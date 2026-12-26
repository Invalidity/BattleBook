//! AQW's daily and weekly resets, and the checklist of Ultras done since.
//!
//! The rules and their sources are in `data/resets.yaml`. They're in the
//! server's time zone, so every calculation here goes through that zone and
//! comes out as a [`Timestamp`], which is the same moment everywhere. The
//! player's own time zone only matters when a time is shown.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::{Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::ultras::{Source, Status};

/// The reset rules that ship with BattleBook, embedded at build time.
pub const BUNDLED_RESETS_YAML: &str = include_str!("../../../data/resets.yaml");

pub const SCHEMA_VERSION: u32 = 1;

/// How often a boss's quest resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetKind {
    Weekly,
    Daily,
}

impl ResetKind {
    pub const ALL: [Self; 2] = [Self::Weekly, Self::Daily];

    pub fn label(self) -> &'static str {
        match self {
            Self::Weekly => "Weekly",
            Self::Daily => "Daily",
        }
    }
}

/// One line about the resets, with what backs it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResetFact {
    pub text: String,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetFile {
    schema: u32,
    license: String,
    sources: Vec<Source>,
    time_zone: String,
    daily: DailyRule,
    weekly: WeeklyRule,
    facts: Vec<ResetFact>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyRule {
    at: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WeeklyRule {
    day: Day,
    at: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl From<Day> for Weekday {
    fn from(day: Day) -> Self {
        match day {
            Day::Monday => Self::Monday,
            Day::Tuesday => Self::Tuesday,
            Day::Wednesday => Self::Wednesday,
            Day::Thursday => Self::Thursday,
            Day::Friday => Self::Friday,
            Day::Saturday => Self::Saturday,
            Day::Sunday => Self::Sunday,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ResetError {
    #[error("resets.yaml does not parse: {0}")]
    Parse(#[from] serde_yaml_ng::Error),
    #[error("resets.yaml: {0}")]
    Invalid(String),
}

/// When the daily and weekly quests reset, checked and ready to use.
#[derive(Debug, Clone)]
pub struct ResetBook {
    pub license: String,
    pub sources: Vec<Source>,
    pub facts: Vec<ResetFact>,
    zone: TimeZone,
    daily_at: Time,
    weekly_on: Weekday,
    weekly_at: Time,
}

impl ResetBook {
    /// Loads the copy compiled into the binary.
    pub fn bundled() -> Result<Self, ResetError> {
        Self::from_yaml(BUNDLED_RESETS_YAML)
    }

    /// Parses YAML text and checks its times and sources.
    pub fn from_yaml(text: &str) -> Result<Self, ResetError> {
        let file: ResetFile = serde_yaml_ng::from_str(text)?;
        let invalid = |problem: String| Err(ResetError::Invalid(problem));
        if file.schema != SCHEMA_VERSION {
            return invalid(format!("unsupported schema version {}", file.schema));
        }
        let ids: BTreeSet<&str> = file.sources.iter().map(|s| s.id.as_str()).collect();
        for fact in &file.facts {
            let cited: BTreeSet<&str> = fact.sources.iter().map(String::as_str).collect();
            if let Some(unknown) = cited.difference(&ids).next() {
                return invalid(format!(
                    "\"{}\" cites unknown source `{unknown}`",
                    fact.text
                ));
            }
            let needed = match fact.status {
                Status::Confirmed | Status::Disputed => 2,
                Status::Unconfirmed => 1,
                Status::Inference => 0,
            };
            if cited.len() < needed {
                return invalid(format!("\"{}\" needs {needed} source(s)", fact.text));
            }
        }
        let time = |at: &str| {
            at.parse::<Time>()
                .map_err(|e| ResetError::Invalid(format!("bad time {at:?}: {e}")))
        };
        let zone = TimeZone::get(&file.time_zone)
            .map_err(|e| ResetError::Invalid(format!("bad time zone: {e}")))?;
        Ok(Self {
            zone,
            daily_at: time(&file.daily.at)?,
            weekly_on: file.weekly.day.into(),
            weekly_at: time(&file.weekly.at)?,
            license: file.license,
            sources: file.sources,
            facts: file.facts,
        })
    }

    /// The first reset after `now`. At the moment of a reset that's the one
    /// after it.
    pub fn next(&self, kind: ResetKind, now: Timestamp) -> Timestamp {
        self.around(kind, now)
            .find(|at| *at > now)
            .expect("a reset within eight days")
    }

    /// The latest reset at or before `now`.
    pub fn last(&self, kind: ResetKind, now: Timestamp) -> Timestamp {
        self.around(kind, now)
            .take_while(|at| *at <= now)
            .last()
            .expect("a reset in the last eight days")
    }

    /// The resets from eight server days before `now` to eight after, in
    /// order. Each is worked out from its own date, so a day of 23 or 25
    /// hours when the clocks change needs no special case.
    fn around(&self, kind: ResetKind, now: Timestamp) -> impl Iterator<Item = Timestamp> + '_ {
        let today = now.to_zoned_datetime(self.zone.clone()).date();
        (-8..=8).filter_map(move |days: i32| {
            let date = today.checked_add(days.days()).ok()?;
            let at = match kind {
                ResetKind::Daily => self.daily_at,
                ResetKind::Weekly if date.weekday() == self.weekly_on => self.weekly_at,
                ResetKind::Weekly => return None,
            };
            let reset = date.to_datetime(at).to_zoned_datetime(self.zone.clone());
            Some(reset.ok()?.timestamp())
        })
    }
}

/// The Ultras ticked off, by card id, each with when it was ticked. A tick
/// counts until that Ultra's next reset, so nothing has to run at the reset
/// itself: a list opened a week later reads right too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checklist {
    done: BTreeMap<String, Timestamp>,
}

impl Checklist {
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a checklist always serializes")
    }

    /// Whether the Ultra was ticked since its last reset. A tick from a time
    /// after the next reset, left by a clock that was set wrong, doesn't
    /// count.
    pub fn is_done(&self, book: &ResetBook, id: &str, kind: ResetKind, now: Timestamp) -> bool {
        self.done
            .get(id)
            .is_some_and(|at| *at >= book.last(kind, now) && *at < book.next(kind, now))
    }

    /// Ticks or unticks an Ultra.
    pub fn set(&mut self, id: &str, done: bool, now: Timestamp) {
        if done {
            self.done.insert(id.to_string(), now);
        } else {
            self.done.remove(id);
        }
    }
}

/// A countdown to the second: "5d 02h 07m 09s", without the days or hours
/// when there are none left.
pub fn countdown(left: SignedDuration) -> String {
    let s = left.as_secs().max(0);
    let (d, h, m, s) = (s / 86_400, s / 3600 % 24, s / 60 % 60, s % 60);
    match (d, h) {
        (0, 0) => format!("{m}m {s:02}s"),
        (0, _) => format!("{h}h {m:02}m {s:02}s"),
        _ => format!("{d}d {h:02}h {m:02}m {s:02}s"),
    }
}

/// A moment as a day and time in `zone`: "Fri, Jan 1 at 1:01 PM".
pub fn local_time(at: Timestamp, zone: &TimeZone) -> String {
    at.to_zoned_datetime(zone.clone())
        .strftime("%a, %b %-d at %-I:%M %p")
        .to_string()
}
