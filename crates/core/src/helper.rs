//! The Ultra Helper: what the boss is doing, who acts now and what comes
//! next, for the overlay's turn strip and the boss's own panel.
//!
//! `data/ultra_helper.yaml` gives each boss its moves, the steps a team
//! shares out and the cues for one class. [`Helper`] takes the fight's
//! events, follows the boss's order with [`Follower`] and turns that into
//! words. It only reads: it never presses, sends or decides anything.
//!
//! It takes plain [`Event`]s and knows nothing of where they come from, so
//! the live parser and a replayed timeline drive it the same way. What the
//! events leave out it shows as not known: without animations it goes by the
//! moves he announces, with a "~" on its times.
//!
//! Who takes a step comes from the chart you set on the Live Mode page
//! ([`HelperSettings`]). Without one, the helper goes by what it has seen:
//! two taunters taking turns, the order the party taunted Gramiel in, or
//! nobody in particular.

use std::collections::{BTreeMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::UltraBook;
use crate::board::{PartyRow, TAUNT_AURA, TAUNT_SECONDS, TauntView};
use crate::timeline::{Event, Target};
use crate::turns::{Actor, Follower};
use crate::ultras::Status;

mod cues;
mod look;
mod panel;
mod strip;

/// The boss moves that ship with BattleBook, embedded at build time.
pub const BUNDLED_HELPER_YAML: &str = include_str!("../../../data/ultra_helper.yaml");

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelperBook {
    pub schema: u32,
    pub bosses: Vec<HelperBoss>,
}

/// One boss's moves, chart and cues.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelperBoss {
    /// The card's id in `data/ultras.yaml`.
    pub id: String,
    /// Which recordings the moves were read from.
    pub from: String,
    /// Where the party list goes, when the boss stands on the left.
    #[serde(default)]
    pub party_side: Side,
    #[serde(default)]
    pub actors: Vec<Actor>,
    /// The chart step the chart goes back to after its last one.
    #[serde(default)]
    pub chart_loop: Option<usize>,
    #[serde(default)]
    pub chart: Vec<ChartStep>,
    #[serde(default)]
    pub cues: Vec<Cue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// One step a team shares out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartStep {
    pub id: String,
    pub label: String,
    pub hint: String,
}

/// One class's skill at one moment of the fight.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub id: String,
    /// The classes it's for, each with the key to press.
    pub keys: BTreeMap<String, u8>,
    /// True when the cue says not to press it.
    #[serde(default)]
    pub avoid: bool,
    /// What it does, in a few words.
    pub what: String,
    #[serde(default)]
    pub why: Option<String>,
    /// Only in this phase of the card.
    #[serde(default)]
    pub phase: Option<u32>,
    #[serde(default)]
    pub after_line: Option<AfterLine>,
    #[serde(default)]
    pub at_hp: Option<AtHp>,
    #[serde(default)]
    pub before_move: Option<BeforeMove>,
    /// A key that has to be pressed again before this one works.
    #[serde(default)]
    pub needs_key: Option<u8>,
    pub status: Status,
    pub sources: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// After the boss says something.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AfterLine {
    /// Part of the line.
    pub text: String,
    /// Seconds the cue stays up.
    #[serde(rename = "for")]
    pub seconds: f64,
    /// The aura on the boss that shows it's done, for as long as it's up.
    #[serde(default)]
    pub aura: Option<String>,
    /// The move he says it with, so the cue can say to get ready.
    #[serde(default, rename = "move")]
    pub id: Option<String>,
}

/// Around an HP mark.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtHp {
    pub hp: u64,
    /// The heads-up starts here.
    pub warn_from: u64,
    /// The cue comes this many seconds early when the HP is falling fast.
    pub lead: f64,
    /// The mark the `lead` counts down to, when it isn't `hp`.
    #[serde(default)]
    pub after_mark: Option<u64>,
    /// Seconds the cue stays up past the mark. Until it's pressed or the
    /// phase ends when left out.
    #[serde(default)]
    pub until: Option<f64>,
}

/// Ahead of one of the boss's moves.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeforeMove {
    #[serde(rename = "move")]
    pub id: String,
    /// Seconds ahead the cue comes up.
    pub from: f64,
    /// The aura on the boss that has to be up when it lands.
    pub aura: String,
    /// Seconds that aura lasts.
    pub lasts: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum HelperError {
    #[error("ultra_helper.yaml: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("ultra_helper.yaml: unsupported schema version {0}")]
    Schema(u32),
}

impl HelperBook {
    pub fn from_yaml(text: &str) -> Result<Self, HelperError> {
        let book: Self = serde_yaml_ng::from_str(text)?;
        if book.schema != 1 {
            return Err(HelperError::Schema(book.schema));
        }
        Ok(book)
    }

    pub fn bundled() -> Result<Self, HelperError> {
        Self::from_yaml(BUNDLED_HELPER_YAML)
    }

    pub fn boss(&self, id: &str) -> Option<&HelperBoss> {
        self.bosses.iter().find(|b| b.id == id)
    }

    /// Problems a loaded file can't work with: a boss with no card, a move
    /// that never comes, a cue with no moment or no source.
    pub fn validate(&self, cards: &UltraBook) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = HashSet::new();
        for boss in &self.bosses {
            let b = &boss.id;
            if !ids.insert(b.as_str()) {
                problems.push(format!("{b}: listed twice"));
            }
            if !cards.ultras.iter().any(|u| &u.id == b) {
                problems.push(format!("{b}: no card with this id in ultras.yaml"));
            }
            for actor in &boss.actors {
                for m in &actor.moves {
                    let at = format!("{b}/{}/{}", actor.id, m.id);
                    let timed = m.first.is_some() && m.every.is_some();
                    let gated = m.on_phase || !m.at_hp.is_empty();
                    if timed == gated {
                        problems.push(format!(
                            "{at}: needs either `first` and `every`, or `at_hp` or `on_phase`"
                        ));
                    }
                    if m.anims.is_empty() {
                        problems.push(format!("{at}: no `anims` to tell it by"));
                    }
                    if m.lands.is_some_and(|l| l > m.takes) {
                        problems.push(format!("{at}: lands after the boss's next move"));
                    }
                    if !m.at_hp.is_sorted_by(|a, b| a > b) {
                        problems.push(format!("{at}: `at_hp` marks go from high to low"));
                    }
                    for held in m.holds.keys() {
                        if !actor.moves.iter().any(|m| &m.id == held) {
                            problems.push(format!("{at}: holds {held}, which isn't a move"));
                        }
                    }
                }
            }
            if boss.chart_loop.is_some_and(|l| l >= boss.chart.len()) {
                problems.push(format!("{b}: `chart_loop` is past the chart's end"));
            }
            for cue in &boss.cues {
                let at = format!("{b}: cue {}", cue.id);
                let moments = [
                    cue.after_line.is_some(),
                    cue.at_hp.is_some(),
                    cue.before_move.is_some(),
                ];
                if moments.iter().filter(|m| **m).count() != 1 {
                    problems.push(format!("{at} needs exactly one moment"));
                }
                if cue.keys.is_empty() || cue.keys.values().any(|k| !(2..=6).contains(k)) {
                    problems.push(format!("{at} needs a key from 2 to 6 for each class"));
                }
                if cue.sources.is_empty() {
                    problems.push(format!("{at} has no source"));
                }
                if cue.status == Status::Confirmed && cue.sources.len() < 2 {
                    problems.push(format!("{at} is confirmed by one source"));
                }
                for source in &cue.sources {
                    if !cards.sources.iter().any(|s| &s.id == source) {
                        problems.push(format!("{at} cites {source}, which isn't a source"));
                    }
                }
                let waits_for = cue
                    .before_move
                    .as_ref()
                    .map(|b| &b.id)
                    .or(cue.after_line.as_ref().and_then(|a| a.id.as_ref()));
                if let Some(id) = waits_for
                    && !boss
                        .actors
                        .iter()
                        .any(|a| a.moves.iter().any(|m| &m.id == id))
                {
                    problems.push(format!("{at} waits for {id}, which isn't a move"));
                }
            }
        }
        problems
    }
}

/// Who takes a chart step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    /// Not set: the helper goes by what it sees.
    #[default]
    Auto,
    You,
    P2,
    P3,
    P4,
}

impl Slot {
    /// The next choice, for a button that goes round them.
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::You,
            Self::You => Self::P2,
            Self::P2 => Self::P3,
            Self::P3 => Self::P4,
            Self::P4 => Self::Auto,
        }
    }

    fn mate(self) -> Option<usize> {
        match self {
            Self::P2 => Some(0),
            Self::P3 => Some(1),
            Self::P4 => Some(2),
            Self::Auto | Self::You => None,
        }
    }
}

/// How a Chaos Avenger holds Dage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DagePlan {
    /// Skill 3 and a Scroll of Enrage in turns.
    #[default]
    Standard,
    /// Advanced: skill 3 alone, on set turns.
    Flux,
}

/// Your team's plan, kept on your PC.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperSettings {
    pub dage_plan: DagePlan,
    /// The other players' names, for the chart and to match them in the
    /// party. Empty shows them as P2, P3 and P4.
    pub mates: [String; 3],
    /// Boss id to chart step id to who takes it. Steps left out are auto.
    pub charts: BTreeMap<String, BTreeMap<String, Slot>>,
}

impl HelperSettings {
    pub fn slot(&self, boss: &str, step: &str) -> Slot {
        self.charts
            .get(boss)
            .and_then(|c| c.get(step))
            .copied()
            .unwrap_or_default()
    }

    pub fn set_slot(&mut self, boss: &str, step: &str, slot: Slot) {
        let chart = self.charts.entry(boss.to_string()).or_default();
        if slot == Slot::Auto {
            chart.remove(step);
        } else {
            chart.insert(step.to_string(), slot);
        }
        self.charts.retain(|_, c| !c.is_empty());
    }

    pub fn mate_name(&self, i: usize) -> String {
        let name = self.mates[i].trim();
        if name.is_empty() {
            format!("P{}", i + 2)
        } else {
            name.to_string()
        }
    }
}

/// How loud the strip's big cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    /// Nothing to do yet.
    #[default]
    Calm,
    /// Get ready.
    Soon,
    /// Act now.
    Now,
    /// Hold back.
    Wait,
    /// Get out, or it hurts.
    Danger,
}

/// The turn strip.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StripView {
    /// What the boss is doing.
    pub now: String,
    pub now_sub: String,
    pub mood: Mood,
    /// The small line over the big one: whose step it is.
    pub kicker: String,
    /// Seconds, as shown: "4.2" or "~4.2".
    pub count: String,
    pub main: String,
    /// The big cell's bar, 0.0 to 1.0.
    pub fraction: f32,
    pub next: String,
    /// Set when a move was missed and the strip goes by the clock.
    pub unsure: Option<String>,
    /// Your class's skill, when there's a moment for it.
    pub cue: Option<CueView>,
    /// Who holds Focus, and how much is left.
    pub focus: Option<FocusView>,
    /// False when the events don't say who taunts, so no Focus doesn't mean
    /// nobody has it.
    pub focus_known: bool,
    /// Whose Focus just ran out, for a few seconds after nobody took over.
    pub dropped: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FocusView {
    pub name: String,
    pub left: f64,
    pub fraction: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CueView {
    pub mood: Mood,
    /// "Skill 5 now".
    pub text: String,
    /// "damage reduction", "0.6M HP to go".
    pub detail: String,
}

/// A row with a countdown.
#[derive(Debug, Clone, PartialEq)]
pub struct TimerRow {
    pub name: String,
    pub at: String,
    pub fraction: f32,
    pub mood: Mood,
}

/// One cell of Dage's Flux track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackCell {
    pub code: String,
    pub kind: CellKind,
    pub past: bool,
    pub now: bool,
    /// Filled in from the order, not seen.
    pub missed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Auto,
    Decay,
    Platform,
    Press,
}

/// One of Speaker's next turns.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueRow {
    /// `T`, `L` or `Z`.
    pub code: String,
    pub name: String,
    /// Empty when nobody is set.
    pub who: String,
    pub you: bool,
    /// Whoever is set can't take it.
    pub blocked: bool,
    /// "now" or seconds.
    pub at: String,
}

/// One Grace Crystal.
#[derive(Debug, Clone, PartialEq)]
pub struct CrystalView {
    pub side: &'static str,
    pub who: String,
    pub you: bool,
    pub then: String,
    pub hp: String,
    pub fraction: f32,
    pub focus: String,
    pub down: bool,
}

/// One place in Gramiel's taunt order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderCell {
    pub name: String,
    pub holding: bool,
    pub next: bool,
}

/// An HP mark on Gramiel's bar.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkView {
    pub label: String,
    /// Where it sits on the bar, 0.0 to 1.0.
    pub at: f32,
    pub passed: bool,
    pub next: bool,
}

/// A name and what it says, for Darkon's rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactRow {
    pub name: String,
    pub value: String,
    pub mood: Mood,
}

/// The boss's own panel.
#[derive(Debug, Clone, PartialEq)]
pub enum PanelView {
    /// Countdowns to the boss's next moves, and Dage's Flux track.
    Timers {
        rows: Vec<TimerRow>,
        track: Vec<TrackCell>,
    },
    Speaker {
        queue: Vec<QueueRow>,
        no_truth: String,
        no_zone: String,
        warning: Option<String>,
    },
    Crystals {
        shatter: String,
        sides: Vec<CrystalView>,
        even: String,
    },
    Gramiel {
        fraction: f32,
        marks: Vec<MarkView>,
        to_go: String,
        order: Vec<OrderCell>,
        warning: Option<String>,
    },
    Darkon {
        act: u32,
        rows: Vec<FactRow>,
        rule: Option<(String, Mood)>,
    },
}

/// Everything the helper shows at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct HelperView {
    pub strip: StripView,
    pub panel: Option<PanelView>,
    /// Which side the party list goes on, for this boss.
    pub party_side: Side,
}

/// What the helper needs from the board to say what to show.
pub struct Input<'a> {
    pub now: f64,
    /// Your player, by lower-case name.
    pub me: Option<&'a str>,
    /// Your most HP.
    pub my_max_hp: Option<u64>,
    pub hp: Option<(u64, u64)>,
    /// Counts from 1, as on the card.
    pub phase: u32,
    pub party: &'a [PartyRow],
    /// Every aura on the boss, with seconds left.
    pub boss_auras: &'a [(String, Option<f64>)],
    pub taunt: Option<&'a TauntView>,
    /// The board's own "next" lines, for a boss with no order.
    pub next: &'a [String],
}

#[derive(Debug, Clone, PartialEq)]
struct Taunted {
    monster: Option<String>,
    /// Lower-case name.
    by: String,
    at: f64,
    lasts: f64,
}

/// A move that landed on one player.
#[derive(Debug, Clone, PartialEq)]
struct Took {
    mv: String,
    at: f64,
    who: String,
}

/// Follows one fight.
#[derive(Debug, Clone)]
pub struct Helper {
    boss: HelperBoss,
    settings: HelperSettings,
    followers: Vec<Follower>,
    taunts: Vec<Taunted>,
    focus_lasts: f64,
    took: Vec<Took>,
    /// When you last pressed each key.
    pressed: BTreeMap<u8, f64>,
    lines: Vec<(String, f64)>,
    /// The boss's HP over the last few seconds.
    falling: VecDeque<(f64, u64)>,
    /// When the boss's HP first went to or below each cue's marks.
    crossed: BTreeMap<u64, f64>,
    monsters: BTreeMap<String, (u64, u64)>,
    /// When a monster died, for the ones that come back.
    downs: BTreeMap<String, f64>,
    ups: BTreeMap<String, f64>,
    /// Whether the events tell auras and taunts. Until they do, who holds
    /// Focus isn't known.
    sees_auras: bool,
    zone: Option<String>,
    /// The last zone turned on, and when.
    last_zone: Option<(String, f64)>,
    /// Lower-case name to class.
    classes: BTreeMap<String, String>,
    phase_at: f64,
    act: u32,
    last_death: Option<f64>,
    /// The last thing the boss did, for a boss with no order.
    last_line: Option<(String, f64)>,
}

/// The seconds of HP the falling speed is read over.
const HP_WINDOW: f64 = 8.0;
impl Helper {
    pub fn new(boss: HelperBoss) -> Self {
        Self {
            followers: boss.actors.iter().cloned().map(Follower::new).collect(),
            boss,
            settings: HelperSettings::default(),
            taunts: Vec::new(),
            focus_lasts: TAUNT_SECONDS,
            took: Vec::new(),
            pressed: BTreeMap::new(),
            lines: Vec::new(),
            falling: VecDeque::new(),
            crossed: BTreeMap::new(),
            monsters: BTreeMap::new(),
            downs: BTreeMap::new(),
            ups: BTreeMap::new(),
            sees_auras: false,
            zone: None,
            last_zone: None,
            classes: BTreeMap::new(),
            phase_at: 0.0,
            act: 1,
            last_death: None,
            last_line: None,
        }
    }

    /// A helper for an Ultra with no recorded order: the taunt, the lines
    /// and nothing else.
    pub fn plain(id: &str) -> Self {
        Self::new(HelperBoss {
            id: id.to_string(),
            from: String::new(),
            party_side: Side::Left,
            actors: Vec::new(),
            chart_loop: None,
            chart: Vec::new(),
            cues: Vec::new(),
        })
    }

    pub fn boss(&self) -> &HelperBoss {
        &self.boss
    }

    pub fn set_settings(&mut self, settings: &HelperSettings) {
        if &self.settings != settings {
            self.settings = settings.clone();
        }
    }

    pub fn settings(&self) -> &HelperSettings {
        &self.settings
    }

    pub fn set_class(&mut self, player: &str, class: &str) {
        self.classes.insert(player.to_lowercase(), class.into());
    }

    /// When the pull started, as far as the order knows.
    fn pulled(&self) -> Option<f64> {
        self.followers
            .iter()
            .filter_map(Follower::pulled)
            .reduce(f64::min)
    }

    /// The followers, one for each monster with an order.
    pub fn followers(&self) -> &[Follower] {
        &self.followers
    }

    /// Fills in moves that are overdue.
    pub fn tick(&mut self, now: f64) {
        for f in &mut self.followers {
            f.tick(now);
        }
    }

    /// The pull is over: a wipe, a kill or a reset. What the party did stays
    /// known, such as who taunts.
    fn new_pull(&mut self) {
        for f in &mut self.followers {
            f.reset();
        }
        self.took.clear();
        self.pressed.clear();
        self.lines.clear();
        self.falling.clear();
        self.crossed.clear();
        self.monsters.clear();
        self.downs.clear();
        self.ups.clear();
        self.zone = None;
        self.last_zone = None;
        self.act = 1;
        self.last_death = None;
        self.last_line = None;
        self.taunts.retain(|t| t.monster.is_none());
    }

    /// Whether this is the boss itself, by its number in the room.
    fn is_boss(&self, monster: &str) -> bool {
        self.boss
            .actors
            .iter()
            .find(|a| a.id == "boss")
            .is_some_and(|a| a.monsters.iter().any(|m| m == monster))
    }

    /// Takes one event.
    pub fn apply(&mut self, at: f64, event: &Event) {
        self.tick(at);
        // Some timelines have no auras or taunts at all.
        self.sees_auras |= matches!(
            event,
            Event::Action { .. }
                | Event::AuraOn { .. }
                | Event::Taunt { .. }
                | Event::MonsterTaunt { .. }
        );
        match event {
            Event::Action { monster, anim, on } => self.action(at, monster, anim, on),
            Event::Line { text } => {
                for f in &mut self.followers {
                    f.line(at, text);
                }
                self.last_line = Some((text.clone(), at));
                self.lines.push((text.clone(), at));
                if self.lines.len() > 12 {
                    self.lines.remove(0);
                }
            }
            Event::BossHp { hp, max_hp } => {
                if hp == max_hp && self.falling.back().is_some_and(|(_, was)| was < hp) {
                    self.falling.clear();
                }
                self.falling.push_back((at, *hp));
                while self
                    .falling
                    .front()
                    .is_some_and(|(t, _)| at - t > HP_WINDOW)
                {
                    self.falling.pop_front();
                }
                for mark in self.boss.cues.iter().filter_map(|c| c.at_hp.as_ref()) {
                    for line in [mark.hp, mark.warn_from] {
                        if *hp <= line {
                            self.crossed.entry(line).or_insert(at);
                        }
                    }
                }
                for f in &mut self.followers {
                    if f.actor().id == "boss" {
                        f.set_hp(*hp);
                    }
                }
                if *hp == 0 && self.boss.actors.len() < 2 {
                    self.new_pull();
                }
            }
            Event::MonsterHp { monster, hp } => {
                let entry = self.monsters.entry(monster.clone()).or_insert((*hp, *hp));
                entry.0 = *hp;
                entry.1 = entry.1.max(*hp);
                if *hp == 0 {
                    self.downs.entry(monster.clone()).or_insert(at);
                }
            }
            Event::MonsterReset { monster } => {
                if self.is_boss(monster) {
                    self.new_pull();
                } else {
                    self.downs.remove(monster);
                    self.ups.insert(monster.clone(), at);
                }
            }
            Event::PhaseChanged { phase } => {
                if *phase > self.act {
                    for f in &mut self.followers {
                        f.phase_changed();
                    }
                }
                self.act = *phase;
                self.phase_at = at;
            }
            Event::AuraOn {
                target: Target::Boss,
                name,
                duration,
                ..
            } if name == TAUNT_AURA => {
                self.focus_lasts = duration.unwrap_or(TAUNT_SECONDS);
                if let Some(t) = self.taunts.last_mut()
                    && t.at == at
                    && t.monster.is_none()
                {
                    t.lasts = self.focus_lasts;
                }
            }
            Event::Taunt { by } => self.taunts.push(Taunted {
                monster: None,
                by: by.to_lowercase(),
                at,
                lasts: self.focus_lasts,
            }),
            Event::MonsterTaunt {
                monster,
                by,
                duration,
            } => self.taunts.push(Taunted {
                monster: Some(monster.clone()),
                by: by.to_lowercase(),
                at,
                lasts: duration.unwrap_or(TAUNT_SECONDS),
            }),
            Event::Zone { zone } => {
                self.zone = (!zone.is_empty()).then(|| zone.clone());
                if let Some(zone) = &self.zone {
                    self.last_zone = Some((zone.clone(), at));
                }
            }
            Event::Class { player, class } => self.set_class(player, class),
            Event::Pressed { key } => {
                self.pressed.insert(*key, at);
            }
            Event::Death { .. } => self.last_death = Some(at),
            _ => {}
        }
        // A fight has a few hundred taunts at most; keep it bounded anyway.
        if self.taunts.len() > 400 {
            self.taunts.drain(..200);
        }
    }

    fn action(&mut self, at: f64, monster: &str, anim: &str, on: &[String]) {
        for f in &mut self.followers {
            if !f.actor().monsters.iter().any(|m| m == monster) {
                continue;
            }
            f.action(at, anim);
            // Who a move landed on, when it was one player: from the move
            // itself, or from the hit that ends it.
            if let [who] = on {
                let landed = f.actor().moves.iter().find(|m| {
                    if m.lands_anims.is_empty() {
                        m.anims.iter().any(|a| a == anim)
                    } else {
                        m.lands_anims.iter().any(|a| a == anim)
                    }
                });
                if let Some(m) = landed {
                    self.took.push(Took {
                        mv: m.id.clone(),
                        at,
                        who: who.to_lowercase(),
                    });
                }
            }
        }
    }

    /// What to show now.
    pub fn view(&self, i: &Input) -> HelperView {
        HelperView {
            strip: self.strip(i),
            panel: self.panel(i),
            party_side: self.boss.party_side,
        }
    }

    fn follower(&self, id: &str) -> Option<&Follower> {
        self.followers.iter().find(|f| f.actor().id == id)
    }

    /// Who holds Focus on a monster at `at`: their lower-case name and how
    /// much is left. `None` for the boss.
    fn held(&self, monster: Option<&str>, at: f64) -> Option<(&str, f64)> {
        self.taunts
            .iter()
            .rev()
            .find(|t| t.monster.as_deref() == monster && t.at <= at)
            .map(|t| (t.by.as_str(), t.at + t.lasts - at))
            .filter(|(_, left)| *left > 0.0)
    }

    /// How fast the boss's HP is falling, in HP a second.
    fn speed(&self) -> f64 {
        let (Some((t0, a)), Some((t1, b))) = (self.falling.front(), self.falling.back()) else {
            return 0.0;
        };
        if t1 - t0 < 1.0 || b >= a {
            return 0.0;
        }
        (a - b) as f64 / (t1 - t0)
    }

    /// Seconds until the boss's HP gets to `mark` at this speed.
    fn until_hp(&self, now: f64, mark: u64) -> Option<f64> {
        let (at, hp) = *self.falling.back()?;
        if hp <= mark {
            return Some(0.0);
        }
        let speed = self.speed();
        // The HP keeps falling between two messages.
        (speed > 0.0).then(|| ((hp - mark) as f64 / speed - (now - at)).max(0.0))
    }
}
