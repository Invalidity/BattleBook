//! The overlay's feed from the live module: game messages run through the
//! fight-state parser onto the board, either from a saved session log or
//! from a recording as it fills.
//!
//! When the player joins a map, the feed looks for the Ultra card whose
//! `join` names it and starts a fresh board from that card. On a map with no
//! card (town, a house) the board stays empty, so the widgets draw nothing.

use crate::fight_overlay::FightFeed;
use crate::helper_settings::SharedPlan;
use battlebook_core::UltraBook;
use battlebook_core::board::FightBoard;
use battlebook_core::timeline::{Event, Target};
use battlebook_core::ultras::Ultra;
use battlebook_live::fight::{AuraState, FightConfig, LogLine, Parser, Update};
use battlebook_live::recorder;
use battlebook_live::session::Session;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Seconds of a saved log shown before the fight's first event, so a replay
/// doesn't open on minutes of town and loading.
pub const LEAD_IN: f64 = 2.0;

/// The recording a live feed reads. The Live Mode panel sets it on
/// Start and clears it on Stop; the feed starts a fresh board each time it
/// changes.
#[derive(Clone, Default)]
pub struct LiveSource(Rc<RefCell<Option<Arc<Mutex<Session>>>>>);

impl LiveSource {
    pub fn set(&self, session: Option<Arc<Mutex<Session>>>) {
        *self.0.borrow_mut() = session;
    }

    fn get(&self) -> Option<Arc<Mutex<Session>>> {
        self.0.borrow().clone()
    }
}

/// Runs game messages through the parser and hands its events to the board.
pub struct ParsedFeed {
    book: UltraBook,
    /// A saved log's lines; empty for a live feed.
    lines: Vec<LogLine>,
    live: Option<LiveSource>,
    /// The recording being read, to notice when the source changes.
    reading: Option<Arc<Mutex<Session>>>,
    parser: Parser,
    /// How far into `lines` or the recording's messages the feed has read.
    next: usize,
    /// Log time the feed's clock starts at.
    start: f64,
    /// Log time of the parser's fight time 0, once its first event comes.
    fight_start: Option<f64>,
    /// The map last joined, from the parser.
    map: Option<String>,
    /// False on a map with no Ultra card, where nothing is shown.
    show: bool,
    /// Your player name. Kept here because joining a map starts a fresh
    /// parser, and the `tfer` that names you comes just before the join.
    me: Option<String>,
    /// Your team's plan for the Ultra Helper, read as it changes.
    plan: SharedPlan,
}

impl ParsedFeed {
    /// A feed over a saved log's `lines` (from
    /// [`battlebook_live::fight::read_probe_log`]), for the Ultra on `card`
    /// until the log joins a map. The clock starts [`LEAD_IN`] seconds
    /// before the first line the parser turns into an event.
    pub fn log(lines: Vec<LogLine>, book: UltraBook, card: Option<&Ultra>) -> Self {
        let config = card.map(FightConfig::for_card).unwrap_or_default();
        let mut scout = Parser::new(config.clone());
        let first_event = lines.iter().find(|l| {
            scout
                .feed(l.at, l.direction, &l.text)
                .iter()
                .any(|u| matches!(u, Update::Event(_)))
        });
        let first_line = lines.first().map_or(0.0, |l| l.at);
        let start = first_event.map_or(first_line, |l| (l.at - LEAD_IN).max(first_line));
        Self {
            book,
            lines,
            live: None,
            reading: None,
            parser: Parser::new(config),
            next: 0,
            start,
            fight_start: None,
            map: None,
            show: true,
            me: None,
            plan: SharedPlan::default(),
        }
    }

    /// A feed over whatever recording `source` holds, read as it fills.
    pub fn live(source: LiveSource, book: UltraBook) -> Self {
        Self {
            book,
            lines: Vec::new(),
            live: Some(source),
            reading: None,
            parser: Parser::default(),
            next: 0,
            start: 0.0,
            fight_start: None,
            map: None,
            show: true,
            me: None,
            plan: SharedPlan::default(),
        }
    }

    /// Uses this plan for the Ultra Helper.
    pub fn with_plan(mut self, plan: SharedPlan) -> Self {
        self.plan = plan;
        self
    }

    /// Seconds from the feed's start to a saved log's last line; 0 for a
    /// live feed.
    pub fn length(&self) -> f64 {
        self.lines
            .last()
            .map_or(0.0, |l| (l.at - self.start).max(0.0))
    }

    /// The parser, for what the board doesn't show (hits, unread commands).
    pub fn parser(&self) -> &Parser {
        &self.parser
    }

    /// The lines due by `now` and the log time `now` stands for.
    fn due(&mut self, now: f64, board: &mut FightBoard) -> Option<(Vec<LogLine>, f64)> {
        let Some(live) = self.live.clone() else {
            let log_now = self.start + now;
            let count = self.lines[self.next..]
                .iter()
                .take_while(|l| l.at <= log_now)
                .count();
            let due = self.lines[self.next..self.next + count].to_vec();
            self.next += count;
            return Some((due, log_now));
        };
        let current = live.get();
        let same = match (&current, &self.reading) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.reading = current;
            self.next = 0;
            self.parser = Parser::default();
            self.fight_start = None;
            self.map = None;
            self.show = true;
            *board = FightBoard::untitled("");
        }
        let session = self.reading.clone()?;
        let s = session.lock().ok()?;
        let due = s.messages[self.next..]
            .iter()
            .map(|m| LogLine {
                at: m.at,
                direction: m.direction,
                text: m.text.clone(),
            })
            .collect();
        self.next = s.messages.len();
        Some((due, recorder::now() - s.started()))
    }

    fn read(&mut self, line: &LogLine, board: &mut FightBoard) {
        let mut updates = self.parser.feed(line.at, line.direction, &line.text);
        if let Some(me) = &self.parser.state().me {
            self.me = Some(me.clone());
        }
        if self.parser.state().map != self.map {
            self.enter_map(board);
            // The new parser reads the join too, for the names and monsters
            // it carries.
            updates = self.parser.feed(line.at, line.direction, &line.text);
        }
        if !self.show {
            return;
        }
        for update in updates {
            let Update::Event(e) = update else { continue };
            self.fight_start.get_or_insert(line.at - e.at);
            board.apply(&e);
            if let Event::AuraOn { target, name, .. } = &e.event
                && let Some(aura) = self.aura(target, name)
            {
                board.set_stacks(target, name, aura.stacks);
                if let Some(icon) = &aura.icon {
                    board.set_icon(target, name, icon);
                }
            }
        }
    }

    /// Starts a fresh parser and board for the map the parser just saw.
    fn enter_map(&mut self, board: &mut FightBoard) {
        self.map = self.parser.state().map.clone();
        let card = self
            .map
            .as_deref()
            .and_then(|map| self.book.ultras.iter().find(|u| u.join == map));
        self.show = card.is_some();
        self.parser = self
            .parser
            .for_next_map(card.map(FightConfig::for_card).unwrap_or_default());
        *board = match card {
            Some(card) => crate::fight_overlay::card_board(card),
            None => FightBoard::untitled(self.map.clone().unwrap_or_default()),
        };
        self.fight_start = None;
    }

    /// The parser's state for an aura: its stack count, which reads the
    /// message's `stk` where the board can only count applications, and
    /// its icon.
    fn aura(&self, target: &Target, name: &str) -> Option<&AuraState> {
        let state = self.parser.state();
        let auras = match target {
            Target::Boss => &state.boss_auras,
            Target::Player(p) => state.player_auras.get(p)?,
        };
        auras.get(name)
    }
}

impl FightFeed for ParsedFeed {
    fn advance(&mut self, now: f64, board: &mut FightBoard) {
        let Some((due, log_now)) = self.due(now, board) else {
            return;
        };
        for line in &due {
            self.read(line, board);
        }
        if self.show {
            let state = self.parser.state();
            for (name, player) in &state.players {
                if let Some(hp) = player.hp {
                    board.set_player_hp(name, hp, player.max_hp.unwrap_or(hp));
                }
                let pair = |now: Option<u64>, max: Option<u64>| now.map(|n| (n, max.unwrap_or(n)));
                board.set_player_mana(
                    name,
                    pair(player.mp, player.max_mp),
                    pair(player.sp, player.max_sp),
                );
            }
            if let Some(me) = &self.me {
                board.set_me(me);
            }
            if let Some(helper) = board.helper_mut() {
                helper.set_settings(&self.plan.get());
                for (name, class) in &state.classes {
                    helper.set_class(name, class);
                }
            }
        }
        if self.show
            && let Some(fight_start) = self.fight_start
        {
            board.tick(log_now - fight_start);
        }
    }

    fn finished(&self) -> bool {
        self.live.is_none() && self.next >= self.lines.len()
    }
}
