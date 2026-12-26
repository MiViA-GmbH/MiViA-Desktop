use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use mivia_plugin_sdk::v1::{Problem, ProblemKind, Text};
use mivia_ports::ipc::plugins::PluginStatus;

use super::kept::KeptSource;

const FIRST_RETRY: Duration = Duration::from_secs(10);
const LAST_RETRY: Duration = Duration::from_hours(1);
const STEADY: Duration = Duration::from_mins(10);
const NOTICED_BY_THEN: Duration = Duration::from_mins(10);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    pub(super) plugin: String,
    pub(super) source: String,
}

impl Key {
    pub(super) fn new(plugin: &str, source: &str) -> Self {
        Self {
            plugin: plugin.to_owned(),
            source: source.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct StatusEntry {
    pub(super) text: Option<Text>,
    pub(super) problem: Option<Problem>,
}

impl StatusEntry {
    pub(super) fn view(&self, language: &str) -> PluginStatus {
        let problem = self.problem.as_ref().map(|problem| problem.shown(language));
        let text = self.text.as_ref().map(|text| text.shown(language));
        let shown = problem.or(text).filter(|text| !text.is_empty());
        PluginStatus {
            text: shown.map(str::to_owned),
            code: None,
            problem: self.problem.is_some(),
        }
    }
}

#[derive(Debug)]
pub(super) struct Wait {
    pause: Duration,
    until: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Started {
    pub(super) pid: u32,
    pub(super) with: KeptSource,
    pub(super) at: Instant,
}

impl Started {
    pub(super) fn is_current(&self, pid: Option<u32>, wanted: Option<&KeptSource>) -> bool {
        pid == Some(self.pid) && wanted == Some(&self.with)
    }
}

#[derive(Debug, Default)]
pub(super) struct Sources {
    pub(super) running: HashMap<Key, Started>,
    pub(super) starting: HashSet<Key>,
    pub(super) waiting: HashMap<Key, Wait>,
    saved: HashMap<String, u32>,
    pub(super) statuses: HashMap<Key, StatusEntry>,
    added: HashMap<Key, Vec<(String, Instant)>>,
    pub(super) held: HashSet<String>,
    pub(super) closing: bool,
}

const fn is_worth_a_retry(kind: ProblemKind) -> bool {
    matches!(
        kind,
        ProblemKind::Connection
            | ProblemKind::Resources
            | ProblemKind::Other
            | ProblemKind::Unspecified
    )
}

impl Sources {
    pub(super) fn added(&mut self, key: Key, file_name: String, now: Instant) {
        self.added.entry(key).or_default().push((file_name, now));
    }

    pub(super) fn unnoticed(&mut self, key: &Key, now: Instant) -> Vec<String> {
        let Some(added) = self.added.get_mut(key) else {
            return Vec::new();
        };
        added.retain(|(_, at)| now.duration_since(*at) < NOTICED_BY_THEN);
        added.iter().map(|(name, _)| name.clone()).collect()
    }

    pub(super) fn noticed(&mut self, key: &Key, names: &[String]) {
        if let Some(added) = self.added.get_mut(key) {
            added.retain(|(name, _)| !names.contains(name));
        }
    }

    pub(super) fn is_running(&self, plugin: &str) -> bool {
        let mut busy = self.running.keys().chain(&self.starting);
        busy.any(|key| key.plugin == plugin)
    }

    pub(super) fn may_start(&self, key: &Key, now: Instant) -> bool {
        self.waiting
            .get(key)
            .is_none_or(|wait| wait.until.is_some_and(|until| until <= now))
    }

    pub(super) fn times_saved(&self, plugin: &str) -> u32 {
        self.saved.get(plugin).copied().unwrap_or_default()
    }

    pub(super) fn failed(&mut self, key: &Key, kind: ProblemKind, now: Instant) {
        let before = self.waiting.get(key).map(|wait| wait.pause * 2);
        let pause = before.unwrap_or(FIRST_RETRY).min(LAST_RETRY);
        let until = is_worth_a_retry(kind).then(|| now + pause);
        self.waiting.insert(key.clone(), Wait { pause, until });
    }

    pub(super) fn ended(&mut self, key: &Key, now: Instant) {
        let started = self.running.remove(key);
        if started.is_some_and(|started| now.duration_since(started.at) >= STEADY) {
            self.waiting.remove(key);
        }
    }

    pub(super) fn try_again(&mut self, plugin: &str) {
        *self.saved.entry(plugin.to_owned()).or_default() += 1;
        self.waiting.retain(|key, _| key.plugin != plugin);
    }

    pub(super) fn forget(&mut self, plugin: &str) {
        self.running.retain(|key, _| key.plugin != plugin);
        self.waiting.retain(|key, _| key.plugin != plugin);
        self.statuses.retain(|key, _| key.plugin != plugin);
        self.added.retain(|key, _| key.plugin != plugin);
    }
}

#[cfg(test)]
mod tests {
    use super::super::kept::Sealed;
    use super::{
        FIRST_RETRY, Instant, KeptSource, Key, LAST_RETRY, NOTICED_BY_THEN, ProblemKind, STEADY,
        Sources, Started,
    };

    fn kept(address: &str) -> KeptSource {
        KeptSource {
            provider: "camera".to_owned(),
            values: [("address".to_owned(), address.into())].into(),
            secrets: Sealed::default(),
        }
    }

    #[test]
    fn only_a_source_that_ran_for_a_while_starts_again_soon() {
        let mut sources = Sources::default();
        let key = Key::new("a", "7");
        let now = Instant::now();
        let mut crash_after = |lasted| {
            let started = Started {
                pid: 5,
                with: kept("a"),
                at: now,
            };
            sources.running.insert(key.clone(), started);
            sources.ended(&key, now + lasted);
            sources.failed(&key, ProblemKind::Other, now);
            sources.may_start(&key, now + FIRST_RETRY)
        };
        assert!(crash_after(FIRST_RETRY));
        assert!(!crash_after(FIRST_RETRY));
        assert!(crash_after(STEADY));
    }

    #[test]
    fn a_failed_source_waits_longer_each_time() {
        let mut sources = Sources::default();
        let key = Key::new("a", "7");
        let now = Instant::now();
        assert!(sources.may_start(&key, now));
        let mut pause = FIRST_RETRY;
        for _ in 0..12 {
            sources.failed(&key, ProblemKind::Connection, now);
            assert!(!sources.may_start(&key, now));
            assert!(!sources.may_start(&key, now + pause / 2));
            assert!(sources.may_start(&key, now + pause));
            pause = (pause * 2).min(LAST_RETRY);
        }
        assert_eq!(pause, LAST_RETRY);
    }

    #[test]
    fn a_wrong_password_waits_for_new_settings() {
        let mut sources = Sources::default();
        let key = Key::new("a", "7");
        let now = Instant::now();
        sources.failed(&key, ProblemKind::SignIn, now);
        assert!(!sources.may_start(&key, now + LAST_RETRY * 10));
        sources.try_again("b");
        assert!(!sources.may_start(&key, now));
        let before = sources.times_saved("a");
        sources.try_again("a");
        assert!(sources.may_start(&key, now));
        assert_ne!(sources.times_saved("a"), before);
        assert_eq!(sources.times_saved("c"), 0);
    }

    #[test]
    fn a_source_with_other_settings_is_started_again() {
        let started = Started {
            pid: 5,
            with: kept("a"),
            at: Instant::now(),
        };
        assert!(started.is_current(Some(5), Some(&kept("a"))));
        assert!(!started.is_current(Some(5), Some(&kept("b"))));
        assert!(!started.is_current(Some(6), Some(&kept("a"))));
        assert!(!started.is_current(Some(5), None));
    }

    #[test]
    fn a_plugin_is_needed_while_its_source_starts() {
        let mut sources = Sources::default();
        assert!(!sources.is_running("a"));
        sources.starting.insert(Key::new("a", "7"));
        assert!(sources.is_running("a"));
        assert!(!sources.is_running("b"));
    }

    #[test]
    fn images_wait_until_the_app_has_noticed_them() {
        let mut sources = Sources::default();
        let key = Key::new("a", "7");
        let now = Instant::now();
        for name in ["1.png", "2.png"] {
            sources.added(key.clone(), name.to_owned(), now);
        }
        let first = sources.unnoticed(&key, now);
        assert_eq!(first, ["1.png", "2.png"]);
        sources.added(key.clone(), "3.png".to_owned(), now + NOTICED_BY_THEN / 2);
        assert_eq!(sources.unnoticed(&key, now).len(), 3);
        sources.noticed(&key, &first);
        assert_eq!(sources.unnoticed(&key, now), ["3.png"]);
        assert_eq!(
            sources.unnoticed(&key, now + NOTICED_BY_THEN * 2),
            Vec::<String>::new()
        );
        assert_eq!(
            sources.unnoticed(&Key::new("b", "7"), now),
            Vec::<String>::new()
        );
    }
}
