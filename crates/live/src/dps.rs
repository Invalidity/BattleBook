//! Damage per second for a fight, from the parser's hits.
//!
//! [`DpsLogger`] reads the [`Update`]s that [`crate::fight::Parser::feed`]
//! returns and keeps every player's damage to the boss over time. From that
//! it gives a live [`Meter`] (damage in the last few seconds and the
//! attempt's average) and, at the end, a [`DpsLog`] that can be saved as a
//! file and read back.
//!
//! Like the parser it only reads; it never talks to the game.
//!
//! # What counts
//!
//! The same damage as [`crate::fight::FightState::boss_damage`]: hits,
//! crits and damage-over-time ticks a player lands on the boss. Heals,
//! damage to adds and damage taken don't count. Misses and dodges on the
//! boss are counted but add no damage.
//!
//! # Attempts
//!
//! A wipe or reset starts a new attempt, so each pull gets its own numbers.
//! The logger starts one when the boss's HP comes back to full after the
//! attempt has done damage, which is what the parser reports when `mtls`
//! resets the boss. That a heal never brings an Ultra boss back to full is
//! our reading (tests named `inferred_*`). [`DpsLogger::new_attempt`] starts
//! one by hand.
//!
//! # Time
//!
//! An attempt's clock runs from its first damage to its latest moment, so
//! the wait before a pull doesn't drag the average down. Every player's
//! average uses the attempt's clock, as most DPS meters do, so the shares
//! add up to the total.

use crate::fight::{Actor, FightState, HitKind, Update};
use battlebook_core::timeline::Event;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The `format` value in a DPS log's header.
pub const FORMAT: &str = "battlebook-dps";
/// The DPS log format version this build writes and reads.
pub const VERSION: u32 = 1;
/// Seconds of damage the meter's rolling DPS looks back over.
pub const DEFAULT_WINDOW: f64 = 5.0;
/// The shortest clock an average is taken over, so the first hit of an
/// attempt doesn't read as a huge DPS.
const MIN_CLOCK: f64 = 1.0;

/// One result a player landed on the boss.
#[derive(Debug, Clone, PartialEq)]
pub struct BossHit {
    /// Fight time.
    pub at: f64,
    pub player: String,
    /// HP taken off the boss; 0 for a miss or a dodge.
    pub damage: u64,
    pub kind: HitKind,
}

/// One pull of the boss, from the start of the fight or a reset to the
/// next reset.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    /// Counts from 1.
    pub number: u32,
    /// Fight time the attempt began: 0 for the first, the reset after that.
    pub began: f64,
    /// In time order.
    pub hits: Vec<BossHit>,
    /// Whether a reset ended it; `false` for the attempt still going.
    pub reset: bool,
    /// The most HP the boss had in this attempt.
    boss_peak: Option<u64>,
}

impl Attempt {
    fn new(number: u32, began: f64) -> Self {
        Self {
            number,
            began,
            hits: Vec::new(),
            reset: false,
            boss_peak: None,
        }
    }

    /// Fight time of the first damage, if any landed.
    pub fn first_damage(&self) -> Option<f64> {
        self.hits.iter().find(|h| h.damage > 0).map(|h| h.at)
    }

    /// All the damage in this attempt.
    pub fn damage(&self) -> u64 {
        self.hits.iter().map(|h| h.damage).sum()
    }

    /// Seconds from the first damage to `now`, at least one second. 0 when
    /// no damage has landed.
    fn clock(&self, now: f64) -> f64 {
        self.first_damage()
            .map_or(0.0, |first| (now - first).max(MIN_CLOCK))
    }

    /// Fight time of the latest hit, or when the attempt began.
    fn last_at(&self) -> f64 {
        self.hits.last().map_or(self.began, |h| h.at)
    }
}

/// One player's line on the meter.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterLine {
    pub player: String,
    /// Damage this attempt.
    pub damage: u64,
    /// Damage in the window, per second.
    pub rolling_dps: f64,
    /// Damage this attempt over the attempt's clock.
    pub average_dps: f64,
    /// This player's part of the attempt's damage, 0 to 1.
    pub share: f64,
}

/// The meter at one moment of the attempt going on.
#[derive(Debug, Clone, PartialEq)]
pub struct Meter {
    /// Fight time.
    pub at: f64,
    pub attempt: u32,
    /// Seconds the averages are over: from the first damage to `at`.
    pub clock: f64,
    pub damage: u64,
    pub rolling_dps: f64,
    pub average_dps: f64,
    /// Most damage first; ties by name.
    pub players: Vec<MeterLine>,
}

/// Keeps every player's damage to the boss, attempt by attempt.
#[derive(Debug, Clone)]
pub struct DpsLogger {
    window: f64,
    attempts: Vec<Attempt>,
    /// The latest fight time seen.
    now: f64,
}

impl Default for DpsLogger {
    fn default() -> Self {
        Self::new(DEFAULT_WINDOW)
    }
}

impl DpsLogger {
    /// A logger whose rolling DPS looks back `window` seconds (at least one).
    pub fn new(window: f64) -> Self {
        Self {
            window: window.max(MIN_CLOCK),
            attempts: vec![Attempt::new(1, 0.0)],
            now: 0.0,
        }
    }

    /// Seconds the rolling DPS looks back over.
    pub fn window(&self) -> f64 {
        self.window
    }

    /// Every attempt so far; the last one is still going.
    pub fn attempts(&self) -> &[Attempt] {
        &self.attempts
    }

    /// The attempt going on now.
    pub fn current(&self) -> &Attempt {
        self.attempts.last().expect("there is always an attempt")
    }

    /// The latest fight time seen.
    pub fn now(&self) -> f64 {
        self.now
    }

    /// Reads what one message changed. `state` is the parser's state after
    /// that message, for which monster is the boss.
    pub fn feed(&mut self, updates: &[Update], state: &FightState) {
        for update in updates {
            match update {
                Update::Event(timed) => {
                    self.tick(timed.at);
                    if let Event::BossHp { hp, max_hp } = timed.event {
                        self.boss_hp(timed.at, hp, max_hp);
                    }
                }
                Update::Hit(hit) => {
                    self.tick(hit.at);
                    let (Actor::Player(player), Actor::Monster(number)) = (&hit.by, &hit.target)
                    else {
                        continue;
                    };
                    if state.boss.as_deref() != Some(number.as_str()) {
                        continue;
                    }
                    let damage = match hit.kind {
                        HitKind::Hit | HitKind::Crit | HitKind::Tick => hit.amount.max(0) as u64,
                        HitKind::Miss | HitKind::Dodge => 0,
                        // No damage, or a kind we can't read: not a hit on
                        // the boss.
                        HitKind::NoDamage | HitKind::Other(_) => continue,
                    };
                    let attempt = self.current_mut();
                    attempt.hits.push(BossHit {
                        at: hit.at,
                        player: player.clone(),
                        damage,
                        kind: hit.kind.clone(),
                    });
                }
                Update::Skill(skill) => self.tick(skill.at),
            }
        }
    }

    /// Ends the attempt going on at fight time `at` and starts the next,
    /// as a reset would. Does nothing if the attempt has no hits yet.
    pub fn new_attempt(&mut self, at: f64) {
        self.tick(at);
        if self.current().hits.is_empty() {
            return;
        }
        let number = self.current().number + 1;
        self.current_mut().reset = true;
        self.attempts.push(Attempt::new(number, at));
    }

    /// The meter for the attempt going on, at the latest fight time seen.
    pub fn meter(&self) -> Meter {
        self.meter_at(self.now)
    }

    /// The meter for the attempt going on, at fight time `at`. Hits after
    /// `at` are left out, so a replay can step through a saved fight.
    pub fn meter_at(&self, at: f64) -> Meter {
        meter(self.current(), at, self.window)
    }

    /// The whole fight as a log for the Ultra with this card id. Attempts
    /// with no hits on the boss are left out.
    pub fn log(&self, ultra: &str) -> DpsLog {
        DpsLog {
            ultra: ultra.to_string(),
            attempts: self
                .attempts
                .iter()
                .filter(|a| !a.hits.is_empty())
                .map(|a| summarize(a, self.now))
                .collect(),
        }
    }

    fn current_mut(&mut self) -> &mut Attempt {
        self.attempts
            .last_mut()
            .expect("there is always an attempt")
    }

    fn tick(&mut self, at: f64) {
        self.now = self.now.max(at);
    }

    fn boss_hp(&mut self, at: f64, hp: u64, max_hp: u64) {
        let attempt = self.current_mut();
        let peak = attempt.boss_peak.map_or(hp, |p| p.max(hp));
        let full = max_hp.min(peak);
        let back_to_full = hp >= full && attempt.damage() > 0;
        attempt.boss_peak = Some(peak);
        if back_to_full {
            self.new_attempt(at);
            self.current_mut().boss_peak = Some(hp);
        }
    }
}

fn meter(attempt: &Attempt, at: f64, window: f64) -> Meter {
    let clock = attempt.clock(at);
    let since = at - window;
    // Over a full window, or the part of it since the first damage.
    let span = attempt
        .first_damage()
        .map_or(window, |first| (at - first).clamp(MIN_CLOCK, window));
    let mut players: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for hit in attempt.hits.iter().filter(|h| h.at <= at) {
        let line = players.entry(&hit.player).or_default();
        line.0 += hit.damage;
        if hit.at > since {
            line.1 += hit.damage;
        }
    }
    let damage: u64 = players.values().map(|(d, _)| d).sum();
    let recent: u64 = players.values().map(|(_, r)| r).sum();
    let mut players: Vec<MeterLine> = players
        .into_iter()
        .map(|(player, (damage_done, recent))| MeterLine {
            player: player.to_string(),
            damage: damage_done,
            rolling_dps: recent as f64 / span,
            average_dps: per_second(damage_done, clock),
            share: share(damage_done, damage),
        })
        .collect();
    players.sort_by(|a, b| b.damage.cmp(&a.damage).then(a.player.cmp(&b.player)));
    Meter {
        at,
        attempt: attempt.number,
        clock,
        damage,
        rolling_dps: recent as f64 / span,
        average_dps: per_second(damage, clock),
        players,
    }
}

fn per_second(damage: u64, clock: f64) -> f64 {
    if clock > 0.0 {
        damage as f64 / clock
    } else {
        0.0
    }
}

fn share(part: u64, whole: u64) -> f64 {
    if whole > 0 {
        part as f64 / whole as f64
    } else {
        0.0
    }
}

/// One player's numbers for one attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerDps {
    pub player: String,
    pub damage: u64,
    /// Damage over the attempt's clock.
    pub dps: f64,
    /// This player's part of the attempt's damage, 0 to 1.
    pub share: f64,
    pub hits: u32,
    pub crits: u32,
    pub ticks: u32,
    /// Misses and dodges.
    pub misses: u32,
    pub biggest_hit: u64,
    /// Seconds from the attempt's first damage to this player's first hit.
    pub first_hit: f64,
    /// Damage in each second of the attempt, from its first damage: what
    /// the graph draws.
    pub per_second: Vec<u64>,
}

/// One attempt's numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttemptDps {
    pub attempt: u32,
    /// Fight time of the first damage.
    pub start: f64,
    /// Fight time of the last hit.
    pub end: f64,
    /// Seconds the averages are over.
    pub clock: f64,
    pub damage: u64,
    pub dps: f64,
    /// Whether a wipe or reset ended it.
    pub reset: bool,
    /// Most damage first; ties by name.
    pub players: Vec<PlayerDps>,
}

/// A saved fight's damage, attempt by attempt.
#[derive(Debug, Clone, PartialEq)]
pub struct DpsLog {
    /// The Ultra's id in `ultras.yaml`, such as `ultradarkon`.
    pub ultra: String,
    pub attempts: Vec<AttemptDps>,
}

/// The first line of a DPS log.
#[derive(Debug, Serialize, Deserialize)]
struct Header {
    format: String,
    version: u32,
    ultra: String,
}

/// Why a DPS log can't be read. Line numbers count from 1.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DpsLogError {
    #[error("the DPS log is empty")]
    Empty,
    #[error("line 1 isn't a BattleBook DPS log header")]
    NotADpsLog,
    #[error(
        "the DPS log is format version {0}; this BattleBook reads version {VERSION}. Update BattleBook to read it"
    )]
    NewerVersion(u32),
    #[error("line {line}: {message}")]
    BadLine { line: usize, message: String },
}

impl DpsLog {
    /// Writes the file text: a header line, then one line per attempt.
    pub fn to_jsonl(&self) -> String {
        let header = Header {
            format: FORMAT.into(),
            version: VERSION,
            ultra: self.ultra.clone(),
        };
        let mut out = to_line(&header);
        for attempt in &self.attempts {
            out.push_str(&to_line(attempt));
        }
        out
    }

    /// Reads file text written by `to_jsonl`. Blank lines are skipped.
    pub fn from_jsonl(text: &str) -> Result<Self, DpsLogError> {
        let mut lines = text
            .lines()
            .enumerate()
            .map(|(i, line)| (i + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty());
        let (_, first) = lines.next().ok_or(DpsLogError::Empty)?;
        let header: Header = serde_json::from_str(first).map_err(|_| DpsLogError::NotADpsLog)?;
        if header.format != FORMAT {
            return Err(DpsLogError::NotADpsLog);
        }
        if header.version > VERSION {
            return Err(DpsLogError::NewerVersion(header.version));
        }
        let attempts = lines
            .map(|(line, text)| {
                serde_json::from_str(text).map_err(|e| DpsLogError::BadLine {
                    line,
                    message: e.to_string(),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            ultra: header.ultra,
            attempts,
        })
    }

    /// A copy with player names swapped for `player1`, `player2` and so on,
    /// as in timeline files: numbered in the order they first hit the boss,
    /// the same name always getting the same number.
    pub fn anonymized(&self) -> Self {
        let mut numbers: HashMap<String, usize> = HashMap::new();
        let mut attempts = self.attempts.clone();
        for attempt in &mut attempts {
            let mut order: Vec<&mut PlayerDps> = attempt.players.iter_mut().collect();
            order.sort_by(|a, b| a.first_hit.total_cmp(&b.first_hit));
            for player in order {
                let next = numbers.len() + 1;
                let number = *numbers.entry(player.player.clone()).or_insert(next);
                player.player = format!("player{number}");
            }
            attempt
                .players
                .sort_by(|a, b| b.damage.cmp(&a.damage).then(a.player.cmp(&b.player)));
        }
        Self {
            ultra: self.ultra.clone(),
            attempts,
        }
    }
}

fn summarize(attempt: &Attempt, now: f64) -> AttemptDps {
    let start = attempt.first_damage().unwrap_or(attempt.began);
    // The attempt going on runs to now; an ended one to its last hit.
    let end = if attempt.reset {
        attempt.last_at()
    } else {
        now.max(attempt.last_at())
    };
    let clock = attempt.clock(end);
    let seconds = if attempt.first_damage().is_some() {
        (end - start).floor() as usize + 1
    } else {
        0
    };
    let damage = attempt.damage();
    let mut players: BTreeMap<&str, PlayerDps> = BTreeMap::new();
    for hit in &attempt.hits {
        let line = players.entry(&hit.player).or_insert_with(|| PlayerDps {
            player: hit.player.clone(),
            damage: 0,
            dps: 0.0,
            share: 0.0,
            hits: 0,
            crits: 0,
            ticks: 0,
            misses: 0,
            biggest_hit: 0,
            first_hit: (hit.at - start).max(0.0),
            per_second: vec![0; seconds],
        });
        line.damage += hit.damage;
        line.biggest_hit = line.biggest_hit.max(hit.damage);
        match hit.kind {
            HitKind::Hit => line.hits += 1,
            HitKind::Crit => line.crits += 1,
            HitKind::Tick => line.ticks += 1,
            HitKind::Miss | HitKind::Dodge => line.misses += 1,
            HitKind::NoDamage | HitKind::Other(_) => {}
        }
        if hit.damage > 0 && hit.at >= start {
            let second = ((hit.at - start).floor() as usize).min(seconds.saturating_sub(1));
            if let Some(slot) = line.per_second.get_mut(second) {
                *slot += hit.damage;
            }
        }
    }
    let mut players: Vec<PlayerDps> = players
        .into_values()
        .map(|mut p| {
            p.dps = per_second(p.damage, clock);
            p.share = share(p.damage, damage);
            p
        })
        .collect();
    players.sort_by(|a, b| b.damage.cmp(&a.damage).then(a.player.cmp(&b.player)));
    AttemptDps {
        attempt: attempt.number,
        start,
        end,
        clock,
        damage,
        dps: per_second(damage, clock),
        reset: attempt.reset,
        players,
    }
}

fn to_line(value: &impl Serialize) -> String {
    let mut line = serde_json::to_string(value).expect("DPS log values always serialize");
    line.push('\n');
    line
}
