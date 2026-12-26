//! The crawler's SQLite database: the page cache, the crawl queue and what
//! the pages say.
//!
//! Everything lives in one file (`aqw.sqlite` by default). Each page is
//! written in its own transaction and the queue lives in the same file, so a
//! crawl stopped at any point picks up where it left off. The file is opened
//! in exclusive mode, so two crawlers can't run against it at once.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::crawl::same_quest;
use crate::parse::{self, Kind, Link, Loose, Page, Parsed};
use crate::polite::Slug;

/// The license every page and everything derived from it carries.
pub const LICENSE: &str = "CC BY-SA 3.0";
pub const LICENSE_URL: &str = "https://creativecommons.org/licenses/by-sa/3.0/";
pub const SOURCE: &str = "AQW Wiki (http://aqwwiki.wikidot.com/) and its contributors";
pub const NOTICE: &str = "Text and data from the AQW Wiki (http://aqwwiki.wikidot.com/), \
by its contributors, licensed CC BY-SA 3.0 \
(https://creativecommons.org/licenses/by-sa/3.0/). Each page's address and the editors \
it thanks are in the pages table. Collected and restructured by BattleBook's crawler. \
If you share this data or something built from it, keep this license and credit. \
No game art is included. AdventureQuest Worlds is a trademark of Artix Entertainment; \
BattleBook is not affiliated with Artix Entertainment.";

/// 2 added `loose_needs` and the `random` role in `quest_items`; 3 added
/// `recipe_gives`.
const SCHEMA_VERSION: i64 = 3;

/// Crawl priority. Lower comes first: the most-farmed items and everything
/// they need, then niche items, then requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Farmed = 0,
    Niche = 1,
    Request = 2,
}

impl Tier {
    pub fn from_i64(n: i64) -> Tier {
        match n {
            0 => Tier::Farmed,
            1 => Tier::Niche,
            _ => Tier::Request,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Farmed => "farmed",
            Tier::Niche => "niche",
            Tier::Request => "request",
        }
    }
}

/// A page waiting in the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub slug: Slug,
    pub tier: Tier,
    pub depth: u32,
    pub attempts: u32,
}

/// A cached page and when it was fetched (Unix seconds).
#[derive(Debug, Clone)]
pub struct Cached {
    pub page: Page,
    pub fetched_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueCount {
    pub tier: String,
    pub state: String,
    pub pages: i64,
}

/// A row of `loose_needs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LooseNeed {
    pub name: String,
    pub qty: Option<u32>,
    pub monsters: Vec<String>,
}

/// A row of `quests`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuestRow {
    pub idx: i64,
    pub name: String,
    pub requirements: Option<String>,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (or creates) the database file and takes an exclusive lock on it.
    pub fn open(path: &std::path::Path) -> rusqlite::Result<Store> {
        Store::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> rusqlite::Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Store> {
        // Fail at once if another crawler holds the file, rather than wait.
        conn.busy_timeout(std::time::Duration::ZERO)?;
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        let store = Store { conn };
        // Writing takes the exclusive lock now, so a second crawler fails here.
        for (k, v) in [
            ("license", LICENSE),
            ("license_url", LICENSE_URL),
            ("source", SOURCE),
            ("notice", NOTICE),
            ("schema_version", &SCHEMA_VERSION.to_string()),
        ] {
            store.set_meta(k, v)?;
        }
        Ok(store)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    }

    /// Adds a page to the queue. A page already queued keeps its place unless
    /// this asks for an earlier tier or a shallower depth. A finished page
    /// reached that way is queued again (it comes from the cache) so its
    /// prerequisites move up with it.
    pub fn enqueue(
        &mut self,
        slug: &Slug,
        tier: Tier,
        depth: u32,
        via: Option<&Slug>,
    ) -> rusqlite::Result<()> {
        enqueue_in(&self.conn, slug, tier, depth, via)
    }

    /// Marks a quest on a quest page as needed, so its required items are
    /// followed when the page is read. A page already read is queued again
    /// (it comes from the cache), since it only followed the quests wanted then.
    pub fn want_quest(&mut self, page: &Slug, quest: &str) -> rusqlite::Result<()> {
        let added = self.conn.execute(
            "INSERT OR IGNORE INTO wanted_quests(page, quest) VALUES (?1, ?2)",
            params![page.as_str(), quest],
        )?;
        if added > 0 {
            self.conn.execute(
                "UPDATE queue SET state = 'pending' WHERE slug = ?1 AND state = 'done'",
                [page.as_str()],
            )?;
        }
        Ok(())
    }

    pub fn wanted_quests(&self, page: &Slug) -> rusqlite::Result<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT quest FROM wanted_quests WHERE page = ?1")?;
        st.query_map([page.as_str()], |r| r.get(0))?.collect()
    }

    /// The next page to crawl: lowest tier, then shallowest, then oldest.
    pub fn next_job(&self) -> rusqlite::Result<Option<Job>> {
        self.conn
            .query_row(
                "SELECT slug, tier, depth, attempts FROM queue WHERE state = 'pending' \
                 ORDER BY tier, depth, seq LIMIT 1",
                [],
                |r| {
                    let slug: String = r.get(0)?;
                    Ok(Job {
                        slug: Slug::parse(&slug).expect("only valid slugs are queued"),
                        tier: Tier::from_i64(r.get(1)?),
                        depth: r.get(2)?,
                        attempts: r.get(3)?,
                    })
                },
            )
            .optional()
    }

    /// Records the end of a job: `done`, `missing`, `disallowed` or `failed`.
    pub fn finish(
        &mut self,
        slug: &Slug,
        state: &str,
        error: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE queue SET state = ?2, error = ?3 WHERE slug = ?1",
            params![slug.as_str(), state, error],
        )?;
        Ok(())
    }

    /// Counts a failed try and sends the page to the back of its tier.
    pub fn retry_later(&mut self, slug: &Slug, error: &str) -> rusqlite::Result<u32> {
        self.conn.execute(
            "UPDATE queue SET attempts = attempts + 1, error = ?2, \
             seq = (SELECT COALESCE(MAX(seq), 0) + 1 FROM queue) WHERE slug = ?1",
            params![slug.as_str(), error],
        )?;
        self.conn.query_row(
            "SELECT attempts FROM queue WHERE slug = ?1",
            [slug.as_str()],
            |r| r.get(0),
        )
    }

    /// Queues every finished page again (fresh ones come from the cache) and
    /// gives failed ones another go.
    pub fn requeue_all(&mut self) -> rusqlite::Result<usize> {
        self.conn.execute("UPDATE queue SET state = 'pending', attempts = 0, error = NULL WHERE state != 'pending'", [])
    }

    pub fn cached(&self, slug: &Slug) -> rusqlite::Result<Option<Cached>> {
        self.conn
            .query_row(
                "SELECT title, tags, kind, content, credits, fetched_at FROM pages WHERE slug = ?1",
                [slug.as_str()],
                |r| {
                    let tags: String = r.get(1)?;
                    let kind: String = r.get(2)?;
                    Ok(Cached {
                        page: Page {
                            slug: slug.clone(),
                            title: r.get(0)?,
                            tags: tags.split_whitespace().map(str::to_string).collect(),
                            kind: Kind::from_name(&kind),
                            content: r.get(3)?,
                            credits: r.get(4)?,
                        },
                        fetched_at: r.get(5)?,
                    })
                },
            )
            .optional()
    }

    /// When the wiki last said it had no such page.
    pub fn missing_since(&self, slug: &Slug) -> rusqlite::Result<Option<i64>> {
        self.conn
            .query_row(
                "SELECT fetched_at FROM missing WHERE slug = ?1",
                [slug.as_str()],
                |r| r.get(0),
            )
            .optional()
    }

    pub fn put_missing(&mut self, slug: &Slug, now: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO missing(slug, fetched_at) VALUES (?1, ?2) \
             ON CONFLICT(slug) DO UPDATE SET fetched_at = excluded.fetched_at",
            params![slug.as_str(), now],
        )?;
        Ok(())
    }

    /// Saves a page and what it says, replacing anything saved before.
    pub fn put_page(
        &mut self,
        page: &Page,
        parsed: &Parsed,
        fetched_at: i64,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        let s = page.slug.as_str();
        tx.execute(
            "INSERT INTO pages(slug, url, title, kind, tags, content, credits, fetched_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT(slug) DO UPDATE SET \
             url = excluded.url, title = excluded.title, kind = excluded.kind, tags = excluded.tags, \
             content = excluded.content, credits = excluded.credits, fetched_at = excluded.fetched_at",
            params![s, page.slug.url(), page.title, page.kind.as_str(), page.tags.join(" "), page.content, page.credits, fetched_at],
        )?;
        tx.execute("DELETE FROM missing WHERE slug = ?1", [s])?;
        for table in [
            "items",
            "item_locations",
            "recipes",
            "recipe_gives",
            "item_quests",
            "item_drops",
            "quests",
            "quest_items",
            "loose_needs",
            "shop_items",
            "monster_drops",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE page = ?1"), [s])?;
        }
        write_parsed(&tx, page, parsed)?;
        tx.commit()
    }

    /// Reads every stored page again with this version's parser, without
    /// asking the wiki for anything or touching the queue.
    pub fn reparse(&mut self) -> rusqlite::Result<usize> {
        let slugs: Vec<String> = self
            .conn
            .prepare("SELECT slug FROM pages")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for slug in &slugs {
            let slug = Slug::parse(slug).expect("only valid slugs are stored");
            if let Some(cached) = self.cached(&slug)? {
                let parsed = parse::parse(&cached.page);
                self.put_page(&cached.page, &parsed, cached.fetched_at)?;
            }
        }
        Ok(slugs.len())
    }

    /// What a merge or quest needs that has no page of its own, by the
    /// merge's or quest's number on the page. `source` is `recipe` or `quest`.
    pub(crate) fn loose_needs(
        &self,
        page: &str,
        source: &str,
    ) -> rusqlite::Result<Vec<(i64, LooseNeed)>> {
        let mut st = self.conn.prepare(
            "SELECT idx, name, qty, monsters FROM loose_needs WHERE page = ?1 AND source = ?2 ORDER BY rowid",
        )?;
        st.query_map([page, source], |r| {
            let monsters: String = r.get(3)?;
            Ok((
                r.get(0)?,
                LooseNeed {
                    name: r.get(1)?,
                    qty: r.get(2)?,
                    monsters: monsters.lines().map(str::to_string).collect(),
                },
            ))
        })?
        .collect()
    }

    /// How many each of an item's merges gives, for those that give more
    /// than one.
    pub(crate) fn recipe_gives(&self, page: &str) -> rusqlite::Result<BTreeMap<i64, u32>> {
        self.conn
            .prepare("SELECT recipe, qty FROM recipe_gives WHERE page = ?1")?
            .query_map([page], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }

    /// The quests on a page that an item page means by `quest`: those with
    /// that name. Some item pages only name the quest page, or name the quest
    /// another way; then it's the ones that reward the item.
    pub(crate) fn quests_meant(
        &self,
        page: &str,
        quest: &str,
        item: &str,
    ) -> rusqlite::Result<Vec<QuestRow>> {
        let mut st = self.conn.prepare(
            "SELECT idx, name, requirements, EXISTS(SELECT 1 FROM quest_items i \
             WHERE i.page = q.page AND i.idx = q.idx AND i.item = ?2 AND i.role IN ('reward', 'random')) \
             FROM quests q WHERE page = ?1 ORDER BY idx",
        )?;
        let all: Vec<(QuestRow, bool)> = st
            .query_map([page, item], |r| {
                Ok((
                    QuestRow {
                        idx: r.get(0)?,
                        name: r.get(1)?,
                        requirements: r.get(2)?,
                    },
                    r.get(3)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        let named = all.iter().any(|(q, _)| same_quest(&q.name, quest));
        Ok(all
            .into_iter()
            .filter(|(q, rewards)| {
                if named {
                    same_quest(&q.name, quest)
                } else {
                    *rewards
                }
            })
            .map(|(q, _)| q)
            .collect())
    }

    /// The items whose pages name this quest on this page.
    pub(crate) fn items_from_quest(
        &self,
        page: &Slug,
        quest: &str,
    ) -> rusqlite::Result<Vec<String>> {
        self.conn
            .prepare("SELECT DISTINCT page FROM item_quests WHERE quest_page = ?1 AND quest = ?2")?
            .query_map([page.as_str(), quest], |r| r.get(0))?
            .collect()
    }

    pub fn queue_counts(&self) -> rusqlite::Result<Vec<QueueCount>> {
        let mut st = self.conn.prepare(
            "SELECT tier, state, COUNT(*) FROM queue GROUP BY tier, state ORDER BY tier, state",
        )?;
        st.query_map([], |r| {
            Ok(QueueCount {
                tier: Tier::from_i64(r.get(0)?).name().to_string(),
                state: r.get(1)?,
                pages: r.get(2)?,
            })
        })?
        .collect()
    }

    /// Pages that ended in anything but `done`, with why.
    pub fn problems(&self) -> rusqlite::Result<Vec<(String, String, Option<String>)>> {
        let mut st = self.conn.prepare(
            "SELECT slug, state, error FROM queue WHERE state NOT IN ('done', 'pending') \
             OR (state = 'pending' AND attempts > 0) ORDER BY tier, seq",
        )?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect()
    }

    /// Seeds and requests that turned out to be disambiguation pages.
    pub fn disambiguations(&self) -> rusqlite::Result<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT q.slug FROM queue q JOIN pages p ON p.slug = q.slug WHERE p.kind = 'disambiguation' AND q.depth = 0",
        )?;
        st.query_map([], |r| r.get(0))?.collect()
    }

    /// Every stored page: address, title and the editors it thanks.
    pub fn credits(&self) -> rusqlite::Result<Vec<(String, String, Option<String>)>> {
        let mut st = self
            .conn
            .prepare("SELECT url, title, credits FROM pages ORDER BY title")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect()
    }

    pub fn page_count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM pages", [], |r| r.get(0))
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }
}

fn enqueue_in(
    conn: &Connection,
    slug: &Slug,
    tier: Tier,
    depth: u32,
    via: Option<&Slug>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO queue(slug, tier, depth, seq, state, attempts, via) \
         VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(seq), 0) + 1 FROM queue), 'pending', 0, ?4) \
         ON CONFLICT(slug) DO UPDATE SET \
           state = CASE WHEN queue.state = 'done' AND (excluded.depth < queue.depth OR excluded.tier < queue.tier) THEN 'pending' ELSE queue.state END, \
           tier = MIN(queue.tier, excluded.tier), \
           depth = MIN(queue.depth, excluded.depth)",
        params![slug.as_str(), tier as i64, depth, via.map(Slug::as_str)],
    )?;
    Ok(())
}

fn write_parsed(tx: &Transaction<'_>, page: &Page, parsed: &Parsed) -> rusqlite::Result<()> {
    let s = page.slug.as_str();
    let link_row = |l: &Link| (l.slug.as_str().to_string(), l.name.clone(), l.qty);
    let put_loose = |source: &str, idx: usize, l: &Loose| {
        let monsters: Vec<&str> = l.dropped_by.iter().map(|m| m.name.as_str()).collect();
        tx.execute(
            "INSERT INTO loose_needs(page, source, idx, name, qty, monsters) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![s, source, idx as i64, l.name, l.qty, monsters.join("\n")],
        )
    };
    match parsed {
        Parsed::Item(info) => {
            tx.execute(
                "INSERT INTO items(page, name, item_type, rarity, price, sellback, description, ac, legend) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    s,
                    page.title,
                    info.item_type,
                    info.rarity,
                    info.price,
                    info.sellback,
                    info.description,
                    page.tags.iter().any(|t| t == "ac"),
                    page.tags.iter().any(|t| t == "legend")
                ],
            )?;
            for loc in &info.locations {
                tx.execute(
                    "INSERT INTO item_locations(page, place, place_name, map, map_name) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        s,
                        loc.place.slug.as_str(),
                        loc.place.name,
                        loc.map.as_ref().map(|m| m.slug.as_str()),
                        loc.map.as_ref().map(|m| m.name.as_str())
                    ],
                )?;
            }
            for (i, recipe) in info.recipes.iter().enumerate() {
                for m in recipe {
                    let (slug, name, qty) = link_row(m);
                    tx.execute(
                        "INSERT INTO recipes(page, recipe, material, material_name, qty) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![s, i as i64, slug, name, qty.unwrap_or(1)],
                    )?;
                }
            }
            for (recipe, n) in &info.gives {
                tx.execute(
                    "INSERT INTO recipe_gives(page, recipe, qty) VALUES (?1, ?2, ?3)",
                    params![s, *recipe as i64, n],
                )?;
            }
            for (recipe, l) in &info.loose {
                put_loose("recipe", *recipe, l)?;
            }
            for q in &info.reward_from {
                tx.execute(
                    "INSERT INTO item_quests(page, quest_page, quest) VALUES (?1, ?2, ?3)",
                    params![s, q.page.as_str(), q.quest],
                )?;
            }
            for d in &info.dropped_by {
                tx.execute(
                    "INSERT INTO item_drops(page, monster, monster_name) VALUES (?1, ?2, ?3)",
                    params![s, d.slug.as_str(), d.name],
                )?;
            }
        }
        Parsed::Quests(quests) => {
            for (i, q) in quests.iter().enumerate() {
                tx.execute(
                    "INSERT INTO quests(page, idx, name, requirements) VALUES (?1, ?2, ?3, ?4)",
                    params![s, i as i64, q.name, q.requirements],
                )?;
                for l in &q.loose {
                    put_loose("quest", i, l)?;
                }
                for (role, list) in [
                    ("required", &q.required),
                    ("reward", &q.rewards),
                    ("random", &q.random),
                ] {
                    for l in list {
                        let (slug, name, qty) = link_row(l);
                        tx.execute(
                            "INSERT INTO quest_items(page, idx, role, item, item_name, qty) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                            params![s, i as i64, role, slug, name, qty],
                        )?;
                    }
                }
            }
        }
        Parsed::Shop(rows) => {
            for (i, row) in rows.iter().enumerate() {
                for c in &row.cost {
                    let (slug, name, qty) = link_row(c);
                    tx.execute(
                        "INSERT INTO shop_items(page, row, item, item_name, material, material_name, qty) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![s, i as i64, row.item.slug.as_str(), row.item.name, slug, name, qty.unwrap_or(1)],
                    )?;
                }
            }
        }
        Parsed::Monster { drops } => {
            for d in drops {
                tx.execute(
                    "INSERT INTO monster_drops(page, item, item_name) VALUES (?1, ?2, ?3)",
                    params![s, d.slug.as_str(), d.name],
                )?;
            }
        }
        Parsed::Nothing => {}
    }
    Ok(())
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
-- The page cache. content is the page body with images and scripts removed.
CREATE TABLE IF NOT EXISTS pages (
    slug       TEXT PRIMARY KEY,
    url        TEXT NOT NULL,
    title      TEXT NOT NULL,
    kind       TEXT NOT NULL,
    tags       TEXT NOT NULL,
    content    TEXT NOT NULL,
    credits    TEXT,
    fetched_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS missing (
    slug       TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL
);
-- state: pending, done, missing, disallowed or failed.
CREATE TABLE IF NOT EXISTS queue (
    slug     TEXT PRIMARY KEY,
    tier     INTEGER NOT NULL,
    depth    INTEGER NOT NULL,
    seq      INTEGER NOT NULL,
    state    TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    error    TEXT,
    via      TEXT
);
CREATE INDEX IF NOT EXISTS queue_order ON queue(state, tier, depth, seq);
CREATE TABLE IF NOT EXISTS wanted_quests (
    page  TEXT NOT NULL,
    quest TEXT NOT NULL,
    PRIMARY KEY (page, quest)
);
CREATE TABLE IF NOT EXISTS items (
    page        TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    item_type   TEXT,
    rarity      TEXT,
    price       TEXT,
    sellback    TEXT,
    description TEXT,
    ac          INTEGER NOT NULL,
    legend      INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS item_locations (
    page       TEXT NOT NULL,
    place      TEXT NOT NULL,
    place_name TEXT NOT NULL,
    map        TEXT,
    map_name   TEXT
);
-- One row per material; rows with the same recipe number make one merge.
CREATE TABLE IF NOT EXISTS recipes (
    page          TEXT NOT NULL,
    recipe        INTEGER NOT NULL,
    material      TEXT NOT NULL,
    material_name TEXT NOT NULL,
    qty           INTEGER NOT NULL
);
-- How many a merge gives, for merges that give more than one.
CREATE TABLE IF NOT EXISTS recipe_gives (
    page   TEXT NOT NULL,
    recipe INTEGER NOT NULL,
    qty    INTEGER NOT NULL,
    PRIMARY KEY (page, recipe)
);
CREATE TABLE IF NOT EXISTS item_quests (
    page       TEXT NOT NULL,
    quest_page TEXT NOT NULL,
    quest      TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS item_drops (
    page         TEXT NOT NULL,
    monster      TEXT NOT NULL,
    monster_name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS quests (
    page         TEXT NOT NULL,
    idx          INTEGER NOT NULL,
    name         TEXT NOT NULL,
    requirements TEXT,
    PRIMARY KEY (page, idx)
);
-- role: required (what one turn-in takes), reward (what it always gives; an
-- item with several rows gives one of those counts) or random (what it gives
-- some of the time).
CREATE TABLE IF NOT EXISTS quest_items (
    page      TEXT NOT NULL,
    idx       INTEGER NOT NULL,
    role      TEXT NOT NULL,
    item      TEXT NOT NULL,
    item_name TEXT NOT NULL,
    qty       INTEGER
);
-- What a merge or quest needs that has no page of its own, such as a drop
-- that only exists during the quest. source: recipe or quest; idx: the
-- recipe or quest number; monsters: who drops it, one per line.
CREATE TABLE IF NOT EXISTS loose_needs (
    page     TEXT NOT NULL,
    source   TEXT NOT NULL,
    idx      INTEGER NOT NULL,
    name     TEXT NOT NULL,
    qty      INTEGER,
    monsters TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS shop_items (
    page          TEXT NOT NULL,
    row           INTEGER NOT NULL,
    item          TEXT NOT NULL,
    item_name     TEXT NOT NULL,
    material      TEXT NOT NULL,
    material_name TEXT NOT NULL,
    qty           INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS monster_drops (
    page      TEXT NOT NULL,
    item      TEXT NOT NULL,
    item_name TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS recipes_page ON recipes(page);
CREATE INDEX IF NOT EXISTS item_quests_page ON item_quests(page);
CREATE INDEX IF NOT EXISTS loose_needs_page ON loose_needs(page, source);
CREATE INDEX IF NOT EXISTS quest_items_page ON quest_items(page, idx);
";
