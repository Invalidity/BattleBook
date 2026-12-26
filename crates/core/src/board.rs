//! What the overlay's Ultra helper shows during a fight, worked out from
//! timeline events and the Ultra's card.
//!
//! A [`FightBoard`] takes [`TimedEvent`]s as they come, from a timeline
//! file being replayed or from the live module's parser, and
//! [`FightBoard::view`] says what to show at a moment: boss HP, the phase
//! and its name from the card, the next mechanics, who holds the taunt and
//! for how long, the party with HP and auras, and short alerts. It draws nothing, so any window (the GPUI overlay
//! or a fallback) can show it, and tests can check it without one.

use std::collections::BTreeMap;

use crate::helper::{Helper, HelperView, Input};
use crate::timeline::{Event, Target, TimedEvent};
use crate::ultras::{Status, Ultra, group_thousands};

/// The aura a taunt puts on the boss. The live parser reads taunts from it.
pub const TAUNT_AURA: &str = "Focus";
/// How long a taunt holds when the event doesn't say: 6 seconds in every
/// capture so far.
pub const TAUNT_SECONDS: f64 = 6.0;
/// How long an alert stays up.
pub const ALERT_SHOWN_FOR: f64 = 3.0;
/// How long before a hard timer its warning comes up.
pub const HARD_TIMER_WARNING: f64 = 10.0;
/// The most boss auras shown at once, newest first.
pub const MAX_BOSS_AURAS: usize = 5;
/// The most auras on one party row, newest first.
pub const MAX_ROW_AURAS: usize = 3;
/// The most auras the party list gives a column each.
pub const MAX_WATCH: usize = 3;
/// The most party rows.
pub const MAX_PARTY: usize = 8;

/// One aura as the board keeps it.
#[derive(Debug, Clone, PartialEq)]
struct Aura {
    stacks: u32,
    since: f64,
    duration: Option<f64>,
    from_monster: bool,
    icon: Option<String>,
}

impl Aura {
    fn left(&self, now: f64) -> Option<f64> {
        self.duration.map(|d| (self.since + d - now).max(0.0))
    }

    /// An aura with a duration that has run out, even if its removal hasn't
    /// come yet.
    fn expired(&self, now: f64) -> bool {
        self.left(now).is_some_and(|left| left <= 0.0)
    }
}

/// One party member as the board keeps them.
#[derive(Debug, Clone, Default, PartialEq)]
struct Member {
    hp: Option<(u64, u64)>,
    mp: Option<(u64, u64)>,
    sp: Option<(u64, u64)>,
    dead_since: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
struct Taunt {
    by: String,
    at: f64,
    duration: f64,
}

/// The fight as the overlay needs it, kept up to date from events.
#[derive(Debug, Clone, Default)]
pub struct FightBoard {
    title: String,
    phase_names: Vec<(String, Status)>,
    phase_starts: Vec<u64>,
    /// The card's hard timer: fight seconds and the ability.
    hard_timer: Option<(f64, String)>,
    /// The card's fact lines, lower case, to tell its mechanics' auras from
    /// the rest.
    card_text: String,
    /// Each phase's watched player auras, from the card's timings.
    watch: Vec<Vec<String>>,
    hp: Option<(u64, u64)>,
    /// When the boss first took damage. The fight timer and the hard timer
    /// count from here, and restart when the boss resets, dies or the party
    /// wipes.
    fight_start: Option<f64>,
    phase: u32,
    /// Seconds of the boss's Focus aura, when its event gave one.
    focus_duration: Option<f64>,
    taunt: Option<Taunt>,
    /// Everyone who has taunted, in order, for the last two.
    taunters: Vec<String>,
    boss_auras: BTreeMap<String, Aura>,
    /// Keyed by the player's lower-case name and the aura.
    party_auras: BTreeMap<(String, String), Aura>,
    /// Keyed by lower-case name. The game writes one player's name in
    /// different cases in different messages.
    members: BTreeMap<String, Member>,
    /// Lower-case name to the name as shown.
    names: BTreeMap<String, String>,
    /// Your own player, by lower-case name, once the live parser knows it.
    me: Option<String>,
    /// Party members by lower-case name, in the order they were first seen.
    seen: Vec<String>,
    /// Alert text and when it came up.
    alerts: Vec<(String, f64)>,
    now: f64,
    /// The Ultra Helper for this boss, when the board has one.
    helper: Option<Helper>,
}

/// The boss's HP line.
#[derive(Debug, Clone, PartialEq)]
pub struct HpView {
    pub hp: u64,
    pub max_hp: u64,
    /// 0.0 to 1.0.
    pub fraction: f32,
    /// "15,555,555 / 22,222,222 (70%)".
    pub text: String,
}

/// The phase line.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseView {
    /// Counts from 1, as on the cards.
    pub number: u32,
    /// "Phase 2: Recitative", or "Phase 2" when the card names no phases.
    pub text: String,
    /// The phase name's status on the card.
    pub status: Option<Status>,
    /// "Next phase at 4,444,444", when the card gives one.
    pub next: Option<String>,
}

/// The taunt line.
#[derive(Debug, Clone, PartialEq)]
pub struct TauntView {
    pub by: String,
    /// True while the Focus aura is up.
    pub holding: bool,
    /// Seconds of Focus left, 0 once it dropped.
    pub left: f64,
    /// Focus left as a share of the taunt's length, 0.0 to 1.0.
    pub fraction: f32,
    /// Seconds since the taunt dropped.
    pub dropped_ago: Option<f64>,
    /// "Taunt: player2, 4s left" or "Taunt dropped: player2".
    pub text: String,
    /// True when the last two taunts came from the same player. Darkon's
    /// cards say nobody taunts twice in a row.
    pub twice_in_a_row: bool,
}

/// What an aura is, for its chip's colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuraKind {
    /// On the boss.
    Boss,
    /// On a player, cast by a monster.
    Harmful,
    /// On a player, cast by a player.
    Buff,
}

/// One aura.
#[derive(Debug, Clone, PartialEq)]
pub struct AuraView {
    /// The player it's on, for a party aura.
    pub on: Option<String>,
    pub name: String,
    /// Two letters for its chip: "CF" for Chaos Fury, "Em" for Empowerment.
    pub code: String,
    /// The game's icon symbols for it, when the live parser read them.
    pub icon: Option<String>,
    pub kind: AuraKind,
    /// Shown by default. Untimed buffs on players (class passives and
    /// stances) are only shown with "show all".
    pub tracked: bool,
    pub stacks: u32,
    pub left: Option<f64>,
    /// "Truth x3 5s" or "player2: Truth 5s".
    pub text: String,
}

/// One of your bars: current, most, and the share filled (0.0 to 1.0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub now: u64,
    pub max: u64,
    pub fraction: f32,
}

impl Bar {
    fn of((now, max): (u64, u64)) -> Self {
        let fraction = if max == 0 {
            0.0
        } else {
            (now as f64 / max as f64).clamp(0.0, 1.0) as f32
        };
        Self { now, max, fraction }
    }
}

/// Your own HP, mana and skill points, for when AQW's Hide UI hides them.
#[derive(Debug, Clone, PartialEq)]
pub struct MeView {
    pub name: String,
    pub hp: Option<Bar>,
    pub mp: Option<Bar>,
    pub sp: Option<Bar>,
}

/// One row of the party list.
#[derive(Debug, Clone, PartialEq)]
pub struct PartyRow {
    pub name: String,
    /// Has taunted this fight. Taunters come first.
    pub taunter: bool,
    /// HP as a share of max, 0.0 to 1.0, when known.
    pub hp: Option<f32>,
    /// "41%", "dead 7s", or empty when HP isn't known.
    pub hp_text: String,
    pub dead: bool,
    /// Seconds of Focus left, on the row of the player holding the taunt.
    pub focus_left: Option<u32>,
    /// Most important first, tracked or not: watched auras and the card's
    /// mechanics, then other monster debuffs, then timed buffs, then the
    /// rest. Newest first within each.
    pub auras: Vec<AuraView>,
}

/// What to show at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardView {
    /// The Ultra's short name, or its id when the card isn't known.
    pub title: String,
    /// Time since the boss first took damage, "1:05". It reads 0:00 before
    /// that, and again after the boss resets or dies or the party wipes.
    pub clock: String,
    pub hp: Option<HpView>,
    pub phase: Option<PhaseView>,
    /// The next one or two mechanics: "Curtain Call in 3:12",
    /// "Phase 2 at 15.6M".
    pub next: Vec<String>,
    pub taunt: Option<TauntView>,
    pub boss_auras: Vec<AuraView>,
    /// Taunters first, then the others as first seen.
    pub party: Vec<PartyRow>,
    /// The player auras the party list gives a column each now, from the
    /// card's timings. Empty when the card watches none.
    pub party_watch: Vec<String>,
    /// The alert to show now, if any: a phase change or a hard timer
    /// coming up.
    pub alert: Option<String>,
    /// You, once the live parser knows which player you are.
    pub me: Option<MeView>,
    /// The Ultra Helper's turn strip and the boss's own panel.
    pub helper: Option<HelperView>,
}

impl FightBoard {
    /// A board for the Ultra on this card. Phase names and the next phase's
    /// HP come from the card's `phases`.
    pub fn new(card: &Ultra) -> Self {
        Self {
            title: card.short_name.clone(),
            phase_names: card
                .phases
                .iter()
                .map(|p| (p.name.clone(), p.status))
                .collect(),
            phase_starts: card.phase_starts(),
            hard_timer: card
                .hard_timer
                .as_ref()
                .map(|t| (f64::from(t.at_seconds), t.ability.clone())),
            card_text: card
                .facts
                .iter()
                .map(|f| f.text.to_lowercase())
                .collect::<Vec<_>>()
                .join("\n"),
            ..Self::default()
        }
    }

    /// Sets each phase's watched player auras, in phase order, from the
    /// card's timings.
    pub fn with_watch(mut self, lists: Vec<Vec<String>>) -> Self {
        self.watch = lists;
        self
    }

    /// Adds the Ultra Helper for this boss.
    pub fn with_helper(mut self, helper: Helper) -> Self {
        self.helper = Some(helper);
        self
    }

    /// The Ultra Helper, to give it your settings and what the live parser
    /// already knows.
    pub fn helper_mut(&mut self) -> Option<&mut Helper> {
        self.helper.as_mut()
    }

    /// A board for an Ultra with no card, such as a timeline whose id isn't
    /// in the data. It shows numbered phases only.
    pub fn untitled(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Fight time of the latest event or clock tick.
    pub fn now(&self) -> f64 {
        self.now
    }

    /// Moves the clock on, for countdowns between events. It never goes
    /// back.
    pub fn tick(&mut self, now: f64) {
        self.now = self.now.max(now);
        if let Some(helper) = &mut self.helper {
            helper.tick(self.now);
        }
    }

    /// Takes one event.
    pub fn apply(&mut self, e: &TimedEvent) {
        self.tick(e.at);
        let at = e.at;
        if let Some(helper) = &mut self.helper {
            helper.apply(at, &e.event);
        }
        match &e.event {
            Event::BossHp { hp, max_hp } => {
                self.hp = Some((*hp, *max_hp));
                if self.phase == 0 {
                    self.phase = 1;
                }
                if *hp == 0 || *hp >= *max_hp {
                    // Dead, or back to full after a reset.
                    self.fight_start = None;
                } else if self.fight_start.is_none() {
                    self.fight_start = Some(at);
                }
            }
            Event::PhaseChanged { phase } => {
                self.phase = *phase;
                let text = self.phase_text(*phase);
                self.alerts.push((text, at));
            }
            Event::AuraOn {
                target,
                name,
                duration,
                from_monster,
            } => {
                if *target == Target::Boss && name == TAUNT_AURA {
                    self.focus_duration = *duration;
                    if let Some(t) = &mut self.taunt
                        && t.at == at
                    {
                        t.duration = duration.unwrap_or(TAUNT_SECONDS);
                    }
                    return;
                }
                let fresh = Aura {
                    stacks: 0,
                    since: at,
                    duration: None,
                    from_monster: false,
                    icon: None,
                };
                let aura = match target {
                    Target::Boss => self.boss_auras.entry(name.clone()).or_insert(fresh),
                    Target::Player(p) => {
                        let key = self.see(p);
                        self.party_auras.entry((key, name.clone())).or_insert(fresh)
                    }
                };
                aura.stacks += 1;
                aura.since = at;
                aura.duration = *duration;
                aura.from_monster = *from_monster;
            }
            Event::AuraOff { target, name } => match target {
                Target::Boss if name == TAUNT_AURA => {
                    // A Focus removed in the same moment as a new taunt is
                    // the old one making way, so it doesn't end the new one.
                    if let Some(t) = &mut self.taunt
                        && at > t.at
                    {
                        t.duration = t.duration.min(at - t.at);
                    }
                }
                Target::Boss => {
                    self.boss_auras.remove(name);
                }
                Target::Player(p) => {
                    self.party_auras.remove(&(p.to_lowercase(), name.clone()));
                }
            },
            Event::Taunt { by } => {
                self.taunt = Some(Taunt {
                    by: by.clone(),
                    at,
                    duration: self.focus_duration.unwrap_or(TAUNT_SECONDS),
                });
                let key = self.see(by);
                self.taunters.push(key);
            }
            Event::Death { player } => {
                let key = self.see(player);
                let member = self.members.entry(key.clone()).or_default();
                member.dead_since.get_or_insert(at);
                if let Some((_, max)) = member.hp {
                    member.hp = Some((0, max));
                }
                self.party_auras.retain(|(p, _), _| *p != key);
                let wiped = !self.seen.is_empty()
                    && self
                        .seen
                        .iter()
                        .all(|p| self.members.get(p).is_some_and(|m| m.dead_since.is_some()));
                if wiped {
                    self.fight_start = None;
                }
            }
            Event::TauntMissed { attack } => self.alerts.push((format!("Missed: {attack}"), at)),
            Event::BossCast { attack } => self.alerts.push((attack.clone(), at)),
            Event::ZoneOwner { .. }
            | Event::Moved { .. }
            | Event::Action { .. }
            | Event::Line { .. }
            | Event::MonsterHp { .. }
            | Event::MonsterTaunt { .. }
            | Event::MonsterReset { .. }
            | Event::Zone { .. }
            | Event::Class { .. }
            | Event::Pressed { .. } => {}
        }
    }

    /// Sets a party member's HP, from the live parser's player state. HP
    /// above 0 brings a dead player back. `max_hp` below `hp` is taken as
    /// `hp`.
    pub fn set_player_hp(&mut self, player: &str, hp: u64, max_hp: u64) {
        let key = self.see(player);
        let member = self.members.entry(key).or_default();
        member.hp = Some((hp, max_hp.max(hp)));
        if hp > 0 {
            member.dead_since = None;
        }
    }

    /// Notes a party member and returns their key, the lower-case name.
    /// The shown name keeps the capitals when any message has them.
    /// Sets which player is you, from the live parser.
    pub fn set_me(&mut self, player: &str) {
        let key = self.see(player);
        self.me = Some(key);
    }

    /// Sets a party member's mana and skill points, each as current and
    /// most, from the live parser's player state.
    pub fn set_player_mana(
        &mut self,
        player: &str,
        mp: Option<(u64, u64)>,
        sp: Option<(u64, u64)>,
    ) {
        let key = self.see(player);
        let member = self.members.entry(key).or_default();
        if mp.is_some() {
            member.mp = mp;
        }
        if sp.is_some() {
            member.sp = sp;
        }
    }

    fn see(&mut self, player: &str) -> String {
        let key = player.to_lowercase();
        // `p:<ID>` is a player whose name hasn't come yet.
        if player.starts_with("p:") {
            return key;
        }
        if !self.seen.contains(&key) {
            self.seen.push(key.clone());
        }
        let shown = self
            .names
            .entry(key.clone())
            .or_insert_with(|| player.to_string());
        if *shown == key && player != key {
            *shown = player.to_string();
        }
        key
    }

    /// Seconds since the boss first took damage, 0 before that.
    fn fight_time(&self) -> f64 {
        self.fight_start.map_or(0.0, |s| (self.now - s).max(0.0))
    }

    /// Lower is shown first: auras the card names (its mechanics), then the
    /// boss's own buffs, then what the party put on it.
    fn boss_aura_rank(&self, name: &str, a: &Aura) -> u8 {
        let named = name.chars().count() >= 4 && self.card_text.contains(&name.to_lowercase());
        match (named, a.from_monster) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        }
    }

    fn phase_text(&self, phase: u32) -> String {
        let named = usize::try_from(phase.saturating_sub(1))
            .ok()
            .and_then(|i| self.phase_names.get(i));
        match named {
            Some((name, _)) => format!("Phase {phase}: {name}"),
            None => format!("Phase {phase}"),
        }
    }

    /// Sets an aura's stacks to a count the caller knows better, such as the
    /// live parser's `stk`. Does nothing if the aura isn't on.
    pub fn set_stacks(&mut self, target: &Target, name: &str, stacks: u32) {
        let aura = match target {
            Target::Boss => self.boss_auras.get_mut(name),
            Target::Player(p) => self
                .party_auras
                .get_mut(&(p.to_lowercase(), name.to_string())),
        };
        if let Some(aura) = aura {
            aura.stacks = stacks.max(1);
        }
    }

    /// Sets an aura's icon from the live parser, which reads it from the
    /// game message. Does nothing if the aura isn't on.
    pub fn set_icon(&mut self, target: &Target, name: &str, icon: &str) {
        let aura = match target {
            Target::Boss => self.boss_auras.get_mut(name),
            Target::Player(p) => self
                .party_auras
                .get_mut(&(p.to_lowercase(), name.to_string())),
        };
        if let Some(aura) = aura {
            aura.icon = Some(icon.to_string());
        }
    }

    /// What to show now.
    pub fn view(&self) -> BoardView {
        let now = self.now;
        let hp = self.hp.map(|(hp, max_hp)| {
            let fraction = if max_hp == 0 {
                0.0
            } else {
                (hp as f64 / max_hp as f64).clamp(0.0, 1.0) as f32
            };
            HpView {
                hp,
                max_hp,
                fraction,
                text: format!(
                    "{} / {} ({}%)",
                    group_thousands(hp),
                    group_thousands(max_hp),
                    (fraction * 100.0).round() as u32
                ),
            }
        });
        let phase = (self.phase > 0).then(|| {
            let named = usize::try_from(self.phase - 1)
                .ok()
                .and_then(|i| self.phase_names.get(i));
            let text = self.phase_text(self.phase);
            let next = usize::try_from(self.phase - 1)
                .ok()
                .and_then(|i| self.phase_starts.get(i))
                .map(|hp| format!("Next phase at {}", group_thousands(*hp)));
            PhaseView {
                number: self.phase,
                text,
                status: named.map(|(_, status)| *status),
                next,
            }
        });
        let fight_time = self.fight_time();
        let mut next = Vec::new();
        if let Some((at, ability)) = &self.hard_timer
            && *at > fight_time
        {
            next.push(format!("{ability} in {}", clock((at - fight_time).ceil())));
        }
        if self.phase > 0
            && let Some(hp) = usize::try_from(self.phase - 1)
                .ok()
                .and_then(|i| self.phase_starts.get(i))
        {
            next.push(format!("Phase {} at {}", self.phase + 1, short_hp(*hp)));
        }
        let taunt = self.taunt.as_ref().map(|t| {
            let left = t.at + t.duration - now;
            let holding = left > 0.0;
            let text = if holding {
                format!("Taunt: {}, {}s left", t.by, left.ceil() as u32)
            } else {
                format!("Taunt dropped: {}", t.by)
            };
            let twice_in_a_row = matches!(self.taunters.as_slice(), [.., a, b] if a == b);
            TauntView {
                by: t.by.clone(),
                holding,
                left: left.max(0.0),
                fraction: if t.duration > 0.0 {
                    (left / t.duration).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                },
                dropped_ago: (!holding).then_some(-left),
                text,
                twice_in_a_row,
            }
        });
        // In a full room the party piles its own debuffs on the boss, so
        // the card's mechanics and the boss's own buffs go first.
        let mut boss_auras: Vec<(u8, f64, AuraView)> = self
            .boss_auras
            .iter()
            .filter(|(_, a)| !a.expired(now))
            .map(|(name, a)| {
                let (since, view) = aura_view(None, name, a, now);
                (self.boss_aura_rank(name, a), since, view)
            })
            .collect();
        boss_auras.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        let boss_auras = boss_auras
            .into_iter()
            .take(MAX_BOSS_AURAS)
            .map(|(_, _, v)| v)
            .collect();
        let party_watch = self.watched();
        let party = self.party(now, taunt.as_ref(), &party_watch);
        let mut alerts: Vec<String> = self
            .alerts
            .iter()
            .filter(|(_, at)| (0.0..ALERT_SHOWN_FOR).contains(&(now - at)))
            .map(|(text, _)| text.clone())
            .collect();
        if let Some((at, ability)) = &self.hard_timer
            && self.fight_start.is_some()
        {
            let before = at - fight_time;
            if before > HARD_TIMER_WARNING - ALERT_SHOWN_FOR && before <= HARD_TIMER_WARNING {
                alerts.push(format!("{ability} in {}s", before.ceil() as u32));
            }
        }
        let helper = self
            .helper
            .as_ref()
            .map(|h| self.helped(h, &next, taunt.as_ref(), &party));
        BoardView {
            title: self.title.clone(),
            clock: clock(fight_time),
            hp,
            phase,
            next,
            taunt,
            boss_auras,
            party,
            party_watch,
            alert: alerts.pop(),
            me: self.me.as_ref().map(|key| {
                let member = self.members.get(key).cloned().unwrap_or_default();
                MeView {
                    name: self.names.get(key).unwrap_or(key).clone(),
                    hp: member.hp.map(Bar::of),
                    mp: member.mp.map(Bar::of),
                    sp: member.sp.map(Bar::of),
                }
            }),
            helper,
        }
    }

    /// What the Ultra Helper says now.
    fn helped(
        &self,
        helper: &Helper,
        next: &[String],
        taunt: Option<&TauntView>,
        party: &[PartyRow],
    ) -> HelperView {
        let boss_auras: Vec<(String, Option<f64>)> = self
            .boss_auras
            .iter()
            .filter(|(_, a)| !a.expired(self.now))
            .map(|(name, a)| (name.clone(), a.left(self.now)))
            .collect();
        let my_max_hp = self
            .me
            .as_ref()
            .and_then(|me| self.members.get(me))
            .and_then(|m| m.hp)
            .map(|(_, max)| max);
        helper.view(&Input {
            now: self.now,
            me: self.me.as_deref(),
            my_max_hp,
            hp: self.hp,
            phase: self.phase.max(1),
            party,
            boss_auras: &boss_auras,
            taunt,
            next,
        })
    }

    /// The watched auras for the phase the fight is in. When the card's
    /// phases and its timings' phases don't line up one to one, every
    /// phase's list together, up to [`MAX_WATCH`].
    fn watched(&self) -> Vec<String> {
        if self.watch.len() > 1 && self.watch.len() == self.phase_names.len() {
            let i = usize::try_from(self.phase.max(1) - 1).unwrap_or(0);
            return self.watch[i.min(self.watch.len() - 1)].clone();
        }
        let mut all: Vec<String> = Vec::new();
        for name in self.watch.iter().flatten() {
            if !all.contains(name) {
                all.push(name.clone());
            }
        }
        all.truncate(MAX_WATCH);
        all
    }

    fn party_aura_rank(&self, watched: &[String], name: &str, a: &Aura) -> u8 {
        let lower = name.to_lowercase();
        let named = watched.iter().any(|w| w.to_lowercase() == lower)
            || (name.chars().count() >= 4 && self.card_text.contains(&lower));
        match (named, a.from_monster, a.duration.is_some()) {
            (true, _, _) => 0,
            (false, true, _) => 1,
            (false, false, true) => 2,
            (false, false, false) => 3,
        }
    }

    fn party(&self, now: f64, taunt: Option<&TauntView>, watched: &[String]) -> Vec<PartyRow> {
        let first_taunt = |p: &String| self.taunters.iter().position(|t| t == p);
        let mut order: Vec<&String> = self.seen.iter().collect();
        // Stable, so non-taunters keep the order they were seen in.
        order.sort_by_key(|p| first_taunt(p).unwrap_or(usize::MAX));
        order
            .into_iter()
            .take(MAX_PARTY)
            .map(|key| {
                let name = self.names.get(key).unwrap_or(key);
                let member = self.members.get(key).cloned().unwrap_or_default();
                let dead = member.dead_since.is_some();
                let hp = member
                    .hp
                    .filter(|(_, max)| *max > 0)
                    .map(|(hp, max)| (hp as f64 / max as f64).clamp(0.0, 1.0) as f32);
                let hp_text = match (member.dead_since, hp) {
                    (Some(since), _) => format!("dead {}s", (now - since).max(0.0).floor() as u32),
                    (None, Some(f)) => format!("{}%", (f * 100.0).round() as u32),
                    (None, None) => String::new(),
                };
                let focus_left = taunt
                    .filter(|t| t.holding && t.by.to_lowercase() == *key)
                    .map(|t| t.left.ceil() as u32);
                let mut auras: Vec<(u8, f64, AuraView)> = self
                    .party_auras
                    .iter()
                    .filter(|((on, _), a)| on == key && !a.expired(now))
                    .map(|((_, aura), a)| {
                        let (since, view) = aura_view(Some(name), aura, a, now);
                        (self.party_aura_rank(watched, aura, a), since, view)
                    })
                    .collect();
                auras.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
                let auras = auras.into_iter().map(|(_, _, v)| v).collect();
                PartyRow {
                    name: name.clone(),
                    taunter: first_taunt(key).is_some(),
                    hp: if dead { Some(0.0) } else { hp },
                    hp_text,
                    dead,
                    focus_left,
                    auras,
                }
            })
            .collect()
    }
}

fn aura_view(on: Option<&String>, name: &str, a: &Aura, now: f64) -> (f64, AuraView) {
    let left = a.left(now);
    let mut text = String::new();
    if let Some(on) = on {
        text.push_str(on);
        text.push_str(": ");
    }
    text.push_str(name);
    if a.stacks > 1 {
        text.push_str(&format!(" x{}", a.stacks));
    }
    if let Some(left) = left {
        text.push_str(&format!(" {}s", left.ceil() as u32));
    }
    let kind = match (on, a.from_monster) {
        (None, _) => AuraKind::Boss,
        (Some(_), true) => AuraKind::Harmful,
        (Some(_), false) => AuraKind::Buff,
    };
    (
        a.since,
        AuraView {
            on: on.cloned(),
            name: name.to_string(),
            code: aura_code(name),
            icon: a.icon.clone(),
            kind,
            tracked: kind != AuraKind::Buff || a.duration.is_some(),
            stacks: a.stacks,
            left,
            text,
        },
    )
}

/// Two letters for an aura's chip: the first letters of its first two words
/// ("Chaos Fury" is "CF"), or the first two letters of a one-word name
/// ("Empowerment" is "Em").
pub fn aura_code(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|w| w.chars().next());
    match (words.next(), words.next()) {
        (Some(a), Some(b)) => [a, b].iter().flat_map(|c| c.to_uppercase()).collect(),
        _ => {
            let mut chars = name.trim().chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            let second = chars.next().map(|c| c.to_lowercase().collect::<String>());
            first.unwrap_or_default() + &second.unwrap_or_default()
        }
    }
}

/// HP in short form: "15.6M", "850K", "900".
pub fn short_hp(hp: u64) -> String {
    match hp {
        1_000_000.. => format!("{:.1}M", hp as f64 / 1_000_000.0),
        1_000.. => format!("{}K", hp / 1_000),
        _ => hp.to_string(),
    }
}

/// Fight seconds as "m:ss".
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
