//! Fight events and the timeline file that records them.
//!
//! The overlay runs on these events. They live in `core` so tests can play
//! a recorded fight without the live module. See docs/wiki/Live-capture-plan.md, "Timeline files".
//!
//! A timeline file is JSON lines: a header object, then one event per line
//! with its time in seconds since the fight started. It holds events, not
//! packets: no addresses, login data or chat.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// The `format` value in a timeline file's header.
pub const FORMAT: &str = "battlebook-timeline";
/// The timeline format version this build writes. It reads this one and every
/// version before it. Version 2 added the events from `Action` on.
pub const VERSION: u32 = 2;

/// Who an aura is on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Boss,
    Player(String),
}

/// Something that happened in a fight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    BossHp {
        hp: u64,
        max_hp: u64,
    },
    /// Phases count from 1, as on the Ultra cards.
    PhaseChanged {
        phase: u32,
    },
    AuraOn {
        target: Target,
        name: String,
        /// Seconds, when the aura says how long it lasts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration: Option<f64>,
        /// True when a monster cast it. On a player that makes it harmful;
        /// one a player cast is a buff. Older timelines leave it out.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_monster: bool,
    },
    AuraOff {
        target: Target,
        name: String,
    },
    Taunt {
        by: String,
    },
    TauntMissed {
        attack: String,
    },
    BossCast {
        attack: String,
    },
    Death {
        player: String,
    },
    ZoneOwner {
        zone: u8,
        player: String,
    },
    Moved {
        player: String,
        x: f64,
        y: f64,
    },
    /// A monster made a move.
    Action {
        /// Its number in the room, as in `m:1`.
        monster: String,
        /// The animation's name, which tells the moves apart.
        anim: String,
        /// The players it was aimed at.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        on: Vec<String>,
    },
    /// Something the boss or the room said.
    Line {
        text: String,
    },
    /// One monster's HP in a room with several, such as a Grace Crystal's.
    MonsterHp {
        monster: String,
        hp: u64,
    },
    /// A taunt on another monster than the boss.
    MonsterTaunt {
        monster: String,
        by: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration: Option<f64>,
    },
    /// A monster went back to its start after a wipe or a respawn.
    MonsterReset {
        monster: String,
    },
    /// The room's zone, such as Dage's `A` or `B`. Empty once it's over.
    Zone {
        zone: String,
    },
    /// The class a player has on.
    Class {
        player: String,
        class: String,
    },
    /// A skill you pressed, by its key on the skill bar: 1 for the auto
    /// attack, 2 to 5 for the class's skills, 6 for the potion.
    Pressed {
        key: u8,
    },
}

impl Event {
    /// The player names this event carries.
    fn players_mut(&mut self) -> Vec<&mut String> {
        match self {
            Event::AuraOn {
                target: Target::Player(name),
                ..
            }
            | Event::AuraOff {
                target: Target::Player(name),
                ..
            }
            | Event::Taunt { by: name }
            | Event::Death { player: name }
            | Event::ZoneOwner { player: name, .. }
            | Event::Moved { player: name, .. }
            | Event::MonsterTaunt { by: name, .. }
            | Event::Class { player: name, .. } => vec![name],
            Event::Action { on, .. } => on.iter_mut().collect(),
            _ => Vec::new(),
        }
    }
}

/// An event and when it happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimedEvent {
    /// Seconds since the fight started.
    pub at: f64,
    #[serde(flatten)]
    pub event: Event,
}

/// The first line of a timeline file.
#[derive(Debug, Serialize, Deserialize)]
struct Header {
    format: String,
    version: u32,
    ultra: String,
}

/// One recorded fight.
#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    /// The Ultra's id in `ultras.yaml`, such as `ultradarkon`.
    pub ultra: String,
    /// In time order.
    pub events: Vec<TimedEvent>,
}

/// Why a timeline file can't be read. Line numbers count from 1.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TimelineError {
    #[error("the timeline file is empty")]
    Empty,
    #[error("line 1 isn't a BattleBook timeline header")]
    NotATimeline,
    #[error(
        "the timeline is format version {0}; this BattleBook reads up to version {VERSION}. Update BattleBook to read it"
    )]
    NewerVersion(u32),
    #[error("line {line}: {message}")]
    BadLine { line: usize, message: String },
    #[error("line {line}: time {at}s goes backwards; times start at 0 and never decrease")]
    OutOfOrder { line: usize, at: f64 },
}

impl Timeline {
    /// Writes the file text: the header line, then one line per event.
    pub fn to_jsonl(&self) -> String {
        let header = Header {
            format: FORMAT.into(),
            version: VERSION,
            ultra: self.ultra.clone(),
        };
        let mut out = to_line(&header);
        for event in &self.events {
            out.push_str(&to_line(event));
        }
        out
    }

    /// Reads file text written by `to_jsonl`. Blank lines are skipped.
    pub fn from_jsonl(text: &str) -> Result<Self, TimelineError> {
        let mut lines = text
            .lines()
            .enumerate()
            .map(|(i, line)| (i + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty());
        let (_, first) = lines.next().ok_or(TimelineError::Empty)?;
        let header: Header =
            serde_json::from_str(first).map_err(|_| TimelineError::NotATimeline)?;
        if header.format != FORMAT {
            return Err(TimelineError::NotATimeline);
        }
        if header.version > VERSION {
            return Err(TimelineError::NewerVersion(header.version));
        }
        let mut events: Vec<TimedEvent> = Vec::new();
        for (line, text) in lines {
            let event: TimedEvent =
                serde_json::from_str(text).map_err(|e| TimelineError::BadLine {
                    line,
                    message: e.to_string(),
                })?;
            let before = events.last().map_or(0.0, |e| e.at);
            if event.at < before {
                return Err(TimelineError::OutOfOrder { line, at: event.at });
            }
            events.push(event);
        }
        Ok(Self {
            ultra: header.ultra,
            events,
        })
    }

    /// A copy with player names swapped for `player1`, `player2` and so on,
    /// numbered in the order they first appear. The same name always gets
    /// the same number, in any mix of capitals: the game isn't consistent.
    pub fn anonymized(&self) -> Self {
        let mut numbers: HashMap<String, usize> = HashMap::new();
        let mut events = self.events.clone();
        for event in &mut events {
            for name in event.event.players_mut() {
                let next = numbers.len() + 1;
                let number = *numbers.entry(name.to_lowercase()).or_insert(next);
                *name = format!("player{number}");
            }
        }
        Self {
            ultra: self.ultra.clone(),
            events,
        }
    }
}

fn to_line(value: &impl Serialize) -> String {
    let mut line = serde_json::to_string(value).expect("timeline values always serialize");
    line.push('\n');
    line
}
