//! The fight state behind the Ultra helper overlay's widgets: boss HP, the
//! phase from the card, who holds the taunt, and the auras worth a glance.
//!
//! A [`FightClock`] keeps a [`FightBoard`] from `core` up to date as time
//! passes, and the widgets in [`crate::widgets`] each draw a part of it. A
//! [`FightFeed`] fills the board: [`TimelineFeed`] replays a timeline file,
//! and with the `live` feature `crate::live_feed::ParsedFeed` runs the
//! fight-state parser over a recording or a saved log.

use battlebook_core::board::{BoardView, FightBoard};
use battlebook_core::helper::{Helper, HelperBook};
use battlebook_core::timeline::{TimedEvent, Timeline};
use battlebook_core::ultras::Ultra;
use battlebook_core::{TimingBook, UltraBook};
use gpui_kit::*;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How often the clock moves on, for countdowns between events.
const REDRAW_EVERY: Duration = Duration::from_millis(100);

/// Something that fills a [`FightBoard`] as time passes.
pub trait FightFeed: 'static {
    /// Applies everything up to `now`, in seconds since the feed started,
    /// and moves the board's clock on.
    fn advance(&mut self, now: f64, board: &mut FightBoard);
    /// True once nothing is left to apply.
    fn finished(&self) -> bool;
}

/// Replays a timeline file's events at their recorded times.
pub struct TimelineFeed {
    events: Vec<TimedEvent>,
    next: usize,
}

impl TimelineFeed {
    pub fn new(timeline: &Timeline) -> Self {
        Self {
            events: timeline.events.clone(),
            next: 0,
        }
    }

    /// The time of the last event.
    pub fn length(&self) -> f64 {
        self.events.last().map_or(0.0, |e| e.at)
    }
}

impl FightFeed for TimelineFeed {
    fn advance(&mut self, now: f64, board: &mut FightBoard) {
        while let Some(e) = self.events.get(self.next) {
            if e.at > now {
                break;
            }
            board.apply(e);
            self.next += 1;
        }
        board.tick(now);
    }

    fn finished(&self) -> bool {
        self.next >= self.events.len()
    }
}

/// The board for a timeline's Ultra: from its card when the data has one,
/// numbered phases only when it doesn't.
pub fn board_for(book: &UltraBook, ultra: &str) -> FightBoard {
    match book.ultras.iter().find(|u| u.id == ultra) {
        Some(card) => card_board(card),
        None => FightBoard::untitled(ultra),
    }
}

/// The board for a card, with the party list's watched auras from the
/// built-in timings and the Ultra Helper for its boss.
pub fn card_board(card: &Ultra) -> FightBoard {
    static TIMINGS: OnceLock<TimingBook> = OnceLock::new();
    // The app checks the built-in timings before any window opens, and a
    // core test checks they load.
    let timings = TIMINGS.get_or_init(|| TimingBook::bundled().expect("built-in timings load"));
    static HELPER: OnceLock<HelperBook> = OnceLock::new();
    let orders = HELPER.get_or_init(|| HelperBook::bundled().expect("built-in orders load"));
    let helper = match orders.boss(&card.id) {
        Some(boss) => Helper::new(boss.clone()),
        None => Helper::plain(&card.id),
    };
    FightBoard::new(card)
        .with_watch(timings.watch_lists(&card.id))
        .with_helper(helper)
}

/// Runs a feed against the clock and holds what the widgets show.
pub struct FightClock {
    board: FightBoard,
    feed: Box<dyn FightFeed>,
    started: Instant,
    speed: f64,
    view: BoardView,
    _ticker: Task<()>,
}

impl FightClock {
    /// Starts the feed now, at `speed` times real time.
    pub fn new(
        board: FightBoard,
        feed: impl FightFeed,
        speed: f64,
        cx: &mut Context<Self>,
    ) -> Self {
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REDRAW_EVERY).await;
                let ticked = this.update(cx, |clock, cx| {
                    let now = clock.started.elapsed().as_secs_f64() * clock.speed;
                    clock.advance_to(now);
                    cx.notify();
                });
                if ticked.is_err() {
                    break;
                }
            }
        });
        Self {
            view: board.view(),
            board,
            feed: Box::new(feed),
            started: Instant::now(),
            speed: if speed > 0.0 { speed } else { 1.0 },
            _ticker: ticker,
        }
    }

    /// Runs the feed to `now` seconds and returns what the widgets show. The
    /// clock calls this itself; tests call it with a set time.
    pub fn advance_to(&mut self, now: f64) -> BoardView {
        self.feed.advance(now, &mut self.board);
        self.view = self.board.view();
        self.view.clone()
    }

    pub fn view(&self) -> &BoardView {
        &self.view
    }

    pub fn finished(&self) -> bool {
        self.feed.finished()
    }
}
