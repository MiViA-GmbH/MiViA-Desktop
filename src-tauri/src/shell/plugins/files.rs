use std::io;
use std::path::{Path, PathBuf};

use mivia_domain::image_format::has_accepted_extension;
use mivia_domain::path::WinPath;
use mivia_ports::server::plain_result_name;
use uuid::Uuid;

const MAX_COPIES: u32 = 10_000;
const NOT_IN_NAMES: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

pub(super) fn staged(folder: &Path, name: &str) -> io::Result<PathBuf> {
    if plain_result_name(name) {
        Ok(folder.join(name))
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the staged name may hold only letters, digits, dots, dashes and underscores",
        ))
    }
}

pub(super) fn save_image(from: &Path, folder: &WinPath, file_name: &str) -> io::Result<String> {
    let wrong = |text: &'static str| io::Error::new(io::ErrorKind::InvalidInput, text);
    let whole = folder
        .join(file_name)
        .map_err(|_| wrong("the file name is not valid"))?;
    if whole.file_name() != Some(file_name) || file_name.contains(NOT_IN_NAMES) {
        return Err(wrong("the file name is not valid"));
    }
    if !has_accepted_extension(file_name) {
        return Err(wrong("the app cannot analyze this kind of file"));
    }
    let folder = PathBuf::from(folder.to_string());
    let part = folder.join(format!(".{}.part", Uuid::now_v7()));
    let copied = std::fs::copy(from, &part).and_then(|_| place(&part, &folder, file_name));
    if copied.is_err() {
        drop(std::fs::remove_file(&part));
    } else {
        drop(std::fs::remove_file(from));
    }
    copied
}

fn place(part: &Path, folder: &Path, file_name: &str) -> io::Result<String> {
    let (stem, extension) = file_name.rsplit_once('.').unwrap_or((file_name, ""));
    let part = part.to_string_lossy();
    for number in 1..MAX_COPIES {
        let name = if number == 1 {
            file_name.to_owned()
        } else {
            format!("{stem} ({number}).{extension}")
        };
        let target = folder.join(&name);
        match mivia_os::move_without_replace(&part, &target.to_string_lossy()) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::{WinPath, save_image, staged};

    #[test]
    fn an_image_is_moved_and_never_replaces_another_one() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("watched");
        std::fs::create_dir(&folder).unwrap();
        let target = WinPath::parse(folder.to_str().unwrap()).unwrap();
        for (text, name) in [
            ("one", "a.png"),
            ("two", "a (2).png"),
            ("three", "a (3).png"),
        ] {
            let from = dir.path().join("staged.png");
            std::fs::write(&from, text).unwrap();
            assert_eq!(save_image(&from, &target, "a.png").unwrap(), name);
            assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), text);
            assert!(!from.exists());
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
    }

    #[test]
    fn images_saved_at_the_same_time_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("watched");
        std::fs::create_dir(&folder).unwrap();
        let target = WinPath::parse(folder.to_str().unwrap()).unwrap();
        let texts: Vec<String> = (0..24)
            .map(|number| number.to_string().repeat(20_000))
            .collect();
        std::thread::scope(|scope| {
            for (number, text) in texts.iter().enumerate() {
                let from = dir.path().join(format!("{number}.png"));
                std::fs::write(&from, text).unwrap();
                let target = &target;
                scope.spawn(move || save_image(&from, target, "field.png").unwrap());
            }
        });
        let saved = std::fs::read_dir(&folder).unwrap();
        let mut saved: Vec<String> = saved
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
            .collect();
        saved.sort();
        let mut expected = texts;
        expected.sort();
        let sizes = |texts: &[String]| texts.iter().map(String::len).collect::<Vec<_>>();
        assert_eq!(sizes(&saved), sizes(&expected));
        assert!(saved.iter().eq(&expected));
    }

    #[test]
    fn names_stay_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("staged.png");
        std::fs::write(&from, "x").unwrap();
        let target = WinPath::parse(dir.path().to_str().unwrap()).unwrap();
        for name in ["..\\a.png", "sub/a.png", "a.exe", "a.png:stream", ""] {
            assert!(save_image(&from, &target, name).is_err(), "{name}");
        }
        assert!(from.exists());
        for name in [
            "phase map.png",
            "../a.png",
            "a\\b.png",
            ".hidden",
            "c:a.png",
        ] {
            assert!(staged(dir.path(), name).is_err(), "{name}");
        }
    }
}
