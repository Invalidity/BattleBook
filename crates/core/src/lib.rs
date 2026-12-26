//! BattleBook core library.
//!
//! Holds the data models the app and crawler share: the Ultra mechanics
//! cards in `data/ultras.yaml`, the class skills and rotations in
//! `data/classes/`, the daily and weekly resets in `data/resets.yaml`, the
//! fight events and timeline files the overlay runs on, the board that turns
//! those events into what the overlay shows, the Ultra Helper that follows each
//! boss's turn order (`data/ultra_helper.yaml`), and the item data and goal plans
//! behind the Ledger page. The char page reader lands here in a later phase.
//!
//! Nothing in this crate talks to the game client.

pub mod board;
pub mod classes;
pub mod helper;
pub mod items;
pub mod ledger;
pub mod resets;
pub mod timeline;
pub mod timings;
pub mod turns;
pub mod ultras;

pub use board::{BoardView, FightBoard};
pub use classes::{Class, ClassBook, ClassError, ClassLoadError, Rotation, Skill};
pub use items::{Item, ItemBook, ItemFileError};
pub use ledger::{LedgerState, Plan};
pub use resets::{Checklist, ResetBook, ResetKind};
pub use timeline::{Event, Target, TimedEvent, Timeline, TimelineError};
pub use timings::{BossTimings, TimingBook};
pub use ultras::{Fact, FactKind, Phase, Source, Status, Ultra, UltraBook, ValidationError};
