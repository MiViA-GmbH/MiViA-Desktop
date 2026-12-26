use std::path::{Path, PathBuf};

use mivia_domain::ids::Timestamp;
use mivia_domain::naming::Language;
use mivia_store::{OpenError, newest_backup, quarantine_corrupt, restore_backup};

use super::cx::now;
use super::locale::system_language;
use super::text::t;

const TITLE: &str = "MiViA Desktop";

#[derive(Debug, PartialEq, Eq)]
enum Question {
    RestoreBackup { date: String },
    StartEmpty,
}

pub(super) async fn recover(database: PathBuf, backups: PathBuf, error: OpenError) -> bool {
    let recovered = tokio::task::spawn_blocking(move || {
        let language = system_language();
        if !matches!(error, OpenError::Corrupt(_)) {
            mivia_os::show_error(TITLE, &refusal(&error, language));
            return false;
        }
        let ask = |question: &Question| confirm(question, language);
        repair(&database, &backups, now(), ask).unwrap_or_else(|problem| {
            tracing::error!(%problem, "store.repairFailed");
            show_failed();
            false
        })
    });
    recovered.await.unwrap_or(false)
}

pub(super) fn show_failed() {
    let text = t!("desktop.native.data.failed", system_language());
    mivia_os::show_error(TITLE, &text);
}

fn refusal(error: &OpenError, language: Language) -> String {
    if matches!(error, OpenError::NewerSchema { .. }) {
        t!("desktop.native.data.newer", language)
    } else {
        t!("desktop.native.data.unavailable", language)
    }
}

fn confirm(question: &Question, language: Language) -> bool {
    let (text, accept, cancel) = match question {
        Question::RestoreBackup { date } => (
            t!("desktop.native.data.damaged", language).replace("{{date}}", date),
            t!("desktop.native.data.restore", language),
            t!("desktop.native.data.skip", language),
        ),
        Question::StartEmpty => (
            t!("desktop.native.data.withoutData", language),
            t!("desktop.native.data.empty", language),
            t!("desktop.native.data.close", language),
        ),
    };
    mivia_os::confirm(0, TITLE, &text, [&accept, &cancel])
}

fn repair(
    database: &Path,
    backups: &Path,
    at: Timestamp,
    ask: impl Fn(&Question) -> bool,
) -> Result<bool, String> {
    if let Some(backup) = newest_backup(backups) {
        let date = backup.date;
        if ask(&Question::RestoreBackup { date }) {
            restore_backup(&backup.path, database, at).map_err(|error| format!("{error:?}"))?;
            return Ok(true);
        }
    }
    if ask(&Question::StartEmpty) {
        quarantine_corrupt(database, at).map_err(|error| error.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use mivia_domain::ids::Timestamp;
    use mivia_store::{SqliteStore, StoreConfig, daily_backup_name, verify_backup};
    use tempfile::TempDir;

    use super::super::feed;
    use super::{Question, repair};

    const AT: Timestamp = Timestamp(7);

    async fn damaged(backup: Option<&str>) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        if let Some(date) = backup {
            let (observer, _commits) = feed::channel();
            let source = dir.path().join("source.db");
            let config = StoreConfig::for_tests();
            let store = SqliteStore::open(&source, config, std::sync::Arc::new(observer))
                .await
                .unwrap();
            let target = backups.join(daily_backup_name(date));
            store.backup_into(target).await.unwrap();
            store.close().await.unwrap();
        }
        fs::write(dir.path().join("mivia.db"), b"damaged").unwrap();
        dir
    }

    fn answer(dir: &TempDir, accepted: &Question) -> (Result<bool, String>, Vec<Question>) {
        let asked = RefCell::new(Vec::new());
        let (database, backups) = (dir.path().join("mivia.db"), dir.path().join("backups"));
        let repaired = repair(&database, &backups, AT, |question| {
            let yes = question == accepted;
            asked.borrow_mut().push(match question {
                Question::RestoreBackup { date } => Question::RestoreBackup { date: date.clone() },
                Question::StartEmpty => Question::StartEmpty,
            });
            yes
        });
        (repaired, asked.into_inner())
    }

    fn restore(date: &str) -> Question {
        Question::RestoreBackup {
            date: date.to_owned(),
        }
    }

    #[tokio::test]
    async fn the_newest_backup_replaces_the_damaged_data_and_the_damaged_file_stays() {
        let dir = damaged(Some("2026-12-20")).await;
        fs::write(dir.path().join("backups/mivia-2026-12-24.db"), b"broken").unwrap();
        let (repaired, asked) = answer(&dir, &restore("2026-12-20"));
        assert_eq!((repaired, asked), (Ok(true), vec![restore("2026-12-20")]));
        assert_eq!(verify_backup(&dir.path().join("mivia.db")), Ok(1));
        let kept = fs::read(dir.path().join("mivia.db.before-restore-7")).unwrap();
        assert_eq!(kept, b"damaged");
    }

    #[tokio::test]
    async fn starting_empty_keeps_the_damaged_file_under_another_name() {
        let dir = damaged(Some("2026-12-20")).await;
        let (repaired, asked) = answer(&dir, &Question::StartEmpty);
        assert_eq!(repaired, Ok(true));
        assert_eq!(asked, [restore("2026-12-20"), Question::StartEmpty]);
        assert!(!dir.path().join("mivia.db").exists());
        assert!(dir.path().join("mivia.db.corrupt-7").exists());
    }

    #[tokio::test]
    async fn nothing_is_touched_when_every_question_is_refused() {
        let dir = damaged(None).await;
        let (repaired, asked) = answer(&dir, &restore("never"));
        assert_eq!((repaired, asked), (Ok(false), vec![Question::StartEmpty]));
        assert_eq!(fs::read(dir.path().join("mivia.db")).unwrap(), b"damaged");
    }
}
