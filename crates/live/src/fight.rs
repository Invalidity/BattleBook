//! Turns game messages into fight state and `core::timeline` events.
//!
//! This only reads text the probe has already kept. It never sends anything
//! to the game, and nothing here talks to the network or the client.
//!
//! The overlay's Ultra helper and a later class rotation helper both read
//! from it: [`Parser::feed`] takes one message and its time, updates
//! [`FightState`], and returns what changed as [`Update`]s.
//!
//! # What is confirmed and what is our reading
//!
//! The formats come from docs/wiki/Live-capture-plan.md, the sample
//! messages in `tests/probe.rs`, and a 23-minute daily run saved with
//! launcher 2.2.0 (December 2026). That run confirmed:
//!
//! - aura entries in `ct`'s `a`: `cmd` `aura+` / `aura-` (and `aura++` /
//!   `aura--` for a monster's own buffs), `auras[]` with `nam`, `dur` in
//!   seconds and `stk` for stacks when adding, one `aura` with `nam` when
//!   removing; a standalone `aura-` message has the same shape;
//! - `mtls` with the monster's number in `id` and its HP in `o.intHP`, a
//!   reset only when it comes with `o.intState`;
//! - `playerDeath` with the dead player's character ID in `did` and the
//!   killer in `entType` plus `monPad` (a monster's number) or `kid`;
//! - `umsg` with its text in `s`, and monster lines in `anims[].msg`;
//! - `event` with `args.zoneSet`;
//! - skill slots in the player's own `gar` messages, which match the
//!   `actRef` of their results (`aa`, `a1` to `a4`, `i1` for a potion);
//! - hit results: the player's own in `ct`'s `sarsa`, everyone's in `sara`.
//!
//! Still our reading, with tests named `inferred_*`: which monster is the
//! boss when the caller doesn't say, that `aura++` / `aura--` work like
//! `aura+` / `aura-`, and that a `sara` result with `typ: "d"` is a
//! damage- or heal-over-time tick.
//!
//! Read but not used yet: `aura+p` (a class's passive auras), `aura*`,
//! `clearAuras` and `auSnap` (a list of a player's auras when they come
//! into view), whose fields the run didn't make clear.

use crate::session::Direction;
use battlebook_core::timeline::{Event, Target, TimedEvent, Timeline};
use battlebook_core::ultras::Ultra;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

/// The aura a taunt puts on the boss. Confirmed: 86 taunts by 8 players in
/// one run, and 6 in a daily run, 6 seconds each, always cast by a player.
///
/// A taunt is read from the aura alone: whoever is in its `cInf` holds the
/// taunt, whether a class skill or a Scroll of Enrage put it there. The
/// parser keeps no list of taunting classes, because which classes taunt
/// changes between game updates.
pub const TAUNT_AURA: &str = "Focus";

/// What the caller knows about the fight before it starts, usually from the
/// Ultra's card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FightConfig {
    /// The boss's number in the room, as in `m:1`. When `None`, the boss is
    /// the monster with the most HP seen so far (our reading; rooms with
    /// crystals or adds may need it set).
    pub boss: Option<String>,
    /// The boss's full HP, usually the card's `hp`. When `None`, the most HP
    /// the boss has had in this fight.
    pub boss_max_hp: Option<u64>,
    /// Boss HP at or below which phase 2, phase 3 and so on start, highest
    /// first. Empty for a one-phase fight. A heal never takes the phase back.
    pub phase_starts: Vec<u64>,
}

impl FightConfig {
    /// What the Ultra's card says: its full HP and the HP each later phase
    /// starts at.
    pub fn for_card(card: &Ultra) -> Self {
        Self {
            boss: None,
            boss_max_hp: card.hp,
            phase_starts: card.phase_starts(),
        }
    }
}

/// One aura on the boss or a player.
#[derive(Debug, Clone, PartialEq)]
pub struct AuraState {
    /// How many stacks it has: the message's `stk` when it gives one, else
    /// how many times it has been applied since it was last removed.
    pub stacks: u32,
    /// Fight time of the latest `aura+`.
    pub since: f64,
    /// Seconds, when the message gave one.
    pub duration: Option<f64>,
    /// The message's `icon`: the game's icon symbols, such as
    /// `i,i,i,i,i,LoO1`.
    pub icon: Option<String>,
}

/// What the parser knows about one player.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerState {
    pub hp: Option<u64>,
    /// `intHPMax` from the latest `uotls`, or the highest `intHP` since.
    pub max_hp: Option<u64>,
    /// Mana and skill points from `ct`, with their most seen.
    pub mp: Option<u64>,
    pub max_mp: Option<u64>,
    pub sp: Option<u64>,
    pub max_sp: Option<u64>,
    pub alive: bool,
    /// The latest position from `uotls`.
    pub position: Option<(f64, f64)>,
    /// Fight time of the latest death, so the same death from HP and from
    /// `playerDeath` counts once.
    pub died_at: Option<f64>,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            hp: None,
            max_hp: None,
            mp: None,
            max_mp: None,
            sp: None,
            max_sp: None,
            alive: true,
            position: None,
            died_at: None,
        }
    }
}

/// Who holds the taunt now.
#[derive(Debug, Clone, PartialEq)]
pub struct TauntState {
    pub by: String,
    /// Fight time the taunt landed.
    pub at: f64,
    pub duration: Option<f64>,
}

/// Something the fight showed at a moment, kept for display.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// Fight time.
    pub at: f64,
    pub text: String,
}

/// A skill the player used, from their own outgoing `gar` message. Our
/// reading of the fields; see the module docs.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillUse {
    /// Fight time.
    pub at: f64,
    /// The skill's slot as sent: `aa` for the auto attack, `a1` to `a4` for
    /// skills 1 to 4, `i1` for the potion (our reading).
    pub slot: String,
    /// Targets as sent, such as `m:1` or `p:198090`.
    pub targets: Vec<String>,
}

/// Who did something, or had it done to them, as a message names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// A monster by its number in the room, as in `m:1`.
    Monster(String),
    /// A player by name, or `p:<entity ID>` when the name isn't known yet.
    Player(String),
}

/// What one hit did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitKind {
    Hit,
    Crit,
    Miss,
    Dodge,
    /// A skill that did no damage, like a self-buff or a potion (`none`).
    NoDamage,
    /// A damage- or heal-over-time tick (`typ: "d"`; our reading).
    Tick,
    /// A kind the parser doesn't know, as sent.
    Other(String),
}

/// One result of an attack or skill, from `ct`: the player's own in
/// `sarsa`, everyone's results the server sends in `sara`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Fight time.
    pub at: f64,
    pub by: Actor,
    pub target: Actor,
    pub kind: HitKind,
    /// HP taken off the target. Negative is a heal.
    pub amount: i64,
    /// The skill's slot (`aa`, `a1` to `a4`, `i1`), for the player's own
    /// results only.
    pub skill: Option<String>,
}

/// The fight as the parser sees it right now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FightState {
    /// The boss's number in the room, once known.
    pub boss: Option<String>,
    pub boss_hp: Option<u64>,
    pub boss_max_hp: Option<u64>,
    /// Counts from 1, as on the Ultra cards. 0 until the boss's HP is seen.
    pub phase: u32,
    /// Every monster's HP by its number in the room.
    pub monsters: BTreeMap<String, u64>,
    /// Players by name (or `p:<entity ID>` when the name isn't known yet).
    pub players: BTreeMap<String, PlayerState>,
    pub boss_auras: BTreeMap<String, AuraState>,
    pub player_auras: BTreeMap<String, BTreeMap<String, AuraState>>,
    pub taunt: Option<TauntState>,
    /// The room's zone from `zoneSet` (Queen Iona's `"A"`), `None` when off.
    pub zone: Option<String>,
    /// The latest boss line, from `umsg` or a monster's `anims[].msg`.
    pub boss_line: Option<Seen>,
    /// The latest animation the boss played, from `anims` in `ct`.
    pub boss_anim: Option<Seen>,
    /// Damage each player has done to the boss, from hits and ticks.
    pub boss_damage: BTreeMap<String, u64>,
    /// Commands the parser doesn't read, with how often each came.
    pub unread: BTreeMap<String, u32>,
    /// Aura entries that named no aura the parser could read.
    pub unnamed_auras: u32,
    /// The map the player last joined, from `moveToArea`'s `strMapName`
    /// (such as `ultradarkon`, an Ultra card's `join`).
    pub map: Option<String>,
    /// The class each player has on, by name.
    pub classes: BTreeMap<String, String>,
    /// Your own player name, from the `tfer` your client sends to join a
    /// map. `None` until the first join while recording.
    pub me: Option<String>,
}

/// What one message changed.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// A timeline event, ready for the overlay or the recorder.
    Event(TimedEvent),
    /// A skill the player used (for the rotation helper).
    Skill(SkillUse),
    /// A hit, miss or tick (for damage numbers and the rotation helper).
    Hit(Hit),
}

/// A player's most HP, mana and skill points, where known.
#[derive(Debug, Clone, Copy)]
struct Most {
    hp: Option<u64>,
    mp: Option<u64>,
    sp: Option<u64>,
}

/// Reads game messages one at a time and keeps the fight state.
#[derive(Debug, Default)]
pub struct Parser {
    config: FightConfig,
    state: FightState,
    /// Entity ID to player name, from `who`, `uotls`, `initUserData` and
    /// `exitArea`.
    names: HashMap<String, String>,
    /// Character ID (`ID` in the `who` list and in `uotls`) to player name, for
    /// `playerDeath`.
    char_names: HashMap<String, String>,
    /// `playerDeath`s whose character ID has no name yet, with their probe
    /// time, waiting for the HP 0 that names them.
    unnamed_deaths: Vec<(String, f64)>,
    /// Players' most HP, mana and skill points on the maps before this one,
    /// by lowercase name. The server doesn't always send them again after a
    /// join.
    earlier_most: HashMap<String, Most>,
    /// The most HP each monster has had.
    peaks: HashMap<String, u64>,
    /// Probe time of the fight's first moment.
    start: Option<f64>,
    last_at: f64,
    events: Vec<TimedEvent>,
    /// The command of the last message fed, when the parser didn't read it.
    last_unread: Option<String>,
}

impl Parser {
    pub fn new(config: FightConfig) -> Self {
        let mut state = FightState::default();
        state.boss.clone_from(&config.boss);
        state.boss_max_hp = config.boss_max_hp;
        Self {
            config,
            state,
            ..Self::default()
        }
    }

    /// A fresh parser for the next map, which still knows players' most HP,
    /// mana and skill points.
    pub fn for_next_map(&self, config: FightConfig) -> Self {
        let mut earlier_most = self.earlier_most.clone();
        for (name, p) in &self.state.players {
            let most = Most {
                hp: p.max_hp,
                mp: p.max_mp,
                sp: p.max_sp,
            };
            earlier_most.insert(name.to_lowercase(), most);
        }
        let mut next = Self {
            earlier_most,
            ..Self::new(config)
        };
        next.state.classes.clone_from(&self.state.classes);
        next
    }

    /// Starts the fight clock at `at` (probe seconds). Without this, it
    /// starts at the first combat tick.
    pub fn start_at(&mut self, at: f64) {
        self.start = Some(at);
    }

    pub fn state(&self) -> &FightState {
        &self.state
    }

    /// Every event so far, in time order.
    pub fn events(&self) -> &[TimedEvent] {
        &self.events
    }

    /// The events so far as a timeline for the Ultra with this card id.
    pub fn timeline(&self, ultra: &str) -> Timeline {
        Timeline {
            ultra: ultra.to_string(),
            events: self.events.clone(),
        }
    }

    /// Reads one message the server sent (`In`) or the player sent (`Out`),
    /// with its time in probe seconds. Messages it doesn't read change
    /// nothing but a count in [`FightState::unread`].
    pub fn feed(&mut self, at: f64, direction: Direction, text: &str) -> Vec<Update> {
        let mut out = Vec::new();
        self.last_unread = None;
        self.flush_unnamed_deaths(at, &mut out);
        // Large updates, such as a busy combat turn, arrive compressed.
        let opened = crate::encoded::unwrap(text);
        let text = opened.as_deref().unwrap_or(text);
        match decode(text) {
            Some(Decoded::Json(cmd, body)) => self.json(at, &cmd, &body, &mut out),
            Some(Decoded::Xt(cmd, args)) => self.xt(at, direction, &cmd, &args, &mut out),
            None => {}
        }
        out
    }

    fn json(&mut self, at: f64, cmd: &str, body: &Map<String, Value>, out: &mut Vec<Update>) {
        match cmd {
            "ct" => {
                if self.start.is_none() {
                    self.start = Some(at);
                }
                self.combat_tick(at, body, out);
            }
            "mtls" => self.monster_state(at, body, out),
            "event" => self.room_event(at, body, out),
            "umsg" => {
                if let Some(text) = longest_text(body) {
                    self.boss_says(at, text, out);
                }
            }
            "updateClass" => {
                if let (Some(id), Some(class)) = (
                    body.get("uid").and_then(id_text),
                    body.get("sClassName").and_then(Value::as_str),
                ) {
                    let player = self.player(&id);
                    self.learn_class(at, &player, class, out);
                }
            }
            "playerDeath" => self.player_death(at, body, out),
            // A class's passive auras, sent on equip; not fight state.
            "aura+p" => {}
            // The same result comes in the next `ct`'s `sarsa`.
            "sars" => {}
            "aura+" | "aura++" | "aura-" | "aura--" => {
                self.aura_entry(at, &Value::Object(body.clone()), out);
            }
            "moveToArea" => {
                self.state.map = body
                    .get("strMapName")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.learn_room(body);
            }
            "who" => self.learn_who(at, body, out),
            "uotls" => {
                self.learn_uotls(body);
                self.respawned(at, body, out);
            }
            "initUserData" => self.learn_user_data(at, body, out),
            "initUserDatas" => {
                for user in body
                    .get("a")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(user) = user.as_object() {
                        self.learn_user_data(at, user, out);
                    }
                }
            }
            other => self.unread(other),
        }
    }

    fn xt(
        &mut self,
        at: f64,
        direction: Direction,
        cmd: &str,
        args: &[&str],
        out: &mut Vec<Update>,
    ) {
        match (direction, cmd) {
            // %xt%uotls%-1%<name>%tx:239,ty:327,sp:8,strFrame:Enter%
            (Direction::In, "uotls") => {
                if let (Some(name), Some(fields)) = (args.get(1), args.get(2)) {
                    self.moved(at, name, fields, out);
                }
            }
            // %xt%exitArea%-1%<entity ID>%<name>%
            (Direction::In, "exitArea") => {
                if let (Some(id), Some(name)) = (args.get(1), args.get(2)) {
                    self.learn(id.to_string(), name);
                }
            }
            (_, "umsg") => {
                if let Some(text) = args.iter().skip(1).rev().find(|a| !a.is_empty()) {
                    self.boss_says(at, text.to_string(), out);
                }
            }
            // %xt%zm%cmd%1%tfer%<your name>%<map>%: you joining a map.
            (Direction::Out, "cmd") if args.get(1) == Some(&"tfer") => {
                if let Some(name) = args.get(2).filter(|n| !n.is_empty()) {
                    self.state.me = Some(name.to_string());
                }
            }
            // %xt%zm%gar%1%0%a1>p:198090,a1>p:198180%wvz%
            (Direction::Out, "gar") => {
                if let Some(skill) = args.get(2).and_then(|a| self.skill_use(at, a)) {
                    let key = skill_key(&skill.slot);
                    out.push(Update::Skill(skill));
                    // The auto attack goes out all fight and says nothing.
                    if let Some(key) = key.filter(|k| *k > 1)
                        && self.start.is_some()
                    {
                        self.emit(at, Event::Pressed { key }, out);
                    }
                }
            }
            (_, other) => self.unread(other),
        }
    }

    /// The command of the last message fed, if the parser didn't read it.
    pub fn last_unread(&self) -> Option<&str> {
        self.last_unread.as_deref()
    }

    fn unread(&mut self, cmd: &str) {
        self.last_unread = Some(cmd.to_string());
        *self.state.unread.entry(cmd.to_string()).or_default() += 1;
    }

    /// Fight seconds for a probe time, never going backwards.
    fn time(&mut self, at: f64) -> f64 {
        let since = (at - self.start.unwrap_or(at)).max(0.0);
        self.last_at = self.last_at.max(since);
        self.last_at
    }

    fn emit(&mut self, at: f64, event: Event, out: &mut Vec<Update>) {
        if self.start.is_none() {
            self.start = Some(at);
        }
        let timed = TimedEvent {
            at: self.time(at),
            event,
        };
        self.events.push(timed.clone());
        out.push(Update::Event(timed));
    }

    fn learn(&mut self, id: String, name: &str) {
        if name.is_empty() {
            return;
        }
        // A player seen by ID before their name is moved over to the name.
        let placeholder = format!("p:{id}");
        if let Some(player) = self.state.players.remove(&placeholder) {
            self.state.players.entry(name.to_string()).or_insert(player);
        }
        if let Some(auras) = self.state.player_auras.remove(&placeholder) {
            self.state
                .player_auras
                .entry(name.to_string())
                .or_insert(auras);
        }
        self.names.insert(id, name.to_string());
    }

    /// A line from the boss or the room.
    fn boss_says(&mut self, at: f64, text: String, out: &mut Vec<Update>) {
        self.state.boss_line = Some(Seen {
            at: self.time(at),
            text: text.clone(),
        });
        if self.start.is_some() {
            self.emit(at, Event::Line { text }, out);
        }
    }

    /// The class a player has on, from `who`, `initUserData(s)` and
    /// `updateClass`. Before the fight it doesn't start the clock.
    fn learn_class(&mut self, at: f64, player: &str, class: &str, out: &mut Vec<Update>) {
        if class.is_empty() || self.state.classes.get(player).is_some_and(|c| c == class) {
            return;
        }
        self.state
            .classes
            .insert(player.to_string(), class.to_string());
        if self.start.is_some() {
            self.emit(
                at,
                Event::Class {
                    player: player.to_string(),
                    class: class.to_string(),
                },
                out,
            );
        }
    }

    /// The `who` list: `users` keyed by entity ID, each with `sName`, the
    /// class in `sClass` and the character ID in `ID`.
    fn learn_who(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        let Some(users) = body.get("users").and_then(Value::as_object) else {
            return;
        };
        for (id, user) in users {
            if let Some(name) = user.get("sName").and_then(Value::as_str) {
                self.learn(id.clone(), name);
                if let Some(char_id) = user.get("ID").and_then(id_text) {
                    self.char_names.insert(char_id, name.to_string());
                }
                if let Some(class) = user.get("sClass").and_then(Value::as_str) {
                    self.learn_class(at, name, class, out);
                }
            }
        }
    }

    /// `moveToArea`'s `uoBranch`: everyone already in the room, each with
    /// `entID` and `uoName`. Rooms joined without a `who` list name players
    /// only here and in `initUserDatas`.
    fn learn_room(&mut self, body: &Map<String, Value>) {
        let Some(users) = body.get("uoBranch").and_then(Value::as_array) else {
            return;
        };
        for user in users {
            let name = user
                .get("uoName")
                .or_else(|| user.get("strUsername"))
                .and_then(Value::as_str);
            if let (Some(id), Some(name)) = (user.get("entID").and_then(id_text), name) {
                self.learn(id, name);
            }
        }
    }

    /// One `initUserData`, or one entry of `initUserDatas`: `uid` (entity
    /// ID) with `data.strUsername`, `data.strClassName` and, for a player who
    /// just joined, `data.CharID`.
    fn learn_user_data(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        let data = body.get("data");
        let Some(name) = data
            .and_then(|d| d.get("strUsername"))
            .and_then(Value::as_str)
        else {
            return;
        };
        if let Some(id) = body.get("uid").and_then(id_text) {
            self.learn(id, name);
        }
        if let Some(char_id) = data.and_then(|d| d.get("CharID")).and_then(id_text) {
            self.char_names.insert(char_id, name.to_string());
        }
        if let Some(class) = data
            .and_then(|d| d.get("strClassName"))
            .and_then(Value::as_str)
        {
            self.learn_class(at, name, class, out);
        }
    }

    /// JSON `uotls`: `unm`, with `o.entID` and `o.uoName`.
    fn learn_uotls(&mut self, body: &Map<String, Value>) {
        let inner = body.get("o");
        let id = inner.and_then(|o| o.get("entID")).and_then(id_text);
        let name = body
            .get("unm")
            .or_else(|| inner.and_then(|o| o.get("uoName")))
            .and_then(Value::as_str);
        let Some(name) = name else {
            return;
        };
        if let Some(id) = id {
            self.learn(id, name);
        }
        // A player who joins after the `who` list only comes with their
        // character ID here, and `playerDeath` names them by it.
        if let Some(char_id) = inner.and_then(|o| o.get("ID")).and_then(id_text) {
            self.char_names.insert(char_id, name.to_string());
        }
        let player = self.player_state(name);
        let most = |key: &str| inner.and_then(|o| o.get(key)).and_then(Value::as_u64);
        // These replace what was known, since a class or gear change can lower
        // them.
        if let Some(max) = most("intHPMax") {
            player.max_hp = Some(max.max(player.hp.unwrap_or(0)));
        }
        if let Some(max) = most("intMPMax") {
            player.max_mp = Some(max.max(player.mp.unwrap_or(0)));
        }
        if let Some(max) = most("intSPMax") {
            player.max_sp = Some(max.max(player.sp.unwrap_or(0)));
        }
    }

    /// A player's state. One new to this map starts with the most HP, mana
    /// and skill points known from the maps before.
    fn player_state(&mut self, name: &str) -> &mut PlayerState {
        let earlier = &self.earlier_most;
        self.state
            .players
            .entry(name.to_string())
            .or_insert_with(|| match earlier.get(&name.to_lowercase()) {
                Some(most) => PlayerState {
                    max_hp: most.hp,
                    max_mp: most.mp,
                    max_sp: most.sp,
                    ..PlayerState::default()
                },
                None => PlayerState::default(),
            })
    }

    /// A player by entity ID: their name when known, else `p:<ID>`.
    fn player(&self, id: &str) -> String {
        self.names
            .get(id)
            .cloned()
            .unwrap_or_else(|| format!("p:{id}"))
    }

    fn boss_is(&mut self, monster: &str) -> bool {
        if self.state.boss.is_none() {
            self.state.boss = Some(monster.to_string());
        }
        self.state.boss.as_deref() == Some(monster)
    }

    /// `ct`: monster HP under `m`, player HP under `p`, auras under `a`,
    /// animations and monster lines under `anims`, hits under `sarsa` and
    /// `sara`.
    fn combat_tick(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        if let Some(monsters) = body.get("m").and_then(Value::as_object) {
            for (number, monster) in monsters {
                if let Some(hp) = monster.get("intHP").and_then(Value::as_u64) {
                    self.record_monster(number, hp);
                }
            }
            self.update_boss(at, out);
            // In a room with more than one, each by its number.
            let several = self.peaks.len() > 1;
            for (number, monster) in monsters {
                if several && let Some(hp) = monster.get("intHP").and_then(Value::as_u64) {
                    self.emit(
                        at,
                        Event::MonsterHp {
                            monster: number.clone(),
                            hp,
                        },
                        out,
                    );
                }
            }
        }
        if let Some(players) = body.get("p").and_then(Value::as_object) {
            for (name, player) in players {
                if let Some(hp) = player.get("intHP").and_then(Value::as_u64) {
                    self.player_hp(at, name, hp, out);
                }
                let state = self.player_state(name);
                if let Some(mp) = player.get("intMP").and_then(Value::as_u64) {
                    state.mp = Some(mp);
                    state.max_mp = Some(state.max_mp.unwrap_or(0).max(mp));
                }
                if let Some(sp) = player.get("intSP").and_then(Value::as_u64) {
                    state.sp = Some(sp);
                    state.max_sp = Some(state.max_sp.unwrap_or(0).max(sp));
                }
            }
        }
        if let Some(entries) = body.get("a").and_then(Value::as_array) {
            for entry in entries {
                self.aura_entry(at, entry, out);
            }
        }
        if let Some(anims) = body.get("anims").and_then(Value::as_array) {
            self.actions(at, anims, out);
            for anim in anims {
                let by_boss = anim
                    .get("cInf")
                    .and_then(Value::as_str)
                    .and_then(|c| c.strip_prefix("m:"))
                    .is_some_and(|m| self.state.boss.as_deref() == Some(m));
                if let (true, Some(name)) = (by_boss, anim.get("animStr").and_then(Value::as_str)) {
                    self.state.boss_anim = Some(Seen {
                        at: self.time(at),
                        text: name.to_string(),
                    });
                }
                let by_monster = anim
                    .get("cInf")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.starts_with("m:"));
                if let (true, Some(text)) = (by_monster, anim.get("msg").and_then(Value::as_str)) {
                    // An attack on the whole party carries the line once for
                    // each player it hits.
                    let now = self.time(at);
                    let again = self
                        .state
                        .boss_line
                        .as_ref()
                        .is_some_and(|l| l.at == now && l.text == text);
                    if !again {
                        self.boss_says(at, text.to_string(), out);
                    }
                }
            }
        }
        // The player's own results: `cInf` and a list of `a`, each with
        // `type`, `hp`, `actRef` and `tInf`.
        if let Some(results) = body.get("sarsa").and_then(Value::as_array) {
            for result in results {
                let by = result.get("cInf").and_then(Value::as_str).unwrap_or("");
                for one in result
                    .get("a")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let kind = hit_kind(one.get("type").and_then(Value::as_str), None);
                    let skill = one
                        .get("actRef")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    self.hit(at, by, one, kind, skill, out);
                }
            }
        }
        // Everyone's results: `actionResult` with `cInf`, `tInf`, `hp` and
        // `type`, or `typ: "d"` for a tick.
        if let Some(results) = body.get("sara").and_then(Value::as_array) {
            for result in results {
                let Some(one) = result.get("actionResult") else {
                    continue;
                };
                let kind = hit_kind(
                    one.get("type").and_then(Value::as_str),
                    one.get("typ").and_then(Value::as_str),
                );
                let by = one.get("cInf").and_then(Value::as_str).unwrap_or("");
                self.hit(at, by, one, kind, None, out);
            }
        }
    }

    /// Monsters' moves in one message's `anims`: one entry per target, so
    /// the entries of one monster's move are put together.
    fn actions(&mut self, at: f64, anims: &[Value], out: &mut Vec<Update>) {
        let mut moves: Vec<(String, String, Vec<String>)> = Vec::new();
        for anim in anims {
            let text = |key: &str| anim.get(key).and_then(Value::as_str);
            let Some(monster) = text("cInf").and_then(|c| c.strip_prefix("m:")) else {
                continue;
            };
            let name = text("animStr").unwrap_or("");
            let on = text("tInf")
                .and_then(|t| t.strip_prefix("p:"))
                .map(|id| self.player(id));
            match moves.iter_mut().find(|(m, a, _)| m == monster && a == name) {
                Some((_, _, targets)) => targets.extend(on),
                None => moves.push((
                    monster.to_string(),
                    name.to_string(),
                    on.into_iter().collect(),
                )),
            }
        }
        for (monster, anim, on) in moves {
            self.emit(at, Event::Action { monster, anim, on }, out);
        }
    }

    fn actor(&self, inf: &str) -> Option<Actor> {
        if let Some(number) = inf.strip_prefix("m:") {
            Some(Actor::Monster(number.to_string()))
        } else {
            inf.strip_prefix("p:")
                .map(|id| Actor::Player(self.player(id)))
        }
    }

    fn hit(
        &mut self,
        at: f64,
        by: &str,
        result: &Value,
        kind: HitKind,
        skill: Option<String>,
        out: &mut Vec<Update>,
    ) {
        let target = result.get("tInf").and_then(Value::as_str).unwrap_or("");
        let (Some(by), Some(target)) = (self.actor(by), self.actor(target)) else {
            return;
        };
        let amount = result.get("hp").and_then(Value::as_i64).unwrap_or(0);
        if let (Actor::Player(name), Actor::Monster(number)) = (&by, &target)
            && amount > 0
            && self.state.boss.as_deref() == Some(number.as_str())
        {
            *self.state.boss_damage.entry(name.clone()).or_default() += amount as u64;
        }
        let at = self.time(at);
        out.push(Update::Hit(Hit {
            at,
            by,
            target,
            kind,
            amount,
            skill,
        }));
    }

    /// Records a monster's HP. Call [`Self::update_boss`] after the tick's
    /// monsters are all in, so the boss is picked from all of them.
    fn record_monster(&mut self, number: &str, hp: u64) {
        self.state.monsters.insert(number.to_string(), hp);
        let peak = self.peaks.entry(number.to_string()).or_insert(hp);
        *peak = (*peak).max(hp);
    }

    /// Picks the boss when the caller didn't, and turns a change in its HP
    /// into `BossHp` and, past a card threshold, `PhaseChanged`.
    fn update_boss(&mut self, at: f64, out: &mut Vec<Update>) {
        if self.config.boss.is_none() {
            // Our reading: the boss is the monster with the most HP.
            self.state.boss = self
                .peaks
                .iter()
                .max_by_key(|(n, hp)| (**hp, std::cmp::Reverse((*n).clone())))
                .map(|(n, _)| n.clone());
        }
        let Some(number) = self.state.boss.clone() else {
            return;
        };
        let Some(hp) = self.state.monsters.get(&number).copied() else {
            return;
        };
        if self.state.boss_hp == Some(hp) {
            return;
        }
        let max_hp = self
            .config
            .boss_max_hp
            .unwrap_or_else(|| self.peaks.get(&number).copied().unwrap_or(hp));
        self.state.boss_hp = Some(hp);
        self.state.boss_max_hp = Some(max_hp);
        self.emit(at, Event::BossHp { hp, max_hp }, out);
        let phase = 1 + self
            .config
            .phase_starts
            .iter()
            .filter(|start| hp <= **start)
            .count() as u32;
        if self.state.phase == 0 {
            self.state.phase = phase;
            if phase > 1 {
                self.emit(at, Event::PhaseChanged { phase }, out);
            }
        } else if phase > self.state.phase {
            self.state.phase = phase;
            self.emit(at, Event::PhaseChanged { phase }, out);
        }
    }

    /// A dead player's `uotls` with HP again: they respawned. The next `ct`
    /// may not come until someone is hit.
    fn respawned(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        let Some(name) = body.get("unm").and_then(Value::as_str) else {
            return;
        };
        let hp = body
            .get("o")
            .and_then(|o| o.get("intHP"))
            .and_then(Value::as_u64);
        if let Some(hp) = hp.filter(|hp| *hp > 0)
            && self.state.players.get(name).is_some_and(|p| !p.alive)
        {
            self.player_hp(at, name, hp, out);
        }
    }

    fn player_hp(&mut self, at: f64, name: &str, hp: u64, out: &mut Vec<Update>) {
        if hp == 0 {
            self.name_unnamed_death(at, name);
        }
        let now = self.time(at);
        let player = self.player_state(name);
        player.hp = Some(hp);
        player.max_hp = Some(player.max_hp.unwrap_or(0).max(hp));
        if hp > 0 {
            player.alive = true;
        } else if player.alive {
            player.alive = false;
            player.died_at = Some(now);
            self.emit(
                at,
                Event::Death {
                    player: name.to_string(),
                },
                out,
            );
        }
    }

    /// One entry of `a` in `ct`, or a standalone aura message: `cmd` is
    /// `aura+` or `aura-` (`aura++` / `aura--` for a monster's own buffs; our
    /// reading is that they work the same), `tInf` is who it's on (`m:N` or
    /// `p:<entity ID>`), `cInf` who cast it.
    fn aura_entry(&mut self, at: f64, entry: &Value, out: &mut Vec<Update>) {
        let on = match entry.get("cmd").and_then(Value::as_str) {
            Some("aura+" | "aura++") => true,
            Some("aura-" | "aura--") => false,
            _ => return,
        };
        let Some(target) = entry.get("tInf").and_then(Value::as_str) else {
            return;
        };
        let target = if let Some(monster) = target.strip_prefix("m:") {
            if !self.boss_is(monster) {
                if on {
                    self.other_taunt(at, monster, entry, out);
                }
                return;
            }
            Target::Boss
        } else if let Some(id) = target.strip_prefix("p:") {
            Target::Player(self.player(id))
        } else {
            return;
        };
        let cast_by = entry.get("cInf").and_then(Value::as_str);
        let caster = cast_by
            .and_then(|c| c.strip_prefix("p:"))
            .map(|id| self.player(id));
        let from_monster = cast_by.is_some_and(|c| c.starts_with("m:"));
        let auras = aura_names(entry);
        if auras.is_empty() {
            self.state.unnamed_auras += 1;
            return;
        }
        for AuraEntry {
            name,
            duration,
            stacks,
            icon,
        } in auras
        {
            if on {
                let aura = NewAura {
                    name: &name,
                    duration,
                    stacks,
                    icon,
                    caster: caster.as_deref(),
                    from_monster,
                };
                self.aura_on(at, &target, aura, out);
            } else {
                self.aura_off(at, &target, &name, out);
            }
        }
    }

    /// A taunt on another monster than the boss, such as a Grace Crystal.
    fn other_taunt(&mut self, at: f64, monster: &str, entry: &Value, out: &mut Vec<Update>) {
        let by = entry
            .get("cInf")
            .and_then(Value::as_str)
            .and_then(|c| c.strip_prefix("p:"))
            .map(|id| self.player(id));
        let focus = aura_names(entry).into_iter().find(|a| a.name == TAUNT_AURA);
        if let (Some(by), Some(focus)) = (by, focus) {
            self.emit(
                at,
                Event::MonsterTaunt {
                    monster: monster.to_string(),
                    by,
                    duration: focus.duration,
                },
                out,
            );
        }
    }

    fn aura_on(&mut self, at: f64, target: &Target, new: NewAura<'_>, out: &mut Vec<Update>) {
        let NewAura {
            name,
            duration,
            stacks,
            icon,
            caster,
            from_monster,
        } = new;
        let now = self.time(at);
        let auras = self.auras_mut(target);
        let aura = auras.entry(name.to_string()).or_insert(AuraState {
            stacks: 0,
            since: now,
            duration,
            icon: None,
        });
        if icon.is_some() {
            aura.icon = icon;
        }
        aura.stacks = stacks.unwrap_or(aura.stacks + 1);
        aura.since = now;
        aura.duration = duration;
        self.emit(
            at,
            Event::AuraOn {
                target: target.clone(),
                name: name.to_string(),
                duration,
                from_monster,
            },
            out,
        );
        if *target == Target::Boss
            && name == TAUNT_AURA
            && let Some(by) = caster
        {
            self.state.taunt = Some(TauntState {
                by: by.to_string(),
                at: now,
                duration,
            });
            self.emit(at, Event::Taunt { by: by.to_string() }, out);
        }
    }

    fn aura_off(&mut self, at: f64, target: &Target, name: &str, out: &mut Vec<Update>) {
        if self.auras_mut(target).remove(name).is_none() {
            return;
        }
        if *target == Target::Boss && name == TAUNT_AURA {
            self.state.taunt = None;
        }
        self.emit(
            at,
            Event::AuraOff {
                target: target.clone(),
                name: name.to_string(),
            },
            out,
        );
    }

    fn auras_mut(&mut self, target: &Target) -> &mut BTreeMap<String, AuraState> {
        match target {
            Target::Boss => &mut self.state.boss_auras,
            Target::Player(name) => self.state.player_auras.entry(name.clone()).or_default(),
        }
    }

    /// `mtls` gives a monster's number in `id`. With `intState` in `o` it's a
    /// reset after a wipe or a respawn, with the HP it's back to when that
    /// comes along; a boss reset starts the phases again and clears its
    /// auras. With `intHP` alone it's a change to its HP mid-fight, such as
    /// a heal or Darkon's second bar (781 of these in the December 2026
    /// recordings, none of them a reset).
    fn monster_state(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        let hp = find_key(body, "intHP").and_then(Value::as_u64);
        let reset = find_key(body, "intState").is_some();
        let number = body
            .get("id")
            .and_then(id_text)
            .or_else(|| self.state.boss.clone());
        let Some(number) = number else {
            return;
        };
        let is_boss = self.state.boss.as_deref() == Some(number.as_str());
        let full = if is_boss {
            self.config.boss_max_hp
        } else {
            None
        }
        .or_else(|| self.peaks.get(&number).copied());
        let hp = if reset { hp.or(full) } else { hp };
        if reset && self.start.is_some() {
            self.emit(
                at,
                Event::MonsterReset {
                    monster: number.clone(),
                },
                out,
            );
        }
        let Some(hp) = hp else {
            return;
        };
        self.record_monster(&number, hp);
        if !reset || !is_boss {
            self.update_boss(at, out);
            if self.start.is_some() && self.peaks.len() > 1 {
                self.emit(
                    at,
                    Event::MonsterHp {
                        monster: number,
                        hp,
                    },
                    out,
                );
            }
            return;
        }
        let names: Vec<String> = self.state.boss_auras.keys().cloned().collect();
        for name in names {
            self.aura_off(at, &Target::Boss, &name, out);
        }
        let before = self.state.phase;
        self.state.phase = 0;
        self.state.boss_hp = None;
        self.update_boss(at, out);
        if before > 1 && self.state.phase == 1 {
            self.emit(at, Event::PhaseChanged { phase: 1 }, out);
        }
    }

    /// `event` with `zoneSet`: `"A"` turns Queen Iona's zone on, `""` turns
    /// it off. Room-wide; it doesn't say who stands where.
    fn room_event(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        if let Some(zone) = find_key(body, "zoneSet").and_then(Value::as_str) {
            let zone = zone.to_string();
            let now = (!zone.is_empty()).then(|| zone.clone());
            if self.state.zone != now {
                self.state.zone = now;
                if self.start.is_some() {
                    self.emit(at, Event::Zone { zone }, out);
                }
            }
        }
    }

    /// `playerDeath`: the dead player's character ID in `did` (the `who`
    /// list's `ID`), and the killer in `entType` with `monPad` (a monster's
    /// number) or `kid` (a player's character ID). `userID` doesn't match
    /// any player the run showed, so it isn't read. Players already in the
    /// room when you join come without their character ID, so an unknown
    /// one waits for the HP 0 that names it; with none, it shows as
    /// `id:<character ID>`.
    fn player_death(&mut self, at: f64, body: &Map<String, Value>, out: &mut Vec<Update>) {
        let Some(id) = body.get("did").and_then(id_text) else {
            return;
        };
        let Some(name) = self.char_names.get(&id).cloned() else {
            // The HP 0 may have come first.
            let now = self.time(at);
            let bound: Vec<&String> = self.char_names.values().collect();
            let mut just_died = self.state.players.iter().filter(|(name, p)| {
                p.died_at.is_some_and(|t| now - t < SAME_DEATH) && !bound.contains(name)
            });
            match (just_died.next(), just_died.next()) {
                (Some((name, _)), None) => {
                    let name = name.clone();
                    self.char_names.insert(id, name);
                }
                _ => self.unnamed_deaths.push((id, at)),
            }
            return;
        };
        self.death_by_id(at, name, out);
    }

    fn death_by_id(&mut self, at: f64, name: String, out: &mut Vec<Update>) {
        let now = self.time(at);
        let player = self.player_state(&name);
        // The same death may already have come as HP 0.
        if player.died_at.is_some_and(|t| now - t < SAME_DEATH) {
            return;
        }
        player.hp = Some(0);
        player.alive = false;
        player.died_at = Some(now);
        self.emit(at, Event::Death { player: name }, out);
    }

    /// A player's HP hit 0 close to an unnamed `playerDeath`: that death was
    /// theirs, and the HP 0 reports it. The character ID is only learned
    /// when one death is waiting, so two at once can't swap names.
    fn name_unnamed_death(&mut self, at: f64, name: &str) {
        if self.char_names.values().any(|n| n == name) {
            return;
        }
        let waiting = self.unnamed_deaths.len();
        let Some(i) = self
            .unnamed_deaths
            .iter()
            .position(|(_, t)| at - t < SAME_DEATH)
        else {
            return;
        };
        let (id, _) = self.unnamed_deaths.remove(i);
        if waiting == 1 {
            self.char_names.insert(id, name.to_string());
        }
    }

    /// Unnamed deaths that no HP 0 claimed in time, under their character
    /// ID.
    fn flush_unnamed_deaths(&mut self, at: f64, out: &mut Vec<Update>) {
        while let Some(i) = self
            .unnamed_deaths
            .iter()
            .position(|(_, t)| at - t >= SAME_DEATH)
        {
            let (id, died) = self.unnamed_deaths.remove(i);
            self.death_by_id(died, format!("id:{id}"), out);
        }
    }

    fn moved(&mut self, at: f64, name: &str, fields: &str, out: &mut Vec<Update>) {
        let mut x = None;
        let mut y = None;
        for pair in fields.split(',') {
            match pair.split_once(':') {
                Some(("tx", v)) => x = v.parse::<f64>().ok(),
                Some(("ty", v)) => y = v.parse::<f64>().ok(),
                _ => {}
            }
        }
        let (Some(x), Some(y)) = (x, y) else {
            return;
        };
        self.state
            .players
            .entry(name.to_string())
            .or_default()
            .position = Some((x, y));
        // Moves before the fight starts only update the state.
        if self.start.is_some() {
            self.emit(
                at,
                Event::Moved {
                    player: name.to_string(),
                    x,
                    y,
                },
                out,
            );
        }
    }

    /// `a1>p:198090,a1>p:198180`: one `slot>target` pair per target.
    fn skill_use(&mut self, at: f64, field: &str) -> Option<SkillUse> {
        let mut slot = None;
        let mut targets = Vec::new();
        for pair in field.split(',') {
            let (s, target) = pair.split_once('>')?;
            slot.get_or_insert_with(|| s.to_string());
            targets.push(target.to_string());
        }
        let at = self.time(at);
        Some(SkillUse {
            at,
            slot: slot?,
            targets,
        })
    }
}

/// A message's command and what it carries.
enum Decoded<'a> {
    /// `{"t":"xt","b":{"o":{"cmd":...}}}`: the command and `b.o`.
    Json(String, Map<String, Value>),
    /// `%xt%<cmd>%<room>%...%` from the server, or `%xt%zm%<cmd>%<room>%...%`
    /// from the player: the command and the fields after it, room first.
    Xt(String, Vec<&'a str>),
}

fn decode(text: &str) -> Option<Decoded<'_>> {
    let text = text.trim_end_matches('\0');
    if text.starts_with('{') {
        let value: Value = serde_json::from_str(text).ok()?;
        if value.get("t").and_then(Value::as_str) != Some("xt") {
            return None;
        }
        let body = value.get("b")?.get("o")?.as_object()?.clone();
        let cmd = body.get("cmd")?.as_str()?.to_string();
        return Some(Decoded::Json(cmd, body));
    }
    let rest = text.strip_prefix("%xt%")?;
    let mut fields: Vec<&str> = rest.split('%').collect();
    // A message ends with '%', which leaves one empty field.
    if fields.last() == Some(&"") {
        fields.pop();
    }
    if fields.first() == Some(&"zm") {
        fields.remove(0);
    }
    if fields.is_empty() {
        return None;
    }
    let cmd = fields.remove(0).to_string();
    Some(Decoded::Xt(cmd, fields))
}

/// An ID that may come as a number or a string.
fn id_text(value: &Value) -> Option<String> {
    match value {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// The first value under `key` anywhere in `body`.
fn find_key<'a>(body: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    if let Some(v) = body.get(key) {
        return Some(v);
    }
    body.values().find_map(|v| match v {
        Value::Object(map) => find_key(map, key),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_object)
            .find_map(|m| find_key(m, key)),
        _ => None,
    })
}

/// The longest text in a message other than its command: `s` in the JSON
/// `umsg`.
fn longest_text(body: &Map<String, Value>) -> Option<String> {
    body.iter()
        .filter(|(k, _)| k.as_str() != "cmd")
        .filter_map(|(_, v)| v.as_str())
        .max_by_key(|s| s.len())
        .map(str::to_string)
}

/// One aura as an aura entry gives it.
struct AuraEntry {
    name: String,
    duration: Option<f64>,
    stacks: Option<u32>,
    icon: Option<String>,
}

/// The auras in an aura entry: `auras` as a list or `aura` as one, each
/// with `nam`, and `dur` in seconds, `stk` and `icon` when added. Names are
/// trimmed; the game sends some with a trailing space.
fn aura_names(entry: &Value) -> Vec<AuraEntry> {
    let one = entry.get("aura").into_iter();
    let list = entry
        .get("auras")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    one.chain(list)
        .filter_map(|aura| {
            let name = aura.get("nam")?.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            let duration = aura.get("dur").and_then(|d| {
                d.as_f64()
                    .or_else(|| d.as_str().and_then(|s| s.parse().ok()))
            });
            let stacks = aura
                .get("stk")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            let icon = aura.get("icon").and_then(Value::as_str).map(str::to_string);
            Some(AuraEntry {
                name: name.to_string(),
                duration,
                stacks,
                icon,
            })
        })
        .collect()
}

/// An aura being added, as [`Parser::aura_on`] takes it.
struct NewAura<'a> {
    name: &'a str,
    duration: Option<f64>,
    stacks: Option<u32>,
    icon: Option<String>,
    caster: Option<&'a str>,
    from_monster: bool,
}

/// Seconds within which HP 0 and `playerDeath` for one player are one death.
const SAME_DEATH: f64 = 2.0;

/// The key on the skill bar for a slot as sent: the auto attack is 1, the
/// class's four skills are 2 to 5 and the potion is 6.
pub fn skill_key(slot: &str) -> Option<u8> {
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

/// A hit's kind from `type`, or from `typ` when there's no `type`.
fn hit_kind(kind: Option<&str>, typ: Option<&str>) -> HitKind {
    match (kind, typ) {
        (Some("hit"), _) => HitKind::Hit,
        (Some("crit"), _) => HitKind::Crit,
        (Some("miss"), _) => HitKind::Miss,
        (Some("dodge"), _) => HitKind::Dodge,
        (Some("none"), _) => HitKind::NoDamage,
        (Some(other), _) => HitKind::Other(other.to_string()),
        (None, Some("d")) => HitKind::Tick,
        (None, other) => HitKind::Other(other.unwrap_or_default().to_string()),
    }
}

/// One message line from a saved probe log.
#[derive(Debug, Clone, PartialEq)]
pub struct LogLine {
    /// Seconds since the probe's Start.
    pub at: f64,
    pub direction: Direction,
    pub text: String,
}

/// Reads the message lines of a probe log (as `report::render` writes them),
/// so a saved fight can be replayed through the parser. Marks and the
/// header are skipped.
pub fn read_probe_log(log: &str) -> Vec<LogLine> {
    log.lines()
        .skip_while(|line| !line.starts_with("Messages ("))
        .skip(1)
        .filter_map(|line| {
            let (at, rest) = line.trim_start().split_once("s  ")?;
            let at = at.parse::<f64>().ok()?;
            let (direction, text) = if let Some(text) = rest.strip_prefix("out  ") {
                (Direction::Out, text)
            } else {
                (Direction::In, rest.strip_prefix("in   ")?)
            };
            let text = text.strip_suffix("  [no message end]").unwrap_or(text);
            Some(LogLine {
                at,
                direction,
                text: text.to_string(),
            })
        })
        .collect()
}
