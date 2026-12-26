//! The turn strip's words, boss by boss.

use super::look::*;
use super::{DagePlan, Helper, Input, Mood, StripView};
use crate::turns::{Follower, Turn};

impl Helper {
    /// What the strip says now.
    pub fn strip(&self, i: &Input) -> StripView {
        let look = Look { h: self, i };
        let mut view = match self.boss.id.as_str() {
            "ultranulgath" => look.nulgath(),
            "ultradage" => look.dage(),
            "ultraspeaker" => look.speaker(),
            "ultragramiel" => look.gramiel(),
            "ultradarkon" => look.darkon(),
            "ultradrago" => look.drago(),
            "championdrakath" => look.drakath(),
            "voidxyfrag" => look.xyfrag(),
            _ => look.no_order(),
        };
        view.cue = look.cue();
        view.focus_known = self.sees_auras;
        if view.focus.is_none() {
            view.focus = look.focus(None);
        }
        if view.focus.is_none() {
            view.dropped = i
                .taunt
                .filter(|t| t.dropped_ago.is_some_and(|s| s < DROP_SHOWN))
                .map(|t| look.name(&t.by.to_lowercase()));
        }
        view
    }

    /// The four-second Focus from skill 3 that Dage's Flux plan runs on: the
    /// next time to press it, and how many turns away that is.
    pub(super) fn flux(&self, order: &Order) -> Option<(f64, usize)> {
        let decay = order.f.place("decay");
        let mut turns: Vec<&Turn> = order.f.recent().iter().collect();
        turns.extend(&order.ahead);
        let opening = turns.first().is_some_and(|t| t.index == 0);
        let mut plain = 0;
        for (n, t) in turns.iter().enumerate() {
            if t.mv.is_none() && t.index == 0 {
                plain += 1;
            }
            if !flux_cue(&turns, n, decay, opening, plain) {
                continue;
            }
            // Pressed already, or gone.
            let done = self.pressed.get(&3).is_some_and(|p| *p > t.at - 1.5);
            if done || t.at < order.now - 0.8 {
                continue;
            }
            let ahead = order.ahead.iter().filter(|a| a.at <= t.at + 0.01).count();
            return Some((t.at - order.now, ahead));
        }
        None
    }
}

/// Whether Flux goes on this turn: the attack right after a Decay, and the
/// second attack of the pull.
pub(super) fn flux_cue(
    turns: &[&Turn],
    n: usize,
    decay: Option<usize>,
    opening: bool,
    plain: usize,
) -> bool {
    let t = turns[n];
    if t.mv.is_some() {
        return false;
    }
    if n > 0 && turns[n - 1].mv.is_some() {
        return turns[n - 1].mv == decay;
    }
    opening && t.index == 0 && plain == 2
}

impl Look<'_> {
    fn order(&self, id: &str) -> Option<Order<'_>> {
        Order::of(self.h.follower(id)?, self.i)
    }

    /// Before the pull, or a fight that shows none of the boss's moves, such
    /// as an old timeline.
    fn waiting(&self) -> StripView {
        let fighting = self.i.hp.is_some_and(|(hp, max)| hp > 0 && hp < max);
        if fighting || self.i.taunt.is_some_and(|t| t.holding) {
            return self.no_order();
        }
        StripView {
            now: "Ready".into(),
            main: "Waiting for the pull".into(),
            ..StripView::default()
        }
    }

    /// Fills in the boss's own cells around the big one.
    fn around(&self, order: &Order, big: StripView, next: String) -> StripView {
        let (now, now_sub) = order.now_name();
        let mut big = big;
        if order.f.lost() {
            // Nothing it says would be right.
            big = cell(Mood::Calm, "", String::new(), "Watching for his next move");
        }
        StripView {
            now,
            now_sub,
            next: if order.f.lost() { String::new() } else { next },
            unsure: order.unsure(),
            ..big
        }
    }

    /// Whether anybody holds Focus on `monster` until `at`, and who.
    fn holder(&self, monster: Option<&str>, at: f64) -> Option<Who> {
        let (by, left) = self.h.held(monster, self.i.now)?;
        (self.i.now + left > at).then(|| self.who(by))
    }

    /// The big cell for a move somebody taunts: counting down to it, then
    /// until it lands.
    fn taunt_step(&self, order: &Order, turn: &Turn, who: &Who, whole: f64) -> StripView {
        let now = self.i.now;
        let name = order.name(turn);
        let about = order.mv(turn).map_or("", |m| order.about(&m.id));
        if turn.at > now {
            let left = turn.at - now;
            let kicker = match who {
                Who::You => "YOUR TAUNT IN".to_string(),
                Who::Mate(mate, _) => format!("{} TAUNTS IN", mate.to_uppercase()),
                Who::Nobody => "NEXT TAUNT IN".to_string(),
            };
            let mood = if *who == Who::You || (*who == Who::Nobody && self.i_taunt()) {
                mood_for(left)
            } else {
                Mood::Calm
            };
            let mut view = cell(mood, kicker, format!("{about}{}", secs(left)), name);
            view.fraction = 1.0 - part(left, whole);
            return view;
        }
        let left = turn.lands - now;
        let mut view = match (self.holder(None, turn.lands), who) {
            (Some(Who::You), _) => cell(
                Mood::Calm,
                "DONE · YOU HOLD FOCUS",
                secs(left),
                format!("until {name} lands"),
            ),
            (Some(holder), _) => cell(
                Mood::Calm,
                format!("{} HOLDS FOCUS", holder.label().to_uppercase()),
                secs(left),
                format!("until {name} lands"),
            ),
            (None, Who::You) => cell(Mood::Now, "YOU · TAUNT NOW", secs(left), "until it lands"),
            (None, Who::Mate(mate, _)) => cell(
                if left < 1.0 && self.i_taunt() {
                    Mood::Soon
                } else {
                    Mood::Calm
                },
                format!("{}'S TAUNT", mate.to_uppercase()),
                secs(left),
                "until it lands",
            ),
            (None, Who::Nobody) if self.i_taunt() => cell(
                Mood::Now,
                "NOBODY HOLDS FOCUS · TAUNT",
                secs(left),
                "until it lands",
            ),
            (None, Who::Nobody) => cell(
                Mood::Calm,
                format!("{} LANDS IN", name.to_uppercase()),
                secs(left),
                if self.h.sees_auras {
                    "nobody holds Focus"
                } else {
                    "somebody taunts it"
                },
            ),
        };
        view.fraction = part(left, turn.lands - turn.at);
        view
    }

    // ------------------------------------------------------------ Nulgath

    fn nulgath(&self) -> StripView {
        let Some(order) = self.order("boss") else {
            return self.waiting();
        };
        let who = match self.slot("behold") {
            Who::Nobody => self.last_took("behold"),
            who => who,
        };
        let Some(behold) = order.next("behold") else {
            return self.around(&order, StripView::default(), String::new());
        };
        let big = self.taunt_step(&order, behold, &who, 15.0);
        let next = self.says_next(&order, behold, |_| Who::Nobody);
        self.around(&order, big, next)
    }

    /// Who the last one of a move landed on.
    fn last_took(&self, id: &str) -> Who {
        self.h
            .took
            .iter()
            .rev()
            .find(|t| t.mv == id)
            .map_or(Who::Nobody, |t| self.who(&t.who))
    }

    /// The nearest move that isn't the one in the big cell: "Zone, P2 in
    /// 4.1 s".
    fn says_next(&self, order: &Order, shown: &Turn, who: impl Fn(&Turn) -> Who) -> String {
        let Some(t) = order
            .ahead
            .iter()
            .find(|t| t.mv.is_some() && t.at > self.i.now && t.at != shown.at)
        else {
            return String::new();
        };
        let about = order.mv(t).map_or("", |m| order.about(&m.id));
        let name = order.name(t);
        let left = secs(t.at - self.i.now);
        match who(t) {
            Who::Nobody => format!("{name} in {about}{left} s"),
            who => format!("{name}, {} in {about}{left} s", who.label()),
        }
    }

    // --------------------------------------------------------------- Dage

    fn dage(&self) -> StripView {
        let Some(order) = self.order("boss") else {
            return self.waiting();
        };
        let now = self.i.now;
        let caster = self.my_class() == Some("Chaos Avenger");
        let flux = caster && self.h.settings.dage_plan == DagePlan::Flux;
        let platform = order.next("platform");
        let platform_in = platform
            .filter(|t| t.at > now)
            .map(|t| {
                format!(
                    "Platform in {}{} s",
                    order.about("platform"),
                    secs(t.at - now)
                )
            })
            .unwrap_or_default();
        let mut next = platform_in;
        if let Some(legion) = order.next("legion") {
            let left = legion.at - now;
            if left <= 0.0 {
                next = format!("Energy blast in {} s", secs(legion.lands - now));
            } else if platform.is_none_or(|p| legion.at < p.at) {
                next = format!("Legion charge in {}{} s", order.about("legion"), secs(left));
            }
        }
        let mine = if flux {
            self.flux_step(&order)
        } else if caster || self.i_taunt() {
            self.dage_loop(caster)
        } else {
            None
        };
        let mine_loops = mine.is_some() && !flux;

        // The platform comes before anything of yours.
        let up = platform.filter(|t| t.at <= now);
        if up.is_some() || self.h.zone.is_some() {
            let left = up.map(|t| t.lands - now);
            // The sign goes off a moment before the hit.
            let zone = self.h.zone.as_deref().or(self
                .h
                .last_zone
                .as_ref()
                .filter(|(_, at)| up.is_some_and(|t| *at > t.at - 1.0))
                .map(|(zone, _)| zone.as_str()));
            let main = match zone {
                Some("A") => "Go left",
                Some("B") => "Go right",
                _ => "Watch for the side",
            };
            let mut big = cell(
                Mood::Danger,
                "EVERYONE · MOVE",
                left.map(secs).unwrap_or_default(),
                main,
            );
            big.fraction = left.map_or(1.0, |l| part(l, 3.1));
            if next.is_empty()
                && let Some(t) = up
            {
                next = self.says_next(&order, t, |_| Who::Nobody);
            }
            let next = mine.map_or(next, |(what, big)| {
                if big.count.is_empty() {
                    format!("{what} now")
                } else {
                    format!("{what} in {} s", big.count)
                }
            });
            return self.around(&order, big, next);
        }
        let big = mine.map(|(_, big)| big).unwrap_or_else(|| match platform {
            Some(t) => {
                let left = t.at - now;
                let mut big = cell(
                    mood_for(left),
                    "PLATFORM IN",
                    format!("{}{}", order.about("platform"), secs(left)),
                    "Get ready to move",
                );
                big.fraction = 1.0 - part(left, 18.0);
                big
            }
            None => cell(Mood::Calm, "", String::new(), "Keep hitting"),
        });
        // With the platform in the big cell, the small one says what else.
        let next = if big.kicker == "PLATFORM IN" {
            platform.map_or(next, |t| self.says_next(&order, t, |_| Who::Nobody))
        } else {
            next
        };
        let looping = mine_loops && !order.f.lost();
        let mut view = self.around(&order, big, next);
        if looping {
            // Your own Focus times this plan, not his order.
            view.unsure = None;
        }
        view
    }

    /// Dage held by one player: taunt again as each Focus ends. A Chaos
    /// Avenger's skill 3 lasts 4 s and a Scroll of Enrage 6 s, so the last
    /// one's length says which comes next. Gives what to press and the cell.
    fn dage_loop(&self, caster: bool) -> Option<(&'static str, StripView)> {
        let last = self.h.taunts.iter().rev().find(|t| t.monster.is_none())?;
        if !self.is_me(&last.by) && !caster {
            return None;
        }
        let mine = self.is_me(&last.by);
        let name = match (caster, mine && last.lasts < 5.0) {
            (true, true) => "Scroll of Enrage",
            (true, false) => "Skill 3",
            (false, _) => "Taunt again",
        };
        let left = self.i.taunt.filter(|t| t.holding).map_or(0.0, |t| t.left);
        let big = if left <= 0.6 {
            cell(Mood::Now, "YOU · TAUNT AGAIN", String::new(), name)
        } else {
            let mut big = cell(
                mood_for(left + 0.8),
                if caster {
                    format!("{} IN", name.to_uppercase())
                } else {
                    "YOUR TAUNT IN".into()
                },
                secs(left),
                "as Focus ends",
            );
            if !caster {
                big.main = "Taunt as Focus ends".into();
            }
            big.fraction = 1.0 - part(left, last.lasts);
            big
        };
        Some((name, big))
    }

    fn flux_step(&self, order: &Order) -> Option<(&'static str, StripView)> {
        let (left, turns) = self.h.flux(order)?;
        let about = if order.f.missed() > 0 { "~" } else { "" };
        let big = if left < 0.9 {
            let mut big = cell(Mood::Now, "YOU · PRESS NOW", String::new(), "Skill 3");
            big.fraction = 1.0;
            big
        } else {
            let turns = match turns {
                0 | 1 => "NEXT TURN".to_string(),
                n => format!("IN {n} TURNS"),
            };
            let mut big = cell(
                if left < 2.2 { Mood::Soon } else { Mood::Calm },
                format!("SKILL 3 {turns}"),
                format!("{about}{}", secs(left)),
                "Flux",
            );
            big.fraction = 1.0 - part(left, 10.0);
            big
        };
        Some(("Skill 3", big))
    }

    // ------------------------------------------------------------ Speaker

    /// Why a player can't take a Speaker move when it lands, if they can't.
    pub(super) fn speaker_block(&self, key: &str, id: &str, lands: f64) -> Option<&'static str> {
        let until = lands - self.i.now;
        let up = |name: &str| self.aura(key, name).is_some_and(|left| left > until + 0.1);
        if up(BURN) && id != "listen" {
            return Some(BURN);
        }
        if id == "zone" && up(STASIS) {
            return Some(STASIS);
        }
        if id == "zone" && up(SANCTITY) {
            return Some(SANCTITY);
        }
        None
    }

    fn speaker(&self) -> StripView {
        let Some(order) = self.order("boss") else {
            return self.waiting();
        };
        let now = self.i.now;
        let steps: Vec<(&Turn, Who)> = order
            .casting()
            .into_iter()
            .chain(order.ahead.iter().filter(|t| t.mv.is_some()))
            .map(|t| (t, self.charted(t.index)))
            .collect();
        let Some((first, first_who)) = steps.first() else {
            return self.around(&order, StripView::default(), String::new());
        };
        let on = first.at <= now;
        let id = |t: &Turn| order.mv(t).map_or("", |m| m.id.as_str());
        let blocked = |t: &Turn| {
            self.i
                .me
                .and_then(|me| self.speaker_block(me, id(t), t.lands))
        };
        // The step in the big cell: the one under way, or your next one.
        let (shown, who) = if on {
            (*first, first_who.clone())
        } else {
            steps
                .iter()
                .find(|(_, who)| *who == Who::You)
                .map_or((*first, first_who.clone()), |(t, who)| (*t, who.clone()))
        };
        let zone = id(shown) == "zone";
        let left = shown.at - now;
        let big = if on && zone {
            let left = shown.lands - now;
            let mut big = match (&who, blocked(shown)) {
                (Who::You, None) => cell(
                    Mood::Now,
                    "YOUR ZONE · STAND IN IT",
                    secs(left),
                    "Soak it alone",
                ),
                (Who::You | Who::Nobody, Some(why)) => cell(
                    Mood::Danger,
                    format!("NOT YOU · {} STILL UP", short_aura(why).to_uppercase()),
                    secs(left),
                    "Step out",
                ),
                (Who::Mate(..), _) => cell(Mood::Danger, "NOT YOUR ZONE", secs(left), "Step out"),
                (Who::Nobody, None) => cell(
                    Mood::Soon,
                    "ZONE · ONE PLAYER ONLY",
                    secs(left),
                    "Soak it or step out",
                ),
            };
            big.fraction = part(left, shown.lands - shown.at);
            big
        } else if let Some((lands, name)) = self.covered(&order, on.then_some(shown)) {
            let mut big = cell(
                Mood::Calm,
                "COVERED BY YOUR TAUNT",
                secs(lands),
                format!("until {name} lands"),
            );
            big.fraction = part(lands, 6.0);
            big
        } else if zone {
            let mut big = match &who {
                Who::You => cell(
                    mood_for(left),
                    "YOUR ZONE IN",
                    String::new(),
                    "Soak it alone",
                ),
                Who::Mate(mate, _) => cell(
                    Mood::Calm,
                    format!("{}'S ZONE IN", mate.to_uppercase()),
                    String::new(),
                    "Stay out of it",
                ),
                Who::Nobody => cell(
                    mood_for(left),
                    "ZONE IN",
                    String::new(),
                    "One player soaks it",
                ),
            };
            big.count = secs(left);
            big.fraction = 1.0 - part(left, 19.0);
            big
        } else {
            match (&who, blocked(shown)) {
                (Who::You | Who::Nobody, Some(why)) if self.i_taunt() => {
                    let until = if on { shown.lands } else { shown.at } - now;
                    let mut big = cell(
                        if on { Mood::Danger } else { Mood::Wait },
                        format!("NOT YOU · {} STILL UP", short_aura(why).to_uppercase()),
                        secs(until),
                        format!("Someone else takes {}", order.name(shown)),
                    );
                    big.fraction = part(until, 7.0);
                    big
                }
                _ => self.taunt_step(&order, shown, &who, 12.0),
            }
        };
        let next = self.says_next(&order, shown, |t| self.charted(t.index));
        self.around(&order, big, next)
    }

    /// Whether the Focus you hold also covers the next Listen or Truth, and
    /// how long until it lands. One taunt covers a Listen and the Truth 3 s
    /// after it.
    fn covered(&self, order: &Order, casting: Option<&Turn>) -> Option<(f64, String)> {
        if casting.is_some() {
            return None;
        }
        let now = self.i.now;
        let t = order.ahead.iter().find(|t| t.mv.is_some())?;
        let id = &order.mv(t)?.id;
        if id == "zone" || !self.i_hold(t.lands - now) {
            return None;
        }
        let me = self.i.me?;
        if self.speaker_block(me, id, t.lands).is_some() {
            return None;
        }
        Some((t.lands - now, order.name(t)))
    }

    // ------------------------------------------------------------ Gramiel

    /// The crystal on this side, by its number in the room.
    pub(super) const CRYSTALS: [(&'static str, &'static str, &'static str); 2] =
        [("2", "Left", "left"), ("3", "Right", "right")];

    /// Whether the fight is still on the two crystals.
    pub(super) fn on_crystals(&self) -> bool {
        let down = |id: &str| self.h.monsters.get(id).is_some_and(|(hp, _)| *hp == 0);
        let hurt = self.i.hp.is_some_and(|(hp, max)| hp * 100 < max * 95);
        !((down("2") && down("3")) || hurt)
    }

    /// Who takes this Shatter on a crystal and who takes the one after: from
    /// the chart, or the two who have been taunting it, in turns.
    pub(super) fn crystal_who(&self, monster: &str, side: &str, shatter: &Turn) -> (Who, Who) {
        let n = shatter.index;
        let first = self.slot(&format!("{side}1"));
        let second = self.slot(&format!("{side}2"));
        if first != Who::Nobody || second != Who::Nobody {
            return if n.is_multiple_of(2) {
                (first, second)
            } else {
                (second, first)
            };
        }
        // A taunt for this Shatter doesn't move the turn on until it's over.
        let mut two = self
            .taunters_of(Some(monster), 2, shatter.at - 2.0)
            .into_iter();
        // The one who taunted last goes second.
        match (two.next(), two.next()) {
            (Some(last), Some(other)) => (self.who(&other), self.who(&last)),
            (Some(last), None) => (Who::Nobody, self.who(&last)),
            _ => (Who::Nobody, Who::Nobody),
        }
    }

    /// The last players to taunt a monster before `until`, latest first, each
    /// once.
    pub(super) fn taunters_of(
        &self,
        monster: Option<&str>,
        most: usize,
        until: f64,
    ) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for t in self.h.taunts.iter().rev() {
            if t.monster.as_deref() == monster && t.at < until && !out.contains(&t.by) {
                out.push(t.by.clone());
                if out.len() == most {
                    break;
                }
            }
        }
        out
    }

    fn gramiel(&self) -> StripView {
        if self.on_crystals() {
            self.gramiel_crystals()
        } else {
            self.gramiel_himself()
        }
    }

    fn gramiel_crystals(&self) -> StripView {
        let Some(order) = self.order("crystals") else {
            return self.waiting();
        };
        let now = self.i.now;
        // "Break his guard" is the big cast he makes during the crystals.
        let guard = self
            .order("boss")
            .and_then(|o| o.casting().filter(|t| t.seen && o.is(t, "ruin")).cloned());
        let down = |id: &str| self.h.downs.get(id).copied();
        let last = match (down("2"), down("3")) {
            (Some(at), None) => Some((Self::CRYSTALS[1], at)),
            (None, Some(at)) => Some((Self::CRYSTALS[0], at)),
            _ => None,
        };
        let shatter = order.next("shatter");
        // The side you taunt: from the chart, or the one you last taunted.
        let side = shatter.and_then(|t| {
            Self::CRYSTALS.into_iter().find_map(|(id, _, side)| {
                let (a, b) = self.crystal_who(id, side, t);
                match (a, b) {
                    (Who::You, _) => Some((id, side, true)),
                    (_, Who::You) => Some((id, side, false)),
                    _ => None,
                }
            })
        });
        let big = if let Some(cast) = guard {
            let left = cast.lands - now;
            let mut big = cell(
                Mood::Now,
                "EVERYONE · BREAK HIS GUARD",
                secs(left),
                "Hit Gramiel",
            );
            big.fraction = part(left, cast.lands - cast.at);
            big
        } else if let Some(((_, name, _), at)) = last {
            let left = at + 10.0 - now;
            let mut big = cell(
                Mood::Danger,
                format!("EVERYONE · {} CRYSTAL", name.to_uppercase()),
                secs(left),
                "Kill it now",
            );
            big.fraction = part(left, 10.0);
            big
        } else if let Some(t) = shatter {
            let on = t.at <= now;
            let left = if on { t.lands } else { t.at } - now;
            let count = format!("{}{}", order.about("shatter"), secs(left));
            let mut big = match side {
                Some((id, side, true)) if on => {
                    let held = self.holder(Some(id), t.lands);
                    if held == Some(Who::You) {
                        cell(
                            Mood::Calm,
                            format!("DONE · YOU HOLD {}", side.to_uppercase()),
                            count,
                            "until it hits",
                        )
                    } else {
                        cell(
                            Mood::Now,
                            format!("YOU · TAUNT {} NOW", side.to_uppercase()),
                            count,
                            "until it hits",
                        )
                    }
                }
                Some((_, side, true)) => cell(
                    mood_for(left),
                    format!("YOUR {} TAUNT IN", side.to_uppercase()),
                    count,
                    "Shatter",
                ),
                _ if on => cell(Mood::Calm, "SHATTER LANDS IN", count, "not your turn"),
                _ => cell(Mood::Calm, "SHATTER IN", count, "one taunt on each side"),
            };
            if side.is_none() && on {
                big.main = "one taunt on each side".into();
            }
            big.fraction = if on {
                part(left, 4.0)
            } else {
                1.0 - part(left, 14.0)
            };
            big
        } else {
            StripView::default()
        };
        let next = if last.is_some() {
            "Gramiel himself".into()
        } else {
            order
                .ahead
                .iter()
                .filter(|t| order.is(t, "shatter"))
                .find(|t| t.at > now && Some(t.at) != shatter.map(|s| s.at))
                .or(shatter.filter(|t| t.at > now))
                .map(|t| {
                    let who = Self::CRYSTALS.map(|(id, _, side)| {
                        // The one after the Shatter in the big cell goes to
                        // the other of the two.
                        let shown = shatter.unwrap_or(t);
                        let (this, then) = self.crystal_who(id, side, shown);
                        let who = if t.at > shown.at { then } else { this };
                        (who, side)
                    });
                    let who: Vec<String> = who
                        .iter()
                        .filter(|(w, _)| *w != Who::Nobody)
                        .map(|(w, side)| format!("{} {side}", w.label()))
                        .collect();
                    let left = format!("{}{}", order.about("shatter"), secs(t.at - now));
                    if who.is_empty() {
                        format!("Shatter in {left} s")
                    } else {
                        format!("Shatter in {left} s: {}", who.join(", "))
                    }
                })
                .unwrap_or_default()
        };
        let mut view = self.around(&order, big, next);
        if let Some((id, ..)) = side {
            view.focus = self.focus(Some(id));
        }
        if last.is_none() && view.now == "…" {
            view.now = "Idle".into();
        }
        view
    }

    /// The order the party taunts Gramiel in: the chart's, or the last few
    /// different players, longest ago first.
    pub(super) fn gramiel_order(&self) -> Vec<Who> {
        let charted: Vec<Who> = ["t1", "t2", "t3", "t4"]
            .iter()
            .map(|id| self.slot(id))
            .filter(|w| *w != Who::Nobody)
            .collect();
        if !charted.is_empty() {
            return charted;
        }
        let mut seen = self.taunters_of(None, 4, f64::INFINITY);
        seen.reverse();
        seen.iter().map(|k| self.who(k)).collect()
    }

    /// Whose turn on Gramiel comes next: the place in [`Self::gramiel_order`]
    /// and when.
    pub(super) fn gramiel_next(&self, order: &[Who]) -> Option<(usize, f64)> {
        if order.is_empty() {
            return None;
        }
        let Some(last) = self.h.taunts.iter().rev().find(|t| t.monster.is_none()) else {
            return Some((0, self.i.now));
        };
        let last_who = self.who(&last.by);
        let place = order.iter().position(|w| same(w, &last_who));
        let next = place.map_or(0, |p| (p + 1) % order.len());
        Some((next, last.at + GRAMIEL_TAUNTS))
    }

    /// The next mark he turns invulnerable at, and its share of his HP.
    pub(super) fn gramiel_mark(&self) -> Option<u64> {
        let (hp, _) = self.i.hp?;
        let boss = self.h.follower("boss")?;
        let hold = boss.place("hold")?;
        boss.actor().moves[hold]
            .at_hp
            .iter()
            .copied()
            .find(|m| *m < hp)
    }

    /// Players with neither of his two tags. Only the tagged ones are safe
    /// when he turns invulnerable.
    pub(super) fn untagged(&self) -> Vec<String> {
        self.i
            .party
            .iter()
            .filter(|r| !r.dead)
            .map(|r| r.name.to_lowercase())
            .filter(|k| {
                self.aura(k, "Vendetta").is_none() && self.aura(k, "Death's Door").is_none()
            })
            .collect()
    }

    /// Whether somebody hasn't taunted him yet, so the order isn't known.
    pub(super) fn gramiel_unknown(&self, known: usize) -> bool {
        let charted = ["t1", "t2", "t3", "t4"]
            .iter()
            .any(|id| self.slot(id) != Who::Nobody);
        let alive = self.i.party.iter().filter(|r| !r.dead).count().min(4);
        !charted && known < alive
    }

    fn gramiel_himself(&self) -> StripView {
        let Some(order) = self.order("boss") else {
            return self.waiting();
        };
        let now = self.i.now;
        let hold = order.casting().filter(|t| order.is(t, "hold"));
        let immune = self
            .boss_aura("Invulnerable")
            .or(hold.map(|t| t.lands - now));
        let turns = self.gramiel_order();
        let next_turn = self.gramiel_next(&turns);
        let mark = self.gramiel_mark();
        let big = if let Some(left) = immune {
            let mut big = cell(
                Mood::Wait,
                "HOLD · NO DAMAGE GOES IN",
                secs(left),
                "Save your burst",
            );
            big.fraction = part(left, 5.0);
            big
        } else if mark.is_none() && self.i.hp.is_some() {
            let mut big = cell(Mood::Calm, "NO TAUNT NEEDED", String::new(), "Finish him");
            big.fraction = 1.0;
            big
        } else if self.gramiel_unknown(turns.len()) {
            let left = next_turn.map_or(0.0, |(_, at)| (at - now).max(0.0));
            let mine = turns.contains(&Who::You);
            let mut big = cell(
                if mine { Mood::Calm } else { mood_for(left) },
                "NEXT TAUNT IN",
                secs(left),
                if mine {
                    "someone who hasn't yet"
                } else {
                    "you, or whoever hasn't"
                },
            );
            big.fraction = 1.0 - part(left, GRAMIEL_TAUNTS);
            big
        } else if let Some((place, at)) = next_turn {
            let left = (at - now).max(0.0);
            let mine = turns.iter().position(|w| *w == Who::You);
            match (mine, &turns[place]) {
                (_, Who::You) => {
                    let mut big = if left < 0.8 {
                        cell(Mood::Now, "YOU · TAUNT NOW", String::new(), "Taunt Gramiel")
                    } else {
                        cell(mood_for(left), "YOU'RE NEXT", secs(left), "Taunt Gramiel")
                    };
                    big.fraction = 1.0 - part(left, GRAMIEL_TAUNTS);
                    big
                }
                (Some(mine), _) => {
                    let more = (mine + turns.len() - place) % turns.len();
                    let left = left + more as f64 * GRAMIEL_TAUNTS;
                    let mut big = cell(
                        Mood::Calm,
                        format!("YOUR TAUNT AFTER {more} MORE"),
                        format!("~{}", secs(left)),
                        "Stay ready",
                    );
                    big.fraction = 1.0 - part(left, GRAMIEL_TAUNTS * turns.len() as f64);
                    big
                }
                (None, who) => {
                    let mut big = cell(
                        Mood::Calm,
                        format!("{} TAUNTS NEXT", who.label().to_uppercase()),
                        if left > 0.0 {
                            secs(left)
                        } else {
                            String::new()
                        },
                        "Everyone taunts once",
                    );
                    big.fraction = 1.0 - part(left, GRAMIEL_TAUNTS);
                    big
                }
            }
        } else {
            cell(Mood::Calm, "", String::new(), "Taunt in turns")
        };
        let next = match (mark, self.i.hp) {
            (Some(mark), Some((hp, max))) => format!(
                "Hold at {}%, {} HP to go",
                (mark * 100 + max / 2) / max.max(1),
                to_go(hp - mark)
            ),
            _ => "the kill".into(),
        };
        let mut view = self.around(&order, big, next);
        if mark.is_none() {
            view.unsure = None;
        }
        view
    }

    // ------------------------------------------------------------- Darkon

    /// Who the next mouth goes to. The two taunters take turns, so it's the
    /// one who didn't take the last.
    pub(super) fn mouth_who(&self, order: &Order) -> Who {
        let mouth = order.f.place("mouth");
        let since = |at: f64| {
            order
                .f
                .recent()
                .iter()
                .filter(|t| t.mv == mouth && t.at > at + 1.0)
                .count()
        };
        if let Some(last) = self.h.took.iter().rev().find(|t| t.mv == "mouth") {
            // An odd number of mouths since, that nobody was seen to take.
            if !since(last.at).is_multiple_of(2) {
                return self.who(&last.who);
            }
            return self
                .taunters_of(None, 4, f64::INFINITY)
                .into_iter()
                .find(|k| *k != last.who)
                .map_or(Who::Nobody, |k| self.who(&k));
        }
        match self.slot("mouth1") {
            Who::Nobody => Who::Nobody,
            first if since(0.0) == 0 => first,
            _ => Who::Nobody,
        }
    }

    fn darkon(&self) -> StripView {
        let Some(order) = self.order("boss") else {
            return self.waiting();
        };
        let Some(mouth) = order.ahead.iter().find(|t| order.is(t, "mouth")) else {
            return self.around(&order, StripView::default(), String::new());
        };
        let left = mouth.at - self.i.now;
        let count = format!("{}{}", order.about("mouth"), secs(left));
        let who = self.mouth_who(&order);
        let grown = self.i.me.and_then(|me| self.aura(me, "Grown")).is_some();
        let mut big = match &who {
            Who::Mate(mate, _) if grown => cell(
                Mood::Danger,
                "YOU'RE GROWN · DON'T TAUNT",
                count,
                format!("{mate} takes it"),
            ),
            Who::You if self.i_hold(left) => cell(
                Mood::Calm,
                "DONE · YOU HOLD FOCUS",
                count,
                "until the mouth",
            ),
            Who::You => cell(
                if left < SOON { Mood::Now } else { Mood::Soon },
                if left < SOON {
                    "YOU · TAUNT NOW"
                } else {
                    "YOUR MOUTH · TAUNT BEFORE"
                },
                count,
                "until the mouth",
            ),
            Who::Mate(mate, _) if self.i_taunt() => cell(
                Mood::Wait,
                format!("WAIT · {}'S MOUTH", mate.to_uppercase()),
                count,
                "then you taunt",
            ),
            Who::Mate(mate, _) => cell(
                Mood::Calm,
                format!("{}'S MOUTH IN", mate.to_uppercase()),
                count,
                "they take turns",
            ),
            Who::Nobody => cell(
                if self.i_taunt() {
                    mood_for(left)
                } else {
                    Mood::Calm
                },
                "MOUTH IN",
                count,
                "Taunt before it, in turns",
            ),
        };
        big.fraction = part(left, 6.1);
        let next = order.next("cycle").map_or(String::new(), |t| {
            format!(
                "Cycle's End, burst in {}{} s",
                order.about("cycle"),
                secs(t.at - self.i.now)
            )
        });
        self.around(&order, big, next)
    }

    // -------------------------------------------------------------- Drago

    fn drago(&self) -> StripView {
        let dead = |id: &str| self.h.monsters.get(id).is_some_and(|(hp, _)| *hp == 0);
        let dene = self.order("boss").filter(|_| !dead("1"));
        let algie = self.order("algie").filter(|_| !dead("3"));
        let Some(order) = dene.as_ref().or(algie.as_ref()) else {
            if dead("1") && dead("3") {
                return cell(Mood::Calm, "BOTH GUARDS DOWN", String::new(), "Hit Drago");
            }
            return self.waiting();
        };
        let id = if dene.is_some() { "big" } else { "bleed" };
        let Some(t) = order.next(id) else {
            return self.around(order, StripView::default(), String::new());
        };
        let left = t.at - self.i.now;
        let mut big = if id == "big" {
            cell(
                mood_for(left),
                "DENE'S BIG HIT IN",
                format!("{}{}", order.about(id), secs(left)),
                "Hits all four",
            )
        } else {
            cell(
                Mood::Calm,
                "ALGIE'S BLEED IN",
                format!("{}{}", order.about(id), secs(left)),
                "on whoever taunts",
            )
        };
        big.fraction = 1.0 - part(left, if id == "big" { 20.0 } else { 12.0 });
        let next = match &algie {
            Some(a) if id == "big" => a.next("bleed").map_or(String::new(), |t| {
                format!("Algie's bleed in ~{} s", secs(t.at - self.i.now))
            }),
            _ => String::new(),
        };
        self.around(order, big, next)
    }

    // ------------------------------------------------------------ Drakath

    fn drakath(&self) -> StripView {
        let (Some(f), Some((hp, max))) = (self.h.follower("boss"), self.i.hp) else {
            return self.waiting();
        };
        let Some(order) = Order::of(f, self.i) else {
            return self.waiting();
        };
        if let Some(meteor) = order.casting().filter(|t| order.is(t, "meteor")) {
            let left = meteor.lands - self.i.now;
            let mut big = cell(
                Mood::Danger,
                "METEOR LANDS IN",
                format!("~{}", secs(left)),
                "Finish him first",
            );
            big.fraction = part(left, 20.0);
            return self.around(&order, big, "the kill".into());
        }
        // Every mark still ahead, nearest first.
        let mut marks: Vec<(u64, &str)> = f
            .actor()
            .moves
            .iter()
            .flat_map(|m| m.at_hp.iter().map(|hp| (*hp, m.id.as_str())))
            .filter(|(mark, _)| *mark < hp)
            .collect();
        marks.sort_by_key(|(mark, _)| std::cmp::Reverse(*mark));
        let millions = |mark: u64| mark / 1_000_000;
        let who = |mark: u64| self.slot(&format!("m{}", millions(mark)));
        let Some((mark, kind)) = marks.first().copied() else {
            let big = cell(Mood::Calm, "", String::new(), "Finish him");
            return self.around(&order, big, "the kill".into());
        };
        let to = hp - mark;
        let eta = self.h.until_hp(self.i.now, mark);
        let near = to <= 200_000 || (to <= 600_000 && eta.is_some_and(|s| s <= 1.5));
        let soon = to <= 500_000 || (to <= 1_000_000 && eta.is_some_and(|s| s <= SOON));
        let label = format!("{}M", millions(mark));
        let count = to_go(to);
        let mut big = match (kind, who(mark)) {
            ("flight", _) => cell(
                Mood::Calm,
                format!("TAKES FLIGHT AT {label}"),
                count,
                "HP to go, no taunt",
            ),
            ("meteor", _) => cell(
                if soon { Mood::Soon } else { Mood::Calm },
                format!("METEOR AT {label}"),
                count,
                "HP to go, save burst",
            ),
            (_, who) if near && self.i_hold(1.0) => {
                let whose = if who == Who::You { "DONE" } else { "COVERED" };
                cell(
                    Mood::Calm,
                    format!("{whose} · YOU HOLD FOCUS"),
                    count,
                    format!("to the {label} hit"),
                )
            }
            (_, Who::You) => cell(
                match (near, soon) {
                    (true, _) => Mood::Now,
                    (_, true) => Mood::Soon,
                    _ => Mood::Calm,
                },
                if near {
                    "YOU · TAUNT NOW".to_string()
                } else {
                    format!("YOUR TAUNT AT {label}")
                },
                count,
                "HP to go",
            ),
            (_, Who::Mate(mate, _)) => cell(
                Mood::Calm,
                format!("{} TAUNTS AT {label}", mate.to_uppercase()),
                count,
                "HP to go",
            ),
            (_, Who::Nobody) => {
                let holder = self.holder(None, self.i.now + 1.0).filter(|_| near);
                cell(
                    match (near && self.i_taunt() && holder.is_none(), soon) {
                        (true, _) => Mood::Now,
                        (_, true) if holder.is_none() => Mood::Soon,
                        _ => Mood::Calm,
                    },
                    match holder {
                        Some(who) => format!("{} HOLDS FOCUS", who.label().to_uppercase()),
                        None if near => format!("TAUNT FOR THE {label} HIT"),
                        None => format!("NEXT HIT AT {label}"),
                    },
                    count,
                    "HP to go",
                )
            }
        };
        let above = max.min(mark + 2_000_000);
        big.fraction = 1.0 - part(to as f64, (above - mark) as f64);
        let next = marks.get(1).map_or("the kill".into(), |(mark, kind)| {
            let at = millions(*mark);
            match (*kind, who(*mark)) {
                ("flight", _) => format!("takes flight at {at}M"),
                ("meteor", _) => format!("meteor at {at}M"),
                (_, Who::Nobody) => format!("hit at {at}M"),
                (_, who) => format!("{at}M, {}", who.label()),
            }
        });
        let mut view = self.around(&order, big, next);
        // His hits come from his HP, not the clock.
        view.unsure = None;
        view
    }

    // ------------------------------------------------------------- Xyfrag

    fn xyfrag(&self) -> StripView {
        let Some(order) = self.order("boss") else {
            return self.waiting();
        };
        let Some(t) = order.next("bleech") else {
            return self.around(&order, StripView::default(), String::new());
        };
        let who = self.last_took("bleech");
        let big = self.taunt_step(&order, t, &who, 20.0);
        let next = self.says_next(&order, t, |_| Who::Nobody);
        self.around(&order, big, next)
    }

    // ----------------------------------------------------- everyone else

    /// A boss with no recorded order: his last line, the taunt and the
    /// card's next mechanic.
    fn no_order(&self) -> StripView {
        let now = self.i.now;
        let mut view = match self.i.taunt {
            Some(t) if t.holding => {
                let who = self.name(&t.by.to_lowercase());
                let mut big = cell(
                    if who == "You" {
                        mood_for(t.left)
                    } else {
                        Mood::Calm
                    },
                    if who == "You" {
                        "YOU HOLD FOCUS".to_string()
                    } else {
                        "FOCUS".to_string()
                    },
                    secs(t.left),
                    if who == "You" { "left".into() } else { who },
                );
                big.fraction = t.fraction;
                big
            }
            Some(t) if t.dropped_ago.is_some_and(|s| s < DROP_SHOWN) => cell(
                Mood::Danger,
                "TAUNT DROPPED",
                String::new(),
                self.name(&t.by.to_lowercase()),
            ),
            _ if !self.h.sees_auras => cell(Mood::Calm, "FOCUS", String::new(), "Not known"),
            _ => cell(Mood::Calm, "FOCUS", String::new(), "Nobody holds it"),
        };
        if let Some((line, at)) = &self.h.last_line
            && now - at < LINE_SHOWN
        {
            view.now = short(line, 34);
        }
        view.next = self.i.next.join(", ");
        view
    }
}

fn same(a: &Who, b: &Who) -> bool {
    match (a, b) {
        (Who::You, Who::You) => true,
        (Who::Mate(x, i), Who::Mate(y, j)) => (i.is_some() && i == j) || x == y,
        _ => false,
    }
}

/// "Burn" for "Magia Burn".
pub(super) fn short_aura(name: &str) -> &str {
    if name == BURN { "Burn" } else { name }
}

/// A follower by its actor's id, for the panels.
pub(super) fn order_of<'a>(h: &'a Helper, i: &Input, id: &str) -> Option<Order<'a>> {
    let f: &Follower = h.follower(id)?;
    Order::of(f, i)
}
