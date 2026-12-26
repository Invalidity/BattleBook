//! One look at the fight: names, who holds what, and the boss's order as the
//! strip and panels use it.

use super::{FocusView, Helper, Input, Mood, Slot, StripView, TimerRow};
use crate::board::short_hp;
use crate::turns::{Follower, Move, Turn};

/// How far ahead the order is worked out.
pub(super) const LOOK_AHEAD: f64 = 90.0;
/// Seconds before your step that the strip says to get ready.
pub(super) const SOON: f64 = 3.0;
/// Seconds after a boss's last move that its name still shows as "now".
pub(super) const NOW_SHOWN: f64 = 2.6;
/// How long a line stands in for the boss's move when it has no order.
pub(super) const LINE_SHOWN: f64 = 4.0;
/// How long the strip says a taunt dropped.
pub(super) const DROP_SHOWN: f64 = 3.0;
/// Seconds between two taunts on Gramiel: two of his hits, as in the
/// recorded run.
pub(super) const GRAMIEL_TAUNTS: f64 = 4.2;
/// Speaker's debuffs that keep a player from taking his next move.
pub(super) const BURN: &str = "Magia Burn";
pub(super) const STASIS: &str = "Stasis";
pub(super) const SANCTITY: &str = "Sanctity";

/// Seconds as the strip shows them: "4.2", or "12" from ten up.
pub(super) fn secs(x: f64) -> String {
    let x = x.max(0.0);
    if x < 10.0 {
        format!("{x:.1}")
    } else {
        format!("{}", x.round() as u64)
    }
}

/// "0.4M" or "350K" to go.
pub(super) fn to_go(hp: u64) -> String {
    if hp >= 100_000 {
        format!("{:.1}M", hp as f64 / 1_000_000.0)
    } else {
        short_hp(hp)
    }
}

pub(super) fn part(left: f64, whole: f64) -> f32 {
    if whole <= 0.0 {
        return 0.0;
    }
    (left / whole).clamp(0.0, 1.0) as f32
}

/// Who a step belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Who {
    You,
    /// Another player: the name to show and, when known, their lower-case
    /// name in the party.
    Mate(String, Option<String>),
    Nobody,
}

impl Who {
    pub(super) fn label(&self) -> String {
        match self {
            Self::You => "You".into(),
            Self::Mate(name, _) => name.clone(),
            Self::Nobody => String::new(),
        }
    }
}

/// Everything one look at the fight needs, with the helpers for names.
pub(super) struct Look<'a> {
    pub(super) h: &'a Helper,
    pub(super) i: &'a Input<'a>,
}

impl<'a> Look<'a> {
    pub(super) fn is_me(&self, key: &str) -> bool {
        self.i.me == Some(key)
    }

    /// Whether you're one of the players who taunt here.
    pub(super) fn i_taunt(&self) -> bool {
        self.i
            .me
            .is_some_and(|me| self.h.taunts.iter().any(|t| t.by == me))
            || self
                .h
                .boss
                .chart
                .iter()
                .any(|s| self.h.settings.slot(&self.h.boss.id, &s.id) == Slot::You)
    }

    pub(super) fn my_class(&self) -> Option<&str> {
        self.h.classes.get(self.i.me?).map(String::as_str)
    }

    /// A player's name as shown: "You", or their name cut short.
    pub(super) fn name(&self, key: &str) -> String {
        if self.is_me(key) {
            return "You".into();
        }
        let shown = self
            .i
            .party
            .iter()
            .find(|r| r.name.to_lowercase() == key)
            .map_or(key, |r| r.name.as_str());
        short(shown, 11)
    }

    pub(super) fn who(&self, key: &str) -> Who {
        if self.is_me(key) {
            Who::You
        } else {
            Who::Mate(self.name(key), Some(key.to_string()))
        }
    }

    /// Who the chart gives a step to.
    pub(super) fn charted(&self, step: usize) -> Who {
        let chart = &self.h.boss.chart;
        let step = match self.h.boss.chart_loop {
            Some(from) if step >= chart.len() => from + (step - from) % (chart.len() - from),
            _ => step,
        };
        let Some(step) = chart.get(step) else {
            return Who::Nobody;
        };
        self.slot(&step.id)
    }

    pub(super) fn slot(&self, id: &str) -> Who {
        let slot = self.h.settings.slot(&self.h.boss.id, id);
        match (slot, slot.mate()) {
            (Slot::You, _) => Who::You,
            (_, Some(i)) => {
                let name = self.h.settings.mate_name(i);
                let key = name.to_lowercase();
                let known = self.i.party.iter().any(|r| r.name.to_lowercase() == key);
                Who::Mate(short(&name, 11), known.then_some(key))
            }
            _ => Who::Nobody,
        }
    }

    /// Seconds left on one of a player's auras.
    pub(super) fn aura(&self, key: &str, name: &str) -> Option<f64> {
        let row = self.i.party.iter().find(|r| r.name.to_lowercase() == key)?;
        row.auras
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
            .map(|a| a.left.unwrap_or(f64::INFINITY))
    }

    pub(super) fn boss_aura(&self, name: &str) -> Option<f64> {
        self.i
            .boss_auras
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, left)| left.unwrap_or(f64::INFINITY))
    }

    pub(super) fn focus(&self, monster: Option<&str>) -> Option<FocusView> {
        let t = self
            .h
            .taunts
            .iter()
            .rev()
            .find(|t| t.monster.as_deref() == monster)?;
        let mut left = t.at + t.lasts - self.i.now;
        if monster.is_none() {
            // The board also hears when Focus was taken off early.
            left = self
                .i
                .taunt
                .map_or(0.0, |v| if v.holding { v.left } else { 0.0 });
        }
        (left > 0.0).then(|| FocusView {
            name: self.name(&t.by),
            left,
            fraction: part(left, t.lasts),
        })
    }

    /// Whether you hold Focus on the boss for at least `seconds` more.
    pub(super) fn i_hold(&self, seconds: f64) -> bool {
        self.h
            .held(None, self.i.now)
            .is_some_and(|(by, left)| self.is_me(by) && left > seconds)
    }
}

pub(super) fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    name.chars().take(max - 1).chain(['…']).collect()
}

/// The big cell on its own.
pub(super) fn cell(
    mood: Mood,
    kicker: impl Into<String>,
    count: String,
    main: impl Into<String>,
) -> StripView {
    StripView {
        mood,
        kicker: kicker.into(),
        count,
        main: main.into(),
        ..StripView::default()
    }
}

/// A countdown that turns from calm to soon in its last seconds.
pub(super) fn mood_for(left: f64) -> Mood {
    if left < SOON { Mood::Soon } else { Mood::Calm }
}

/// A follower's order as the views use it: the move under way and what's
/// ahead, with names.
pub(super) struct Order<'a> {
    pub(super) f: &'a Follower,
    phase: u32,
    pub(super) now: f64,
    pub(super) ahead: Vec<Turn>,
}

impl<'a> Order<'a> {
    pub(super) fn of(f: &'a Follower, i: &Input) -> Option<Self> {
        if !f.started() {
            return None;
        }
        Some(Self {
            f,
            phase: i.phase,
            now: i.now,
            ahead: f.forecast(i.now, LOOK_AHEAD),
        })
    }

    pub(super) fn mv(&self, turn: &Turn) -> Option<&'a Move> {
        turn.mv.map(|m| self.f.mv(m))
    }

    pub(super) fn name(&self, turn: &Turn) -> String {
        self.mv(turn).map_or_else(
            || self.f.actor().filler.name.clone(),
            |m| m.name_in(self.phase).to_string(),
        )
    }

    pub(super) fn is(&self, turn: &Turn, id: &str) -> bool {
        self.mv(turn).is_some_and(|m| m.id == id)
    }

    /// The move under way, while it's still winding up.
    pub(super) fn casting(&self) -> Option<&Turn> {
        self.f
            .last()
            .filter(|t| t.mv.is_some() && t.lands > self.now && !self.f.lost())
    }

    /// The next one of a move, under way or ahead.
    pub(super) fn next(&self, id: &str) -> Option<&Turn> {
        self.casting()
            .filter(|t| self.is(t, id))
            .or_else(|| self.ahead.iter().find(|t| self.is(t, id)))
    }

    /// "~" when the time isn't certain.
    pub(super) fn about(&self, id: &str) -> &'static str {
        let est = self.f.actor().moves.iter().any(|m| m.id == id && m.est);
        if est || self.f.missed() > 0 || !self.f.sees_moves() {
            "~"
        } else {
            ""
        }
    }

    /// What the boss is doing now, for the strip's left cell.
    pub(super) fn now_name(&self) -> (String, String) {
        let Some(last) = self.f.last().filter(|_| !self.f.lost()) else {
            return ("?".into(), "not seen lately".into());
        };
        // A plain attack that doesn't show on this boss isn't in doubt.
        let shows = last.mv.is_some() || !self.f.actor().filler.silent;
        if !last.seen && shows {
            let why = if self.f.sees_moves() {
                "not seen"
            } else {
                "by the clock"
            };
            return (format!("{}?", self.name(last)), why.into());
        }
        if last.lands > self.now {
            let sub = format!("lands in {}", secs(last.lands - self.now));
            return (self.name(last), sub);
        }
        let ends = last.lands.max(last.at) + NOW_SHOWN;
        let name = if self.now < ends {
            self.name(last)
        } else {
            "…".into()
        };
        (name, String::new())
    }

    /// Why the strip isn't sure, when it isn't.
    pub(super) fn unsure(&self) -> Option<String> {
        if self.f.lost() {
            return Some("Lost his order. Waiting to see a move.".into());
        }
        match self.f.missed() {
            0 => None,
            n if self.f.last().is_some_and(|t| !t.seen) => Some(match n {
                1 => "A move wasn't seen. Counting on the clock.".into(),
                n => format!("{n} moves weren't seen. Counting on the clock."),
            }),
            n => Some(format!(
                "Filled in {n} missed {}. Sure again at the next big one.",
                if n == 1 { "move" } else { "moves" }
            )),
        }
    }

    pub(super) fn row(&self, id: &str, name: &str, whole: f64, mood: Mood) -> Option<TimerRow> {
        let t = self.next(id)?;
        let left = t.at - self.now;
        Some(TimerRow {
            name: name.to_string(),
            at: if left <= 0.0 {
                "now".into()
            } else {
                format!("{}{} s", self.about(id), secs(left))
            },
            fraction: 1.0 - part(left, whole),
            mood,
        })
    }
}
