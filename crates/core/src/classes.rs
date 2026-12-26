//! Class skills and skill rotations, contributed as one JSON file per class.
//!
//! The files live in `data/classes/` and are compiled into the app. Every
//! claim in them (a skill's name, whether it applies Focus, a rotation)
//! carries a [`Status`] and the ids of the sources that back it, like the
//! lines on the Ultra cards. The format is described in
//! `docs/wiki/Class-rotation-format.md`.
//!
//! Skill slots use the names the game sends, so a rotation can be matched
//! against the skills the live parser records: `aa` for the auto attack,
//! `a1` to `a4` for the four other skills, and `i1` for the consumable slot
//! (a potion or a scroll such as Scroll of Enrage).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use serde::Deserialize;

use crate::ultras::{Source, Status, UltraBook};

include!(concat!(env!("OUT_DIR"), "/bundled_classes.rs"));

/// The format version the loader reads.
pub const CLASS_SCHEMA_VERSION: u32 = 1;

/// The license every class file is under, the same as `data/ultras.yaml`.
pub const CLASS_LICENSE: &str = "CC-BY-SA-3.0";

/// A class's five active skills, in the order the game and the wiki list
/// them.
pub const SKILL_SLOTS: [&str; 5] = ["aa", "a1", "a2", "a3", "a4"];

/// The consumable slot. A rotation may use it; a class doesn't list it as a
/// skill.
pub const ITEM_SLOT: &str = "i1";

/// The hotbar key a slot sits on: `aa` is key 1, `a1` key 2, and so on to
/// `i1` on key 6. Guides that say "skill 3" mean key 3, `a2`.
///
/// The slot names are confirmed from the probe; that they line up with the
/// keys in this order is our reading.
pub fn hotbar_key(slot: &str) -> Option<u8> {
    match slot {
        "aa" => Some(1),
        "a1" => Some(2),
        "a2" => Some(3),
        "a3" => Some(4),
        "a4" => Some(5),
        "i1" => Some(6),
        _ => None,
    }
}

/// Whether a class taunts at all. Useful when the answer is no, such as a
/// class that lost its taunt in an update.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TauntClaim {
    pub applies: bool,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Whether one skill puts Focus on its target, so the target attacks only
/// the caster.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusClaim {
    pub applies: bool,
    /// How long the Focus lasts, when a source gives it.
    #[serde(default)]
    pub seconds: Option<f64>,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// One active skill.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    /// One of [`SKILL_SLOTS`].
    pub slot: String,
    pub name: String,
    #[serde(default)]
    pub cooldown_seconds: Option<f64>,
    /// Whether the skill applies Focus. Leave it out when no source says.
    #[serde(default)]
    pub focus: Option<FocusClaim>,
    /// How well the name and cooldown are backed.
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// One press in a rotation.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// A skill slot or [`ITEM_SLOT`].
    pub slot: String,
    /// How many presses in a row, such as a guide's "3 (x8)". Leave it out
    /// for one.
    #[serde(default)]
    pub times: Option<u32>,
    #[serde(default)]
    pub note: Option<String>,
}

impl Step {
    /// Presses in a row: `times`, or 1.
    pub fn presses(&self) -> u32 {
        self.times.unwrap_or(1)
    }
}

/// A skill order for one job, such as a taunt loop or plain damage.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rotation {
    /// Unique within the class, like `taunt-loop`.
    pub id: String,
    pub label: String,
    /// The Ultra card id the rotation is for. Leave it out for a rotation
    /// that fits any fight.
    #[serde(default)]
    pub ultra: Option<String>,
    pub steps: Vec<Step>,
    /// Whether the steps repeat from the top.
    #[serde(default)]
    pub repeat: bool,
    /// Whether the steps are a set of skills to use as they come off
    /// cooldown, in no fixed order, as when a guide says "just spam".
    #[serde(default)]
    pub any_order: bool,
    /// Skills to leave out of this rotation.
    #[serde(default)]
    pub skip: Vec<String>,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A line about the class that fits nowhere else.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub text: String,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// One class file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Class {
    pub schema: u32,
    pub license: String,
    /// Lowercase words joined by `-`, the same as the file name.
    pub id: String,
    pub name: String,
    /// Short names players use, like `CAV`.
    #[serde(default)]
    pub aliases: Vec<String>,
    pub sources: Vec<Source>,
    pub skills: Vec<Skill>,
    #[serde(default)]
    pub taunt: Option<TauntClaim>,
    #[serde(default)]
    pub rotations: Vec<Rotation>,
    #[serde(default)]
    pub notes: Vec<Line>,
}

impl Class {
    pub fn skill(&self, slot: &str) -> Option<&Skill> {
        self.skills.iter().find(|s| s.slot == slot)
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    /// Skills whose sources say they apply Focus.
    pub fn focus_skills(&self) -> impl Iterator<Item = &Skill> {
        self.skills
            .iter()
            .filter(|s| s.focus.as_ref().is_some_and(|f| f.applies))
    }

    /// Whether `name` is this class's name, id or one of its aliases,
    /// ignoring case and dots (`K.E` matches `KE`).
    pub fn answers_to(&self, name: &str) -> bool {
        let wanted = name_key(name);
        std::iter::once(self.name.as_str())
            .chain(std::iter::once(self.id.as_str()))
            .chain(self.aliases.iter().map(String::as_str))
            .any(|n| name_key(n) == wanted)
    }

    /// Checks the rules CI enforces on one class file. `file` is the file's
    /// name, such as `kings-echo.json`, when there is one.
    pub fn validate(&self, file: Option<&str>) -> Vec<ClassError> {
        let mut errors = Vec::new();
        let mut push = |problem| {
            errors.push(ClassError {
                class: self.id.clone(),
                problem,
            })
        };

        if self.schema != CLASS_SCHEMA_VERSION {
            push(Problem::Schema(self.schema));
        }
        if self.license != CLASS_LICENSE {
            push(Problem::License(self.license.clone()));
        }
        if !is_kebab(&self.id) {
            push(Problem::BadId);
        }
        if let Some(file) = file {
            let expected = format!("{}.json", self.id);
            if file != expected {
                push(Problem::FileName {
                    file: file.to_string(),
                    expected,
                });
            }
        }
        for alias in &self.aliases {
            if alias.trim().is_empty() {
                push(Problem::EmptyAlias);
            }
        }

        let mut source_ids = BTreeSet::new();
        for s in &self.sources {
            if !source_ids.insert(s.id.as_str()) {
                push(Problem::DuplicateSource(s.id.clone()));
            }
        }
        let mut check =
            |what: String, status: Status, sources: &[String], note: &Option<String>| {
                for sid in sources {
                    if !source_ids.contains(sid.as_str()) {
                        push(Problem::UnknownSource {
                            what: what.clone(),
                            source_id: sid.clone(),
                        });
                    }
                }
                let distinct: BTreeSet<_> = sources.iter().collect();
                match status {
                    Status::Inference if note.is_none() => push(Problem::InferenceNeedsNote(what)),
                    Status::Inference => {}
                    _ if sources.is_empty() => push(Problem::NoSources(what)),
                    Status::Confirmed | Status::Disputed if distinct.len() < 2 => {
                        push(Problem::NeedsTwoSources { what, status })
                    }
                    _ => {}
                }
            };

        for skill in &self.skills {
            let what = format!("skill {} ({})", skill.slot, skill.name);
            check(what.clone(), skill.status, &skill.sources, &skill.note);
            if let Some(f) = &skill.focus {
                check(format!("{what} focus"), f.status, &f.sources, &f.note);
            }
        }
        if let Some(t) = &self.taunt {
            check("taunt".to_string(), t.status, &t.sources, &t.note);
        }
        for r in &self.rotations {
            check(format!("rotation {}", r.id), r.status, &r.sources, &r.note);
        }
        for line in &self.notes {
            check(
                format!("note \"{}\"", line.text),
                line.status,
                &line.sources,
                &line.note,
            );
        }

        // Exactly one skill per active slot.
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for skill in &self.skills {
            if !SKILL_SLOTS.contains(&skill.slot.as_str()) {
                push(Problem::BadSkillSlot(skill.slot.clone()));
            }
            *seen.entry(skill.slot.as_str()).or_default() += 1;
        }
        for slot in SKILL_SLOTS {
            match seen.get(slot) {
                None => push(Problem::MissingSkill(slot)),
                Some(n) if *n > 1 => push(Problem::DuplicateSkill(slot)),
                _ => {}
            }
        }

        for skill in &self.skills {
            if let Some(f) = &skill.focus {
                match f.seconds {
                    Some(_) if !f.applies => push(Problem::SecondsWithoutFocus(skill.slot.clone())),
                    Some(s) if !(s.is_finite() && s > 0.0) => {
                        push(Problem::BadSeconds(skill.slot.clone()))
                    }
                    _ => {}
                }
            }
            if skill
                .cooldown_seconds
                .is_some_and(|c| !c.is_finite() || c < 0.0)
            {
                push(Problem::BadSeconds(skill.slot.clone()));
            }
        }
        let taunting = self.focus_skills().count();
        if let Some(t) = &self.taunt
            && !t.applies
            && taunting > 0
        {
            push(Problem::TauntContradiction);
        }

        let mut rotation_ids = BTreeSet::new();
        for r in &self.rotations {
            if !rotation_ids.insert(r.id.as_str()) {
                push(Problem::DuplicateRotation(r.id.clone()));
            }
            if !is_kebab(&r.id) {
                push(Problem::BadRotationId(r.id.clone()));
            }
            if r.steps.is_empty() {
                push(Problem::EmptyRotation(r.id.clone()));
            }
            for step in &r.steps {
                if !SKILL_SLOTS.contains(&step.slot.as_str()) && step.slot != ITEM_SLOT {
                    push(Problem::BadStepSlot {
                        rotation: r.id.clone(),
                        slot: step.slot.clone(),
                    });
                }
                if step.times == Some(0) {
                    push(Problem::ZeroTimes {
                        rotation: r.id.clone(),
                        slot: step.slot.clone(),
                    });
                }
            }
            for slot in &r.skip {
                if !SKILL_SLOTS.contains(&slot.as_str()) {
                    push(Problem::BadStepSlot {
                        rotation: r.id.clone(),
                        slot: slot.clone(),
                    });
                } else if r.steps.iter().any(|s| &s.slot == slot) {
                    push(Problem::SkippedButUsed {
                        rotation: r.id.clone(),
                        slot: slot.clone(),
                    });
                }
            }
        }
        errors
    }
}

/// A rule a class file breaks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{class}: {problem}")]
pub struct ClassError {
    /// The class id, as the file gives it.
    pub class: String,
    pub problem: Problem,
}

/// What is wrong, without the class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Parse(String),
    Schema(u32),
    License(String),
    BadId,
    FileName {
        file: String,
        expected: String,
    },
    EmptyAlias,
    DuplicateId,
    /// The name or alias is also another class's name or alias.
    NameClash {
        name: String,
        other: String,
    },
    DuplicateSource(String),
    UnknownSource {
        what: String,
        source_id: String,
    },
    NoSources(String),
    NeedsTwoSources {
        what: String,
        status: Status,
    },
    InferenceNeedsNote(String),
    BadSkillSlot(String),
    MissingSkill(&'static str),
    DuplicateSkill(&'static str),
    SecondsWithoutFocus(String),
    BadSeconds(String),
    TauntContradiction,
    DuplicateRotation(String),
    BadRotationId(String),
    EmptyRotation(String),
    BadStepSlot {
        rotation: String,
        slot: String,
    },
    SkippedButUsed {
        rotation: String,
        slot: String,
    },
    ZeroTimes {
        rotation: String,
        slot: String,
    },
    UnknownUltra {
        rotation: String,
        ultra: String,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Parse(e) => write!(f, "does not parse: {e}"),
            Problem::Schema(v) => write!(f, "unsupported schema version {v}"),
            Problem::License(l) => write!(f, "license is `{l}`, expected `{CLASS_LICENSE}`"),
            Problem::BadId => write!(f, "id must be lowercase letters, digits and single dashes"),
            Problem::FileName { file, expected } => {
                write!(f, "file is named `{file}`, expected `{expected}`")
            }
            Problem::EmptyAlias => write!(f, "has an empty alias"),
            Problem::DuplicateId => write!(f, "another file uses the same id"),
            Problem::NameClash { name, other } => {
                write!(f, "name or alias `{name}` is also used by `{other}`")
            }
            Problem::DuplicateSource(id) => write!(f, "duplicate source id `{id}`"),
            Problem::UnknownSource { what, source_id } => {
                write!(f, "{what} cites unknown source `{source_id}`")
            }
            Problem::NoSources(what) => write!(f, "{what} has no sources"),
            Problem::NeedsTwoSources { what, status } => write!(
                f,
                "{what} is marked {} but cites fewer than two sources",
                status.label().to_lowercase()
            ),
            Problem::InferenceNeedsNote(what) => {
                write!(f, "{what} is our own reading but has no note saying how")
            }
            Problem::BadSkillSlot(s) => {
                write!(f, "skill slot `{s}` is not one of aa, a1, a2, a3, a4")
            }
            Problem::MissingSkill(s) => write!(f, "no skill in slot `{s}`"),
            Problem::DuplicateSkill(s) => write!(f, "more than one skill in slot `{s}`"),
            Problem::SecondsWithoutFocus(s) => {
                write!(
                    f,
                    "skill {s} gives Focus seconds but says it applies no Focus"
                )
            }
            Problem::BadSeconds(s) => {
                write!(
                    f,
                    "skill {s} has a Focus length or cooldown that is negative or not a number (Focus must also be above zero)"
                )
            }
            Problem::TauntContradiction => {
                write!(f, "taunt says the class applies no Focus, but a skill does")
            }
            Problem::DuplicateRotation(id) => write!(f, "duplicate rotation id `{id}`"),
            Problem::BadRotationId(id) => write!(
                f,
                "rotation id `{id}` must be lowercase letters, digits and single dashes"
            ),
            Problem::EmptyRotation(id) => write!(f, "rotation {id} has no steps"),
            Problem::BadStepSlot { rotation, slot } => write!(
                f,
                "rotation {rotation} uses slot `{slot}`, not one of aa, a1, a2, a3, a4, i1"
            ),
            Problem::SkippedButUsed { rotation, slot } => {
                write!(f, "rotation {rotation} both uses and skips `{slot}`")
            }
            Problem::ZeroTimes { rotation, slot } => {
                write!(f, "rotation {rotation} presses `{slot}` 0 times")
            }
            Problem::UnknownUltra { rotation, ultra } => {
                write!(f, "rotation {rotation} is for unknown Ultra `{ultra}`")
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ClassLoadError {
    #[error("could not read {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("class data has {} problem(s):\n{}", .0.len(), .0.iter().map(|e| format!("  - {e}")).collect::<Vec<_>>().join("\n"))]
    Invalid(Vec<ClassError>),
}

/// Every class file, loaded and checked together.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClassBook {
    /// Sorted by id.
    pub classes: Vec<Class>,
}

impl ClassBook {
    /// Parses and validates `(file name, text)` pairs. Reports every problem
    /// in every file, not only the first.
    pub fn from_files<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, ClassLoadError> {
        let mut classes = Vec::new();
        let mut errors = Vec::new();
        for (file, text) in files {
            match serde_json::from_str::<Class>(text) {
                Ok(class) => {
                    errors.extend(class.validate(Some(file)));
                    classes.push(class);
                }
                Err(e) => errors.push(ClassError {
                    class: file.to_string(),
                    problem: Problem::Parse(e.to_string()),
                }),
            }
        }
        classes.sort_by(|a, b| a.id.cmp(&b.id));
        let book = ClassBook { classes };
        errors.extend(book.cross_check());
        if errors.is_empty() {
            Ok(book)
        } else {
            Err(ClassLoadError::Invalid(errors))
        }
    }

    /// Loads the copies compiled into the binary.
    pub fn bundled() -> Result<Self, ClassLoadError> {
        Self::from_files(BUNDLED_CLASS_FILES.iter().copied())
    }

    /// Loads every `.json` file in a folder, such as a checkout's
    /// `data/classes`.
    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self, ClassLoadError> {
        let dir = dir.as_ref();
        let io = |path: &Path, source| ClassLoadError::Io {
            path: path.display().to_string(),
            source,
        };
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(|e| io(dir, e))? {
            let path = entry.map_err(|e| io(dir, e))?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let text = std::fs::read_to_string(&path).map_err(|e| io(&path, e))?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                files.push((name, text));
            }
        }
        Self::from_files(files.iter().map(|(n, t)| (n.as_str(), t.as_str())))
    }

    pub fn get(&self, id: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.id == id)
    }

    /// The class with this name, id or alias, as [`Class::answers_to`]
    /// matches it.
    pub fn find(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.answers_to(name))
    }

    /// Rules across files: unique ids, and no name or alias shared by two
    /// classes.
    fn cross_check(&self) -> Vec<ClassError> {
        let mut errors = Vec::new();
        let mut ids = BTreeSet::new();
        let mut names: BTreeMap<String, &str> = BTreeMap::new();
        for c in &self.classes {
            if !ids.insert(c.id.as_str()) {
                errors.push(ClassError {
                    class: c.id.clone(),
                    problem: Problem::DuplicateId,
                });
                continue;
            }
            let own: BTreeSet<String> = std::iter::once(&c.name)
                .chain(&c.aliases)
                .map(|n| name_key(n))
                .collect();
            for key in own {
                if let Some(other) = names.insert(key.clone(), &c.id) {
                    errors.push(ClassError {
                        class: c.id.clone(),
                        problem: Problem::NameClash {
                            name: key,
                            other: other.to_string(),
                        },
                    });
                }
            }
        }
        errors
    }

    /// Checks that every rotation tied to an Ultra names a card that exists.
    pub fn check_ultras(&self, ultras: &UltraBook) -> Vec<ClassError> {
        let mut errors = Vec::new();
        for c in &self.classes {
            for r in &c.rotations {
                if let Some(ultra) = &r.ultra
                    && !ultras.ultras.iter().any(|u| &u.id == ultra)
                {
                    errors.push(ClassError {
                        class: c.id.clone(),
                        problem: Problem::UnknownUltra {
                            rotation: r.id.clone(),
                            ultra: ultra.clone(),
                        },
                    });
                }
            }
        }
        errors
    }
}

/// Lowercase letters and digits in words joined by single dashes.
fn is_kebab(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// How names are compared: case and dots ignored, spaces kept as one.
fn name_key(name: &str) -> String {
    name.split_whitespace()
        .map(|w| w.replace('.', "").to_lowercase())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"{
  "schema": 1,
  "license": "CC-BY-SA-3.0",
  "id": "test-class",
  "name": "Test Class",
  "aliases": ["TC"],
  "sources": [
    { "id": "wiki", "title": "Wiki", "url": "https://example.org/a" },
    { "id": "guide", "title": "Guide", "url": "https://example.org/b" }
  ],
  "skills": [
    { "slot": "aa", "name": "Hit", "status": "unconfirmed", "sources": ["wiki"] },
    { "slot": "a1", "name": "One", "status": "unconfirmed", "sources": ["wiki"] },
    { "slot": "a2", "name": "Two", "status": "confirmed", "sources": ["wiki", "guide"],
      "focus": { "applies": true, "seconds": 4, "status": "unconfirmed", "sources": ["wiki"] } },
    { "slot": "a3", "name": "Three", "status": "unconfirmed", "sources": ["wiki"] },
    { "slot": "a4", "name": "Four", "status": "unconfirmed", "sources": ["wiki"] }
  ],
  "rotations": [
    { "id": "taunt-loop", "label": "Taunt loop", "repeat": true,
      "steps": [{ "slot": "a2" }, { "slot": "i1", "note": "Scroll of Enrage" }],
      "skip": ["a3"],
      "status": "inference", "sources": [], "note": "Our reading." }
  ]
}"#;

    fn load(text: &str) -> Result<ClassBook, Vec<Problem>> {
        ClassBook::from_files([("test-class.json", text)]).map_err(|e| match e {
            ClassLoadError::Invalid(errors) => errors.into_iter().map(|e| e.problem).collect(),
            other => panic!("{other}"),
        })
    }

    #[test]
    fn minimal_file_loads() {
        let book = load(MINIMAL).unwrap();
        let class = book.find("tc").expect("alias lookup");
        assert_eq!(class.id, "test-class");
        let taunts: Vec<_> = class.focus_skills().map(|s| s.slot.as_str()).collect();
        assert_eq!(taunts, ["a2"]);
        assert!(book.find("TEST CLASS").is_some());
        assert!(book.find("Nope").is_none());
    }

    #[test]
    fn dots_and_case_do_not_matter_in_names() {
        let text = MINIMAL.replace(r#"["TC"]"#, r#"["K.E"]"#);
        let book = load(&text).unwrap();
        assert!(book.find("ke").is_some());
        assert!(book.find("K.E.").is_some());
    }

    #[test]
    fn hotbar_keys() {
        assert_eq!(hotbar_key("aa"), Some(1));
        assert_eq!(hotbar_key("a2"), Some(3));
        assert_eq!(hotbar_key("i1"), Some(6));
        assert_eq!(hotbar_key("a5"), None);
    }

    #[test]
    fn unknown_fields_are_refused() {
        let text = MINIMAL.replace(r#""aliases""#, r#""alias": [], "aliases""#);
        let problems = load(&text).unwrap_err();
        assert!(
            matches!(problems.as_slice(), [Problem::Parse(_)]),
            "{problems:?}"
        );
    }

    #[test]
    fn source_rules() {
        let text = MINIMAL
            .replace(
                r#""status": "unconfirmed", "sources": ["wiki"] } }"#,
                r#""status": "confirmed", "sources": ["wiki"] } }"#,
            )
            .replace(
                r#""name": "One", "status": "unconfirmed", "sources": ["wiki"]"#,
                r#""name": "One", "status": "unconfirmed", "sources": ["ghost"]"#,
            )
            .replace(r#", "note": "Our reading." }"#, " }");
        let problems = load(&text).unwrap_err();
        assert!(
            problems.iter().any(|p| matches!(
                p,
                Problem::NeedsTwoSources {
                    status: Status::Confirmed,
                    ..
                }
            )),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(
                |p| matches!(p, Problem::UnknownSource { source_id, .. } if source_id == "ghost")
            ),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| matches!(p, Problem::InferenceNeedsNote(_))),
            "{problems:?}"
        );
    }

    #[test]
    fn slot_rules() {
        let text = MINIMAL
            .replace(r#""slot": "a4""#, r#""slot": "a3""#)
            .replace(
                r#"{ "slot": "i1", "note": "Scroll of Enrage" }"#,
                r#"{ "slot": "a3" }, { "slot": "x9" }"#,
            );
        let problems = load(&text).unwrap_err();
        assert!(
            problems.contains(&Problem::MissingSkill("a4")),
            "{problems:?}"
        );
        assert!(
            problems.contains(&Problem::DuplicateSkill("a3")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| matches!(p, Problem::BadStepSlot { slot, .. } if slot == "x9")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| matches!(p, Problem::SkippedButUsed { slot, .. } if slot == "a3")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_step_is_pressed_at_least_once() {
        let book = load(MINIMAL).unwrap();
        let step = &book.classes[0].rotations[0].steps[0];
        assert_eq!(step.presses(), 1);
        let text = MINIMAL.replace(r#"{ "slot": "a2" }"#, r#"{ "slot": "a2", "times": 0 }"#);
        let problems = load(&text).unwrap_err();
        assert!(
            problems
                .iter()
                .any(|p| matches!(p, Problem::ZeroTimes { slot, .. } if slot == "a2")),
            "{problems:?}"
        );
    }

    #[test]
    fn file_name_must_match_id() {
        let err = ClassBook::from_files([("other.json", MINIMAL)]).unwrap_err();
        let ClassLoadError::Invalid(errors) = err else {
            panic!("expected validation errors")
        };
        assert!(
            errors.iter().any(|e| matches!(&e.problem, Problem::FileName { expected, .. } if expected == "test-class.json")),
            "{errors:?}"
        );
    }

    #[test]
    fn a_class_that_does_not_taunt_cannot_have_a_focus_skill() {
        let text = MINIMAL.replace(
            r#""rotations""#,
            r#""taunt": { "applies": false, "status": "unconfirmed", "sources": ["wiki"] }, "rotations""#,
        );
        let problems = load(&text).unwrap_err();
        assert_eq!(problems, [Problem::TauntContradiction]);
    }

    #[test]
    fn two_classes_cannot_share_an_alias() {
        let other = MINIMAL
            .replace(r#""id": "test-class""#, r#""id": "other-class""#)
            .replace(r#""name": "Test Class""#, r#""name": "Other Class""#);
        let err = ClassBook::from_files([
            ("test-class.json", MINIMAL),
            ("other-class.json", other.as_str()),
        ])
        .unwrap_err();
        let ClassLoadError::Invalid(errors) = err else {
            panic!("expected validation errors")
        };
        assert!(
            errors
                .iter()
                .any(|e| matches!(&e.problem, Problem::NameClash { name, .. } if name == "tc")),
            "{errors:?}"
        );
    }

    #[test]
    fn kebab_ids() {
        assert!(is_kebab("kings-echo"));
        assert!(is_kebab("lr2"));
        assert!(!is_kebab("Kings-Echo"));
        assert!(!is_kebab("kings--echo"));
        assert!(!is_kebab("-kings"));
        assert!(!is_kebab(""));
    }
}
