//! BattleBook's optional live module (Phase 3). Read-only, with no UI.
//!
//! It finds the AQW game connection in your own traffic ([`capture`],
//! [`session`]), opens and cleans the messages ([`encoded`], [`clean`]),
//! turns them into fight state and timeline events ([`fight`]) and damage
//! per second ([`dps`]), and records and saves a session ([`recorder`],
//! [`report`]). The app's `live` feature shows this in the overlay and adds
//! the Record session panel; see docs/wiki/Live-capture-plan.md.
//!
//! This crate may only read. It never sends, changes, blocks or injects
//! packets or code, never sits between the client and the server, and never
//! touches the game client. `tests/read_only.rs` checks the source for the
//! pcap functions that send packets.
//!
//! It is not built by default: only the app's `live` feature pulls it in.
//! Using any third-party program with AQW may put your account at risk under
//! Artix's rules.

pub mod capture;
pub mod clean;
pub mod dps;
pub mod encoded;
pub mod fight;
pub mod packet;
pub mod pcapfile;
pub mod recorder;
pub mod report;
pub mod session;
pub mod stream;
pub mod tls;
