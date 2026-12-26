//! A boss's turn order, followed live and worked out ahead.
//!
//! In every recorded run an AQW boss makes one move about every 2 seconds:
//! the first move on its list that is off cooldown, or a plain attack. So
//! [`Follower`] keeps the boss's cooldowns, corrects them with each move it
//! sees, and [`Follower::forecast`] plays them forward to say what comes
//! next and when.
//!
//! The game's messages drop a move now and then. When a move is overdue the
//! follower fills it in from the order, says so ([`Follower::missed`]), and
//! is sure again once it sees a move that isn't a plain attack.
//!
//! When no animations come in, as in a timeline recorded without them,
//! [`Follower::line`] places the moves he announces and the rest runs on the
//! clock, marked as not seen.

use serde::Deserialize;
use std::collections::BTreeMap;

/// How many turns the follower keeps.
const RECENT: usize = 12;
/// How late a move can be before the follower fills it in.
const GRACE: f64 = 0.8;
/// How early a cooldown can count as over, for the server's uneven ticks.
const EARLY: f64 = 0.2;
/// The most moves filled in by the clock before the follower stops guessing.
const MOST_GUESSES: u32 = 4;
/// The same for a boss whose plain attacks don't show in the messages.
const MOST_QUIET: u32 = 8;
/// The same with only the boss's lines to go by: about 40 seconds.
const MOST_QUIET_BY_LINES: u32 = 20;
/// Seconds without a move after which the next one is a new pull.
const NEW_PULL: f64 = 15.0;
/// The same with only the boss's lines to go by.
const NEW_PULL_BY_LINES: f64 = 45.0;

/// One of the monsters in a fight and its list of moves, highest priority
/// first.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub id: String,
    /// The monster's number in the room. Two numbers act together.
    pub monsters: Vec<String>,
    /// Seconds a plain attack takes.
    pub turn: f64,
    pub filler: Filler,
    pub moves: Vec<Move>,
}

/// The plain attack.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filler {
    pub name: String,
    pub anims: Vec<String>,
    /// The game's messages mostly leave these out, so one that never comes
    /// isn't a miss.
    #[serde(default)]
    pub silent: bool,
}

/// One move. The fields are described in `data/ultra_helper.yaml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub id: String,
    pub name: String,
    /// Its name in each of the card's phases, when that changes.
    #[serde(default)]
    pub names: Vec<String>,
    /// One letter for a track cell.
    pub code: String,
    pub anims: Vec<String>,
    #[serde(default)]
    pub lands_anims: Vec<String>,
    /// Part of what the boss says as it starts, when he announces it.
    #[serde(default)]
    pub line: Option<String>,
    #[serde(default)]
    pub first: Option<f64>,
    #[serde(default)]
    pub every: Option<f64>,
    pub takes: f64,
    #[serde(default)]
    pub lands: Option<f64>,
    #[serde(default)]
    pub at_hp: Vec<u64>,
    #[serde(default)]
    pub on_phase: bool,
    #[serde(default)]
    pub holds: BTreeMap<String, f64>,
    #[serde(default)]
    pub est: bool,
}

impl Move {
    /// Its name in the card's phase `phase` (counting from 1).
    pub fn name_in(&self, phase: u32) -> &str {
        let i = phase.max(1) as usize - 1;
        self.names.get(i).unwrap_or(&self.name)
    }

    fn gated(&self) -> bool {
        self.on_phase || !self.at_hp.is_empty()
    }
}

/// A move in the order: seen, filled in, or still to come.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// The move's place in [`Actor::moves`], `None` for a plain attack.
    pub mv: Option<usize>,
    /// When it starts, in fight seconds.
    pub at: f64,
    /// When it hits: the same as `at` unless it has a wind-up.
    pub lands: f64,
    /// How many moves other than plain attacks came before it this pull.
    pub index: usize,
    /// True once the game's messages showed it.
    pub seen: bool,
}

/// What one message said about the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The first move of a pull.
    Pull,
    /// The move the order expected.
    Expected,
    /// Another move than the order expected.
    Surprise,
    /// A move after `0` or more that never arrived, matching the order.
    CaughtUp { missed: u32 },
    /// The end of a move already seen, or an animation that isn't a move.
    Nothing,
}

#[derive(Debug, Clone, Default)]
struct State {
    /// When each move is off cooldown.
    ready: Vec<f64>,
    /// How many of a move's HP marks or phase changes it has used up.
    used: Vec<usize>,
    free_at: f64,
    /// Moves other than plain attacks so far this pull.
    count: usize,
    last: Option<Turn>,
    /// The last few turns, oldest first, `last` included.
    recent: Vec<Turn>,
}

impl State {
    fn turn(&mut self, turn: Turn) {
        if self.recent.len() >= RECENT {
            self.recent.remove(0);
        }
        self.recent.push(turn.clone());
        self.last = Some(turn);
    }
}

/// Follows one actor through a fight.
#[derive(Debug, Clone)]
pub struct Follower {
    actor: Actor,
    state: State,
    /// The state after the last move seen, to replay guesses from.
    seen: State,
    /// Moves filled in since the last one seen.
    guesses: u32,
    /// Plain attacks that don't show filled in since the last move seen.
    quiet: u32,
    /// Moves filled in since the follower was last sure of its place, as of
    /// the last move seen.
    unsure: u32,
    /// True once an animation came. Until then only the boss's lines place
    /// him, and a move without one can't be seen at all.
    sees_moves: bool,
    hp: Option<u64>,
    /// Phase changes seen this pull.
    phases: usize,
    /// When the pull started, worked back from the first move seen.
    pulled: Option<f64>,
}

impl Follower {
    pub fn new(actor: Actor) -> Self {
        Self {
            actor,
            state: State::default(),
            seen: State::default(),
            guesses: 0,
            quiet: 0,
            unsure: 0,
            sees_moves: false,
            hp: None,
            phases: 0,
            pulled: None,
        }
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    /// Forgets the pull: the boss reset, died or wiped the party.
    pub fn reset(&mut self) {
        *self = Self {
            sees_moves: self.sees_moves,
            ..Self::new(self.actor.clone())
        };
    }

    /// When the pull started.
    pub fn pulled(&self) -> Option<f64> {
        self.pulled
    }

    /// True once the boss has made a move this pull.
    pub fn started(&self) -> bool {
        self.state.last.is_some()
    }

    /// True when too many moves in a row never came, so the follower waits
    /// to see one before it says anything.
    pub fn lost(&self) -> bool {
        let quiet = if self.sees_moves {
            MOST_QUIET
        } else {
            MOST_QUIET_BY_LINES
        };
        self.guesses >= MOST_GUESSES || self.quiet >= quiet
    }

    /// Moves filled in from the order since the follower was last sure.
    pub fn missed(&self) -> u32 {
        self.unsure + self.guesses
    }

    /// The move under way, or the last one made.
    pub fn last(&self) -> Option<&Turn> {
        self.state.last.as_ref()
    }

    /// The last few turns this pull, oldest first, with the one under way
    /// last.
    pub fn recent(&self) -> &[Turn] {
        &self.state.recent
    }

    /// The next of a move's HP marks, if it has any left.
    pub fn next_mark(&self, mv: usize) -> Option<u64> {
        let marks = &self.actor.moves[mv].at_hp;
        let used = self.state.used.get(mv).copied().unwrap_or(0);
        marks
            .iter()
            .skip(used)
            .find(|m| self.hp.is_none_or(|hp| hp > **m) || !self.started())
            .copied()
    }

    /// The move at `index` in [`Actor::moves`].
    pub fn mv(&self, index: usize) -> &Move {
        &self.actor.moves[index]
    }

    /// The place of the move with this id.
    pub fn place(&self, id: &str) -> Option<usize> {
        self.actor.moves.iter().position(|m| m.id == id)
    }

    pub fn set_hp(&mut self, hp: u64) {
        self.hp = Some(hp);
    }

    /// The card's next phase started, which can set off a move.
    pub fn phase_changed(&mut self) {
        self.phases += 1;
    }

    /// Whether the boss's animations come in, or only his lines.
    pub fn sees_moves(&self) -> bool {
        self.sees_moves
    }

    /// Whether a move that doesn't come is news. A plain attack that never
    /// shows isn't, nor is a move he doesn't announce when only his lines
    /// come in.
    fn would_show(&self, mv: Option<usize>) -> bool {
        match mv {
            Some(i) => self.sees_moves || self.actor.moves[i].line.is_some(),
            None => self.sees_moves && !self.actor.filler.silent,
        }
    }

    fn check_new_pull(&mut self, at: f64) {
        let gap = if self.sees_moves {
            NEW_PULL
        } else {
            NEW_PULL_BY_LINES
        };
        if self.started()
            && let Some(last) = &self.seen.last
            && at - last.at > gap
        {
            self.reset();
        }
    }

    /// Reads something the boss said. It counts as the move he says it with,
    /// so his place is known even with no animations.
    pub fn line(&mut self, at: f64, text: &str) -> Step {
        let said = self.actor.moves.iter().position(|m| {
            m.line
                .as_ref()
                .is_some_and(|line| text.to_lowercase().contains(&line.to_lowercase()))
        });
        let Some(mv) = said else {
            return Step::Nothing;
        };
        self.check_new_pull(at);
        // Two crystals say it at once, and an animation says it too.
        if self
            .seen
            .last
            .as_ref()
            .is_some_and(|l| l.mv == Some(mv) && at - l.at < 1.5)
        {
            return Step::Nothing;
        }
        self.play(at, Some(mv))
    }

    /// Reads one animation.
    pub fn action(&mut self, at: f64, anim: &str) -> Step {
        self.sees_moves = true;
        self.check_new_pull(at);
        let start = self
            .actor
            .moves
            .iter()
            .position(|m| m.anims.iter().any(|a| a == anim));
        if let Some(mv) = start {
            return self.play(at, Some(mv));
        }
        let landing = self
            .actor
            .moves
            .iter()
            .position(|m| m.lands_anims.iter().any(|a| a == anim));
        if let Some(mv) = landing {
            let began = at - self.actor.moves[mv].lands.unwrap_or(0.0);
            if self
                .seen
                .last
                .as_ref()
                .is_some_and(|l| l.mv == Some(mv) && (l.at - began).abs() < 1.5)
            {
                return Step::Nothing;
            }
            // Its start never arrived, but its end places it.
            return self.play(began, Some(mv));
        }
        if self.actor.filler.anims.iter().any(|a| a == anim) {
            return self.play(at, None);
        }
        Step::Nothing
    }

    /// Fills in moves that are overdue at `now`.
    pub fn tick(&mut self, now: f64) {
        while self.started() && !self.lost() && now > self.state.free_at + GRACE {
            let mv = self.pick(&self.state, self.state.free_at);
            let at = self.state.free_at;
            self.apply_guess(at, mv);
            if self.would_show(mv) {
                self.guesses += 1;
            } else {
                self.quiet += 1;
            }
        }
    }

    /// The next moves after the one under way, up to `seconds` past `now`.
    /// Empty before the first move and while the follower is lost.
    pub fn forecast(&self, now: f64, seconds: f64) -> Vec<Turn> {
        let mut out = Vec::new();
        if !self.started() || self.lost() {
            return out;
        }
        let mut state = self.state.clone();
        while state.free_at <= now + seconds && out.len() < 200 {
            let at = state.free_at;
            let mv = self.pick(&state, at);
            Self::apply(&self.actor, &mut state, at, mv, false);
            out.extend(state.last.clone());
        }
        out
    }

    /// The move a boss with this state makes when it's free at `at`.
    fn pick(&self, state: &State, at: f64) -> Option<usize> {
        self.actor
            .moves
            .iter()
            .enumerate()
            .find(|(i, m)| {
                if m.on_phase {
                    return self.phases > state.used[*i];
                }
                if !m.at_hp.is_empty() {
                    return m
                        .at_hp
                        .get(state.used[*i])
                        .is_some_and(|mark| self.hp.is_some_and(|hp| hp <= *mark));
                }
                state.ready[*i] <= at + EARLY
            })
            .map(|(i, _)| i)
    }

    fn apply_guess(&mut self, at: f64, mv: Option<usize>) {
        Self::apply(&self.actor, &mut self.state, at, mv, false);
    }

    fn apply(actor: &Actor, state: &mut State, at: f64, mv: Option<usize>, seen: bool) {
        let index = state.count;
        let Some(i) = mv else {
            state.free_at = at + actor.turn;
            state.turn(Turn {
                mv,
                at,
                lands: at,
                index,
                seen,
            });
            return;
        };
        let m = &actor.moves[i];
        if let Some(every) = m.every {
            state.ready[i] = at + every;
        }
        if m.gated() {
            state.used[i] += 1;
        }
        for (id, seconds) in &m.holds {
            if let Some(held) = actor.moves.iter().position(|m| &m.id == id) {
                state.ready[held] = state.ready[held].max(at + seconds);
            }
        }
        state.free_at = at + m.takes;
        state.count += 1;
        state.turn(Turn {
            mv,
            at,
            lands: at + m.lands.unwrap_or(0.0),
            index,
            seen,
        });
    }

    fn play(&mut self, at: f64, mv: Option<usize>) -> Step {
        if !self.started() {
            // The first move to show may not be the first one made: a
            // move that opens at 8 s puts the pull 8 s back.
            let pulled = at - mv.and_then(|i| self.actor.moves[i].first).unwrap_or(0.0);
            self.pulled = Some(pulled);
            self.state = State {
                ready: self
                    .actor
                    .moves
                    .iter()
                    .map(|m| pulled + m.first.unwrap_or(0.0))
                    .collect(),
                // HP marks already passed when the pull was joined late.
                used: self
                    .actor
                    .moves
                    .iter()
                    .map(|m| {
                        let below = |mark: &&u64| self.hp.is_some_and(|hp| hp <= **mark);
                        m.at_hp.iter().filter(below).count()
                    })
                    .collect(),
                ..State::default()
            };
            // The opening move of a fight that changes phase isn't one of
            // its phase changes.
            if let Some(i) = mv
                && self.actor.moves[i].on_phase
            {
                self.phases += 1;
            }
            Self::apply(&self.actor, &mut self.state, at, mv, true);
            self.seen = self.state.clone();
            self.guesses = 0;
            self.quiet = 0;
            self.unsure = 0;
            return Step::Pull;
        }
        // The same move from a twin, or the same message in two parts.
        if let Some(last) = &self.seen.last
            && last.mv == mv
            && at - last.at < 0.6
        {
            return Step::Nothing;
        }
        // Go back to the last move seen and fill in what came between, now
        // that it's known when this one came.
        let mut state = self.seen.clone();
        let (mut missed, mut filled) = (0, 0);
        while state.free_at + 1.1 < at && filled < 50 {
            let start = state.free_at;
            let mut pick = self.pick(&state, start);
            if let Some(i) = pick
                && start + self.actor.moves[i].takes > at + 1.1
            {
                // Something long would still be going, so it didn't come.
                state.ready[i] = at;
                pick = None;
            }
            Self::apply(&self.actor, &mut state, start, pick, false);
            if self.would_show(pick) {
                missed += 1;
            }
            filled += 1;
        }
        let expected = self.pick(&state, at);
        if let (None, Some(i)) = (mv, expected)
            && !self.actor.moves[i].gated()
        {
            // It wasn't ready after all; it's next in line.
            state.ready[i] = at + self.actor.turn;
        }
        if let Some(i) = mv
            && !self.actor.moves[i].at_hp.is_empty()
            && let Some(hp) = self.hp
        {
            // It answers the lowest mark passed.
            let passed = self.actor.moves[i]
                .at_hp
                .iter()
                .filter(|m| hp <= **m)
                .count();
            state.used[i] = state.used[i].max(passed.saturating_sub(1));
        }
        Self::apply(&self.actor, &mut state, at, mv, true);
        self.state = state.clone();
        self.seen = state;
        self.guesses = 0;
        self.quiet = 0;
        self.unsure = if mv.is_some() {
            0
        } else {
            self.unsure + missed
        };
        match (expected == mv, missed) {
            (true, 0) => Step::Expected,
            (true, missed) => Step::CaughtUp { missed },
            (false, _) => Step::Surprise,
        }
    }
}
