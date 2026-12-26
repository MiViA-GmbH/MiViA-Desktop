use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use tauri::AppHandle;
use tauri::http::{Response, StatusCode, header};

use super::blocking;
use super::window::{head, mime};

pub(super) const PREFIX: &str = "own/";
const PLACES: [&str; 3] = ["files", "inbox", "outbox"];

pub(super) async fn serve(
    app: &AppHandle,
    id: String,
    path: String,
    range: Option<String>,
) -> Option<Response<Vec<u8>>> {
    let read = blocking(app, move |plugins| {
        read(&plugins.data_dir(&id), &path, range.as_deref())
    });
    match read.await.ok()? {
        Ok(answer) => Some(answer),
        Err(error) => {
            tracing::warn!(%error, "plugin.fileMissing");
            None
        }
    }
}

fn locate(root: &Path, path: &str) -> Option<PathBuf> {
    let wanted = Path::new(path);
    let mut parts = wanted.components();
    let place = parts.next()?.as_os_str().to_str()?;
    let is_inside = parts.all(|part| matches!(part, Component::Normal(_)));
    let is_allowed = PLACES.contains(&place) && is_inside && !path.contains(':');
    is_allowed.then(|| root.join(wanted))
}

fn read(root: &Path, path: &str, range: Option<&str>) -> io::Result<Response<Vec<u8>>> {
    let file = locate(root, path).ok_or(io::ErrorKind::NotFound)?;
    let mut file = File::open(file)?;
    let size = file.metadata()?.len();
    let kind =
        Some(mime(path)).filter(|kind| kind.starts_with("image/") && *kind != "image/svg+xml");
    let kind = kind.unwrap_or("application/octet-stream");
    let part = range.map(|range| part_of(range, size));
    let (status, from, length) = match part {
        None => (StatusCode::OK, 0, size),
        Some(Some((from, length))) => (StatusCode::PARTIAL_CONTENT, from, length),
        Some(None) => (StatusCode::RANGE_NOT_SATISFIABLE, 0, 0),
    };
    let mut answer = head(status, kind).header(header::ACCEPT_RANGES, "bytes");
    if status == StatusCode::PARTIAL_CONTENT {
        let last = from + length - 1;
        answer = answer.header(header::CONTENT_RANGE, format!("bytes {from}-{last}/{size}"));
    }
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    answer.body(bytes).map_err(io::Error::other)
}

fn part_of(range: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let end = size.checked_sub(1)?;
    let (from, last) = match (from, to) {
        ("", count) => (size.saturating_sub(count.parse().ok()?), end),
        (from, "") => (from.parse().ok()?, end),
        (from, to) => (from.parse().ok()?, to.parse::<u64>().ok()?.min(end)),
    };
    let length = last.checked_sub(from)? + 1;
    Some((from, length))
}

#[cfg(test)]
mod tests {
    use super::{StatusCode, header, locate, read};

    #[test]
    fn only_own_files_are_reachable() {
        let root = std::path::Path::new("root");
        assert!(locate(root, "files/tiles/1/2.png").is_some());
        assert!(locate(root, "files/Größe 1.png").is_some());
        for path in [
            "webview/x",
            "delivered.json",
            "files/../delivered.json",
            "../other/files/a.png",
            "files/c:/a.png",
            "files\\..\\delivered.json",
            "",
        ] {
            assert!(locate(root, path).is_none(), "{path}");
        }
    }

    #[test]
    fn a_part_of_a_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("files")).unwrap();
        std::fs::write(dir.path().join("files").join("a.js"), "0123456789").unwrap();
        let get = |range| read(dir.path(), "files/a.js", range).unwrap();

        let whole = get(None);
        assert_eq!(whole.body(), b"0123456789");
        assert_eq!(
            whole.headers()[header::CONTENT_TYPE],
            "application/octet-stream"
        );
        let part = get(Some("bytes=2-4"));
        assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(part.body(), b"234");
        assert_eq!(part.headers()[header::CONTENT_RANGE], "bytes 2-4/10");
        assert_eq!(get(Some("bytes=8-")).body(), b"89");
        assert_eq!(get(Some("bytes=8-99")).body(), b"89");
        let tail = get(Some("bytes=-3"));
        assert_eq!(tail.body(), b"789");
        assert_eq!(tail.headers()[header::CONTENT_RANGE], "bytes 7-9/10");
        assert_eq!(get(Some("bytes=-99")).body(), b"0123456789");
        for wrong in ["bytes=-0", "bytes=-", "bytes=10-", "bytes=5-2", "lines=1-2"] {
            assert_eq!(get(Some(wrong)).status(), StatusCode::RANGE_NOT_SATISFIABLE);
        }
    }
}
