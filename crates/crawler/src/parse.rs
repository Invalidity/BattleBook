//! Reading AQW Wiki pages.
//!
//! [`extract`] cuts the page body out of the wiki's HTML and drops images,
//! scripts and iframes, so no art, not even a link to it, is kept.
//! [`parse`] reads that body into items, merge recipes, quests and shops.

use ego_tree::NodeRef;
use scraper::node::Element;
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

/// Something needed that has no page of its own, such as a drop that only
/// exists during its quest (`Arcane Parchment x1`, dropped by two monsters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
    pub name: String,
    pub qty: Option<u32>,
    pub dropped_by: Vec<Link>,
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
    /// Materials without a page, each with the index of its merge in `recipes`.
    pub loose: Vec<(usize, Loose)>,
    /// Merges that give more than one, as the merge's index in `recipes` and
    /// how many it gives.
    pub gives: Vec<(usize, u32)>,
    pub reward_from: Vec<QuestRef>,
    pub dropped_by: Vec<Link>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Quest {
    pub name: String,
    pub requirements: Option<String>,
    /// What one turn-in takes.
    pub required: Vec<Link>,
    /// What one turn-in takes that has no page of its own.
    pub loose: Vec<Loose>,
    /// What every turn-in gives. An item listed more than once gives one of
    /// those counts (`x5`, `x6` or `x7`).
    pub rewards: Vec<Link>,
    /// What a turn-in gives only some of the time.
    pub random: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopRow {
    pub item: Link,
    pub cost: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Item(Box<ItemInfo>),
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

/// Whether an element holds lines of its own: a list, or a block folded
/// behind a "+ List of Monsters" link.
fn is_nested(e: &Element) -> bool {
    matches!(e.name(), "ul" | "ol") || is_fold(e)
}

fn is_fold(e: &Element) -> bool {
    e.name() == "div" && e.classes().any(|c| c == "collapsible-block")
}

/// A folded block's title and the element with its content.
fn fold(el: ElementRef<'_>) -> Option<(String, ElementRef<'_>)> {
    let content = el.select(&sel(".collapsible-block-content")).next()?;
    let title = el.select(&sel(".collapsible-block-link")).next()?;
    let title = squash(&title.text().collect::<String>());
    let title = title.trim_start_matches(['+', '-']).trim();
    Some((title.to_string(), content))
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
                if skip_lists && is_nested(e) {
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
                Node::Element(e) if !is_nested(e) => walk(child, out),
                _ => {}
            }
        }
    }
    let mut s = String::new();
    walk(*el, &mut s);
    squash(&s)
}

/// A label with its text and links.
type Field = (String, String, Vec<Link>);

/// Headings that some pages write without the colon.
const BARE_LABELS: [&str; 4] = ["Items Required", "Rewards", "Items", "Items Dropped"];

/// `<strong>Label:</strong> value <br/> <strong>Next:</strong> ...` split
/// into its labels.
fn fields<'a>(nodes: impl Iterator<Item = NodeRef<'a, Node>>) -> Vec<Field> {
    let mut out: Vec<Field> = Vec::new();
    for child in nodes {
        if let Some(el) = ElementRef::wrap(child)
            && el.value().name() == "strong"
        {
            let label = squash(&el.text().collect::<String>());
            let bare = BARE_LABELS.contains(&label.as_str());
            if let Some(label) = label.strip_suffix(':').or(bare.then_some(&label)) {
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

/// The parts of a page body the parsers read, in order.
enum Block<'a> {
    Fields(Vec<Field>),
    List(ElementRef<'a>),
    /// A folded block: its title and its content.
    Fold(String, ElementRef<'a>),
}

/// The labelled paragraphs and lists directly under `el`. The wiki leaves
/// out the `<p>` when a picture comes first (every Legend quest starts with
/// its badge), so loose text between blocks is read like a paragraph.
fn blocks(el: ElementRef<'_>) -> Vec<Block<'_>> {
    fn flush<'a>(run: &mut Vec<NodeRef<'a, Node>>, out: &mut Vec<Block<'a>>) {
        let found = fields(run.drain(..));
        if !found.is_empty() {
            out.push(Block::Fields(found));
        }
    }
    let mut out = Vec::new();
    let mut run = Vec::new();
    for child in el.children() {
        let name = child.value().as_element().map(|e| e.name());
        match name {
            None | Some("a" | "br" | "em" | "strong" | "span" | "sub" | "sup") => run.push(child),
            Some(name) => {
                flush(&mut run, &mut out);
                let el = ElementRef::wrap(child).expect("element node");
                match name {
                    "p" => out.push(Block::Fields(fields(el.children()))),
                    "ul" => out.push(Block::List(el)),
                    _ if is_fold(el.value()) => {
                        out.extend(fold(el).map(|(title, content)| Block::Fold(title, content)));
                    }
                    _ => {}
                }
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// One line of a list of needed things.
enum Entry {
    Linked(Link),
    Loose(Loose),
}

/// Reads `Void Aura x20`, or a line whose item has no page: `Arcane
/// Parchment x1` with its monsters in a nested list, or `Gem x3 (Dropped by
/// Ogre)`, where the link is the monster and not the item.
fn entry(li: ElementRef<'_>) -> Option<Entry> {
    let text = own_text(li);
    let inline = links_in(li, true);
    if !inline.is_empty() && (starts_with_link(li) || !text.contains("Dropped by")) {
        return inline.into_iter().next().map(Entry::Linked);
    }
    let head = text.split("(Dropped").next().unwrap_or(&text);
    let head = head.split_once(" for ").map_or(head, |(item, given)| {
        // "Gem x1 for 10 Doomatter" ends in what the merge gives.
        if count_given(given).is_some() {
            item
        } else {
            head
        }
    });
    let (name, qty) = name_and_count(head);
    if name.is_empty() || name == "N/A" {
        return None;
    }
    let mut dropped_by = inline;
    if let Some(list) = sublist(li) {
        for li in direct_items(list).filter(|li| own_text(*li).contains("Dropped by")) {
            dropped_by.extend(links_in(li, true));
            // Several monsters get a list of their own.
            dropped_by.extend(sublist(li).map(first_links).into_iter().flatten());
        }
    }
    Some(Entry::Loose(Loose {
        name,
        qty,
        dropped_by,
    }))
}

/// Whether nothing but quotes and pictures comes before the first link.
fn starts_with_link(li: ElementRef<'_>) -> bool {
    for node in li.descendants() {
        match node.value() {
            Node::Text(t) if !unquote(&squash(t)).is_empty() => return false,
            Node::Element(e) if e.name() == "a" => return true,
            _ => {}
        }
    }
    false
}

/// `Arcane Parchment x1` as its name and count; `50,000 Gold` too. A note
/// after the count, such as `(Stacks up to 600)`, isn't part of the name.
fn name_and_count(text: &str) -> (String, Option<u32>) {
    let text = text.trim();
    if text.ends_with(')')
        && let Some((head, note)) = text.rsplit_once(" (")
    {
        let counted = head
            .rsplit_once(' ')
            .is_some_and(|(_, last)| parse_qty(last).is_some());
        if counted || note.starts_with("Stacks up to") {
            return name_and_count(head);
        }
    }
    if let Some(amount) = text.strip_suffix(" Gold")
        && let Ok(n) = amount.replace(',', "").parse()
    {
        return ("Gold".into(), Some(n));
    }
    if let Some((name, last)) = text.rsplit_once(' ')
        && let Some(n) = parse_qty(last)
    {
        return (unquote(name), Some(n));
    }
    (unquote(text), None)
}

/// Splits list lines into linked things and those without a page.
fn entries<'a>(lines: impl Iterator<Item = ElementRef<'a>>) -> (Vec<Link>, Vec<Loose>) {
    let (mut linked, mut loose) = (Vec::new(), Vec::new());
    for line in lines.filter_map(entry) {
        match line {
            Entry::Linked(l) => linked.push(l),
            Entry::Loose(l) => loose.push(l),
        }
    }
    (linked, loose)
}

fn direct_items(list: ElementRef<'_>) -> impl Iterator<Item = ElementRef<'_>> {
    list.children()
        .filter_map(ElementRef::wrap)
        .filter(|e| e.value().name() == "li")
}

/// The list nested in a line, folded or not.
fn sublist(li: ElementRef<'_>) -> Option<ElementRef<'_>> {
    let list = |el: ElementRef<'_>| matches!(el.value().name(), "ul" | "ol");
    let mut inner = li.children().filter_map(ElementRef::wrap);
    let found = inner.find(|e| is_nested(e.value()))?;
    if list(found) {
        return Some(found);
    }
    let (_, content) = fold(found)?;
    content
        .children()
        .filter_map(ElementRef::wrap)
        .find(|e| list(*e))
}

/// The first link of each line.
fn first_links(list: ElementRef<'_>) -> Vec<Link> {
    direct_items(list)
        .filter_map(|li| links_in(li, true).into_iter().next())
        .collect()
}

fn quest_refs(links: Vec<Link>) -> impl Iterator<Item = QuestRef> {
    links.into_iter().map(|l| QuestRef {
        page: l.slug,
        quest: l.name,
    })
}

/// A list of quests. A line is a link named after the quest, or, for a quest
/// that several NPCs give, the plain name over a list of their quest pages.
fn quest_list(list: ElementRef<'_>) -> Vec<QuestRef> {
    let mut out = Vec::new();
    for li in direct_items(list) {
        let link = links_in(li, true).into_iter().next();
        if let Some(l) = link {
            out.extend(quest_refs(vec![l]));
        } else if let Some(givers) = sublist(li) {
            let quest = unquote(&own_text(li));
            out.extend(first_links(givers).into_iter().map(|l| QuestRef {
                page: l.slug,
                quest: quest.clone(),
            }));
        }
    }
    out
}

/// The count at the start of what a merge gives: `10 Dark Crystal Shards`.
/// Money isn't an item, so `100 Gold` gives none.
fn count_given(text: &str) -> Option<u32> {
    let (n, what) = text.trim().split_once(' ')?;
    if what.starts_with("Gold") || what.starts_with("AC") {
        return None;
    }
    n.replace(',', "").parse().ok().filter(|&n| n > 0)
}

/// How many a merge gives: from its heading (`Merge the following to make 10
/// Gems:`) or a material's line (`Receipt of Swindle x1 for 10 Doomatter`).
fn merge_gives(head: &str, list: Option<ElementRef<'_>>) -> u32 {
    let in_line = |line: String| {
        let (item, given) = line.split_once(" for ")?;
        name_and_count(item).1?;
        count_given(given)
    };
    let lines = list.into_iter().flat_map(direct_items).map(own_text);
    head.split_once(" to make ")
        .and_then(|(_, given)| count_given(given))
        .or_else(|| in_line(head.to_string()))
        .or_else(|| lines.filter_map(in_line).max())
        .unwrap_or(1)
}

/// Reads a page body into what it describes.
pub fn parse(page: &Page) -> Parsed {
    match page.kind {
        Kind::Item => Parsed::Item(Box::new(parse_item(&page.content))),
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
    let mut info = item_info(frag.root_element());
    // An item with older versions of itself has a tab for each, the current
    // one first. Tabs under a page's own details only hold pictures.
    let found_a_way =
        !(info.recipes.is_empty() && info.reward_from.is_empty() && info.dropped_by.is_empty());
    if info.price.is_none()
        && !found_a_way
        && let Some(tab) = frag.select(&sel(".yui-content > div")).next()
    {
        info = item_info(tab);
    }
    info
}

fn item_info(body: ElementRef<'_>) -> ItemInfo {
    let mut info = ItemInfo::default();
    let mut label = String::new();
    for block in blocks(body) {
        match block {
            Block::Fields(found) => {
                for (lab, text, links) in found {
                    item_field(&mut info, &lab, &text, links);
                    label = lab;
                }
            }
            Block::List(ul) => item_list(&mut info, &label, ul),
            Block::Fold(title, content) => {
                let lists = content.children().filter_map(ElementRef::wrap);
                for ul in lists.filter(|e| e.value().name() == "ul") {
                    // The title takes the place of the line over a list,
                    // unless it only says "List of Monsters".
                    if label == "Price" && title.contains("quest") {
                        price_group(&mut info, &title, Vec::new(), Some(ul));
                    } else {
                        item_list(&mut info, &label, ul);
                    }
                }
            }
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
                price_group(info, &own_text(li), links_in(li, true), sublist(li));
            }
        }
        _ => {}
    }
}

/// One way to get the item: the line that says how, its links, and the list
/// under it.
fn price_group(info: &mut ItemInfo, head: &str, links: Vec<Link>, list: Option<ElementRef<'_>>) {
    if head.contains("Merge") {
        let (mut linked, loose) = list.map(|ul| entries(direct_items(ul))).unwrap_or_default();
        if linked.is_empty() && loose.is_empty() {
            linked = links;
        }
        if linked.is_empty() && loose.is_empty() {
            return;
        }
        let recipe = info.recipes.len();
        let gives = merge_gives(head, list);
        if gives > 1 {
            info.gives.push((recipe, gives));
        }
        info.recipes.push(linked);
        info.loose.extend(loose.into_iter().map(|l| (recipe, l)));
    } else if head.contains("Reward from") && head.contains("quest") {
        let mut found = list.map(quest_list).unwrap_or_default();
        if found.is_empty() {
            found.extend(quest_refs(links));
        }
        info.reward_from.extend(found);
    } else if head.contains("Dropped by") {
        let nested = list.map(first_links).unwrap_or_default();
        info.dropped_by
            .extend(if nested.is_empty() { links } else { nested });
    } else if is_price(head) && !info.price.as_deref().is_some_and(is_price) {
        info.price = Some(head.to_string());
    }
}

/// Whether a price line is a price, and not "N/A (Dropped by ...)".
pub(crate) fn is_price(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit()) && (text.contains("Gold") || text.contains("AC"))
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
        if !(quest.required.is_empty()
            && quest.loose.is_empty()
            && quest.rewards.is_empty()
            && quest.random.is_empty())
        {
            quest.name = title.to_string();
            quests.push(quest);
        }
    }
    quests
}

/// Whether a quest's list is of what it gives. Rewards that are items often
/// come under a plain "Items:" after the gold and experience.
fn gives(label: &str) -> bool {
    ["Reward", "receive", "choose"]
        .iter()
        .any(|w| label.contains(w))
        || matches!(label, "Items" | "Item")
}

fn parse_quest(pane: ElementRef<'_>) -> Quest {
    let mut quest = Quest::default();
    let mut label = String::new();
    for block in blocks(pane) {
        match block {
            Block::Fields(found) => {
                for (lab, text, _) in found {
                    if lab == "Requirements" && !text.is_empty() {
                        quest.requirements = Some(text);
                    }
                    label = lab;
                }
            }
            Block::List(ul) if label.contains("Required") => {
                let (linked, loose) = entries(direct_items(ul));
                quest.required.extend(linked);
                quest.loose.extend(loose);
            }
            Block::List(ul) if gives(&label) => {
                let given: Vec<Link> = direct_items(ul)
                    .filter_map(|li| links_in(li, true).into_iter().next())
                    .collect();
                // "One of the following" is luck when it lists several items,
                // and only a varying count when it lists one. One you choose
                // is never luck, though "may also" often leads to it.
                let one_of_many = label.contains("one of the following")
                    && given.iter().any(|l| l.slug != given[0].slug);
                let luck = label.contains("random") || label.contains("may also") || one_of_many;
                if luck && !label.contains("choose") {
                    quest.random.extend(given);
                } else {
                    quest.rewards.extend(given);
                }
            }
            Block::List(_) | Block::Fold(..) => {}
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
                for (lab, _, links) in fields(el.children()) {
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
    fn names_with_counts() {
        let of = |t: &str| {
            let (name, n) = name_and_count(t);
            (name, n)
        };
        assert_eq!(
            of("Arcane Parchment x1"),
            ("Arcane Parchment".into(), Some(1))
        );
        assert_eq!(of("Undead Energy x5,000").1, Some(5000));
        assert_eq!(of("50,000 Gold"), ("Gold".into(), Some(50_000)));
        assert_eq!(of("Heart of Gold"), ("Heart of Gold".into(), None));
        assert_eq!(of("'Slime'"), ("Slime".into(), None));
        // A note after the count isn't part of the name.
        assert_eq!(
            of("War Medals x5 (Stacks up to 600)"),
            ("War Medals".into(), Some(5))
        );
        assert_eq!(
            of("War Medal (Stacks up to 20)"),
            ("War Medal".into(), None)
        );
        assert_eq!(of("Gem (Rare) x3"), ("Gem (Rare)".into(), Some(3)));
        assert_eq!(of("Gem (Rare)"), ("Gem (Rare)".into(), None));
    }

    /// The HTML in the tests below is written for them in the wiki's layout.
    fn folded(title: &str, content: &str) -> String {
        let title = title.replace(' ', "&nbsp;");
        format!(
            "<div class=\"collapsible-block\">\n<div class=\"collapsible-block-folded\">\
             <a class=\"collapsible-block-link\" href=\"javascript:;\">+&nbsp;{title}</a></div>\n\
             <div class=\"collapsible-block-unfolded\" style=\"display:none\">\n\
             <div class=\"collapsible-block-unfolded-link\">\
             <a class=\"collapsible-block-link\" href=\"javascript:;\">-&nbsp;{title}</a></div>\n\
             <div class=\"collapsible-block-content\">\n{content}\n</div>\n</div>\n</div>\n"
        )
    }

    fn names(links: &[Link]) -> Vec<&str> {
        links.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn folded_lists_on_item_pages_are_read() {
        let html = format!(
            "<p><strong>Locations:</strong></p>\n{}\
             <p><strong>Price:</strong> N/A</p>\n{}{}\
             <p><strong>Sellback:</strong> 0 AC</p>\n\
             <p><strong>Notes:</strong></p>\n{}",
            folded(
                "List of Locations",
                "<ul>\n<li><a href=\"/old-crypt\">Old Crypt</a></li>\n\
                 <li><a href=\"/bone-shop\">Bone Shop</a> - <a href=\"/old-town\">Old Town</a></li>\n</ul>",
            ),
            folded(
                "List of Monsters",
                "<ul>\n<li>Dropped by:\n<ul>\n<li><a href=\"/bone-one\">Bone One</a> (1)</li>\n\
                 <li><a href=\"/bone-two\">Bone Two</a></li>\n</ul>\n</li>\n</ul>",
            ),
            folded(
                "Reward from the following quests:",
                "<ul>\n<li>'<a href=\"/a-quests\">First Quest</a>'</li>\n\
                 <li><a href=\"/b-quests\">B's Quests</a></li>\n\
                 <li>'Spin the Wheel'\n<ul>\n<li><a href=\"/c-quests#Farming\">C (NPC)</a></li>\n\
                 <li><a href=\"/d-quests\">D's Pet</a></li>\n</ul>\n</li>\n</ul>",
            ),
            folded(
                "Used in the following quests:",
                "<ul>\n<li>'<a href=\"/z-quests\">Not a source</a>'</li>\n</ul>",
            ),
        );
        let info = parse_item(&html);
        assert_eq!(info.locations.len(), 2);
        assert_eq!(info.locations[1].map.as_ref().unwrap().name, "Old Town");
        assert_eq!(names(&info.dropped_by), ["Bone One", "Bone Two"]);
        let quests: Vec<(&str, &str)> = info
            .reward_from
            .iter()
            .map(|q| (q.page.as_str(), q.quest.as_str()))
            .collect();
        assert_eq!(
            quests,
            [
                ("a-quests", "First Quest"),
                ("b-quests", "B's Quests"),
                ("c-quests", "Spin the Wheel"),
                ("d-quests", "Spin the Wheel"),
            ]
        );
        assert_eq!(info.sellback.as_deref(), Some("0 AC"));
    }

    #[test]
    fn a_page_with_tabs_gives_its_first_tab() {
        let tab = |quest: &str| {
            format!(
                "<div>\n<p><strong>Price:</strong> N/A</p>\n<ul>\n<li>Reward from the \
                 '<a href=\"/a-quests\">{quest}</a>' quest</li>\n</ul>\n\
                 <p><strong>Sellback:</strong> 0 AC</p>\n</div>\n"
            )
        };
        let html = format!(
            "<div class=\"yui-navset\">\n<ul class=\"yui-nav\">\n<li><a><em>Helm</em></a></li>\n\
             <li><a><em>Helm 14</em></a></li>\n</ul>\n<div class=\"yui-content\">\n{}{}</div>\n</div>",
            tab("This Year"),
            tab("Last Year")
        );
        let info = parse_item(&html);
        assert_eq!(info.reward_from.len(), 1);
        assert_eq!(info.reward_from[0].quest, "This Year");
        assert_eq!(info.price.as_deref(), Some("N/A"));
    }

    #[test]
    fn tabs_of_pictures_leave_the_merge_above_them_alone() {
        let html = "<p><strong>Price:</strong></p>\n<ul>\n\
            <li>Dropped by <a href=\"/bone-terror\">Bone Terror</a></li>\n\
            <li>Merge the following:\n<ul>\n\
            <li><a href=\"/dual-axes\">Dual Axes</a> x1</li>\n<li>100 Gold</li>\n</ul>\n</li>\n</ul>\n\
            <p><strong>Sellback:</strong> 25 Gold</p>\n\
            <div class=\"yui-navset\">\n<ul class=\"yui-nav\">\n<li><a><em>Normal</em></a></li>\n\
            <li><a><em>Animated</em></a></li>\n</ul>\n<div class=\"yui-content\">\n\
            <div></div>\n<div></div>\n</div>\n</div>";
        let info = parse_item(html);
        assert_eq!(names(&info.recipes[0]), ["Dual Axes"]);
        assert_eq!(info.loose[0].1.name, "Gold");
        assert_eq!(names(&info.dropped_by), ["Bone Terror"]);
    }

    #[test]
    fn a_price_can_be_a_line_in_a_list() {
        let html = "<p><strong>Price:</strong></p>\n<ul>\n<li>100,000 Gold</li>\n\
            <li>Reward from <a href=\"/someone\">Someone</a> as a gift</li>\n</ul>";
        let info = parse_item(html);
        assert_eq!(info.price.as_deref(), Some("100,000 Gold"));
        assert!(info.reward_from.is_empty());
    }

    #[test]
    fn merges_say_how_many_they_give() {
        let html = "<p><strong>Price:</strong> N/A</p>\n<ul>\n\
            <li>Merge the following:\n<ul>\n\
            <li><a href=\"/badge\">Badge</a> x5 for 2 Gems</li>\n</ul>\n</li>\n\
            <li>Merge the following to make 1,000 Gems:\n<ul>\n\
            <li><a href=\"/receipt\">Receipt</a> x3</li>\n<li>50,000 Gold</li>\n</ul>\n</li>\n\
            <li>Merge the following:\n<ul>\n\
            <li><a href=\"/letter-for-2-friends\">Letter for 2 Friends</a> x1</li>\n</ul>\n</li>\n\
            <li>Merge the following:\n<ul>\n\
            <li>Odd Coin x4 for 10 Gems</li>\n</ul>\n</li>\n</ul>";
        let info = parse_item(html);
        assert_eq!(info.recipes.len(), 4);
        assert_eq!(info.gives, [(0, 2), (1, 1000), (3, 10)]);
        assert_eq!(info.recipes[0][0].qty, Some(5));
        assert_eq!(info.loose[0].1.name, "Gold");
        assert_eq!(
            (info.loose[1].1.name.as_str(), info.loose[1].1.qty),
            ("Odd Coin", Some(4))
        );
    }

    #[test]
    fn a_quest_drop_lists_every_monster() {
        let html = "<p><strong>Items Required:</strong></p>\n<ul>\n\
            <li>Rough Ore x30\n<ul>\n<li>Dropped by:\n<ul>\n\
            <li><a href=\"/rock-one\">Rock One</a></li>\n\
            <li><a href=\"/rock-two\">Rock Two</a> (2)</li>\n</ul>\n</li>\n</ul>\n</li>\n\
            <li>War Medals x5 (Stacks up to 600)\n<ul>\n\
            <li>Dropped by <a href=\"/soldier\">Soldier</a></li>\n</ul>\n</li>\n\
            <li>Holly x3\n<ul>\n<li>Click on the arrows</li>\n</ul>\n</li>\n</ul>";
        let quest = &parse_quests(html, "Dig")[0];
        let got: Vec<_> = quest
            .loose
            .iter()
            .map(|l| (l.name.as_str(), l.qty, names(&l.dropped_by)))
            .collect();
        assert_eq!(
            got,
            [
                ("Rough Ore", Some(30), vec!["Rock One", "Rock Two"]),
                ("War Medals", Some(5), vec!["Soldier"]),
                ("Holly", Some(3), vec![]),
            ]
        );
    }

    #[test]
    fn quest_headings_can_leave_out_the_colon() {
        let html = "<p><strong>Items Required</strong></p>\n<ul>\n<li>Frost Heart x10</li>\n</ul>\n\
            <p><strong>Rewards</strong></p>\n<ul>\n<li>2,000 Gold</li>\n<li>1,000 Exp</li>\n</ul>\n\
            <p><strong>Items:</strong></p>\n<ul>\n\
            <li><a href=\"/legion-token\">Legion Token</a> x20</li>\n</ul>";
        let quest = &parse_quests(html, "Winter")[0];
        let needs: Vec<_> = quest.loose.iter().map(|l| (&*l.name, l.qty)).collect();
        assert_eq!(needs, [("Frost Heart", Some(10))]);
        assert_eq!(names(&quest.rewards), ["Legion Token"]);
    }

    #[test]
    fn a_reward_you_choose_is_given_every_time() {
        for heading in [
            "You may also choose one of:",
            "You may also choose one of the following:",
        ] {
            let html = format!(
                "<p><strong>Items Required:</strong></p>\n<ul>\n<li>Blood Rune x7</li>\n</ul>\n\
                 <p><strong>{heading}</strong></p>\n<ul>\n\
                 <li><a href=\"/tainted-gem\">Tainted Gem</a> x40</li>\n\
                 <li><a href=\"/blood-gem\">Blood Gem</a> x10</li>\n</ul>"
            );
            let quest = &parse_quests(&html, "Tenacity")[0];
            let given: Vec<_> = quest.rewards.iter().map(|l| (&*l.name, l.qty)).collect();
            assert_eq!(
                given,
                [("Tainted Gem", Some(40)), ("Blood Gem", Some(10))],
                "{heading}"
            );
            assert!(quest.random.is_empty(), "{heading}");
        }
    }

    #[test]
    fn a_quest_can_need_nothing() {
        let html = "<p><strong>Items Required:</strong></p>\n<ul>\n<li>N/A</li>\n</ul>\n\
            <p><strong>Items:</strong></p>\n<ul>\n\
            <li><a href=\"/the-contract\">The Contract</a></li>\n</ul>";
        let quest = &parse_quests(html, "Contract")[0];
        assert!(quest.required.is_empty() && quest.loose.is_empty());
        assert_eq!(names(&quest.rewards), ["The Contract"]);
    }

    #[test]
    fn a_linked_monster_is_not_the_item_it_drops() {
        // Written for this test in the wiki's layout.
        let html = "<p><strong>Items Required:</strong></p>\n<ul>\n\
            <li><a href=\"/shiny-gem\">Shiny Gem</a> x2</li>\n\
            <li>Ogre Tooth x3 (Dropped by <a href=\"/ogre\">Ogre</a>)</li>\n</ul>\n\
            <p><strong>You will receive one of the following items:</strong></p>\n<ul>\n\
            <li><a href=\"/hat\">Hat</a></li>\n<li><a href=\"/cape\">Cape</a></li>\n</ul>";
        let quests = parse_quests(html, "A Quest");
        let q = &quests[0];
        assert_eq!(q.required.len(), 1);
        assert_eq!(q.required[0].name, "Shiny Gem");
        assert_eq!(
            (q.loose[0].name.as_str(), q.loose[0].qty),
            ("Ogre Tooth", Some(3))
        );
        assert_eq!(q.loose[0].dropped_by[0].name, "Ogre");
        assert!(q.rewards.is_empty(), "one of two items is luck");
        assert_eq!(q.random.len(), 2);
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
