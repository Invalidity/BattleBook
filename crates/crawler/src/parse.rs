//! Reading AQW Wiki pages.
//!
//! [`extract`] cuts the page body out of the wiki's HTML and drops images,
//! scripts and iframes, so no art, not even a link to it, is kept.
//! [`parse`] reads that body into items, merge recipes, quests and shops.

use ego_tree::NodeRef;
use scraper::{ElementRef, Html, Node, Selector};

use crate::polite::Slug;

/// A page as the crawler keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub slug: Slug,
    pub title: String,
    pub tags: Vec<String>,
    pub kind: Kind,
    /// The page body without images, scripts or iframes.
    pub content: String,
    /// The wiki editors the page thanks ("Thanks to ..."), if it names any.
    pub credits: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Item,
    Quests,
    Shop,
    Monster,
    Disambiguation,
    Other,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Item => "item",
            Kind::Quests => "quests",
            Kind::Shop => "shop",
            Kind::Monster => "monster",
            Kind::Disambiguation => "disambiguation",
            Kind::Other => "other",
        }
    }

    pub fn from_name(s: &str) -> Kind {
        match s {
            "item" => Kind::Item,
            "quests" => Kind::Quests,
            "shop" => Kind::Shop,
            "monster" => Kind::Monster,
            "disambiguation" => Kind::Disambiguation,
            _ => Kind::Other,
        }
    }
}

/// A link to another wiki page, with the count next to it (`Void Aura x800`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub slug: Slug,
    pub name: String,
    pub qty: Option<u32>,
}

/// A quest on a quest page, as an item page names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestRef {
    pub page: Slug,
    pub quest: String,
}

/// Where an item is: a map, or a shop and the map it's in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub place: Link,
    pub map: Option<Link>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemInfo {
    pub item_type: Option<String>,
    pub rarity: Option<String>,
    pub price: Option<String>,
    pub sellback: Option<String>,
    pub description: Option<String>,
    pub locations: Vec<Location>,
    /// Each alternative merge, as its materials.
    pub recipes: Vec<Vec<Link>>,
    pub reward_from: Vec<QuestRef>,
    pub dropped_by: Vec<Link>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Quest {
    pub name: String,
    pub requirements: Option<String>,
    pub required: Vec<Link>,
    pub rewards: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopRow {
    pub item: Link,
    pub cost: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Item(ItemInfo),
    Quests(Vec<Quest>),
    Shop(Vec<ShopRow>),
    Monster { drops: Vec<Link> },
    Nothing,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ExtractError {
    #[error("no page body found (not a wiki page?)")]
    NoContent,
    #[error("the wiki has no such page")]
    Missing,
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("selectors in this file are valid")
}

/// Cuts a page out of the wiki's full HTML.
pub fn extract(slug: &Slug, html: &str) -> Result<Page, ExtractError> {
    let doc = Html::parse_document(html);
    let body = doc
        .select(&sel("#page-content"))
        .next()
        .ok_or(ExtractError::NoContent)?;
    let title = doc
        .select(&sel("#page-title"))
        .next()
        .map(|t| squash(&t.text().collect::<String>()))
        .filter(|t| !t.is_empty())
        .or_else(|| {
            doc.select(&sel("title")).next().map(|t| {
                let t = squash(&t.text().collect::<String>());
                t.strip_suffix(" - AQW").unwrap_or(&t).to_string()
            })
        })
        .unwrap_or_else(|| slug.to_string());
    let text = squash(&body.text().collect::<String>());
    if text.contains("does not (yet) exist") || text.contains("you want to access does not exist") {
        return Err(ExtractError::Missing);
    }
    let tags: Vec<String> = doc
        .select(&sel(".page-tags a"))
        .map(|a| squash(&a.text().collect::<String>()))
        .filter(|t| !t.is_empty())
        .collect();
    let content = strip_media(&body.inner_html());
    let credits = credits(&content);
    let kind = classify(slug, &tags, &content);
    Ok(Page {
        slug: slug.clone(),
        title,
        tags,
        kind,
        content,
        credits,
    })
}

fn classify(slug: &Slug, tags: &[String], content: &str) -> Kind {
    let has_tag = |t: &str| tags.iter().any(|x| x == t);
    if has_tag("disambiguation") {
        Kind::Disambiguation
    } else if slug.as_str().ends_with("-quests") || content.contains("Items Required:") {
        Kind::Quests
    } else if content.contains("Sellback:") {
        Kind::Item
    } else if content.contains("wiki-content-table") && content.contains("Price</th>") {
        Kind::Shop
    } else if content.contains("Total HP:") || content.contains("HP:</strong>") {
        Kind::Monster
    } else {
        Kind::Other
    }
}

/// Removes `<img>`, `<script>`, `<iframe>`, `<style>` and comments.
pub fn strip_media(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    loop {
        let Some(start) = rest.find('<') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let lower: String = tail
            .chars()
            .take(10)
            .collect::<String>()
            .to_ascii_lowercase();
        let skip_to = if lower.starts_with("<!--") {
            tail.find("-->").map(|e| e + 3)
        } else if lower.starts_with("<img") {
            tail.find('>').map(|e| e + 1)
        } else if let Some(name) = ["script", "iframe", "style"]
            .into_iter()
            .find(|n| lower.starts_with(&format!("<{n}")))
        {
            let close = format!("</{name}>");
            tail.to_ascii_lowercase()
                .find(&close)
                .map(|e| e + close.len())
        } else {
            out.push('<');
            rest = &tail[1..];
            continue;
        };
        match skip_to {
            Some(n) => rest = &tail[n..],
            None => break,
        }
    }
    // Lines left empty by the removals.
    let mut tidy = String::with_capacity(out.len());
    let mut blank = false;
    for line in out.lines() {
        let empty = line.trim().is_empty();
        if !(empty && blank) {
            tidy.push_str(if empty { "" } else { line });
            tidy.push('\n');
        }
        blank = empty;
    }
    tidy.trim().to_string()
}

/// Every distinct "Thanks to ..." line on the page, joined with "; ".
fn credits(content: &str) -> Option<String> {
    let frag = Html::parse_fragment(content);
    let mut lines: Vec<String> = Vec::new();
    for t in frag
        .select(&sel("em"))
        .map(|e| squash(&e.text().collect::<String>()))
    {
        let t = t.trim_end_matches('.').to_string();
        if t.starts_with("Thanks to ") && !lines.contains(&t) {
            lines.push(t);
        }
    }
    (!lines.is_empty()).then(|| lines.join("; "))
}

/// Collapses runs of whitespace and trims.
fn squash(s: &str) -> String {
    s.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads a count such as `x800` or `x1,000` from text.
pub fn parse_qty(text: &str) -> Option<u32> {
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if (b == b'x' || b == b'X') && before_ok {
            let digits: String = text[i + 1..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == ',')
                .filter(|c| *c != ',')
                .collect();
            if let Ok(n) = digits.parse() {
                return Some(n);
            }
        }
    }
    None
}

/// Links in a run of nodes, each with the count in the text after it.
/// Nested lists are skipped when `skip_lists` is set.
fn collect_links<'a>(
    nodes: impl Iterator<Item = NodeRef<'a, Node>>,
    skip_lists: bool,
    out: &mut Vec<Link>,
) {
    for node in nodes {
        match node.value() {
            Node::Text(t) => {
                if let Some(last) = out.last_mut()
                    && last.qty.is_none()
                {
                    last.qty = parse_qty(t);
                }
            }
            Node::Element(e) => {
                if skip_lists && matches!(e.name(), "ul" | "ol") {
                    continue;
                }
                if e.name() == "a" {
                    let el = ElementRef::wrap(node).expect("element node");
                    if let Some(slug) = e.attr("href").and_then(Slug::from_href) {
                        let name = squash(&el.text().collect::<String>());
                        out.push(Link {
                            slug,
                            name: unquote(&name),
                            qty: None,
                        });
                    }
                } else {
                    collect_links(node.children(), skip_lists, out);
                }
            }
            _ => {}
        }
    }
}

fn links_in(el: ElementRef<'_>, skip_lists: bool) -> Vec<Link> {
    let mut out = Vec::new();
    collect_links(el.children(), skip_lists, &mut out);
    out
}

fn unquote(s: &str) -> String {
    s.trim()
        .trim_matches(|c| c == '\'' || c == '"' || c == '‘' || c == '’')
        .trim()
        .to_string()
}

/// Text of an element without its nested lists.
fn own_text(el: ElementRef<'_>) -> String {
    fn walk(node: NodeRef<'_, Node>, out: &mut String) {
        for child in node.children() {
            match child.value() {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) if !matches!(e.name(), "ul" | "ol") => walk(child, out),
                _ => {}
            }
        }
    }
    let mut s = String::new();
    walk(*el, &mut s);
    squash(&s)
}

/// `<p><strong>Label:</strong> value <br/> <strong>Next:</strong> ...</p>`
/// split into (label, text, links).
fn fields(p: ElementRef<'_>) -> Vec<(String, String, Vec<Link>)> {
    let mut out: Vec<(String, String, Vec<Link>)> = Vec::new();
    for child in p.children() {
        if let Some(el) = ElementRef::wrap(child)
            && el.value().name() == "strong"
        {
            let label = squash(&el.text().collect::<String>());
            if let Some(label) = label.strip_suffix(':') {
                out.push((label.trim().to_string(), String::new(), Vec::new()));
                continue;
            }
        }
        if let Some((_, text, links)) = out.last_mut() {
            match child.value() {
                Node::Text(t) => text.push_str(t),
                Node::Element(_) => {
                    let el = ElementRef::wrap(child).expect("element node");
                    text.push_str(&el.text().collect::<String>());
                    collect_links(std::iter::once(child), false, links);
                }
                _ => {}
            }
        }
    }
    for (_, text, _) in &mut out {
        *text = squash(text);
    }
    out
}

fn direct_items(list: ElementRef<'_>) -> impl Iterator<Item = ElementRef<'_>> {
    list.children()
        .filter_map(ElementRef::wrap)
        .filter(|e| e.value().name() == "li")
}

fn sublist(li: ElementRef<'_>) -> Option<ElementRef<'_>> {
    li.children()
        .filter_map(ElementRef::wrap)
        .find(|e| matches!(e.value().name(), "ul" | "ol"))
}

fn quest_refs(links: Vec<Link>) -> impl Iterator<Item = QuestRef> {
    links.into_iter().map(|l| QuestRef {
        page: l.slug,
        quest: l.name,
    })
}

/// Reads a page body into what it describes.
pub fn parse(page: &Page) -> Parsed {
    match page.kind {
        Kind::Item => Parsed::Item(parse_item(&page.content)),
        Kind::Quests => Parsed::Quests(parse_quests(&page.content, &page.title)),
        Kind::Shop => Parsed::Shop(parse_shop(&page.content)),
        Kind::Monster => Parsed::Monster {
            drops: parse_monster(&page.content),
        },
        Kind::Disambiguation | Kind::Other => Parsed::Nothing,
    }
}

fn parse_item(content: &str) -> ItemInfo {
    let frag = Html::parse_fragment(content);
    let mut info = ItemInfo::default();
    let mut label = String::new();
    for el in frag.root_element().children().filter_map(ElementRef::wrap) {
        match el.value().name() {
            "p" => {
                for (lab, text, links) in fields(el) {
                    item_field(&mut info, &lab, &text, links);
                    label = lab;
                }
            }
            "ul" => item_list(&mut info, &label, el),
            _ => {}
        }
    }
    info
}

fn item_field(info: &mut ItemInfo, label: &str, text: &str, links: Vec<Link>) {
    let value = (!text.is_empty()).then(|| text.to_string());
    match label {
        "Location" | "Locations" => info
            .locations
            .extend(links.into_iter().map(|place| Location { place, map: None })),
        "Price" => {
            info.price = value;
            price_text(info, text, links);
        }
        "Sellback" => info.sellback = value,
        "Rarity" => info.rarity = value,
        "Type" => info.item_type = value,
        "Description" => info.description = value,
        _ => {}
    }
}

/// Inline price notes: `N/A (Reward from the 'X' quest)`, `(Dropped by Y)`.
fn price_text(info: &mut ItemInfo, text: &str, links: Vec<Link>) {
    if text.contains("Reward from") && text.contains("quest") {
        info.reward_from.extend(quest_refs(links));
    } else if text.contains("Dropped by") {
        info.dropped_by.extend(links);
    } else if text.contains("Merge") && !links.is_empty() {
        info.recipes.push(links);
    }
}

fn item_list(info: &mut ItemInfo, label: &str, list: ElementRef<'_>) {
    match label {
        "Location" | "Locations" => {
            for li in direct_items(list) {
                let mut links = links_in(li, true).into_iter();
                if let Some(place) = links.next() {
                    info.locations.push(Location {
                        place,
                        map: links.next(),
                    });
                }
            }
        }
        "Price" => {
            for li in direct_items(list) {
                let head = own_text(li);
                let nested: Vec<Link> = sublist(li)
                    .map(|ul| {
                        direct_items(ul)
                            .filter_map(|i| links_in(i, true).into_iter().next())
                            .collect()
                    })
                    .unwrap_or_default();
                let inline = links_in(li, true);
                let links = if nested.is_empty() { inline } else { nested };
                if head.contains("Merge") {
                    if !links.is_empty() {
                        info.recipes.push(links);
                    }
                } else {
                    price_text(info, &head, links);
                }
            }
        }
        _ => {}
    }
}

fn parse_quests(content: &str, title: &str) -> Vec<Quest> {
    let frag = Html::parse_fragment(content);
    let mut quests = Vec::new();
    for navset in frag.select(&sel(".yui-navset")) {
        let names: Vec<String> = navset
            .select(&sel(".yui-nav li"))
            .map(|li| squash(&li.text().collect::<String>()))
            .collect();
        let Some(panes) = navset.select(&sel(".yui-content")).next() else {
            continue;
        };
        let panes = panes
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|e| e.value().name() == "div");
        for (name, pane) in names.into_iter().zip(panes) {
            let mut quest = parse_quest(pane);
            quest.name = name;
            quests.push(quest);
        }
    }
    if quests.is_empty() {
        let mut quest = parse_quest(frag.root_element());
        if !quest.required.is_empty() || !quest.rewards.is_empty() {
            quest.name = title.to_string();
            quests.push(quest);
        }
    }
    quests
}

fn parse_quest(pane: ElementRef<'_>) -> Quest {
    let mut quest = Quest::default();
    let mut label = String::new();
    for el in pane.children().filter_map(ElementRef::wrap) {
        match el.value().name() {
            "p" => {
                for (lab, text, _) in fields(el) {
                    if lab == "Requirements" && !text.is_empty() {
                        quest.requirements = Some(text);
                    }
                    label = lab;
                }
            }
            "ul" => {
                let entries =
                    direct_items(el).filter_map(|li| links_in(li, true).into_iter().next());
                if label.contains("Required") {
                    quest.required.extend(entries);
                } else if label.contains("Reward") || label.contains("receive") {
                    quest.rewards.extend(entries);
                }
            }
            _ => {}
        }
    }
    quest
}

fn parse_shop(content: &str) -> Vec<ShopRow> {
    let frag = Html::parse_fragment(content);
    let mut rows = Vec::new();
    for tr in frag.select(&sel("table.wiki-content-table tr")) {
        let cells: Vec<ElementRef<'_>> = tr
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|e| e.value().name() == "td")
            .collect();
        if cells.len() < 3 {
            continue;
        }
        let Some(item) = links_in(cells[1], false).into_iter().next() else {
            continue;
        };
        rows.push(ShopRow {
            item,
            cost: links_in(cells[2], false),
        });
    }
    rows
}

fn parse_monster(content: &str) -> Vec<Link> {
    // Monster pages label the list "Items Dropped:" (and "Temporary Items
    // Dropped:" for quest items); "Drops" is kept for older pages.
    let is_drops = |label: &str| label.starts_with("Drops") || label.ends_with("Dropped");
    let frag = Html::parse_fragment(content);
    let mut label = String::new();
    let mut drops = Vec::new();
    for el in frag.root_element().children().filter_map(ElementRef::wrap) {
        match el.value().name() {
            "p" => {
                for (lab, _, links) in fields(el) {
                    if is_drops(&lab) {
                        drops.extend(links);
                    }
                    label = lab;
                }
            }
            "ul" if is_drops(&label) => {
                drops.extend(
                    direct_items(el).filter_map(|li| links_in(li, true).into_iter().next()),
                );
            }
            _ => {}
        }
    }
    drops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        assert_eq!(parse_qty(" x800"), Some(800));
        assert_eq!(parse_qty(" x1,000,"), Some(1000));
        assert_eq!(parse_qty("Box"), None);
        assert_eq!(parse_qty(" (Shop)"), None);
    }

    #[test]
    fn media_is_stripped() {
        let html = "<p>a <img src=\"https://i.imgur.com/x.png\" alt=\"x\" /> b</p>\n<script>var x = '<p>';</script>\n<!-- ad -->\n<iframe src=\"y\"></iframe><p>c</p>";
        let out = strip_media(html);
        assert!(
            !out.contains("img")
                && !out.contains("script")
                && !out.contains("iframe")
                && !out.contains("ad")
        );
        assert!(out.contains("<p>a  b</p>") && out.contains("<p>c</p>"));
    }

    #[test]
    fn monster_drops_under_items_dropped() {
        // Trimmed from the wiki's monster page layout (Laken, Dec 2026).
        let html = "<p><strong>Total HP:</strong> 19,320<br />\n<strong>Attacks:</strong></p>\n<ul>\n<li>Kick: 94-116</li>\n</ul>\n<p><strong>Temporary Items Dropped:</strong></p>\n<ul>\n<li>Nulgath Trophy</li>\n</ul>\n<p><strong>Items Dropped:</strong></p>\n<ul>\n<li><a href=\"/archfiend-s-favor\">Archfiend's Favor</a>  x1-3</li>\n<li><a href=\"/laken-s-soul\">Laken's Soul</a> (Dropped during the '<a href=\"/dage-the-evil-s-quests\">Image of Dage</a>' quest)</li>\n</ul>";
        let names: Vec<String> = parse_monster(html).into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["Archfiend's Favor", "Laken's Soul"]);
    }
}
