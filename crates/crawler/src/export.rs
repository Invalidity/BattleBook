//! The item data file for the app, built from the crawler's database.
//!
//! The app ships no crawler and no page text: it gets this one file, with
//! what each item needs and the wiki's license and credit for every page
//! behind it. See [`battlebook_core::items`] for the layout.

use std::collections::{BTreeMap, BTreeSet};

use battlebook_core::items::{
    ITEM_SCHEMA, Item, ItemBook, Merge, Need, PageCredit, Place, QuestWay,
};
use rusqlite::params;

use crate::parse::is_price;
use crate::store::{LICENSE, LICENSE_URL, LooseNeed, NOTICE, QuestRow, SOURCE, Store};

/// Builds the file's contents. `now` is when it's written, in Unix seconds.
pub fn build(store: &Store, now: i64) -> rusqlite::Result<ItemBook> {
    let conn = store.conn();
    let mut items: BTreeMap<String, Item> = BTreeMap::new();

    let mut st = conn.prepare(
        "SELECT i.page, i.name, i.item_type, i.price, i.ac, i.legend, p.fetched_at \
         FROM items i JOIN pages p ON p.slug = i.page ORDER BY i.page",
    )?;
    let rows = st.query_map([], |r| {
        let price: Option<String> = r.get(3)?;
        Ok((
            r.get::<_, String>(0)?,
            Item {
                name: r.get(1)?,
                item_type: r.get(2)?,
                price: price.filter(|p| is_price(p)),
                ac: r.get(4)?,
                legend: r.get(5)?,
                fetched_at: Some(r.get(6)?),
                ..Item::default()
            },
        ))
    })?;
    for row in rows {
        let (key, item) = row?;
        items.insert(key, item);
    }

    // Items named by others are added as they come up, so go over a copy.
    let keys: Vec<String> = items.keys().cloned().collect();
    for key in &keys {
        let places = places(store, key)?;
        let merges = merges(store, key, &mut items)?;
        let quests = quests(store, key, &mut items)?;
        let mut st = conn.prepare(
            "SELECT monster_name FROM item_drops WHERE page = ?1 GROUP BY monster_name ORDER BY MIN(rowid)",
        )?;
        let drops = st
            .query_map([key], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let item = items.get_mut(key).expect("listed above");
        item.places = places;
        item.merges = merges;
        item.quests = quests;
        item.drops = drops;
    }

    let mut st = conn.prepare(
        "SELECT q.slug FROM queue q JOIN items i ON i.page = q.slug WHERE q.depth = 0 ORDER BY q.tier, q.seq",
    )?;
    let goals = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let credits = store
        .credits()?
        .into_iter()
        .map(|(url, title, editors)| PageCredit {
            title,
            url,
            editors,
        })
        .collect();
    Ok(ItemBook {
        schema: ITEM_SCHEMA,
        license: LICENSE.into(),
        license_url: LICENSE_URL.into(),
        source: SOURCE.into(),
        notice: NOTICE.replace("are in the pages table", "are in the credits list"),
        exported_at: now,
        goals,
        items,
        credits,
    })
}

/// Items something needs that the crawl has no page for. Quest drops never
/// have one, so they don't count.
pub fn unread(book: &ItemBook) -> Vec<&str> {
    book.items
        .iter()
        .filter(|(key, item)| item.fetched_at.is_none() && !key.contains('#'))
        .map(|(key, _)| key.as_str())
        .collect()
}

/// Quest pages that items name and the crawl hasn't read, so what their
/// quests take isn't known.
pub fn unread_quests(store: &Store, book: &ItemBook) -> rusqlite::Result<Vec<String>> {
    let mut st = store
        .conn()
        .prepare("SELECT 1 FROM pages WHERE slug = ?1")?;
    let named: BTreeSet<&str> = book
        .items
        .values()
        .flat_map(|i| &i.quests)
        .map(|q| q.page.as_str())
        .collect();
    let mut out = Vec::new();
    for page in named {
        if !st.exists([page])? {
            out.push(page.to_string());
        }
    }
    Ok(out)
}

fn places(store: &Store, key: &str) -> rusqlite::Result<Vec<Place>> {
    let mut st = store.conn().prepare(
        "SELECT place_name, map_name FROM item_locations WHERE page = ?1 ORDER BY rowid",
    )?;
    st.query_map([key], |r| {
        Ok(Place {
            name: r.get(0)?,
            map: r.get(1)?,
        })
    })?
    .collect()
}

/// Lists an item that others need, if it isn't there yet.
fn linked(
    store: &Store,
    items: &mut BTreeMap<String, Item>,
    slug: String,
    name: String,
    qty: Option<u32>,
) -> rusqlite::Result<Need> {
    if !items.contains_key(&slug) {
        // A page that isn't an item page (a badge, a faction) has a title.
        let mut st = store
            .conn()
            .prepare("SELECT title, fetched_at FROM pages WHERE slug = ?1")?;
        let page = st
            .query_map([&slug], |r| Ok((r.get(0)?, r.get(1)?)))?
            .next()
            .transpose()?;
        let (name, fetched_at) = page.unwrap_or((name, None));
        items.insert(
            slug.clone(),
            Item {
                name,
                fetched_at,
                ..Item::default()
            },
        );
    }
    Ok(Need {
        item: slug,
        qty: qty.unwrap_or(1).max(1),
    })
}

/// Lists something without a page. Its key carries the page that asks for
/// it, since two quests can use one name for different things; gold is gold.
fn loose(items: &mut BTreeMap<String, Item>, page: &str, l: LooseNeed) -> Need {
    let key = if l.name == "Gold" {
        "#gold".to_string()
    } else {
        let name: Vec<String> = l
            .name
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        format!("{page}#{}", name.join("-"))
    };
    let item = items.entry(key.clone()).or_insert_with(|| Item {
        name: l.name,
        ..Item::default()
    });
    for m in l.monsters {
        if !item.drops.contains(&m) {
            item.drops.push(m);
        }
    }
    Need {
        item: key,
        qty: l.qty.unwrap_or(1).max(1),
    }
}

fn merges(
    store: &Store,
    key: &str,
    items: &mut BTreeMap<String, Item>,
) -> rusqlite::Result<Vec<Merge>> {
    let mut st = store.conn().prepare(
        "SELECT recipe, material, material_name, qty FROM recipes WHERE page = ?1 ORDER BY recipe, rowid",
    )?;
    let rows: Vec<(i64, String, String, u32)> = st
        .query_map([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let mut out: BTreeMap<i64, Vec<Need>> = BTreeMap::new();
    for (recipe, slug, name, qty) in rows {
        let need = linked(store, items, slug, name, Some(qty))?;
        out.entry(recipe).or_default().push(need);
    }
    for (recipe, l) in store.loose_needs(key, "recipe")? {
        let need = loose(items, key, l);
        out.entry(recipe).or_default().push(need);
    }
    let gives = store.recipe_gives(key)?;
    Ok(out
        .into_iter()
        .map(|(recipe, needs)| Merge {
            gives: gives.get(&recipe).copied().unwrap_or(1),
            needs,
        })
        .collect())
}

fn quests(
    store: &Store,
    key: &str,
    items: &mut BTreeMap<String, Item>,
) -> rusqlite::Result<Vec<QuestWay>> {
    let conn = store.conn();
    let mut st =
        conn.prepare("SELECT quest_page, quest FROM item_quests WHERE page = ?1 ORDER BY rowid")?;
    let named: Vec<(String, String)> = st
        .query_map([key], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut out: Vec<QuestWay> = Vec::new();
    for (page, quest) in named {
        let found = store.quests_meant(&page, &quest, key)?;
        if found.is_empty() {
            // The quest page isn't crawled, or doesn't list it by that name.
            out.push(QuestWay {
                page,
                name: quest,
                requirements: None,
                gives_min: 1,
                gives_max: 1,
                random: false,
                needs: Vec::new(),
            });
            continue;
        }
        let mut ways: Vec<(bool, QuestWay)> = Vec::new();
        for QuestRow {
            idx,
            name,
            requirements,
        } in found
        {
            let gives = |role: &str| -> rusqlite::Result<Option<(u32, u32)>> {
                conn.query_row(
                    "SELECT MIN(COALESCE(qty, 1)), MAX(COALESCE(qty, 1)) FROM quest_items \
                     WHERE page = ?1 AND idx = ?2 AND role = ?3 AND item = ?4",
                    params![page, idx, role, key],
                    |r| {
                        let (min, max): (Option<u32>, Option<u32>) = (r.get(0)?, r.get(1)?);
                        Ok(min.zip(max))
                    },
                )
            };
            let always = gives("reward")?;
            let random = match always {
                Some(_) => None,
                None => gives("random")?,
            };
            let listed = always.or(random);
            let (min, max) = listed.unwrap_or((1, 1));

            let mut st = conn.prepare(
                "SELECT item, item_name, qty FROM quest_items \
                 WHERE page = ?1 AND idx = ?2 AND role = 'required' ORDER BY rowid",
            )?;
            let rows: Vec<(String, String, Option<u32>)> = st
                .query_map(params![page, idx], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?
                .collect::<Result<_, _>>()?;
            let mut needs = Vec::new();
            for (slug, name, qty) in rows {
                needs.push(linked(store, items, slug, name, qty)?);
            }
            for (i, l) in store.loose_needs(&page, "quest")? {
                if i == idx {
                    needs.push(loose(items, &page, l));
                }
            }
            ways.push((
                listed.is_some(),
                QuestWay {
                    page: page.clone(),
                    name,
                    requirements,
                    gives_min: min.max(1),
                    gives_max: max.max(1),
                    random: random.is_some(),
                    needs,
                },
            ));
        }
        // Quests can share a name; keep those that list the item, if any do.
        let any = ways.iter().any(|(listed, _)| *listed);
        for (listed, way) in ways {
            if (listed || !any) && !out.contains(&way) {
                out.push(way);
            }
        }
    }
    Ok(out)
}
