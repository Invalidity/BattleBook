//! The boss's own panel.

use super::look::*;
use super::strip::{flux_cue, order_of};
use super::{
    CellKind, CrystalView, DagePlan, FactRow, Helper, Input, MarkView, Mood, OrderCell, PanelView,
    QueueRow, TimerRow, TrackCell,
};
use crate::board::short_hp;
use crate::turns::Turn;

/// Cells on Dage's Flux track.
const TRACK: usize = 9;
/// Speaker's next turns in the panel.
const QUEUE: usize = 5;
/// The Overfiend Blade beside Nulgath, and when guides say it nukes.
const BLADE: &str = "1";
const BLADE_NUKE: f64 = 45.0;
/// Seconds before the Blade comes back, seen three times.
const BLADE_BACK: f64 = 16.0;
/// Darkon: seconds to push him to 70% before he starts one-shotting.
const DARKON_PUSH: f64 = 72.0;
/// Darkon: seconds of hard hits at the start of his last act.
const DARKON_HARD: f64 = 50.0;

impl Helper {
    /// The boss's own panel, when it has one.
    pub fn panel(&self, i: &Input) -> Option<PanelView> {
        let look = Look { h: self, i };
        match self.boss.id.as_str() {
            "ultranulgath" => look.nulgath_timers(),
            "ultradage" => look.dage_timers(),
            "ultradrago" => look.drago_timers(),
            "voidxyfrag" => look.xyfrag_timers(),
            "ultraspeaker" => look.speaker_panel(),
            "ultragramiel" if look.on_crystals() => look.crystals_panel(),
            "ultragramiel" => look.gramiel_panel(),
            "ultradarkon" => look.darkon_panel(),
            _ => None,
        }
    }
}

impl Look<'_> {
    fn nulgath_timers(&self) -> Option<PanelView> {
        let order = order_of(self.h, self.i, "boss")?;
        let mut rows = Vec::new();
        let now = self.i.now;
        let down = self.h.monsters.get(BLADE).is_some_and(|(hp, _)| *hp == 0);
        if down {
            if let Some(at) = self.h.downs.get(BLADE) {
                let left = at + BLADE_BACK - now;
                rows.push(TimerRow {
                    name: "Blade is back".into(),
                    at: format!("~{} s", secs(left)),
                    fraction: 1.0 - part(left, BLADE_BACK),
                    mood: Mood::Calm,
                });
            }
        } else {
            let up = self.h.ups.get(BLADE).copied();
            if let Some(up) = up.or_else(|| self.h.pulled())
                && now - up < BLADE_NUKE + 2.0
            {
                let left = up + BLADE_NUKE - now;
                rows.push(TimerRow {
                    name: "Blade nuke".into(),
                    at: format!("~{} s", secs(left)),
                    fraction: 1.0 - part(left, BLADE_NUKE),
                    mood: Mood::Danger,
                });
            }
        }
        rows.extend(order.row("behold", "Behold", 15.0, Mood::Soon));
        rows.extend(order.row("contract", "Contract", 8.0, Mood::Soon));
        Some(PanelView::Timers {
            rows,
            track: Vec::new(),
        })
    }

    fn dage_timers(&self) -> Option<PanelView> {
        let order = order_of(self.h, self.i, "boss")?;
        let mut rows = Vec::new();
        rows.extend(order.row("platform", "Platform", 18.0, Mood::Danger));
        rows.extend(order.row("decay", "Noxious Decay", 8.0, Mood::Calm));
        rows.extend(order.row("legion", "Legion charge", 60.0, Mood::Soon));
        let flux =
            self.my_class() == Some("Chaos Avenger") && self.h.settings.dage_plan == DagePlan::Flux;
        let track = if flux && !order.f.lost() {
            track(&order)
        } else {
            Vec::new()
        };
        Some(PanelView::Timers { rows, track })
    }

    fn drago_timers(&self) -> Option<PanelView> {
        let mut rows = Vec::new();
        let dead = |id: &str| self.h.monsters.get(id).is_some_and(|(hp, _)| *hp == 0);
        if !dead("1")
            && let Some(order) = order_of(self.h, self.i, "boss")
        {
            rows.extend(order.row("big", "Dene's big hit", 20.0, Mood::Danger));
        }
        if !dead("3")
            && let Some(order) = order_of(self.h, self.i, "algie")
        {
            rows.extend(order.row("bleed", "Algie's bleed", 12.0, Mood::Soon));
        }
        (!rows.is_empty()).then_some(PanelView::Timers {
            rows,
            track: Vec::new(),
        })
    }

    fn xyfrag_timers(&self) -> Option<PanelView> {
        let order = order_of(self.h, self.i, "boss")?;
        let mut rows = Vec::new();
        rows.extend(order.row("bleech", "BLEECH", 20.0, Mood::Danger));
        rows.extend(order.row("heal", "Heal", 10.0, Mood::Calm));
        Some(PanelView::Timers {
            rows,
            track: Vec::new(),
        })
    }

    fn speaker_panel(&self) -> Option<PanelView> {
        let order = order_of(self.h, self.i, "boss")?;
        let now = self.i.now;
        let steps: Vec<&Turn> = order
            .casting()
            .into_iter()
            .chain(order.ahead.iter().filter(|t| t.mv.is_some()))
            .collect();
        let blocked = |who: &Who, t: &Turn| {
            let key = match who {
                Who::You => self.i.me,
                Who::Mate(_, key) => key.as_deref(),
                Who::Nobody => None,
            };
            key.and_then(|k| self.speaker_block(k, &order.mv(t)?.id, t.lands))
        };
        let queue = steps
            .iter()
            .take(QUEUE)
            .map(|t| {
                let who = self.charted(t.index);
                QueueRow {
                    code: order.mv(t).map_or(String::new(), |m| m.code.clone()),
                    name: order.name(t),
                    who: who.label(),
                    you: who == Who::You,
                    blocked: blocked(&who, t).is_some(),
                    at: if t.at <= now {
                        "now".into()
                    } else {
                        secs(t.at - now)
                    },
                }
            })
            .collect();
        let cannot = |id: &str| {
            let Some(t) = steps.iter().find(|t| order.is(t, id)) else {
                return "everyone can".to_string();
            };
            let names: Vec<String> = self
                .i
                .party
                .iter()
                .filter(|r| !r.dead)
                .filter_map(|r| {
                    let key = r.name.to_lowercase();
                    let why = self.speaker_block(&key, id, t.lands)?;
                    Some(format!(
                        "{} ({})",
                        short(&self.name(&key), 8),
                        super::strip::short_aura(why)
                    ))
                })
                .collect();
            if names.is_empty() {
                "everyone can".into()
            } else {
                names.join(", ")
            }
        };
        let warning = steps.iter().take(QUEUE).find_map(|t| {
            let who = self.charted(t.index);
            let why = blocked(&who, t)?;
            let whose = match &who {
                Who::You => "You still have".to_string(),
                who => format!("{} still has", who.label()),
            };
            Some(format!(
                "{whose} {}. Swap the {} or cover it.",
                super::strip::short_aura(why),
                order.name(t)
            ))
        });
        Some(PanelView::Speaker {
            queue,
            no_truth: cannot("truth"),
            no_zone: cannot("zone"),
            warning,
        })
    }

    fn crystals_panel(&self) -> Option<PanelView> {
        let order = order_of(self.h, self.i, "crystals")?;
        let now = self.i.now;
        let shatter = order.next("shatter")?;
        let hp = |id: &str| self.h.monsters.get(id).copied();
        let sides = Self::CRYSTALS
            .map(|(id, name, side)| {
                let (who, then) = self.crystal_who(id, side, shatter);
                let (left, most) = hp(id).unwrap_or((0, 0));
                let down = hp(id).is_some_and(|(hp, _)| hp == 0);
                CrystalView {
                    side: name,
                    you: who == Who::You && !down,
                    who: if down {
                        "Down".into()
                    } else if who == Who::Nobody {
                        "anyone".into()
                    } else {
                        who.label()
                    },
                    then: if down || then == Who::Nobody {
                        String::new()
                    } else {
                        format!("then {}", then.label())
                    },
                    hp: if hp(id).is_some() {
                        format!("{} HP", short_hp(left))
                    } else {
                        String::new()
                    },
                    fraction: part(left as f64, most as f64),
                    focus: match self.focus(Some(id)) {
                        Some(f) => format!("Focus {} s", secs(f.left)),
                        None => "no Focus".into(),
                    },
                    down,
                }
            })
            .to_vec();
        let one_down = sides.iter().find(|s| s.down);
        let even = match (hp("2"), hp("3"), one_down) {
            (_, _, Some(side)) => format!("{} is down", side.side),
            (Some((l, most)), Some((r, _)), _) => {
                let apart = l.abs_diff(r);
                if apart * 16 <= most {
                    format!("Even: {} HP apart", short_hp(apart))
                } else {
                    let behind = if l > r { "Left" } else { "Right" };
                    format!("{behind} is {} HP behind", short_hp(apart))
                }
            }
            _ => String::new(),
        };
        let title = if shatter.at <= now {
            format!("Shatter lands in {} s", secs(shatter.lands - now))
        } else {
            format!(
                "Shatter in {}{} s",
                order.about("shatter"),
                secs(shatter.at - now)
            )
        };
        Some(PanelView::Crystals {
            shatter: title,
            sides,
            even,
        })
    }

    fn gramiel_panel(&self) -> Option<PanelView> {
        let (hp, max) = self.i.hp?;
        let boss = self.h.follower("boss")?;
        let hold = boss.mv(boss.place("hold")?);
        let next = self.gramiel_mark();
        let marks = hold
            .at_hp
            .iter()
            .map(|m| MarkView {
                label: format!("{}%", (m * 100 + max / 2) / max.max(1)),
                at: part(*m as f64, max as f64),
                passed: *m >= hp,
                next: next == Some(*m),
            })
            .collect();
        let frozen = self.boss_aura("Invulnerable");
        let to_go = match (frozen, next) {
            (Some(left), _) => format!("Frozen for {} s", secs(left)),
            (None, Some(m)) => format!("{} HP to the next hold", to_go(hp - m)),
            (None, None) => "Last stretch, no more holds".into(),
        };
        let turns = self.gramiel_order();
        let after = self.gramiel_next(&turns).map(|(place, _)| place);
        let holding = self.h.held(None, self.i.now).map(|(by, _)| self.who(by));
        let order = turns
            .iter()
            .enumerate()
            .map(|(n, w)| OrderCell {
                name: short(&w.label(), 7),
                holding: holding.as_ref() == Some(w),
                next: frozen.is_none()
                    && next.is_some()
                    && !self.gramiel_unknown(turns.len())
                    && after == Some(n),
            })
            .collect();
        let died = self
            .h
            .last_death
            .is_some_and(|at| self.i.now - at < 5.0)
            .then(|| "A death healed him 750K".to_string());
        Some(PanelView::Gramiel {
            fraction: part(hp as f64, max as f64),
            marks,
            to_go,
            order,
            warning: died,
        })
    }

    fn darkon_panel(&self) -> Option<PanelView> {
        let order = order_of(self.h, self.i, "boss")?;
        let now = self.i.now;
        let (hp, _) = self.i.hp?;
        let act = self.i.phase.clamp(1, 3);
        let mut rows = Vec::new();
        let mut row = |name: &str, value: String, mood: Mood| {
            rows.push(FactRow {
                name: name.into(),
                value,
                mood,
            });
        };
        if let Some(mouth) = order.ahead.iter().find(|t| order.is(t, "mouth")) {
            let who = self.mouth_who(&order);
            let left = format!("{}{} s", order.about("mouth"), secs(mouth.at - now));
            row(
                "Next mouth",
                match &who {
                    Who::Nobody => left,
                    who => format!("{}, {left}", who.label()),
                },
                if who == Who::You {
                    Mood::Soon
                } else {
                    Mood::Calm
                },
            );
        }
        if let Some(cycle) = order.next("cycle") {
            let stacks = self.boss_aura("The Cycle's End").is_some();
            row(
                "Cycle's End",
                format!(
                    "{}{} s{}",
                    order.about("cycle"),
                    secs(cycle.at - now),
                    if stacks { " · up" } else { "" }
                ),
                Mood::Calm,
            );
        }
        let starts = |at: u64| to_go(hp.saturating_sub(at));
        match act {
            1 => {
                let left = self.h.pulled().map_or(0.0, |at| at + DARKON_PUSH - now);
                let value = if left > 0.0 {
                    format!("{} in {} s", starts(15_555_555), secs(left))
                } else {
                    format!("{} left, late", starts(15_555_555))
                };
                let late = left < 15.0;
                row(
                    "Push to 70%",
                    value,
                    if late { Mood::Danger } else { Mood::Calm },
                );
            }
            2 => row(
                "To Act 3",
                format!("{} left", starts(4_444_444)),
                Mood::Calm,
            ),
            _ => {
                let left = self.h.phase_at + DARKON_HARD - now;
                row(
                    "Hard hits",
                    if left > 0.0 {
                        format!("~{} s more", secs(left))
                    } else {
                        "over, burst".into()
                    },
                    Mood::Calm,
                );
                if let Some(note) = order.next("note") {
                    row(
                        &order.name(note),
                        format!("{} s", secs(note.at - now)),
                        Mood::Danger,
                    );
                }
            }
        }
        let grown = self.i.me.and_then(|me| self.aura(me, "Grown")).is_some();
        let rule = (act == 2).then(|| {
            if grown {
                (
                    "You took two in a row. A third kills you.".to_string(),
                    Mood::Danger,
                )
            } else {
                ("Nobody takes two mouths in a row.".to_string(), Mood::Calm)
            }
        });
        Some(PanelView::Darkon { act, rows, rule })
    }
}

/// Dage's last turn, the one under way and the next few, for the Flux plan.
fn track(order: &Order) -> Vec<TrackCell> {
    let recent = order.f.recent();
    let mut turns: Vec<&Turn> = recent.iter().collect();
    turns.extend(&order.ahead);
    let under_way = recent.len().saturating_sub(1);
    let decay = order.f.place("decay");
    let opening = turns.first().is_some_and(|t| t.index == 0);
    let mut plain = 0;
    let mut out = Vec::new();
    for (n, t) in turns.iter().enumerate() {
        if t.mv.is_none() && t.index == 0 {
            plain += 1;
        }
        if n + 1 < under_way || out.len() == TRACK {
            continue;
        }
        let press = flux_cue(&turns, n, decay, opening, plain);
        let m = order.mv(t);
        out.push(TrackCell {
            code: if press {
                "3".into()
            } else {
                m.map_or("A".into(), |m| m.code.clone())
            },
            kind: match m.map(|m| m.id.as_str()) {
                _ if press => CellKind::Press,
                Some("decay") => CellKind::Decay,
                Some(_) => CellKind::Platform,
                None => CellKind::Auto,
            },
            past: n < under_way,
            now: n == under_way,
            missed: n <= under_way && !t.seen,
        });
    }
    out
}
