//! The item data file: what each AQW item needs, read from the AQW Wiki.
//!
//! `battlebook-crawler export` writes it from the crawler's database, and
//! the app's Ledger page reads it. One crawl feeds everyone: the app itself
//! never talks to the wiki.
//!
//! The data is derived from the wiki, so the file carries the wiki's license
//! (CC BY-SA 3.0), a notice, and the credit for every page it was built
//! from. A file without them doesn't load.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file name the exporter writes and the app looks for.
pub const ITEM_FILE: &str = "aqw-items.json";

/// The file layout this build reads and writes. 2 gave merges a count of
/// what they give.
pub const ITEM_SCHEMA: u32 = 2;

/// The license any AQW Wiki data must carry.
pub const ITEM_LICENSE: &str = "CC BY-SA 3.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemBook {
    pub schema: u32,
    pub license: String,
    pub license_url: String,
    pub source: String,
    pub notice: String,
    /// When the file was written, in Unix seconds.
    pub exported_at: i64,
    /// The crawl's seeds and requests, in crawl order: what the app suggests
    /// as goals.
    pub goals: Vec<String>,
    /// Every item by its key: the end of its wiki address (`void-aura`), or
    /// `quest-page#name` for a quest drop that has no page of its own.
    pub items: BTreeMap<String, Item>,
    /// The wiki pages the data comes from.
    pub credits: Vec<PageCredit>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub name: String,
    /// When its wiki page was fetched, in Unix seconds. `None` when the
    /// crawl has no page for it, so what it needs isn't known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<i64>,
    /// The wiki's type, such as "Class" or "Sword".
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    /// The wiki's price line, such as "50,000 Gold", if it can be bought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ac: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legend: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Place>,
    /// Each way to merge it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<Merge>,
    /// Quests that reward it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quests: Vec<QuestWay>,
    /// Monsters that drop it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drops: Vec<String>,
}

impl Item {
    /// Whether there is anything to farm for it: a merge, a quest or a
    /// monster. Items sold in a shop and nothing more have nothing to track.
    pub fn is_farmed(&self) -> bool {
        !(self.merges.is_empty() && self.quests.is_empty() && self.drops.is_empty())
    }
}

/// A map, or a shop and the map it's in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
}

/// An item and how many one merge or one quest turn-in takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub item: String,
    pub qty: u32,
}

/// One way to merge an item: what it takes, and how many it gives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gives: u32,
    pub needs: Vec<Need>,
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

/// A quest that rewards an item. `needs` is what one turn-in takes, and
/// `gives_min` to `gives_max` is how many of the item it gives back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestWay {
    /// The wiki page the quest is on.
    pub page: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirements: Option<String>,
    pub gives_min: u32,
    pub gives_max: u32,
    /// The quest only gives the item some of the time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub random: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageCredit {
    pub title: String,
    pub url: String,
    /// The editors the page thanks, if it names any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editors: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ItemFileError {
    #[error("can't read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("the file doesn't parse: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the file is layout {0}, and this BattleBook reads layout {ITEM_SCHEMA}")]
    Schema(u32),
    #[error("the file is missing its {ITEM_LICENSE} license, notice or page credits")]
    License,
    #[error("{0} needs {1}, which isn't in the file")]
    UnknownItem(String, String),
    #[error("{0} has a count of zero")]
    ZeroCount(String),
}

impl ItemBook {
    pub fn from_path(path: &Path) -> Result<Self, ItemFileError> {
        let text = std::fs::read_to_string(path).map_err(|source| ItemFileError::Read {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_json(&text)
    }

    pub fn from_json(text: &str) -> Result<Self, ItemFileError> {
        // The layout number first, so a newer file says so instead of
        // failing on its first unknown field.
        #[derive(Deserialize)]
        struct Head {
            schema: u32,
        }
        let head: Head = serde_json::from_str(text)?;
        if head.schema != ITEM_SCHEMA {
            return Err(ItemFileError::Schema(head.schema));
        }
        let book: Self = serde_json::from_str(text)?;
        book.validate()?;
        Ok(book)
    }

    /// The file's text: compact JSON with a final newline.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("item data always serializes") + "\n"
    }

    /// Checks the license and credit are there and every item named exists.
    pub fn validate(&self) -> Result<(), ItemFileError> {
        if self.schema != ITEM_SCHEMA {
            return Err(ItemFileError::Schema(self.schema));
        }
        if self.license != ITEM_LICENSE
            || self.license_url.trim().is_empty()
            || self.source.trim().is_empty()
            || self.notice.trim().is_empty()
            || (self.credits.is_empty() && !self.items.is_empty())
        {
            return Err(ItemFileError::License);
        }
        for goal in &self.goals {
            if !self.items.contains_key(goal) {
                return Err(ItemFileError::UnknownItem(
                    "the goal list".into(),
                    goal.clone(),
                ));
            }
        }
        for (key, item) in &self.items {
            for need in item
                .merges
                .iter()
                .flat_map(|m| &m.needs)
                .chain(item.quests.iter().flat_map(|q| &q.needs))
            {
                if !self.items.contains_key(&need.item) {
                    return Err(ItemFileError::UnknownItem(key.clone(), need.item.clone()));
                }
                if need.qty == 0 {
                    return Err(ItemFileError::ZeroCount(key.clone()));
                }
            }
            if item
                .quests
                .iter()
                .any(|q| q.gives_min == 0 || q.gives_max < q.gives_min)
                || item.merges.iter().any(|m| m.gives == 0)
            {
                return Err(ItemFileError::ZeroCount(key.clone()));
            }
        }
        Ok(())
    }

    pub fn item(&self, key: &str) -> Option<&Item> {
        self.items.get(key)
    }
}

/// The wiki address of an item's page, or `None` for a quest drop without
/// one. Only plain page names make an address, so a data file can't point
/// the app anywhere else.
pub fn wiki_url(key: &str) -> Option<String> {
    let plain = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    plain.then(|| format!("https://aqwwiki.wikidot.com/{key}"))
}
