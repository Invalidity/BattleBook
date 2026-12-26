//! BattleBook core library.
//!
//! Holds the data models the app and crawler share: the Ultra mechanics
//! cards in `data/ultras.yaml`, the class skills and rotations in
//! `data/classes/`, the daily and weekly resets in `data/resets.yaml`, the
//! fight events and timeline files the overlay runs
//! on, and the board that turns those events into what the overlay shows.
//! The goal tree and char page reader land here in later
//! phases.
//!
//! Nothing in this crate talks to the game client.

pub mod board;
pub mod classes;
pub mod resets;
pub mod timeline;
pub mod timings;
pub mod ultras;

pub use board::{BoardView, FightBoard};
pub use classes::{Class, ClassBook, ClassError, ClassLoadError, Rotation, Skill};
pub use resets::{Checklist, ResetBook, ResetKind};
pub use timeline::{Event, Target, TimedEvent, Timeline, TimelineError};
pub use timings::{BossTimings, TimingBook};
pub use ultras::{Fact, FactKind, Phase, Source, Status, Ultra, UltraBook, ValidationError};
