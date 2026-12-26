//! The Ledger page: item goals, with everything each one needs.
//!
//! A goal shows as an outline (a foldable tree with a detail panel) or a map
//! (a card per requirement with a detail strip). Counts are typed in by the
//! player and saved in `ledger.json` beside the app's settings.
//!
//! What items need comes from one ready-made file, `aqw-items.json`, which
//! `battlebook-crawler export` writes. The app never asks the wiki for
//! anything. Without the file the page says so and the rest of the app works
//! as usual.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use battlebook_core::items::{ITEM_FILE, Item, ItemBook, wiki_url};
use battlebook_core::ledger::{LedgerLayout, LedgerState, Plan, Row, Shown, Way, WayKind, ways};
use battlebook_core::ultras::group_thousands;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{AppTheme, Palette};
use crate::ultra_cards::{chip, section_label};

/// A map with more requirements than this opens as an outline.
pub const MAP_LIMIT: usize = 5;

/// The most materials a map card lists; the outline has the rest.
const CARD_LIMIT: usize = 5;

/// The most items the goal picker lists at once.
const PICKER_LIMIT: usize = 40;

/// The largest count that can be typed in.
const MAX_COUNT: u32 = 9_999_999;

/// The item data, or why there is none.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemData {
    Loaded(Box<ItemBook>),
    /// No file in any of the places the app looks.
    Missing,
    /// A file is there but can't be used.
    Broken(String),
}

impl ItemData {
    /// Reads the newest usable file among `places`.
    pub fn load(places: &[PathBuf]) -> Self {
        let mut newest: Option<ItemBook> = None;
        let mut problem = None;
        for path in places.iter().filter(|p| p.exists()) {
            match ItemBook::from_path(path) {
                Ok(book) => {
                    if newest
                        .as_ref()
                        .is_none_or(|n| book.exported_at > n.exported_at)
                    {
                        newest = Some(book);
                    }
                }
                Err(e) => problem = Some(format!("{}: {e}", path.display())),
            }
        }
        match (newest, problem) {
            (Some(book), _) => Self::Loaded(Box::new(book)),
            (None, Some(problem)) => Self::Broken(problem),
            (None, None) => Self::Missing,
        }
    }

    fn book(&self) -> Option<&ItemBook> {
        match self {
            Self::Loaded(book) => Some(book),
            _ => None,
        }
    }
}

/// A goal's card in the strip.
struct GoalCard {
    key: String,
    name: String,
    /// `None` when the item data doesn't have it.
    percent: Option<u32>,
}

pub struct LedgerView {
    theme: AppTheme,
    /// Where the item data may be. The first is the folder shown to the
    /// player; with none, nothing is read.
    places: Vec<PathBuf>,
    data: ItemData,
    state: LedgerState,
    /// Where the ledger is saved; `None` keeps it for this run only.
    path: Option<PathBuf>,
    problem: Option<SharedString>,
    plan: Option<Plan>,
    cards: Vec<GoalCard>,
    selected: usize,
    /// Unfolded outline rows, by [`row_path`].
    unfolded: HashSet<String>,
    picking: bool,
    search: Entity<InputState>,
    count: Entity<InputState>,
    _subscriptions: [Subscription; 2],
}

impl LedgerView {
    /// `settings` is the app's settings file: the ledger is saved beside it,
    /// and the item data is looked for there and beside the program.
    pub fn new(
        settings: Option<&std::path::Path>,
        theme: AppTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path = settings.map(|s| s.with_file_name("ledger.json"));
        let mut places = Vec::new();
        if let Some(settings) = settings {
            places.push(settings.with_file_name(ITEM_FILE));
            if let Ok(exe) = std::env::current_exe() {
                places.push(exe.with_file_name(ITEM_FILE));
            }
        }
        let (state, path, problem) = match path {
            None => (LedgerState::default(), None, None),
            Some(path) => match LedgerState::load(&path) {
                Ok(state) => (state, Some(path), None),
                // Don't save over counts that might still be rescued.
                Err(e) => (
                    LedgerState::default(),
                    None,
                    Some(
                        format!("Your saved goals couldn't be read, so changes aren't saved: {e}")
                            .into(),
                    ),
                ),
            },
        };
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search every item"));
        let count = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&count, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let typed = parse_count(&input.read(cx).value());
                    this.set_count(typed, cx);
                }
            }),
        ];
        let mut this = Self {
            theme,
            data: ItemData::load(&places),
            places,
            state,
            path,
            problem,
            plan: None,
            cards: Vec::new(),
            selected: 0,
            unfolded: HashSet::new(),
            picking: false,
            search,
            count,
            _subscriptions: subscriptions,
        };
        this.open_first(window, cx);
        this
    }

    pub fn set_theme(&mut self, theme: AppTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn data(&self) -> &ItemData {
        &self.data
    }

    pub fn state(&self) -> &LedgerState {
        &self.state
    }

    pub fn plan(&self) -> Option<&Plan> {
        self.plan.as_ref()
    }

    /// The selected row, or `None` with no goal open.
    pub fn selected(&self) -> Option<&Row> {
        self.plan.as_ref()?.rows.get(self.selected)
    }

    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    /// The layout on screen: the picked one, unless the goal has too many
    /// requirements (or none) for a map.
    pub fn layout(&self) -> LedgerLayout {
        let top = self.plan.as_ref().map_or(0, |p| p.goal().children.len());
        if (1..=MAP_LIMIT).contains(&top) {
            self.state.layout
        } else {
            LedgerLayout::Outline
        }
    }

    /// Looks for the item data again.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.data = ItemData::load(&self.places);
        self.open_first(window, cx);
    }

    fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picking = self.state.goals.is_empty();
        let open = self
            .state
            .open
            .clone()
            .filter(|g| self.state.goals.contains(g))
            .or_else(|| self.state.goals.first().cloned());
        self.state.open = open;
        self.rebuild();
        self.select_first(window, cx);
    }

    /// Works the plan and the goal cards out again.
    fn rebuild(&mut self) {
        let Some(book) = self.data.book() else {
            self.plan = None;
            self.cards.clear();
            return;
        };
        let state = &self.state;
        self.plan = state
            .open
            .as_deref()
            .and_then(|g| Plan::build(book, state, g));
        self.cards = state
            .goals
            .iter()
            .map(|key| {
                let percent = if state.open.as_ref() == Some(key) {
                    self.plan.as_ref().map(|p| p.goal().percent())
                } else {
                    Plan::build(book, state, key).map(|p| p.goal().percent())
                };
                GoalCard {
                    key: key.clone(),
                    name: book
                        .item(key)
                        .map_or_else(|| key.clone(), |i| i.name.clone()),
                    percent,
                }
            })
            .collect();
    }

    /// Saves the ledger and redraws, after any change to it.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.rebuild();
        if let Some(path) = &self.path {
            self.problem = self
                .state
                .save(path)
                .err()
                .map(|e| format!("Your last change wasn't saved: {e}").into());
        }
        cx.notify();
    }

    /// Puts the selected item's count in the count box.
    fn show_count(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let have = self
            .selected()
            .map_or(0, |r| self.state.have(&r.item))
            .to_string();
        self.count
            .update(cx, |input, cx| input.set_value(have, window, cx));
        cx.notify();
    }

    fn select_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.plan.as_ref().map_or(0, |p| p.rows.len());
        self.selected = usize::from(rows > 1);
        self.show_count(window, cx);
    }

    pub fn select(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = row;
        self.show_count(window, cx);
    }

    /// Selects a row and unfolds everything above it, so it's in view.
    fn reveal(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(plan) = &self.plan {
            let above = std::iter::successors(plan.rows[row].parent, |&i| plan.rows[i].parent);
            self.unfolded.extend(above.map(|i| row_path(plan, i)));
        }
        self.select(row, window, cx);
    }

    pub fn open_goal(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.open = Some(key.to_string());
        self.picking = false;
        self.changed(cx);
        self.select_first(window, cx);
    }

    pub fn add_goal(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.add_goal(key);
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.open_goal(key, window, cx);
    }

    pub fn remove_goal(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.remove_goal(key);
        self.picking = self.state.goals.is_empty();
        self.changed(cx);
        self.select_first(window, cx);
    }

    pub fn set_layout(
        &mut self,
        layout: LedgerLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.layout = layout;
        self.changed(cx);
        // Keep the selected item in view in the outline.
        if self.plan.is_some() {
            self.reveal(self.selected, window, cx);
        }
    }

    /// Sets how many of the selected item the player has.
    fn set_count(&mut self, count: u32, cx: &mut Context<Self>) {
        let Some(key) = self.selected().map(|r| r.item.clone()) else {
            return;
        };
        if self.state.have(&key) != count.min(MAX_COUNT) {
            self.state.set_have(&key, count.min(MAX_COUNT));
            self.changed(cx);
        }
    }

    pub fn set_have(&mut self, count: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.set_count(count, cx);
        self.show_count(window, cx);
    }

    /// How many of the selected item the open steps ask for between them.
    fn asked(&self) -> u32 {
        let (Some(plan), Some(row)) = (&self.plan, self.selected()) else {
            return 0;
        };
        plan.needed_in_all(&row.item).max(row.need)
    }

    pub fn mark_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self
            .selected()
            .map_or(0, |r| self.state.have(&r.item))
            .max(self.asked());
        self.set_have(count, window, cx);
    }

    /// Records a turn-in or merge of a row that's ready.
    pub fn hand_in(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(book), Some(key)) = (
            self.data.book(),
            self.plan
                .as_ref()
                .and_then(|p| p.rows.get(row))
                .map(|r| r.item.clone()),
        ) else {
            return;
        };
        if self.state.hand_in(book, &key) {
            self.changed(cx);
            self.show_count(window, cx);
        }
    }

    /// Picks how an item is obtained, by [`Way::id`].
    pub fn pick_way(&mut self, item: &str, way: &str, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.plan.as_ref().map(|p| row_path(p, self.selected));
        self.state.ways.insert(item.to_string(), way.to_string());
        self.changed(cx);
        // The rows moved; find the selected one again.
        if let Some(plan) = &self.plan {
            self.selected = (0..plan.rows.len())
                .find(|&i| Some(row_path(plan, i)) == at)
                .unwrap_or(0);
        }
        self.show_count(window, cx);
    }

    /// The goals the picker offers: the crawl's own list until something is
    /// typed, then every item whose name has it. The list leaves out items
    /// that are only sold in a shop, since they have nothing to farm.
    pub fn suggestions(&self, typed: &str) -> Vec<&str> {
        let Some(book) = self.data.book() else {
            return Vec::new();
        };
        let typed = typed.trim().to_lowercase();
        let fresh = |key: &&str| !self.state.goals.iter().any(|g| g == key);
        if typed.is_empty() {
            return book
                .goals
                .iter()
                .map(String::as_str)
                .filter(|key| book.item(key).is_some_and(Item::is_farmed))
                .filter(fresh)
                .collect();
        }
        let mut found: Vec<(&str, &Item)> = book
            .items
            .iter()
            .filter(|(_, i)| i.fetched_at.is_some() && i.name.to_lowercase().contains(&typed))
            .map(|(key, i)| (key.as_str(), i))
            .filter(|(key, _)| fresh(key))
            .collect();
        // Names that start with it first, then the shortest.
        found.sort_by_key(|(_, i)| {
            let name = i.name.to_lowercase();
            (!name.starts_with(&typed), name.len(), name)
        });
        found.truncate(PICKER_LIMIT);
        found.into_iter().map(|(key, _)| key).collect()
    }
}

/// The keys from the goal down to a row: what tells two rows of the same
/// item apart, and stays the same when other rows come and go.
fn row_path(plan: &Plan, row: usize) -> String {
    let mut keys: Vec<&str> = std::iter::successors(Some(row), |&i| plan.rows[i].parent)
        .map(|i| plan.rows[i].item.as_str())
        .collect();
    keys.reverse();
    keys.join(" > ")
}

/// A typed count: digits, with spaces, commas and dots ignored.
fn parse_count(text: &str) -> u32 {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    digits.parse().unwrap_or(MAX_COUNT).min(MAX_COUNT)
}

fn count(n: u32) -> String {
    group_thousands(n.into())
}

/// How much the + and - buttons move a count.
fn step(need: u32) -> u32 {
    match need {
        1000.. => 100,
        100.. => 10,
        _ => 1,
    }
}

/// "today", "1 day ago", "12 days ago".
fn days_ago(then: i64, now: i64) -> String {
    match (now - then).max(0) / 86_400 {
        0 => "today".into(),
        1 => "1 day ago".into(),
        n => format!("{n} days ago"),
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Where an item is: its shop or map, with the shop's map.
fn place_line(item: &Item) -> Option<String> {
    let names: Vec<String> = item
        .places
        .iter()
        .map(|p| match &p.map {
            Some(map) => format!("{} in {map}", p.name),
            None => p.name.clone(),
        })
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// One line on how an item is obtained.
fn way_line(way: &Way<'_>) -> String {
    let gives = match way.gives {
        (1, 1) => String::new(),
        (a, b) if a == b => format!(", gives {}", count(a)),
        (a, b) => format!(", gives {} to {}", count(a), count(b)),
    };
    match way.kind {
        WayKind::Merge => format!("{}{gives}", way.label),
        WayKind::Quest => {
            let luck = if way.random { ", not every time" } else { "" };
            format!("Quest: {}{gives}{luck}", way.label)
        }
        WayKind::Drop => format!("Dropped by {}", way.label),
        WayKind::Buy => format!("Costs {}", way.label),
        WayKind::Unknown => way.label.clone(),
    }
}

fn hex(c: u32) -> Hsla {
    rgb(c).into()
}

/// A button's fill and text; the border is the fill's, or the theme's on a
/// plain one.
fn filled_button(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    (bg, fg): (u32, u32),
    border: u32,
    hover: Hsla,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(34.))
        .px_3()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded_lg()
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label)
}

fn button(id: impl Into<ElementId>, label: impl IntoElement, p: &Palette) -> Stateful<Div> {
    filled_button(id, label, (p.panel, p.ink), p.border, hex(p.track))
}

/// A button that's switched on.
fn on_button(id: impl Into<ElementId>, label: impl IntoElement, p: &Palette) -> Stateful<Div> {
    filled_button(id, label, (p.nav_bg, p.nav_fg), p.nav_bg, hex(p.nav_bg))
}

fn main_button(id: impl Into<ElementId>, label: impl IntoElement, p: &Palette) -> Stateful<Div> {
    let hover = hex(p.bar).opacity(0.85);
    filled_button(id, label, (p.bar, p.panel), p.bar, hover).font_weight(FontWeight::SEMIBOLD)
}

fn bar(progress: f32, height: f32, color: u32, p: &Palette) -> Div {
    div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(rgb(p.track))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(progress.clamp(0., 1.)))
                .rounded_full()
                .bg(rgb(color)),
        )
}

fn ok_chip(label: &'static str, p: &Palette) -> Div {
    chip(
        label,
        hex(p.ok).opacity(0.16),
        hex(p.ok).blend(hex(p.ink).opacity(0.35)),
    )
    .flex_shrink_0()
    .font_weight(FontWeight::SEMIBOLD)
}

fn plain_chip(label: impl Into<SharedString>, p: &Palette) -> Div {
    chip(label, hex(p.chip), hex(p.chip_fg)).flex_shrink_0()
}

fn ready_label(kind: WayKind) -> &'static str {
    match kind {
        WayKind::Merge => "Ready to merge",
        _ => "Ready to turn in",
    }
}

fn hand_in_label(kind: WayKind) -> &'static str {
    match kind {
        WayKind::Merge => "I merged it",
        _ => "I turned it in",
    }
}

impl LedgerView {
    fn heading(&self, text: impl Into<SharedString>, p: &Palette) -> Div {
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(p.head))
            .when_some(self.theme.heading_font(), |el, f| el.font_family(f))
            .child(text.into())
    }

    fn panel(p: &Palette) -> Div {
        v_flex()
            .p_5()
            .gap_4()
            .rounded_xl()
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(p.panel))
            .text_color(rgb(p.ink))
    }

    /// The page without item data: what's missing and where it goes.
    fn no_data(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let folder = self
            .places
            .first()
            .and_then(|f| f.parent())
            .map(PathBuf::from);
        let (title, text): (&str, SharedString) = match &self.data {
            ItemData::Broken(e) => (
                "The item data can't be used",
                format!("{e}. Replace the file with a fresh one, then check again.").into(),
            ),
            _ => (
                "No item data yet",
                format!(
                    "The Ledger reads what each item needs from one file, {ITEM_FILE}, and it \
                     isn't on this PC. Put it in the folder below, then check again. \
                     Everything else in BattleBook works without it."
                )
                .into(),
            ),
        };
        Self::panel(p)
            .child(self.heading(title, p).text_2xl())
            .child(div().child(text))
            .when_some(folder.clone(), |el, folder| {
                el.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(rgb(p.chip))
                        .text_color(rgb(p.chip_fg))
                        .child(folder.display().to_string()),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        main_button("check-again", "Check again", p)
                            .on_click(cx.listener(|this, _, window, cx| this.reload(window, cx))),
                    )
                    .when_some(folder, |el, folder| {
                        el.child(button("open-folder", "Open the folder", p).on_click(
                            move |_, _, cx| {
                                std::fs::create_dir_all(&folder).ok();
                                cx.open_with_system(&folder);
                            },
                        ))
                    }),
            )
    }

    fn goal_strip(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .flex_shrink_0()
            .gap_2()
            .children(self.cards.iter().enumerate().map(|(ix, g)| {
                let active = !self.picking && self.state.open.as_ref() == Some(&g.key);
                let key = g.key.clone();
                v_flex()
                    .id(("goal", ix))
                    .w(px(200.))
                    .min_h(px(54.))
                    .px_3()
                    .py_2()
                    .gap_2()
                    .justify_center()
                    .rounded_lg()
                    .border_1()
                    .cursor_pointer()
                    .map(|el| {
                        if active {
                            el.bg(rgb(p.panel)).border_color(rgb(p.bar))
                        } else {
                            el.border_color(rgb(p.border))
                                .hover(|s| s.bg(hex(p.panel).opacity(0.6)))
                        }
                    })
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_goal(&key, window, cx)),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(g.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(rgb(p.muted))
                                    .child(match g.percent {
                                        Some(n) => format!("{n}%"),
                                        None => "no data".into(),
                                    }),
                            ),
                    )
                    .child(bar(g.percent.unwrap_or(0) as f32 / 100., 5., p.bar, p))
            }))
            .child(
                div()
                    .id("add-goal")
                    .min_h(px(54.))
                    .px_4()
                    .flex()
                    .items_center()
                    .rounded_lg()
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(if self.picking { p.bar } else { p.muted }))
                    .text_color(rgb(p.head))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.picking = !this.picking || this.state.goals.is_empty();
                        cx.notify();
                    }))
                    .child("Add a goal"),
            )
    }

    fn picker(&self, book: &ItemBook, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.search.read(cx).value();
        let found = self.suggestions(&typed);
        Self::panel(p)
            .child(self.heading("Pick an item to work towards", p).text_2xl())
            .child(Input::new(&self.search))
            .child(section_label(
                if typed.trim().is_empty() {
                    "Farmed by many players"
                } else {
                    "Matching items"
                },
                p,
            ))
            .when(found.is_empty(), |el| {
                el.child(div().text_color(rgb(p.muted)).child(
                    "Nothing by that name in the item data. It covers the most-farmed items and \
                     what they need, not the whole wiki.",
                ))
            })
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_2()
                    .children(found.into_iter().enumerate().map(|(ix, key)| {
                        let item = book.item(key);
                        let owned = key.to_string();
                        h_flex()
                            .id(("suggestion", ix))
                            .min_w_0()
                            .min_h(px(40.))
                            .px_3()
                            .gap_2()
                            .justify_between()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(p.border))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(p.track)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.add_goal(&owned, window, cx)
                            }))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(item.map_or_else(|| key.into(), |i| i.name.clone())),
                            )
                            .children(
                                item.and_then(|i| i.item_type.clone())
                                    .map(|t| plain_chip(t, p)),
                            )
                    })),
            )
    }

    fn goal_header(
        &self,
        plan: &Plan,
        book: &ItemBook,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let goal = plan.goal();
        let item = book.item(&goal.item);
        let way = item.and_then(|i| self.state.way(&goal.item, i));
        let (done, all) = plan.parts();
        let layout = self.layout();
        let top = goal.children.len();
        let mut kind: Vec<String> = Vec::new();
        kind.extend(item.and_then(|i| i.item_type.clone()));
        kind.extend(way.as_ref().map(way_line));
        let key = goal.item.clone();
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(self.heading(goal.name.clone(), p).text_2xl())
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(p.muted))
                                    .child(kind.join(" · ")),
                            ),
                    )
                    .when((1..=MAP_LIMIT).contains(&top), |el| {
                        el.child(
                            h_flex()
                                .flex_shrink_0()
                                .p(px(3.))
                                .gap(px(3.))
                                .rounded_lg()
                                .bg(rgb(p.chip))
                                .children(
                                    [
                                        (LedgerLayout::Outline, "Outline"),
                                        (LedgerLayout::Map, "Map"),
                                    ]
                                    .map(|(l, name)| {
                                        let on = l == layout;
                                        div()
                                            .id(name)
                                            .min_h(px(30.))
                                            .min_w(px(76.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .map(|el| {
                                                if on {
                                                    el.bg(rgb(p.panel))
                                                        .text_color(rgb(p.head))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                } else {
                                                    el.text_color(rgb(p.chip_fg))
                                                }
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.set_layout(l, window, cx)
                                            }))
                                            .child(name)
                                    }),
                                ),
                        )
                    }),
            )
            .child(bar(goal.progress, 9., p.bar, p))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .text_color(rgb(p.muted))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(format!("{}% there", goal.percent())),
                    )
                    .when(all > 0, |el| {
                        el.child(format!("{done} of {all} parts done"))
                    })
                    .when(item.is_some_and(|i| i.legend), |el| {
                        el.child(plain_chip("Legend only", p))
                    })
                    .when(goal.done(), |el| el.child(ok_chip("Done", p)))
                    .when(goal.ready, |el| {
                        el.child(ok_chip(ready_label(goal.kind), p)).child(
                            main_button("goal-hand-in", hand_in_label(goal.kind), p).on_click(
                                cx.listener(|this, _, window, cx| this.hand_in(0, window, cx)),
                            ),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("remove-goal")
                            .text_xs()
                            .underline()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_goal(&key, window, cx)
                            }))
                            .child("Remove goal"),
                    ),
            )
            .when(
                top > MAP_LIMIT && self.state.layout == LedgerLayout::Map,
                |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(rgb(p.muted))
                            .child(format!(
                                "Map shows up to {MAP_LIMIT} parts. This goal has more, so it opens in Outline."
                            )),
                    )
                },
            )
    }

    /// The outline's rows in order, folded ones left out.
    pub fn outline_rows(&self) -> Vec<usize> {
        fn walk(view: &LedgerView, plan: &Plan, row: usize, out: &mut Vec<usize>) {
            for &i in &plan.rows[row].children {
                if view.state.hide_done && plan.rows[i].done() {
                    continue;
                }
                out.push(i);
                if view.unfolded.contains(&row_path(plan, i)) {
                    walk(view, plan, i, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(plan) = &self.plan {
            walk(self, plan, 0, &mut out);
        }
        out
    }

    pub fn toggle_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(plan) = &self.plan {
            let path = row_path(plan, row);
            if !self.unfolded.remove(&path) {
                self.unfolded.insert(path);
            }
            cx.notify();
        }
    }

    pub fn unfold_all(&mut self, cx: &mut Context<Self>) {
        if let Some(plan) = &self.plan {
            self.unfolded = (0..plan.rows.len())
                .filter(|&i| !plan.rows[i].children.is_empty())
                .map(|i| row_path(plan, i))
                .collect();
            cx.notify();
        }
    }

    pub fn set_hide_done(&mut self, hide: bool, cx: &mut Context<Self>) {
        self.state.hide_done = hide;
        self.changed(cx);
    }

    fn outline(&self, plan: &Plan, book: &ItemBook, p: &Palette, cx: &mut Context<Self>) -> Div {
        let hide = self.state.hide_done;
        let rows = self.outline_rows();
        let nothing: Option<String> = if plan.goal().children.is_empty() {
            Some(
                "The wiki lists no items to gather for this. The panel says where to get it."
                    .into(),
            )
        } else {
            rows.is_empty()
                .then(|| "Every part is done and hidden.".into())
        };
        v_flex()
            .gap_2()
            .when(!plan.goal().children.is_empty(), |el| {
                el.child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .pt_3()
                        .border_t_1()
                        .border_color(rgb(p.track))
                        .child(
                            button("unfold-all", "Expand all", p)
                                .on_click(cx.listener(|this, _, _, cx| this.unfold_all(cx))),
                        )
                        .child(button("fold-all", "Collapse all", p).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.unfolded.clear();
                                cx.notify();
                            },
                        )))
                        .child(
                            if hide {
                                on_button("hide-done", "Hide done", p)
                            } else {
                                button("hide-done", "Hide done", p)
                            }
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_hide_done(!hide, cx)),
                            ),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(p.muted))
                                .child("Hover a row for where it drops"),
                        ),
                )
            })
            .children(nothing.map(|t| div().text_color(rgb(p.muted)).child(t)))
            .child(
                v_flex().gap_0p5().children(
                    rows.into_iter()
                        .map(|i| self.outline_row(plan, i, book, p, cx)),
                ),
            )
    }

    fn outline_row(
        &self,
        plan: &Plan,
        ix: usize,
        book: &ItemBook,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = &plan.rows[ix];
        let on = ix == self.selected;
        let done = row.done();
        let open = self.unfolded.contains(&row_path(plan, ix));
        let name = SharedString::from(format!("row-{ix}"));
        let tag = book.item(&row.item).and_then(|item| {
            let way = self.state.way(&row.item, item).map(|w| way_line(&w));
            match (way, place_line(item)) {
                (Some(way), Some(place)) => Some(format!("{way} · {place}")),
                (way, place) => way.or(place),
            }
        });
        let caret = div()
            .id(("fold", ix))
            .w(px(28.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(p.muted))
            .when(!row.children.is_empty(), |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_row(ix, cx)))
                    .child(Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }))
            });
        h_flex()
            .items_stretch()
            .pl(px((row.depth.saturating_sub(1) * 24) as f32))
            .child(caret)
            .child(
                h_flex()
                    .id(("row", ix))
                    .group(name.clone())
                    .flex_1()
                    .min_w_0()
                    .min_h(px(38.))
                    .px_2()
                    .gap_2()
                    .rounded_lg()
                    .border_1()
                    .cursor_pointer()
                    .map(|el| {
                        if on {
                            el.bg(rgb(p.track)).border_color(hex(p.bar).opacity(0.5))
                        } else {
                            el.border_color(transparent_black())
                                .hover(|s| s.bg(hex(p.track).opacity(0.5)))
                        }
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.select(ix, window, cx)))
                    .child(self.mark(row, p))
                    .child(
                        div()
                            .min_w(px(40.))
                            .truncate()
                            .when(row.depth == 1, |el| el.font_weight(FontWeight::SEMIBOLD))
                            .child(row.name.clone()),
                    )
                    .when(row.ready, |el| el.child(ok_chip(ready_label(row.kind), p)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(rgb(p.muted))
                            .when(!on, |el| el.invisible().group_hover(name, |s| s.visible()))
                            .children(tag),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(if done { p.accent } else { p.ink }))
                            .child(if row.covered {
                                "Not needed now".to_string()
                            } else {
                                format!("{} / {}", count(row.have), count(row.need))
                            }),
                    ),
            )
    }

    /// The round mark before a name: ticked, started or empty.
    fn mark(&self, row: &Row, p: &Palette) -> impl IntoElement {
        div()
            .size(px(18.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|el| {
                if row.done() {
                    el.bg(rgb(p.accent))
                        .text_color(rgb(p.panel))
                        .child(Icon::new(IconName::Check).size(px(12.)))
                } else {
                    el.border_2().border_color(if row.progress > 0. {
                        hex(p.accent)
                    } else {
                        hex(p.muted).opacity(0.5)
                    })
                }
            })
    }

    fn map(&self, plan: &Plan, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let goal = plan.goal();
        let n = goal.children.len();
        let line = hex(p.muted).opacity(0.35);
        v_flex()
            .pt_3()
            .border_t_1()
            .border_color(rgb(p.track))
            .items_center()
            .child(
                h_flex()
                    .id("map-goal")
                    .px_4()
                    .py_1p5()
                    .gap_2()
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(p.bar))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.select(0, window, cx)))
                    .child(self.heading(goal.name.clone(), p))
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child(format!("{}%", goal.percent())),
                    ),
            )
            .child(div().w(px(2.)).h(px(18.)).bg(line))
            .child(h_flex().w_full().items_start().gap_3().children(
                goal.children.iter().enumerate().map(|(at, &ix)| {
                    // The line across runs from the first card's middle
                    // to the last one's, over the gaps between them.
                    let across = div()
                        .absolute()
                        .top_0()
                        .h(px(2.))
                        .bg(line)
                        .map(|el| {
                            if at == 0 {
                                el.left(relative(0.5))
                            } else {
                                el.left_0()
                            }
                        })
                        .map(|el| {
                            if at + 1 == n {
                                el.right(relative(0.5))
                            } else {
                                el.right(px(-12.))
                            }
                        });
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(18.))
                                .flex()
                                .justify_center()
                                .when(n > 1, |el| el.child(across))
                                .child(div().w(px(2.)).h_full().bg(line)),
                        )
                        .child(self.map_card(plan, ix, p, cx))
                }),
            ))
    }

    fn map_card(
        &self,
        plan: &Plan,
        ix: usize,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let row = &plan.rows[ix];
        let in_branch = ix == self.selected || row.children.contains(&self.selected);
        // A list one over the limit is shown whole: "and 1 more" is no shorter.
        let shown = match row.children.len() {
            n if n > CARD_LIMIT + 1 => CARD_LIMIT,
            n => n,
        };
        let more = row.children.len() - shown;
        v_flex()
            .p_1p5()
            .gap_1()
            .rounded_xl()
            .border_2()
            .map(|el| {
                if in_branch {
                    el.border_color(rgb(p.bar)).bg(hex(p.track).opacity(0.6))
                } else {
                    el.border_color(rgb(p.border)).bg(rgb(p.panel))
                }
            })
            .child(
                v_flex()
                    .id(("card", ix))
                    .p_1p5()
                    .gap_1p5()
                    .rounded_lg()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.select(ix, window, cx)))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_1()
                            .child(plain_chip(row.kind.label(), p))
                            .when(row.ready, |el| el.child(ok_chip(ready_label(row.kind), p)))
                            .when(row.done(), |el| el.child(ok_chip("Done", p))),
                    )
                    .child(self.heading(row.name.clone(), p).text_base())
                    .child(h_flex().justify_end().child(format!(
                        "{} / {}",
                        count(row.have),
                        count(row.need)
                    )))
                    .child(bar(row.progress, 5., p.accent, p)),
            )
            .when(!row.children.is_empty(), |el| {
                el.child(div().px_1p5().pt_1().child(section_label(
                    if row.kind == WayKind::Quest {
                        "Each turn-in needs"
                    } else {
                        "Each merge needs"
                    },
                    p,
                )))
                .children(row.children.iter().take(shown).map(|&k| {
                    let kid = &plan.rows[k];
                    let on = k == self.selected;
                    v_flex()
                        .id(("kid", k))
                        .px_1p5()
                        .py_1()
                        .gap_1()
                        .rounded_lg()
                        .border_1()
                        .cursor_pointer()
                        .map(|el| {
                            if on {
                                el.border_color(hex(p.bar).opacity(0.5)).bg(rgb(p.panel))
                            } else {
                                el.border_color(transparent_black())
                                    .hover(|s| s.bg(hex(p.track).opacity(0.5)))
                            }
                        })
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.select(k, window, cx)),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_start()
                                .child(
                                    div()
                                        .mt(px(6.))
                                        .size(px(8.))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .bg(if kid.done() {
                                            hex(p.accent)
                                        } else if kid.progress > 0. {
                                            hex(p.nav_bg)
                                        } else {
                                            hex(p.muted).opacity(0.4)
                                        }),
                                )
                                .child(div().min_w_0().flex_1().child(kid.name.clone())),
                        )
                        .child(
                            h_flex()
                                .pl_4()
                                .gap_2()
                                .child(div().flex_1().child(bar(kid.progress, 4., p.accent, p)))
                                .child(div().flex_shrink_0().text_xs().child(format!(
                                    "{}/{}",
                                    count(kid.have),
                                    count(kid.need)
                                ))),
                        )
                }))
                .when(more > 0, |el| {
                    let next = row.children[shown];
                    el.child(
                        div()
                            .id(("more", ix))
                            .px_1p5()
                            .py_1()
                            .text_xs()
                            .underline()
                            .text_color(rgb(p.muted))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select(next, window, cx);
                                this.set_layout(LedgerLayout::Outline, window, cx);
                            }))
                            .child(format!("and {more} more, in Outline")),
                    )
                })
            })
    }

    /// The selected item's name, count and buttons.
    fn count_part(&self, row: &Row, p: &Palette, cx: &mut Context<Self>) -> Div {
        let have = self.state.have(&row.item);
        let asked = self.asked();
        let by = step(asked);
        let ix = self.selected;
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(110.)).child(Input::new(&self.count)))
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child(format!("/ {}", count(asked))),
                    ),
            )
            .child(bar(have as f32 / asked.max(1) as f32, 7., p.accent, p))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button("less", format!("−{}", count(by)), p).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.set_have(have.saturating_sub(by), window, cx)
                            },
                        )),
                    )
                    .child(button("more", format!("+{}", count(by)), p).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.set_have(have + by, window, cx)
                        }),
                    ))
                    .map(|el| {
                        if row.ready {
                            el.child(main_button("hand-in", hand_in_label(row.kind), p).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.hand_in(ix, window, cx)
                                }),
                            ))
                        } else {
                            el.child(main_button("mark-done", "Mark done", p).on_click(
                                cx.listener(|this, _, window, cx| this.mark_done(window, cx)),
                            ))
                        }
                    }),
            )
    }

    /// What the selected row's count means.
    fn count_note(&self, plan: &Plan, row: &Row) -> Option<String> {
        let parent = &plan.rows[row.parent?];
        if row.covered {
            return Some(format!("Not needed any more: {} is done.", parent.name));
        }
        let what = match parent.kind {
            WayKind::Quest => format!("each {} turn-in", parent.name),
            _ if parent.need > 1 => format!("each {} merge", parent.name),
            _ => format!("the {} merge", parent.name),
        };
        Some(if self.asked() == row.need {
            format!("Needed for {what}.")
        } else {
            format!(
                "{} of them for {what}. The rest is for other steps of this goal.",
                count(row.need)
            )
        })
    }

    fn chips(&self, row: &Row, item: Option<&Item>, p: &Palette) -> Div {
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .child(plain_chip(row.kind.label(), p))
            .when(item.is_some_and(|i| i.legend), |el| {
                el.child(plain_chip("Legend only", p))
            })
            .when(item.is_some_and(|i| i.ac), |el| {
                el.child(plain_chip("AC tagged", p))
            })
            .when(row.ready, |el| el.child(ok_chip(ready_label(row.kind), p)))
            .when(row.done(), |el| el.child(ok_chip("Done", p)))
    }

    /// How to get the selected item, with the other ways to pick from.
    fn ways_part(&self, row: &Row, item: &Item, p: &Palette, cx: &mut Context<Self>) -> Div {
        let all = ways(item);
        let used = self.state.way(&row.item, item);
        let many = all.len() > 1;
        v_flex()
            .gap_1p5()
            .child(section_label("Where to get it", p))
            .when(!all.is_empty() && !item.is_farmed(), |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(rgb(p.muted))
                        .child("Sold in a shop. The wiki lists nothing to farm for it."),
                )
            })
            .when(all.is_empty(), |el| {
                el.child(if row.item == "#gold" {
                    "Gold comes from quests, monsters and selling items."
                } else if item.fetched_at.is_some() {
                    "The wiki page doesn't list a way we can read."
                } else {
                    "Its wiki page isn't in the item data."
                })
            })
            .children(all.iter().enumerate().map(|(n, way)| {
                let on = used.as_ref().is_some_and(|u| u.id == way.id);
                let (key, id) = (row.item.clone(), way.id.clone());
                let line = way_line(way);
                h_flex()
                    .id(("way", n))
                    .items_start()
                    .gap_2()
                    .when(many, |el| {
                        el.cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.pick_way(&key, &id, window, cx)
                            }))
                            .child(
                                div()
                                    .mt(px(4.))
                                    .size(px(12.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .border_2()
                                    .border_color(if on {
                                        hex(p.accent)
                                    } else {
                                        hex(p.muted).opacity(0.5)
                                    })
                                    .when(on, |el| el.bg(rgb(p.accent))),
                            )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(many && !on, |el| el.text_color(rgb(p.muted)))
                            .child(line),
                    )
            }))
            .children(used.as_ref().and_then(|w| w.requirements).map(|r| {
                div()
                    .text_xs()
                    .text_color(rgb(p.muted))
                    .child(r.to_string())
            }))
            .children(place_line(item).map(|t| div().text_xs().text_color(rgb(p.muted)).child(t)))
    }

    /// What one turn-in or merge of the selected item takes.
    fn needs_part(
        &self,
        plan: &Plan,
        row: &Row,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        // A row that's broken down elsewhere borrows that row's list.
        let from = match row.shown {
            Shown::Here => self.selected,
            Shown::Elsewhere => plan.breakdown_of(&row.item)?,
            Shown::Loop => {
                return Some(div().text_xs().text_color(rgb(p.muted)).child(format!(
                    "{} is made from this and back again, so the steps stop here.",
                    row.name
                )));
            }
        };
        let kids = &plan.rows[from].children;
        if kids.is_empty() {
            return None;
        }
        Some(
            v_flex()
                .child(section_label(
                    if row.kind == WayKind::Quest {
                        "Each turn-in needs"
                    } else {
                        "Each merge needs"
                    },
                    p,
                ))
                .children(kids.iter().map(|&k| {
                    let kid = &plan.rows[k];
                    h_flex()
                        .id(("need", k))
                        .min_h(px(34.))
                        .gap_2()
                        .justify_between()
                        .border_b_1()
                        .border_color(rgb(p.track))
                        .cursor_pointer()
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.reveal(k, window, cx)),
                        )
                        .child(div().min_w_0().flex_1().child(kid.name.clone()))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(rgb(if kid.done() { p.accent } else { p.ink }))
                                .child(format!("{} / {}", count(kid.have), count(kid.need))),
                        )
                })),
        )
    }

    /// The wiki page the selected item's data is from, with its credit.
    fn source_part(&self, row: &Row, book: &ItemBook, p: &Palette) -> Option<Div> {
        let fetched = book.item(&row.item)?.fetched_at?;
        let url = wiki_url(&row.item)?;
        let editors = book
            .credits
            .iter()
            .find(|c| c.url == url)
            .and_then(|c| c.editors.clone());
        Some(
            v_flex()
                .p_3()
                .gap_2()
                .rounded_lg()
                .bg(hex(p.track).opacity(0.5))
                .text_xs()
                .text_color(rgb(p.muted))
                .child(format!(
                    "AQW Wiki · {} · fetched {}",
                    book.license,
                    days_ago(fetched, now())
                ))
                .children(editors.map(|e| div().child(format!("{e}."))))
                .child(
                    h_flex().child(
                        button("wiki", "Open on the wiki", p)
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    ),
                ),
        )
    }

    /// The outline's side panel.
    fn detail_panel(
        &self,
        plan: &Plan,
        book: &ItemBook,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let row = plan.rows.get(self.selected)?;
        let item = book.item(&row.item);
        Some(
            Self::panel(p)
                .id(SharedString::from(format!("detail {}", row.item)))
                .w(px(290.))
                .flex_shrink_0()
                .max_h_full()
                .overflow_y_scroll()
                .child(self.chips(row, item, p))
                .child(self.heading(row.name.clone(), p).text_xl())
                .child(self.count_part(row, p, cx))
                .children(
                    self.count_note(plan, row)
                        .map(|t| div().text_xs().text_color(rgb(p.muted)).child(t)),
                )
                .children(item.map(|i| self.ways_part(row, i, p, cx)))
                .children(self.needs_part(plan, row, p, cx))
                .children(self.source_part(row, book, p)),
        )
    }

    /// The same details as a strip under the map.
    fn detail_strip(
        &self,
        plan: &Plan,
        book: &ItemBook,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let row = plan.rows.get(self.selected)?;
        let item = book.item(&row.item);
        Some(
            h_flex()
                .pt_4()
                .border_t_1()
                .border_color(rgb(p.track))
                .flex_wrap()
                .items_start()
                .gap_5()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(220.))
                        .gap_2()
                        .child(self.chips(row, item, p))
                        .child(self.heading(row.name.clone(), p).text_xl())
                        .children(
                            self.count_note(plan, row)
                                .map(|t| div().text_xs().text_color(rgb(p.muted)).child(t)),
                        ),
                )
                .child(self.count_part(row, p, cx).w(px(230.)).flex_shrink_0())
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(220.))
                        .gap_3()
                        .children(item.map(|i| self.ways_part(row, i, p, cx)))
                        .children(self.source_part(row, book, p)),
                ),
        )
    }

    fn open_page(&self, book: &ItemBook, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(plan) = &self.plan else {
            let key = self.state.open.clone().unwrap_or_default();
            return Self::panel(p)
                .child(
                    self.heading("This goal isn't in the item data", p)
                        .text_2xl(),
                )
                .child(format!(
                    "The item data on this PC doesn't have \"{key}\". Your counts are kept, and \
                     it comes back with a file that has it."
                ))
                .child(
                    h_flex().child(button("remove-goal", "Remove goal", p).on_click(
                        cx.listener(move |this, _, window, cx| this.remove_goal(&key, window, cx)),
                    )),
                )
                .into_any_element();
        };
        let header = self.goal_header(plan, book, p, cx);
        match self.layout() {
            LedgerLayout::Outline => h_flex()
                .size_full()
                .items_start()
                .gap_4()
                .child(
                    Self::panel(p)
                        .id(SharedString::from(format!("outline {}", plan.goal().item)))
                        .flex_1()
                        .min_w_0()
                        .max_h_full()
                        .overflow_y_scroll()
                        .child(header)
                        .child(self.outline(plan, book, p, cx)),
                )
                .children(self.detail_panel(plan, book, p, cx))
                .into_any_element(),
            LedgerLayout::Map => Self::panel(p)
                .id(SharedString::from(format!("map {}", plan.goal().item)))
                .max_h_full()
                .overflow_y_scroll()
                .child(header)
                .child(self.map(plan, p, cx))
                .children(self.detail_strip(plan, book, p, cx))
                .into_any_element(),
        }
    }
}

impl Render for LedgerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let page = v_flex()
            .size_full()
            .gap_4()
            .when_some(self.problem.clone(), |el, problem| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(p.bar))
                        .bg(rgb(p.panel))
                        .child(problem),
                )
            });
        let Some(book) = self.data.book() else {
            return page.child(self.no_data(&p, cx));
        };
        let body: AnyElement = if self.picking {
            div()
                .id("picker")
                .size_full()
                .overflow_y_scroll()
                .child(self.picker(book, &p, cx))
                .into_any_element()
        } else {
            self.open_page(book, &p, cx)
        };
        page.child(self.goal_strip(&p, cx))
            .child(div().flex_1().min_h_0().child(body))
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(rgb(p.muted))
                    .child(format!(
                        "Item data from the AQW Wiki and its contributors, {}. Unofficial fan tool, \
                         not affiliated with Artix Entertainment.",
                        book.license
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_COUNT, days_ago, parse_count, step};

    #[test]
    fn typed_counts_are_read_leniently() {
        assert_eq!(parse_count(""), 0);
        assert_eq!(parse_count("1,250"), 1250);
        assert_eq!(parse_count(" 40 x"), 40);
        assert_eq!(parse_count("99999999999999"), MAX_COUNT);
    }

    #[test]
    fn steps_follow_the_size_of_the_need() {
        assert_eq!([1, 99, 100, 999, 1000].map(step), [1, 1, 10, 10, 100]);
    }

    #[test]
    fn ages_in_days() {
        assert_eq!(days_ago(0, 86_399), "today");
        assert_eq!(days_ago(0, 86_400), "1 day ago");
        assert_eq!(days_ago(0, 86_400 * 12), "12 days ago");
        assert_eq!(days_ago(100, 0), "today", "a clock set back");
    }
}
