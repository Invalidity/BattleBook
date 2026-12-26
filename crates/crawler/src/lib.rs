//! BattleBook's AQW Wiki crawler.
//!
//! One central crawler feeds the item goals: it starts from the most-farmed
//! items, follows everything they need (merge materials, the quests that
//! reward them and those quests' items, the monsters that drop them), then
//! does the same for niche items, then for player requests.
//!
//! It is polite to the wiki (see CONTRIBUTING.md): one request at a time,
//! seconds apart, robots.txt obeyed, every page cached in SQLite so it is
//! fetched once, and a queue in the same file so a stopped crawl resumes.
//! It fetches pages only, never images, and keeps no images or image links.
//!
//! The data it collects comes from the AQW Wiki and stays under the wiki's
//! license, CC BY-SA 3.0, with credit (see `docs/DATA_LICENSE.md`).

pub mod crawl;
pub mod export;
pub mod fetch;
pub mod parse;
pub mod polite;
pub mod seeds;
pub mod store;
pub mod tree;

pub use crawl::{Options, Report};
pub use fetch::{FetchError, Fetched, Fetcher, HttpFetcher};
pub use polite::{Slug, SystemClock};
pub use store::{Store, Tier};
