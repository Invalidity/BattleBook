//! The prerequisite tree for an item, read back from the database.
//!
//! This is the crawler's check on its own data (Phase 0's gate is a tree
//! that comes out right with no manual fixes). The app's Ledger page reads
//! the same tables through [`crate::export`].

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

use rusqlite::{OptionalExtension, params};

use crate::crawl::same_quest;
use crate::store::{LooseNeed, Store};

/// One thing in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// An item, with how many are needed (if a count was given).
    Item {
        slug: String,
        name: String,
        qty: Option<u32>,
        crawled: bool,
        how: Vec<Node>,
    },
    /// One way to merge the item, from these materials.
    Merge { materials: Vec<Node> },
    /// A quest that rewards the item, with what it asks for.
    Quest {
        page: String,
        name: String,
        requirements: Option<String>,
        needs: Vec<Node>,
    },
    /// Something needed that has no page of its own.
    Loose {
        name: String,
        qty: Option<u32>,
        monsters: Vec<String>,
    },
    /// A monster that drops the item.
    Drop { slug: String, name: String },
    /// An item already broken down earlier in the tree (also stops loops).
    Repeat {
        slug: String,
        name: String,
        qty: Option<u32>,
    },
}

/// Builds the tree for `slug`, at most `max_depth` items deep. Each item is
/// broken down once; later mentions of it are [`Node::Repeat`].
pub fn build(store: &Store, slug: &str, max_depth: u32) -> rusqlite::Result<Node> {
    let mut shown = HashSet::new();
    item(store, slug, None, None, max_depth, &mut shown)
}

fn item(
    store: &Store,
    slug: &str,
    name: Option<&str>,
    qty: Option<u32>,
    depth: u32,
    path: &mut HashSet<String>,
) -> rusqlite::Result<Node> {
    let conn = store.conn();
    let stored: Option<String> = conn
        .query_row("SELECT name FROM items WHERE page = ?1", [slug], |r| {
            r.get(0)
        })
        .optional()?;
    let title: Option<String> = match &stored {
        Some(_) => None,
        None => conn
            .query_row("SELECT title FROM pages WHERE slug = ?1", [slug], |r| {
                r.get(0)
            })
            .optional()?,
    };
    let crawled = stored.is_some() || title.is_some();
    let name = stored
        .or(title)
        .or(name.map(str::to_string))
        .unwrap_or_else(|| slug.to_string());
    if path.contains(slug) {
        return Ok(Node::Repeat {
            slug: slug.to_string(),
            name,
            qty,
        });
    }
    let mut how = Vec::new();
    if depth > 0 && crawled {
        path.insert(slug.to_string());

        let mut st = conn.prepare(
            "SELECT recipe, material, material_name, qty FROM recipes WHERE page = ?1 ORDER BY recipe, rowid",
        )?;
        let rows: Vec<(i64, String, String, u32)> = st
            .query_map([slug], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        let mut merges: BTreeMap<i64, Vec<Node>> = BTreeMap::new();
        for (recipe, mat, mat_name, q) in rows {
            let node = item(store, &mat, Some(&mat_name), Some(q), depth - 1, path)?;
            merges.entry(recipe).or_default().push(node);
        }
        for (recipe, l) in store.loose_needs(slug, "recipe")? {
            merges.entry(recipe).or_default().push(loose(l));
        }
        how.extend(
            merges
                .into_values()
                .map(|materials| Node::Merge { materials }),
        );

        let mut st = conn
            .prepare("SELECT quest_page, quest FROM item_quests WHERE page = ?1 ORDER BY rowid")?;
        let quests: Vec<(String, String)> = st
            .query_map([slug], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (page, quest) in quests {
            how.extend(quest_nodes(store, &page, &quest, depth, path)?);
        }

        let mut st = conn.prepare(
            "SELECT monster, monster_name FROM item_drops WHERE page = ?1 ORDER BY rowid",
        )?;
        let drops: Vec<(String, String)> = st
            .query_map([slug], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        how.extend(
            drops
                .into_iter()
                .map(|(slug, name)| Node::Drop { slug, name }),
        );
    }
    Ok(Node::Item {
        slug: slug.to_string(),
        name,
        qty,
        crawled,
        how,
    })
}

fn loose(l: LooseNeed) -> Node {
    Node::Loose {
        name: l.name,
        qty: l.qty,
        monsters: l.monsters,
    }
}

fn quest_nodes(
    store: &Store,
    page: &str,
    quest: &str,
    depth: u32,
    path: &mut HashSet<String>,
) -> rusqlite::Result<Vec<Node>> {
    let conn = store.conn();
    let mut st =
        conn.prepare("SELECT idx, name, requirements FROM quests WHERE page = ?1 ORDER BY idx")?;
    let found: Vec<(i64, String, Option<String>)> = st
        .query_map([page], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|(_, name, _)| same_quest(name, quest))
        .collect();
    if found.is_empty() {
        return Ok(vec![Node::Quest {
            page: page.to_string(),
            name: quest.to_string(),
            requirements: None,
            needs: vec![],
        }]);
    }
    let extras = store.loose_needs(page, "quest")?;
    let mut out = Vec::new();
    for (idx, name, requirements) in found {
        let mut st = conn.prepare(
            "SELECT item, item_name, qty FROM quest_items WHERE page = ?1 AND idx = ?2 AND role = 'required' ORDER BY rowid",
        )?;
        let items: Vec<(String, String, Option<u32>)> = st
            .query_map(params![page, idx], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut needs = Vec::new();
        for (slug, item_name, qty) in items {
            needs.push(item(store, &slug, Some(&item_name), qty, depth - 1, path)?);
        }
        needs.extend(
            extras
                .iter()
                .filter(|(i, _)| *i == idx)
                .map(|(_, l)| loose(l.clone())),
        );
        out.push(Node::Quest {
            page: page.to_string(),
            name,
            requirements,
            needs,
        });
    }
    Ok(out)
}

/// The tree as indented text.
pub fn render(node: &Node) -> String {
    let mut out = String::new();
    render_into(node, 0, &mut out);
    out
}

fn render_into(node: &Node, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);
    match node {
        Node::Item {
            name,
            qty,
            crawled,
            how,
            ..
        } => {
            let qty = qty.map(|q| format!(" x{q}")).unwrap_or_default();
            let note = if *crawled { "" } else { "  (not crawled yet)" };
            let _ = writeln!(out, "{pad}{name}{qty}{note}");
            let merges = how
                .iter()
                .filter(|n| matches!(n, Node::Merge { .. }))
                .count();
            for child in how {
                if let Node::Merge { materials } = child {
                    let _ = writeln!(
                        out,
                        "{pad}  {}",
                        if merges > 1 {
                            "merge (one way):"
                        } else {
                            "merge:"
                        }
                    );
                    for m in materials {
                        render_into(m, indent + 2, out);
                    }
                } else {
                    render_into(child, indent + 1, out);
                }
            }
        }
        Node::Quest {
            page,
            name,
            requirements,
            needs,
        } => {
            let _ = writeln!(out, "{pad}quest '{name}' ({page})");
            if let Some(r) = requirements {
                let _ = writeln!(out, "{pad}  requires: {r}");
            }
            for n in needs {
                render_into(n, indent + 1, out);
            }
        }
        Node::Loose {
            name,
            qty,
            monsters,
        } => {
            let qty = qty.map(|q| format!(" x{q}")).unwrap_or_default();
            let _ = writeln!(out, "{pad}{name}{qty}");
            for m in monsters {
                let _ = writeln!(out, "{pad}  dropped by {m}");
            }
        }
        Node::Drop { name, .. } => {
            let _ = writeln!(out, "{pad}dropped by {name}");
        }
        Node::Repeat { name, qty, .. } => {
            let qty = qty.map(|q| format!(" x{q}")).unwrap_or_default();
            let _ = writeln!(out, "{pad}{name}{qty}  (see above)");
        }
        Node::Merge { materials } => {
            for m in materials {
                render_into(m, indent, out);
            }
        }
    }
}
