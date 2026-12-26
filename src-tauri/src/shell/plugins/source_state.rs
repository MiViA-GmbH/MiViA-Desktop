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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Added {
    pub(super) label: String,
    pub(super) since: String,
    pub(super) at: Instant,
}

#[derive(Debug)]
pub(super) struct Closed {
    pub(super) closed_at: String,
    pub(super) labels: Vec<String>,
}

impl Added {
    pub(super) fn is_in(&self, closed: &[Closed]) -> bool {
        closed
            .iter()
            .any(|series| series.closed_at >= self.since && series.labels.contains(&self.label))
    }
}

#[derive(Debug, Default)]
pub(super) struct Sources {
    pub(super) running: HashMap<Key, Started>,
    pub(super) starting: HashSet<Key>,
    pub(super) waiting: HashMap<Key, Wait>,
    saved: HashMap<String, u32>,
    pub(super) statuses: HashMap<Key, StatusEntry>,
    added: HashMap<Key, Vec<Added>>,
    pub(super) held: HashSet<String>,
    unreadable: HashSet<String>,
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
    pub(super) fn is_newly_unreadable(&mut self, plugin: &str) -> bool {
        self.unreadable.insert(plugin.to_owned())
    }

    pub(super) fn readable(&mut self, plugin: &str) {
        self.unreadable.remove(plugin);
    }

    pub(super) fn added(&mut self, key: Key, image: Added) {
        self.added.entry(key).or_default().push(image);
    }

    pub(super) fn unnoticed(&mut self, key: &Key, now: Instant) -> Vec<Added> {
        let Some(added) = self.added.get_mut(key) else {
            return Vec::new();
        };
        added.retain(|image| now.duration_since(image.at) < NOTICED_BY_THEN);
        added.clone()
    }

    pub(super) fn noticed(&mut self, key: &Key, images: &[Added]) {
        if let Some(added) = self.added.get_mut(key) {
            added.retain(|image| !images.contains(image));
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
    use super::super::kept::Settings;
    use super::{
        Added, Closed, FIRST_RETRY, Instant, KeptSource, Key, LAST_RETRY, NOTICED_BY_THEN,
        ProblemKind, STEADY, Sources, Started,
    };

    fn kept(address: &str) -> KeptSource {
        KeptSource {
            provider: "camera".to_owned(),
            settings: Settings {
                values: [("address".to_owned(), address.into())].into(),
                ..Settings::default()
            },
        }
    }

    fn added(label: &str, at: Instant) -> Added {
        Added {
            label: label.to_owned(),
            since: "2026-01-02".to_owned(),
            at,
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
    fn unreadable_settings_are_reported_once_until_they_can_be_read() {
        let mut sources = Sources::default();
        assert!(sources.is_newly_unreadable("a"));
        assert!(!sources.is_newly_unreadable("a"));
        assert!(sources.is_newly_unreadable("b"));
        sources.readable("a");
        assert!(sources.is_newly_unreadable("a"));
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
        let first = [added("1.png", now), added("2.png", now)];
        for image in first.clone() {
            sources.added(key.clone(), image);
        }
        assert_eq!(sources.unnoticed(&key, now), first);
        let again = added("1.png", now + NOTICED_BY_THEN / 2);
        sources.added(key.clone(), again.clone());
        assert_eq!(sources.unnoticed(&key, now).len(), 3);
        sources.noticed(&key, &first);
        assert_eq!(sources.unnoticed(&key, now), [again]);
        assert_eq!(sources.unnoticed(&key, now + NOTICED_BY_THEN * 2), []);
        assert_eq!(sources.unnoticed(&Key::new("b", "7"), now), []);
    }

    #[test]
    fn an_older_series_with_the_same_names_does_not_count() {
        let image = added("1.png", Instant::now());
        let closed = |closed_at: &str| Closed {
            closed_at: closed_at.to_owned(),
            labels: vec!["1.png".to_owned()],
        };
        assert!(!image.is_in(&[closed("2026-01-01")]));
        assert!(image.is_in(&[closed("2026-01-01"), closed("2026-01-03")]));
    }
}
