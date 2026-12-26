//! The Ledger: item goals worked out from the item data and the player's
//! own counts.
//!
//! [`Plan::build`] lays a goal out as rows: the item, what it needs, what
//! those need, and so on. Counts are per merge or per quest turn-in, as the
//! wiki lists them: a quest that wants 20 essences shows 20, not 20 times
//! the turn-ins left.
//!
//! The player keeps one count per item, as in their bag. When a goal needs
//! an item in several places, the count fills the deepest step first (that's
//! the one to finish next) and what's left goes further up. Nothing here
//! reads the game; every count is typed in by the player.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::items::{Item, ItemBook, Need};

/// The most rows a plan lays out, and how deep it goes. Real goals stay far
/// below both; they stop a broken data file from hanging the app.
const MAX_ROWS: usize = 4000;
const MAX_DEPTH: usize = 32;

/// How an item is obtained, as the row's chip shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayKind {
    Merge,
    Quest,
    Drop,
    Buy,
    /// The data doesn't say, or the crawl has no page for the item.
    Unknown,
}

impl WayKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Merge => "Merge",
            Self::Quest => "Quest",
            Self::Drop => "Drop",
            Self::Buy => "Buy",
            Self::Unknown => "Item",
        }
    }
}

/// One way to get an item.
#[derive(Debug, Clone, PartialEq)]
pub struct Way<'a> {
    /// What the player's choice is saved as.
    pub id: String,
    pub kind: WayKind,
    /// The quest's name, the monsters, the price, or "Merge".
    pub label: String,
    /// What one merge or turn-in takes.
    pub needs: &'a [Need],
    /// How many one merge or turn-in gives, at least and at most.
    pub gives: (u32, u32),
    /// Not every turn-in gives the item.
    pub random: bool,
    pub requirements: Option<&'a str>,
}

/// Every way to get an item: merges, then quests, then drops, then buying.
pub fn ways(item: &Item) -> Vec<Way<'_>> {
    let mut out = Vec::new();
    for (i, merge) in item.merges.iter().enumerate() {
        out.push(Way {
            id: format!("merge:{i}"),
            kind: WayKind::Merge,
            label: if item.merges.len() > 1 {
                format!("Merge {}", i + 1)
            } else {
                "Merge".into()
            },
            needs: &merge.needs,
            gives: (merge.gives, merge.gives),
            random: false,
            requirements: None,
        });
    }
    for (i, q) in item.quests.iter().enumerate() {
        // Two quests on a page can share a name; the later one gets a number.
        let twin = item.quests[..i]
            .iter()
            .filter(|o| o.page == q.page && o.name == q.name)
            .count();
        out.push(Way {
            id: match twin {
                0 => format!("quest:{}:{}", q.page, q.name),
                n => format!("quest:{}:{}:{}", q.page, q.name, n + 1),
            },
            kind: WayKind::Quest,
            label: q.name.clone(),
            needs: &q.needs,
            gives: (q.gives_min, q.gives_max),
            random: q.random,
            requirements: q.requirements.as_deref(),
        });
    }
    let plain = |id: &str, kind, label| Way {
        id: id.into(),
        kind,
        label,
        needs: &[],
        gives: (1, 1),
        random: false,
        requirements: None,
    };
    if !item.drops.is_empty() {
        out.push(plain("drop", WayKind::Drop, item.drops.join(", ")));
    }
    if let Some(price) = &item.price {
        out.push(plain("buy", WayKind::Buy, price.clone()));
    }
    out
}

/// The way used until the player picks one: a merge if there is one, else
/// the quest with the fewest strings attached, else a drop, else buying.
/// A merge or quest whose materials aren't in the data comes after all of
/// those, since it would leave the goal with nothing to track.
fn default_way(ways: &[Way<'_>]) -> usize {
    let unread =
        |w: &Way<'_>| w.needs.is_empty() && matches!(w.kind, WayKind::Merge | WayKind::Quest);
    let strings = |w: &Way<'_>| {
        let owns_item = w.requirements.is_some_and(|r| r.contains("inventory"));
        let daily = w.label.contains("(Daily)") || w.label.contains("(Weekly)");
        (unread(w), w.random, owns_item, daily)
    };
    let first = ways
        .iter()
        .find(|w| !unread(w))
        .or(ways.first())
        .map(|w| w.kind);
    (0..ways.len())
        .filter(|&i| Some(ways[i].kind) == first)
        .min_by_key(|&i| (strings(&ways[i]), i))
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerLayout {
    #[default]
    Outline,
    Map,
}

/// What the player keeps: their goals, counts and choices. Saved as
/// `ledger.json` beside the app's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LedgerState {
    pub goals: Vec<String>,
    /// The goal that's open.
    pub open: Option<String>,
    pub layout: LedgerLayout,
    pub hide_done: bool,
    /// How many of each item the player has.
    pub have: BTreeMap<String, u32>,
    /// The way picked for an item, where it isn't the default.
    pub ways: BTreeMap<String, String>,
}

impl LedgerState {
    /// Reads the file, or gives an empty ledger when there is none. A file
    /// that doesn't parse is an error, so it isn't overwritten.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("{} doesn't parse: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("can't read {}: {e}", path.display())),
        }
    }

    /// Writes the file whole or not at all: a crash midway keeps the old one.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let err = |p: &Path, e: std::io::Error| format!("can't write {}: {e}", p.display());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| err(dir, e))?;
        }
        let text = serde_json::to_string_pretty(self).expect("the ledger always serializes");
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, text + "\n").map_err(|e| err(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| err(path, e))
    }

    pub fn have(&self, item: &str) -> u32 {
        self.have.get(item).copied().unwrap_or(0)
    }

    pub fn set_have(&mut self, item: &str, count: u32) {
        if count == 0 {
            self.have.remove(item);
        } else {
            self.have.insert(item.to_string(), count);
        }
    }

    pub fn add_goal(&mut self, item: &str) {
        if !self.goals.iter().any(|g| g == item) {
            self.goals.push(item.to_string());
        }
        self.open = Some(item.to_string());
    }

    /// Takes a goal off the list. The counts stay: they're the player's bag.
    pub fn remove_goal(&mut self, item: &str) {
        self.goals.retain(|g| g != item);
        if self.open.as_deref() == Some(item) {
            self.open = self.goals.first().cloned();
        }
    }

    /// The way in use for an item: the player's pick, or the default.
    pub fn way<'a>(&self, key: &str, item: &'a Item) -> Option<Way<'a>> {
        let mut all = ways(item);
        let picked = self
            .ways
            .get(key)
            .and_then(|id| all.iter().position(|w| &w.id == id))
            .unwrap_or_else(|| default_way(&all));
        (picked < all.len()).then(|| all.swap_remove(picked))
    }

    /// Records one merge or turn-in: its materials leave the bag and what it
    /// gives (the least it can give) goes in. False, with nothing changed,
    /// if the bag is short or the item isn't made from anything.
    pub fn hand_in(&mut self, book: &ItemBook, key: &str) -> bool {
        let Some(way) = book.item(key).and_then(|item| self.way(key, item)) else {
            return false;
        };
        // One quest can list an item twice, so add up before checking.
        let mut takes: BTreeMap<&str, u32> = BTreeMap::new();
        for n in way.needs {
            let t = takes.entry(&n.item).or_default();
            *t = t.saturating_add(n.qty);
        }
        if takes.is_empty() || takes.iter().any(|(item, &qty)| self.have(item) < qty) {
            return false;
        }
        for (item, qty) in takes {
            self.set_have(item, self.have(item) - qty);
        }
        self.set_have(key, self.have(key).saturating_add(way.gives.0));
        true
    }
}

/// Why a row that needs things shows none of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Its needs, if any, are the rows under it.
    Here,
    /// It's broken down at another row of the plan.
    Elsewhere,
    /// It's made from an item that is made from it.
    Loop,
}

/// One line of the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub item: String,
    pub name: String,
    pub depth: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// How many one merge or turn-in of the parent takes.
    pub need: u32,
    /// How much of the player's count goes to this row, at most `need`.
    pub have: u32,
    pub kind: WayKind,
    pub shown: Shown,
    /// A row above it is done, so this one is no longer needed.
    pub covered: bool,
    /// Everything it takes is in the bag.
    pub ready: bool,
    /// From 0 to 1, counting progress on what it's made from.
    pub progress: f32,
}

impl Row {
    pub fn done(&self) -> bool {
        self.covered || self.have >= self.need
    }

    pub fn percent(&self) -> u32 {
        percent(self.progress)
    }
}

/// Rounded down, so nothing reads 100% before it's done.
fn percent(progress: f32) -> u32 {
    if progress >= 1.0 {
        100
    } else {
        ((progress * 100.0) as u32).min(99)
    }
}

/// A goal laid out as rows. Row 0 is the goal itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub rows: Vec<Row>,
}

impl Plan {
    /// `None` when the goal isn't in the item data.
    pub fn build(book: &ItemBook, state: &LedgerState, goal: &str) -> Option<Plan> {
        book.item(goal)?;
        let mut plan = Plan { rows: Vec::new() };
        plan.lay_out(book, state, goal);
        plan.share_out(state);
        plan.measure(book, state);
        Some(plan)
    }

    /// Breadth first, so an item needed in several places is broken down at
    /// the one nearest the goal.
    fn lay_out(&mut self, book: &ItemBook, state: &LedgerState, goal: &str) {
        let row = |item: &str, need, parent: Option<usize>, depth| {
            let entry = book.item(item);
            Row {
                item: item.to_string(),
                name: entry.map_or_else(|| item.to_string(), |i| i.name.clone()),
                depth,
                parent,
                children: Vec::new(),
                need,
                have: 0,
                kind: entry
                    .and_then(|i| state.way(item, i))
                    .map_or(WayKind::Unknown, |w| w.kind),
                shown: Shown::Here,
                covered: false,
                ready: false,
                progress: 0.0,
            }
        };
        self.rows.push(row(goal, 1, None, 0));
        let mut broken_down: HashSet<String> = HashSet::new();
        let mut queue = VecDeque::from([0]);
        while let Some(ix) = queue.pop_front() {
            let key = self.rows[ix].item.clone();
            let depth = self.rows[ix].depth;
            let Some(way) = book.item(&key).and_then(|i| state.way(&key, i)) else {
                continue;
            };
            if way.needs.is_empty() {
                continue;
            }
            if self.ancestors(ix).any(|a| self.rows[a].item == key) {
                self.rows[ix].shown = Shown::Loop;
                continue;
            }
            if broken_down.contains(&key)
                || depth >= MAX_DEPTH
                || self.rows.len() + way.needs.len() > MAX_ROWS
            {
                self.rows[ix].shown = Shown::Elsewhere;
                continue;
            }
            for need in way.needs {
                let child = self.rows.len();
                self.rows
                    .push(row(&need.item, need.qty, Some(ix), depth + 1));
                self.rows[ix].children.push(child);
                queue.push_back(child);
            }
            broken_down.insert(key);
        }
    }

    /// Splits each item's count over the rows that need it, deepest first.
    /// Rows under a finished one need nothing, which can free counts for
    /// others, so it repeats until no more rows are covered.
    fn share_out(&mut self, state: &LedgerState) {
        let mut order: Vec<usize> = (0..self.rows.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(self.rows[i].depth), i));
        loop {
            let mut left: BTreeMap<String, u32> = BTreeMap::new();
            for &i in &order {
                let row = &mut self.rows[i];
                row.have = 0;
                if row.covered {
                    continue;
                }
                let left = left
                    .entry(row.item.clone())
                    .or_insert_with(|| state.have(&row.item));
                row.have = row.need.min(*left);
                *left -= row.have;
            }
            let mut changed = false;
            // Parents come before their children in `rows`.
            for i in 1..self.rows.len() {
                let above = self.rows[i].parent.is_some_and(|p| self.rows[p].done());
                if above && !self.rows[i].covered {
                    self.rows[i].covered = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    fn measure(&mut self, book: &ItemBook, state: &LedgerState) {
        // Children come after their parents, so go backwards.
        for i in (0..self.rows.len()).rev() {
            let row = &self.rows[i];
            if row.done() {
                self.rows[i].progress = 1.0;
                continue;
            }
            let kids = &row.children;
            let toward_next = if kids.is_empty() {
                0.0
            } else {
                kids.iter().map(|&k| self.rows[k].progress).sum::<f32>() / kids.len() as f32
            };
            let ready = !kids.is_empty() && kids.iter().all(|&k| self.rows[k].done());
            let batch = book
                .item(&row.item)
                .and_then(|item| state.way(&row.item, item))
                .map_or(1, |w| w.gives.0)
                .min(row.need - row.have);
            let progress = (row.have as f32 + batch as f32 * toward_next) / row.need as f32;
            self.rows[i].ready = ready;
            self.rows[i].progress = progress;
        }
    }

    fn ancestors(&self, ix: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.rows[ix].parent, |&i| self.rows[i].parent)
    }

    pub fn goal(&self) -> &Row {
        &self.rows[0]
    }

    /// Done and total rows below the goal.
    pub fn parts(&self) -> (usize, usize) {
        let below = &self.rows[1..];
        (below.iter().filter(|r| r.done()).count(), below.len())
    }

    /// How many of an item the rows still open ask for between them.
    pub fn needed_in_all(&self, item: &str) -> u32 {
        self.rows
            .iter()
            .filter(|r| r.item == item && !r.covered)
            .fold(0, |sum, r| sum.saturating_add(r.need))
    }

    /// The row that breaks an item down, for rows that point elsewhere.
    pub fn breakdown_of(&self, item: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| r.item == item && !r.children.is_empty())
    }
}
