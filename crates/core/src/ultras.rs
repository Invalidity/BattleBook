//! Ultra boss mechanics cards.
//!
//! Every line on a card carries a [`Status`] and the ids of the sources that
//! back it, so the app can show how far a line can be trusted.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

use crate::resets::ResetKind;

/// The curated Ultra data that ships with BattleBook, embedded at build time.
pub const BUNDLED_ULTRAS_YAML: &str = include_str!("../../../data/ultras.yaml");

/// How well a line is backed by sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Two or more independent sources agree.
    Confirmed,
    /// Sources disagree; the line states each version with its source.
    Disputed,
    /// Only one source says so, or a detail no second source checks.
    Unconfirmed,
    /// Our own reading of the data. No guide states it.
    Inference,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Confirmed => "Confirmed",
            Status::Disputed => "Disputed",
            Status::Unconfirmed => "Unconfirmed",
            Status::Inference => "Our reading",
        }
    }
}

/// What part of the fight a line is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactKind {
    Stat,
    Timer,
    Phase,
    Ability,
    Taunt,
    Comp,
    Tip,
}

impl FactKind {
    pub fn label(self) -> &'static str {
        match self {
            FactKind::Stat => "Stat",
            FactKind::Timer => "Timer",
            FactKind::Phase => "Phase",
            FactKind::Ability => "Ability",
            FactKind::Taunt => "Taunt",
            FactKind::Comp => "Comp",
            FactKind::Tip => "Tip",
        }
    }
}

/// A source the cards cite.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Source {
    pub id: String,
    pub title: String,
    /// Who keeps the source, for credit.
    #[serde(default)]
    pub author: Option<String>,
    /// Where to find the author, such as a profile page.
    #[serde(default)]
    pub author_url: Option<String>,
    pub url: String,
    /// When the source was last checked or last edited, as YYYY-MM-DD.
    #[serde(default)]
    pub as_of: Option<String>,
    /// People whose videos the source embeds and credits, such as the
    /// fight videos on a guild guide page.
    #[serde(default)]
    pub video_credits: Vec<String>,
    /// Anything worth knowing about the source, such as a guide that names
    /// no writer.
    #[serde(default)]
    pub note: Option<String>,
}

/// One line on a card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Fact {
    pub kind: FactKind,
    pub text: String,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A class slot in a team comp.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CompSlot {
    pub class: String,
    #[serde(default)]
    pub enhancements: Option<String>,
    #[serde(default)]
    pub job: Option<String>,
}

/// A team comp as one source gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Comp {
    pub label: String,
    pub source: String,
    pub slots: Vec<CompSlot>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A hard fight timer, such as Darkon's Curtain Call.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HardTimer {
    pub at_seconds: u32,
    pub ability: String,
}

/// One phase of a fight, for the overlay's phase callout. The first phase has
/// no `starts_at_hp`; each later one starts when the boss's HP drops to or
/// below it. The numbers come from a phase line on the same card, and carry
/// that line's status and sources.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Phase {
    pub name: String,
    #[serde(default)]
    pub starts_at_hp: Option<u64>,
    pub status: Status,
    pub sources: Vec<String>,
}

/// One Ultra boss card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ultra {
    pub id: String,
    pub name: String,
    pub short_name: String,
    /// The map to /join.
    pub join: String,
    /// How often the boss's quest resets.
    pub reset: ResetKind,
    /// Total HP, when a source gives it. Left out when no source does.
    #[serde(default)]
    pub hp: Option<u64>,
    #[serde(default)]
    pub hard_timer: Option<HardTimer>,
    #[serde(default)]
    pub reward: Option<String>,
    /// The fight's phases in order, when a source gives their HP
    /// thresholds. Empty when none does.
    #[serde(default)]
    pub phases: Vec<Phase>,
    pub facts: Vec<Fact>,
    #[serde(default)]
    pub comps: Vec<Comp>,
}

impl Ultra {
    pub fn count(&self, status: Status) -> usize {
        self.facts.iter().filter(|f| f.status == status).count()
    }

    /// The HP at which phase 2, phase 3 and so on start, highest first, as
    /// the fight-state parser takes them.
    pub fn phase_starts(&self) -> Vec<u64> {
        self.phases.iter().filter_map(|p| p.starts_at_hp).collect()
    }

    /// A phase by its number, counting from 1.
    pub fn phase(&self, number: u32) -> Option<&Phase> {
        let index = usize::try_from(number).ok()?.checked_sub(1)?;
        self.phases.get(index)
    }
}

/// The whole `ultras.yaml` file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UltraBook {
    pub schema: u32,
    pub license: String,
    pub sources: Vec<Source>,
    pub ultras: Vec<Ultra>,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("could not read {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("ultras.yaml does not parse: {0}")]
    Parse(#[from] serde_yaml_ng::Error),
    #[error("ultras.yaml has {} problem(s):\n{}", .0.len(), .0.iter().map(|e| format!("  - {e}")).collect::<Vec<_>>().join("\n"))]
    Invalid(Vec<ValidationError>),
}

/// A rule the data breaks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    #[error("unsupported schema version {0}")]
    Schema(u32),
    #[error("duplicate id `{0}`")]
    DuplicateId(String),
    #[error("{ultra}: line \"{text}\" cites unknown source `{source_id}`")]
    UnknownSource {
        ultra: String,
        text: String,
        source_id: String,
    },
    #[error("{ultra}: line \"{text}\" has no sources")]
    NoSources { ultra: String, text: String },
    #[error("{ultra}: line \"{text}\" is marked confirmed but cites fewer than two sources")]
    ConfirmedNeedsTwo { ultra: String, text: String },
    #[error("{ultra}: line \"{text}\" is marked disputed but cites fewer than two sources")]
    DisputedNeedsTwo { ultra: String, text: String },
    #[error("{ultra}: comp \"{label}\" cites unknown source `{source_id}`")]
    UnknownCompSource {
        ultra: String,
        label: String,
        source_id: String,
    },
    #[error("{0}: has no lines")]
    Empty(String),
    #[error("{ultra}: phase \"{name}\" {problem}")]
    BadPhase {
        ultra: String,
        name: String,
        problem: &'static str,
    },
}

pub const SCHEMA_VERSION: u32 = 1;

impl UltraBook {
    /// Parses and validates YAML text.
    pub fn from_yaml(text: &str) -> Result<Self, LoadError> {
        let book: UltraBook = serde_yaml_ng::from_str(text)?;
        let errors = book.validate();
        if errors.is_empty() {
            Ok(book)
        } else {
            Err(LoadError::Invalid(errors))
        }
    }

    /// Loads the copy compiled into the binary.
    pub fn bundled() -> Result<Self, LoadError> {
        Self::from_yaml(BUNDLED_ULTRAS_YAML)
    }

    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, LoadError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|source| LoadError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_yaml(&text)
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    /// Checks the rules CI enforces on the data.
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.schema != SCHEMA_VERSION {
            errors.push(ValidationError::Schema(self.schema));
        }

        let mut source_ids = BTreeSet::new();
        for s in &self.sources {
            if !source_ids.insert(s.id.as_str()) {
                errors.push(ValidationError::DuplicateId(s.id.clone()));
            }
        }

        let mut ultra_ids = BTreeSet::new();
        for u in &self.ultras {
            if !ultra_ids.insert(u.id.as_str()) {
                errors.push(ValidationError::DuplicateId(u.id.clone()));
            }
            if u.facts.is_empty() {
                errors.push(ValidationError::Empty(u.id.clone()));
            }
            for f in &u.facts {
                check_sources(
                    &u.id,
                    &f.text,
                    f.status,
                    &f.sources,
                    &source_ids,
                    &mut errors,
                );
            }
            check_phases(u, &source_ids, &mut errors);
            for c in &u.comps {
                if !source_ids.contains(c.source.as_str()) {
                    errors.push(ValidationError::UnknownCompSource {
                        ultra: u.id.clone(),
                        label: c.label.clone(),
                        source_id: c.source.clone(),
                    });
                }
            }
        }
        errors
    }
}

/// Checks one line's sources against its status.
fn check_sources(
    ultra: &str,
    text: &str,
    status: Status,
    sources: &[String],
    source_ids: &BTreeSet<&str>,
    errors: &mut Vec<ValidationError>,
) {
    let ctx = || (ultra.to_string(), text.to_string());
    if sources.is_empty() && status != Status::Inference {
        let (ultra, text) = ctx();
        errors.push(ValidationError::NoSources { ultra, text });
    }
    for sid in sources {
        if !source_ids.contains(sid.as_str()) {
            let (ultra, text) = ctx();
            errors.push(ValidationError::UnknownSource {
                ultra,
                text,
                source_id: sid.clone(),
            });
        }
    }
    let distinct: BTreeSet<_> = sources.iter().collect();
    if status == Status::Confirmed && distinct.len() < 2 {
        let (ultra, text) = ctx();
        errors.push(ValidationError::ConfirmedNeedsTwo { ultra, text });
    }
    if status == Status::Disputed && distinct.len() < 2 {
        let (ultra, text) = ctx();
        errors.push(ValidationError::DisputedNeedsTwo { ultra, text });
    }
}

/// Checks a card's phases: only the first has no start, the starts go down,
/// and they sit below the card's HP.
fn check_phases(u: &Ultra, source_ids: &BTreeSet<&str>, errors: &mut Vec<ValidationError>) {
    let mut bad = |name: &str, problem| {
        errors.push(ValidationError::BadPhase {
            ultra: u.id.clone(),
            name: name.to_string(),
            problem,
        })
    };
    let mut last: Option<u64> = None;
    for (i, p) in u.phases.iter().enumerate() {
        if p.name.trim().is_empty() {
            bad(&p.name, "has no name");
        }
        match (i, p.starts_at_hp) {
            (0, Some(_)) => bad(&p.name, "is the first phase, so it has no starts_at_hp"),
            (0, None) => {}
            (_, None) => bad(&p.name, "needs starts_at_hp"),
            (_, Some(start)) => {
                if last.is_some_and(|l| start >= l) || u.hp.is_some_and(|hp| start >= hp) {
                    bad(&p.name, "must start below the HP of the phase before it");
                }
                last = Some(start);
            }
        }
    }
    for p in &u.phases {
        let text = format!("phase {}", p.name);
        check_sources(&u.id, &text, p.status, &p.sources, source_ids, errors);
    }
}

/// Formats a whole number with thousands separators: 22222222 -> "22,222,222".
pub fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1,000");
        assert_eq!(group_thousands(22_222_222), "22,222,222");
    }

    #[test]
    fn confirmed_needs_two_sources() {
        let yaml = r#"
schema: 1
license: CC-BY-SA-3.0
sources:
  - { id: wiki, title: Wiki, url: "https://example.org" }
ultras:
  - id: x
    name: X
    short_name: X
    join: x
    reset: weekly
    hp: 1
    facts:
      - { kind: stat, text: "one source", status: confirmed, sources: [wiki] }
      - { kind: stat, text: "ghost", status: unconfirmed, sources: [nope] }
"#;
        let err = UltraBook::from_yaml(yaml).unwrap_err();
        let LoadError::Invalid(errors) = err else {
            panic!("expected validation errors")
        };
        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::ConfirmedNeedsTwo { .. },
                    ValidationError::UnknownSource { source_id, .. },
                ] if source_id == "nope"
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn phases_go_down_and_cite_sources() {
        let yaml = r#"
schema: 1
license: CC-BY-SA-3.0
sources:
  - { id: a, title: A, url: "https://example.org/a" }
  - { id: b, title: B, url: "https://example.org/b" }
ultras:
  - id: x
    name: X
    short_name: X
    join: x
    reset: weekly
    hp: 100
    phases:
      - { name: One, status: confirmed, sources: [a, b] }
      - { name: Two, starts_at_hp: 70, status: confirmed, sources: [a, b] }
      - { name: Three, starts_at_hp: 20, status: unconfirmed, sources: [a] }
    facts:
      - { kind: stat, text: "line", status: unconfirmed, sources: [a] }
"#;
        let book = UltraBook::from_yaml(yaml).unwrap();
        let x = &book.ultras[0];
        assert_eq!(x.phase_starts(), vec![70, 20]);
        assert_eq!(x.phase(2).map(|p| p.name.as_str()), Some("Two"));
        assert_eq!(x.phase(0), None);
        assert_eq!(x.phase(4), None);

        let broken = yaml
            .replace("starts_at_hp: 20", "starts_at_hp: 80")
            .replace("{ name: One,", "{ name: One, starts_at_hp: 100,")
            .replace("sources: [a] }\n    facts", "sources: [c] }\n    facts");
        let LoadError::Invalid(errors) = UltraBook::from_yaml(&broken).unwrap_err() else {
            panic!("expected validation errors")
        };
        let problems: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(
            problems,
            [
                "x: phase \"One\" is the first phase, so it has no starts_at_hp",
                "x: phase \"Three\" must start below the HP of the phase before it",
                "x: line \"phase Three\" cites unknown source `c`",
            ]
        );
    }
}
