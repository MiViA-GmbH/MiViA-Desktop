use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use mivia_plugin_sdk::v1::{Problem, ProblemKind, Text};
use mivia_ports::ipc::plugins::PluginStatus;

const FIRST_RETRY: Duration = Duration::from_secs(10);
const LAST_RETRY: Duration = Duration::from_hours(1);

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
            problem: self.problem.is_some(),
        }
    }
}

#[derive(Debug)]
pub(super) struct Wait {
    pause: Duration,
    until: Option<Instant>,
}

#[derive(Debug, Default)]
pub(super) struct Sources {
    pub(super) running: HashMap<Key, u32>,
    pub(super) waiting: HashMap<Key, Wait>,
    pub(super) statuses: HashMap<Key, StatusEntry>,
    added: HashMap<Key, u32>,
    pub(super) held: HashSet<String>,
    pub(super) restart: HashSet<Key>,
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
    pub(super) fn added(&mut self, key: Key) {
        *self.added.entry(key).or_default() += 1;
    }

    pub(super) fn take_added(&mut self, key: &Key) -> u32 {
        self.added.remove(key).unwrap_or_default()
    }

    pub(super) fn is_running(&self, plugin: &str) -> bool {
        self.running.keys().any(|key| key.plugin == plugin)
    }

    pub(super) fn may_start(&self, key: &Key, now: Instant) -> bool {
        self.waiting
            .get(key)
            .is_none_or(|wait| wait.until.is_some_and(|until| until <= now))
    }

    pub(super) fn failed(&mut self, key: &Key, kind: ProblemKind, now: Instant) {
        let before = self.waiting.get(key).map(|wait| wait.pause * 2);
        let pause = before.unwrap_or(FIRST_RETRY).min(LAST_RETRY);
        let until = is_worth_a_retry(kind).then(|| now + pause);
        self.waiting.insert(key.clone(), Wait { pause, until });
    }

    pub(super) fn try_again(&mut self, plugin: &str) {
        self.waiting.retain(|key, _| key.plugin != plugin);
    }

    pub(super) fn forget(&mut self, plugin: &str) {
        self.running.retain(|key, _| key.plugin != plugin);
        self.waiting.retain(|key, _| key.plugin != plugin);
        self.statuses.retain(|key, _| key.plugin != plugin);
        self.added.retain(|key, _| key.plugin != plugin);
        self.restart.retain(|key| key.plugin != plugin);
    }
}

#[cfg(test)]
mod tests {
    use super::{FIRST_RETRY, Instant, Key, LAST_RETRY, ProblemKind, Sources};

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
        sources.try_again("a");
        assert!(sources.may_start(&key, now));
    }

    #[test]
    fn images_are_counted_per_series() {
        let mut sources = Sources::default();
        let key = Key::new("a", "7");
        sources.added(key.clone());
        sources.added(key.clone());
        assert_eq!(sources.take_added(&key), 2);
        assert_eq!(sources.take_added(&key), 0);
    }
}
