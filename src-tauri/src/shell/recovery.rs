use std::path::{Path, PathBuf};
use std::sync::Arc;

use mivia_domain::ids::Timestamp;
use mivia_domain::naming::Language;
use mivia_ports::store::history::{NewEvent, Trigger};
use mivia_ports::store::{AccountScope, StoreExt};
use mivia_store::{
    Health, OpenError, SqliteStore, StoreConfig, newest_backup, quarantine_corrupt, restore_backup,
};
use tokio::task::spawn_blocking;

use super::cx::now;
use super::feed::Feed;
use super::locale::system_language;
use super::text::t;

const TITLE: &str = "MiViA Desktop";
const DAMAGED_MARK: &str = "mivia.db.damaged";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Question {
    RestoreBackup { date: String },
    StartEmpty,
}

#[derive(Debug, PartialEq, Eq)]
enum Repair {
    FromBackup { date: String },
    Empty,
    Refused,
}

struct Data {
    database: PathBuf,
    backups: PathBuf,
    damaged_mark: PathBuf,
    observer: Arc<Feed>,
}

impl Data {
    async fn open(&self) -> Result<SqliteStore, OpenError> {
        let observer = Arc::clone(&self.observer);
        SqliteStore::open(&self.database, StoreConfig::production(), observer).await
    }

    async fn open_unmarked(&self) -> Result<SqliteStore, OpenError> {
        if self.damaged_mark.exists() {
            return Err(OpenError::Corrupt("found by the last check".to_owned()));
        }
        self.open().await
    }

    async fn repair(&self) -> Result<Option<SqliteStore>, String> {
        let repair = repair_with_dialogs(self.database.clone(), self.backups.clone()).await?;
        if repair == Repair::Refused {
            return Ok(None);
        }
        let store = self.open().await.map_err(|error| format!("{error:?}"))?;
        std::fs::remove_file(&self.damaged_mark).ok();
        tracing::warn!(?repair, "store.repaired");
        if let Repair::FromBackup { date } = &repair {
            log_restore(&store, date).await;
        }
        Ok(Some(store))
    }
}

pub(super) async fn open_store(data_dir: &Path, observer: Feed) -> Option<SqliteStore> {
    let data = Data {
        database: data_dir.join("mivia.db"),
        backups: data_dir.join("backups"),
        damaged_mark: data_dir.join(DAMAGED_MARK),
        observer: Arc::new(observer),
    };
    let error = match data.open_unmarked().await {
        Ok(store) => return Some(store),
        Err(error) => error,
    };
    tracing::error!(?error, "store.openFailed");
    if !matches!(error, OpenError::Corrupt(_)) {
        show(move |language| refusal(&error, language)).await;
        return None;
    }
    match data.repair().await {
        Ok(store) => store,
        Err(problem) => {
            tracing::error!(%problem, "store.repairFailed");
            show(|language| t!("desktop.native.data.failed", language)).await;
            None
        }
    }
}

pub(super) async fn check(store: &SqliteStore, data_dir: &Path) {
    match store.check().await {
        Ok(Health::Good) => tracing::info!("store.checked"),
        Ok(Health::SearchDamaged(problem)) => {
            let rebuilt = store.rebuild_search().await;
            tracing::warn!(%problem, ?rebuilt, "store.searchRebuilt");
        }
        Ok(Health::Damaged(problems)) => {
            tracing::error!(?problems, "store.damaged");
            if let Err(error) = std::fs::write(data_dir.join(DAMAGED_MARK), b"") {
                tracing::warn!(%error, "store.damageNotMarked");
            }
        }
        Err(error) => tracing::warn!(?error, "store.checkFailed"),
    }
}

async fn show(text: impl FnOnce(Language) -> String + Send + 'static) {
    let shown = spawn_blocking(move || mivia_os::show_error(TITLE, &text(system_language())));
    drop(shown.await);
}

fn refusal(error: &OpenError, language: Language) -> String {
    if matches!(error, OpenError::NewerSchema { .. }) {
        t!("desktop.native.data.newer", language)
    } else if *error == OpenError::DiskFull {
        t!("desktop.native.data.fullDisk", language)
    } else {
        t!("desktop.native.data.unavailable", language)
    }
}

async fn log_restore(store: &SqliteStore, date: &str) {
    let mut event = NewEvent::new("backup_restored", Trigger::User, now());
    event.after = Some(serde_json::json!({ "backup": date }).to_string());
    let logged = store
        .write(move |tx| match tx.accounts().active()? {
            Some(account) => tx.history(AccountScope(account)).log(&event),
            None => Ok(()),
        })
        .await;
    if let Err(error) = logged {
        tracing::warn!(?error, "backup.restoreNotLogged");
    }
}

async fn repair_with_dialogs(database: PathBuf, backups: PathBuf) -> Result<Repair, String> {
    let repair = spawn_blocking(move || {
        let language = system_language();
        let ask = |question: &Question| confirm(question, language);
        repair(&database, &backups, now(), ask)
    });
    repair.await.map_err(|error| error.to_string())?
}

fn shown_date(date: &str, language: Language) -> String {
    match language {
        Language::En => date.to_owned(),
        Language::De => date.rsplit('-').collect::<Vec<_>>().join("."),
    }
}

fn confirm(question: &Question, language: Language) -> bool {
    let (text, accept, cancel) = match question {
        Question::RestoreBackup { date } => (
            t!("desktop.native.data.damaged", language)
                .replace("{{date}}", &shown_date(date, language)),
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
) -> Result<Repair, String> {
    if let Some(backup) = newest_backup(backups) {
        let date = backup.date;
        if ask(&Question::RestoreBackup { date: date.clone() }) {
            restore_backup(&backup.path, database, at).map_err(|error| format!("{error:?}"))?;
            return Ok(Repair::FromBackup { date });
        }
    }
    if !ask(&Question::StartEmpty) {
        return Ok(Repair::Refused);
    }
    quarantine_corrupt(database, at).map_err(|error| error.to_string())?;
    Ok(Repair::Empty)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use mivia_domain::ids::Timestamp;
    use mivia_store::{SqliteStore, StoreConfig, daily_backup_name, verify_backup};
    use tempfile::TempDir;

    use super::super::feed;
    use super::{DAMAGED_MARK, Language, Question, Repair, check, open_store, repair, shown_date};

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

    fn answer(dir: &TempDir, accepted: &Question) -> (Result<Repair, String>, Vec<Question>) {
        let asked = RefCell::new(Vec::new());
        let (database, backups) = (dir.path().join("mivia.db"), dir.path().join("backups"));
        let repaired = repair(&database, &backups, AT, |question| {
            let yes = question == accepted;
            asked.borrow_mut().push(question.clone());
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
        let date = "2026-12-20".to_owned();
        assert_eq!(repaired, Ok(Repair::FromBackup { date }));
        assert_eq!(asked, [restore("2026-12-20")]);
        assert_eq!(verify_backup(&dir.path().join("mivia.db")), Ok(1));
        let kept = fs::read(dir.path().join("mivia.db.before-restore-7")).unwrap();
        assert_eq!(kept, b"damaged");
    }

    #[tokio::test]
    async fn starting_empty_keeps_the_damaged_file_under_another_name() {
        let dir = damaged(Some("2026-12-20")).await;
        let (repaired, asked) = answer(&dir, &Question::StartEmpty);
        assert_eq!(repaired, Ok(Repair::Empty));
        assert_eq!(asked, [restore("2026-12-20"), Question::StartEmpty]);
        assert!(!dir.path().join("mivia.db").exists());
        assert!(dir.path().join("mivia.db.corrupt-7").exists());
    }

    #[tokio::test]
    async fn nothing_is_touched_when_every_question_is_refused() {
        let dir = damaged(None).await;
        let (repaired, asked) = answer(&dir, &restore("never"));
        assert_eq!(
            (repaired, asked),
            (Ok(Repair::Refused), vec![Question::StartEmpty])
        );
        assert_eq!(fs::read(dir.path().join("mivia.db")).unwrap(), b"damaged");
    }

    #[test]
    fn dates_are_shown_the_way_the_language_writes_them() {
        assert_eq!(shown_date("2026-12-24", Language::De), "24.12.2026");
        assert_eq!(shown_date("2026-12-24", Language::En), "2026-12-24");
    }

    #[tokio::test]
    async fn a_healthy_store_opens_and_leaves_no_mark() {
        let dir = tempfile::tempdir().unwrap();
        let (observer, _commits) = feed::channel();
        let store = open_store(dir.path(), observer).await.unwrap();
        check(&store, dir.path()).await;
        assert!(!dir.path().join(DAMAGED_MARK).exists());
    }

    #[test]
    fn every_text_exists_in_both_languages() {
        for language in [Language::En, Language::De] {
            let texts = [
                super::t!("desktop.native.data.close", language),
                super::t!("desktop.native.data.damaged", language),
                super::t!("desktop.native.data.empty", language),
                super::t!("desktop.native.data.failed", language),
                super::t!("desktop.native.data.fullDisk", language),
                super::t!("desktop.native.data.newer", language),
                super::t!("desktop.native.data.restore", language),
                super::t!("desktop.native.data.skip", language),
                super::t!("desktop.native.data.unavailable", language),
                super::t!("desktop.native.data.withoutData", language),
            ];
            assert!(texts.iter().all(|text| !text.starts_with("desktop.")));
        }
    }
}
