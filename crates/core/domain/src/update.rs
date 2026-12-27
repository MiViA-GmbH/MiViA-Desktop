pub use semver::Version;

use semver::BuildMetadata;
use serde::Serialize;
use serde_plain::derive_display_from_serialize;

use crate::ids::{HOUR_MS, MINUTE_MS, SECOND_MS, Timestamp};

pub const FIRST_CHECK_MS: i64 = 60 * SECOND_MS;
pub const CHECK_EVERY_MS: i64 = 6 * HOUR_MS;
pub const CHECK_JITTER_MS: i64 = 30 * MINUTE_MS;
pub const CHECK_GAP_MS: i64 = HOUR_MS;
pub const MANUAL_GAP_MS: i64 = MINUTE_MS;
pub const AUTO_INSTALL_AFTER_MS: i64 = 24 * HOUR_MS;
pub const NOTICE_AFTER_MS: i64 = 72 * HOUR_MS;
pub const USER_IDLE_MS: i64 = 10 * MINUTE_MS;
pub const IDLE_RECHECK_MS: i64 = 30 * MINUTE_MS;
pub const MAX_DOWNLOAD_BYTES: u64 = 300 * 1024 * 1024;
pub const DOWNLOAD_TIMEOUT_MS: i64 = 10 * MINUTE_MS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}

derive_display_from_serialize!(Channel);

impl Channel {
    pub fn of_version(version: &str) -> Self {
        if parse(version).is_some_and(|version| !version.pre.is_empty()) {
            Self::Beta
        } else {
            Self::Stable
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Signature,
    SignedVersion,
    Prerelease,
    UrlPrefix,
    Blocked,
    Authenticode,
    TooLarge,
    Downgrade,
}

pub fn parse(text: &str) -> Option<Version> {
    let text = text.trim();
    let mut version = Version::parse(text.strip_prefix('v').unwrap_or(text)).ok()?;
    version.build = BuildMetadata::EMPTY;
    Some(version)
}

fn listed(version: &Version, list: &[String]) -> bool {
    list.iter()
        .filter_map(|entry| parse(entry))
        .any(|entry| entry == *version)
}

pub struct Rules<'a> {
    pub channel: Channel,
    pub blocked: &'a [String],
    pub prefix: &'a str,
}

pub fn vet(offer: &Offer, current: &str, rules: &Rules<'_>) -> Result<Version, Refusal> {
    let offered = parse(&offer.version).ok_or(Refusal::Downgrade)?;
    if parse(current).is_some_and(|current| offered <= current) {
        return Err(Refusal::Downgrade);
    }
    if rules.channel == Channel::Stable && !offered.pre.is_empty() {
        return Err(Refusal::Prerelease);
    }
    let tail = offer
        .url
        .strip_prefix(rules.prefix)
        .ok_or(Refusal::UrlPrefix)?;
    if tail.is_empty() || tail.contains(['?', '#', '\\']) || tail.contains("..") {
        return Err(Refusal::UrlPrefix);
    }
    if listed(&offered, rules.blocked) {
        return Err(Refusal::Blocked);
    }
    Ok(offered)
}

pub fn too_old(current: &str, min: Option<&str>, blocked: &[String]) -> bool {
    let Some(current) = parse(current) else {
        return false;
    };
    let below = min.and_then(parse).is_some_and(|min| current < min);
    below || listed(&current, blocked)
}

pub fn satisfies(offered: &str, min: Option<&str>) -> bool {
    match (parse(offered), min.and_then(parse)) {
        (Some(offered), Some(min)) => offered >= min,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

pub fn next_check(earliest: Timestamp, last_check: Option<Timestamp>) -> Timestamp {
    last_check.map_or(earliest, |last| earliest.max(last.plus_ms(CHECK_GAP_MS)))
}

pub fn after_check(at: Timestamp, random: u64) -> Timestamp {
    let span = u64::try_from(2 * CHECK_JITTER_MS + 1).unwrap_or(1);
    let jitter = i64::try_from(random % span).unwrap_or(0) - CHECK_JITTER_MS;
    at.plus_ms(CHECK_EVERY_MS + jitter)
}
