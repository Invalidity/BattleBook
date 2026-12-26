//! Mechanic timings for the Ultra cards, read from recorded runs.
//!
//! `data/ultra_timings.yaml` gives each boss with recorded timings its
//! phases, the mechanics in each phase as rows of segments on a timeline,
//! short tips and the debuffs players see. A segment sits at a time (seconds
//! from the phase's axis) or, for a phase that moves on HP, at an HP percent.
//! The guide lines with their sources stay in `data/ultras.yaml`; a boss here
//! names its card there by id.

use std::collections::HashSet;

use serde::Deserialize;

use crate::UltraBook;

/// The timings that ship with BattleBook, embedded at build time.
pub const BUNDLED_TIMINGS_YAML: &str = include_str!("../../../data/ultra_timings.yaml");

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimingBook {
    pub schema: u32,
    pub bosses: Vec<BossTimings>,
}

/// One boss's card parts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BossTimings {
    /// The card's id in `data/ultras.yaml`.
    pub id: String,
    /// HP as the header chip shows it, such as "22.2M, then 20M".
    pub hp: String,
    /// The boss's rhythm, such as "Zone every ~20 s".
    pub beat: String,
    /// Where the timings come from, such as "From a recorded run, Dec 17".
    pub from: String,
    /// Mechanics that run across every phase on one clock from the pull,
    /// such as Darkon's Cycle's End, shown above the phase tabs.
    #[serde(default)]
    pub fight_wide: Option<TimingPhase>,
    pub phases: Vec<TimingPhase>,
    #[serde(default)]
    pub tips: Vec<Tip>,
    #[serde(default)]
    pub debuffs: Vec<Debuff>,
    #[serde(default)]
    pub team: Vec<TeamSlot>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimingPhase {
    pub id: String,
    pub label: String,
    /// A short line under the tab: HP or what starts the phase.
    pub sub: String,
    /// What 0 is on the track, such as "seconds from the pull".
    pub from: String,
    #[serde(default)]
    pub axis: Axis,
    /// How many seconds the track shows, for a time axis.
    #[serde(default = "default_span")]
    pub span: f32,
    pub mechs: Vec<Mech>,
    /// Auras on players that the overlay's party list gives a column each
    /// in this phase, spelled as the game names them, at most
    /// [`MAX_WATCH`](crate::board::MAX_WATCH).
    #[serde(default)]
    pub watch: Vec<String>,
}

fn default_span() -> f32 {
    60.0
}

/// What the timeline track runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// Seconds, 0 to the phase's span.
    #[default]
    Time,
    /// Boss HP, 100% down to 0%.
    Hp,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mech {
    pub id: String,
    pub name: String,
    pub kind: MechKind,
    #[serde(default)]
    pub trigger: Trigger,
    /// How often, as the row and tile show it, such as "~18 s" or "every 10%".
    pub every: String,
    #[serde(default)]
    pub lasts: Option<String>,
    /// Who it lands on.
    pub on: String,
    /// What to do, in one line.
    pub act: String,
    /// The longer note behind Details.
    #[serde(default)]
    pub more: Option<String>,
    #[serde(default)]
    pub segs: Vec<Seg>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechKind {
    /// A big hit.
    Big,
    /// On the boss.
    Boss,
    /// On a player.
    Player,
    /// The boss's rhythm.
    Beat,
}

impl MechKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Big => "Big hit",
            Self::Boss => "On the boss",
            Self::Player => "On a player",
            Self::Beat => "Rhythm",
        }
    }

    /// Tile order: big hits first, then player, boss and rhythm.
    pub fn rank(self) -> u8 {
        match self {
            Self::Big => 0,
            Self::Player => 1,
            Self::Boss => 2,
            Self::Beat => 3,
        }
    }
}

/// What sets a mechanic off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// On a clock.
    #[default]
    Time,
    /// At an HP percent.
    Hp,
    /// After a boss line.
    Line,
    /// After something else happens, such as a death.
    Event,
}

/// One bar (with a length) or tick (length 0) on a row.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seg {
    /// Seconds from the phase's axis, on a time axis.
    #[serde(default)]
    pub at: Option<f32>,
    /// HP percent, on an HP axis.
    #[serde(default)]
    pub hp: Option<f32>,
    /// Seconds on a time axis, percent on an HP axis; 0 is a tick.
    #[serde(default)]
    pub len: f32,
    #[serde(default)]
    pub label: Option<String>,
    /// Estimated or not seen: drawn dashed.
    #[serde(default)]
    pub est: bool,
    /// A second target, drawn in the lighter shade.
    #[serde(default)]
    pub alt: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tip {
    pub role: Role,
    #[serde(rename = "do")]
    pub action: String,
    /// What to watch for.
    pub sign: String,
    pub when: String,
    /// The mechanics it goes with, highlighted when one is picked.
    #[serde(default)]
    pub mechs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    All,
    Taunt,
    Damage,
    Support,
}

impl Role {
    pub const ALL: [Self; 4] = [Self::All, Self::Taunt, Self::Damage, Self::Support];

    /// The tip's chip.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Everyone",
            Self::Taunt => "Taunter",
            Self::Damage => "Damage",
            Self::Support => "Support",
        }
    }

    /// The filter chip.
    pub fn filter_label(self) -> &'static str {
        match self {
            Self::All => "All roles",
            other => other.label(),
        }
    }

    /// Whether a tip for `self` shows under the `filter` chip. Everyone's
    /// tips always show.
    pub fn shows_under(self, filter: Self) -> bool {
        filter == Self::All || self == Self::All || self == filter
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Debuff {
    pub name: String,
    pub dur: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamSlot {
    pub role: String,
    pub class: String,
}

#[derive(Debug, thiserror::Error)]
pub enum TimingsError {
    #[error("ultra_timings.yaml: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("ultra_timings.yaml: unsupported schema version {0}")]
    Schema(u32),
}

impl TimingBook {
    pub fn from_yaml(text: &str) -> Result<Self, TimingsError> {
        let book: Self = serde_yaml_ng::from_str(text)?;
        if book.schema != 1 {
            return Err(TimingsError::Schema(book.schema));
        }
        Ok(book)
    }

    pub fn bundled() -> Result<Self, TimingsError> {
        Self::from_yaml(BUNDLED_TIMINGS_YAML)
    }

    pub fn boss(&self, id: &str) -> Option<&BossTimings> {
        self.bosses.iter().find(|b| b.id == id)
    }

    /// Each phase's watched auras for a card, in phase order. Empty when the
    /// boss has no timings.
    pub fn watch_lists(&self, id: &str) -> Vec<Vec<String>> {
        self.boss(id)
            .map(|b| b.phases.iter().map(|p| p.watch.clone()).collect())
            .unwrap_or_default()
    }

    /// Problems a loaded file can't show right: a boss with no card, a
    /// segment on the wrong axis or past the track, a tip pointing at a
    /// mechanic that isn't there.
    pub fn validate(&self, cards: &UltraBook) -> Vec<String> {
        let mut problems = Vec::new();
        let mut seen = HashSet::new();
        for boss in &self.bosses {
            let b = &boss.id;
            if !seen.insert(b) {
                problems.push(format!("{b}: listed twice"));
            }
            if !cards.ultras.iter().any(|u| &u.id == b) {
                problems.push(format!("{b}: no card with this id in ultras.yaml"));
            }
            if boss.phases.is_empty() {
                problems.push(format!("{b}: no phases"));
            }
            for phase in &boss.phases {
                if phase.watch.len() > crate::board::MAX_WATCH {
                    problems.push(format!(
                        "{b}/{}: watches {} auras, the party list has room for {}",
                        phase.id,
                        phase.watch.len(),
                        crate::board::MAX_WATCH
                    ));
                }
                for name in &phase.watch {
                    if !boss.debuffs.iter().any(|d| &d.name == name) {
                        problems.push(format!(
                            "{b}/{}: watches {name}, which isn't in the boss's debuffs",
                            phase.id
                        ));
                    }
                }
            }
            let mut ids = HashSet::new();
            let rows = boss
                .fight_wide
                .iter()
                .chain(&boss.phases)
                .flat_map(|p| p.mechs.iter().map(move |m| (p, m)));
            for (phase, mech) in rows {
                let at = format!("{b}/{}/{}", phase.id, mech.id);
                if !ids.insert(mech.id.as_str()) {
                    problems.push(format!("{at}: mechanic id used twice"));
                }
                for seg in &mech.segs {
                    match (phase.axis, seg.at, seg.hp) {
                        (Axis::Time, Some(t), None) if (0.0..phase.span).contains(&t) => {}
                        (Axis::Hp, None, Some(hp)) if (0.0..=100.0).contains(&hp) => {}
                        _ => problems.push(format!(
                            "{at}: a segment needs `at` within 0-{} s on a time axis, or `hp` 0-100 on an HP axis",
                            phase.span
                        )),
                    }
                    if seg.len < 0.0 {
                        problems.push(format!("{at}: negative length"));
                    }
                }
            }
            for tip in &boss.tips {
                for m in &tip.mechs {
                    if !ids.contains(m.as_str()) {
                        problems.push(format!(
                            "{b}: a tip names mechanic {m}, which isn't on the card"
                        ));
                    }
                }
            }
        }
        problems
    }
}
