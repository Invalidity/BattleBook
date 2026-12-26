//! Headless checks for the Ledger page: it opens without item data, lays a
//! goal out both ways, and keeps the player's counts between runs. The item
//! data here is made up. Every state is drawn, so a panic while drawing
//! fails the test.

use std::path::{Path, PathBuf};

use battlebook_app::ledger::{ItemData, LedgerView, MAP_LIMIT};
use battlebook_app::theme::AppTheme;
use battlebook_app::{BattleBookView, Section};
use battlebook_core::items::ITEM_FILE;
use battlebook_core::ledger::{LedgerLayout, LedgerState, WayKind};
use battlebook_core::{TimingBook, UltraBook};
use gpui_kit::{Entity, TestAppContext, WindowHandle};

const ITEMS: &str = r##"{
  "schema": 2,
  "license": "CC BY-SA 3.0",
  "license_url": "https://creativecommons.org/licenses/by-sa/3.0/",
  "source": "test",
  "notice": "made-up test data",
  "exported_at": 100,
  "goals": ["sword", "aura", "armor", "essence"],
  "items": {
    "sword": {"name": "Test Sword", "fetched_at": 100, "type": "Sword", "ac": true,
      "places": [{"name": "Sword Shop", "map": "Test Town"}],
      "merges": [{"needs": [{"item": "blade", "qty": 1}, {"item": "aura", "qty": 800}, {"item": "heart", "qty": 1}]},
                 {"needs": [{"item": "heart", "qty": 9}]}]},
    "blade": {"name": "Test Blade", "fetched_at": 100, "merges": [{"needs": [{"item": "aura", "qty": 100}]}]},
    "aura": {"name": "Test Aura", "fetched_at": 100, "quests": [
      {"page": "test-quests", "name": "Gather", "requirements": "Must be Level 50.",
       "gives_min": 5, "gives_max": 7,
       "needs": [{"item": "essence", "qty": 20}, {"item": "test-quests#rune", "qty": 3}]}]},
    "heart": {"name": "Test Heart", "fetched_at": 100, "legend": true, "drops": ["Test Boss"]},
    "essence": {"name": "Test Essence", "price": "5,000 Gold", "fetched_at": 100},
    "test-quests#rune": {"name": "Test Rune", "drops": ["Imp"]},
    "unread": {"name": "Unread Plate"},
    "armor": {"name": "Test Armor", "fetched_at": 100, "merges": [{"needs": [
      {"item": "blade", "qty": 1}, {"item": "aura", "qty": 1}, {"item": "heart", "qty": 1},
      {"item": "essence", "qty": 1}, {"item": "test-quests#rune", "qty": 1}, {"item": "unread", "qty": 1}]}]}
  },
  "credits": [{"title": "Test Aura", "url": "https://aqwwiki.wikidot.com/aura", "editors": "Thanks to Tester"}]
}"##;

/// A settings folder of its own for one test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("battlebook-page-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn with_items(name: &str) -> Self {
        let folder = Self::new(name);
        std::fs::write(folder.file(ITEM_FILE), ITEMS).unwrap();
        folder
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The main window on its Ledger page.
fn open(
    settings: &Path,
    cx: &mut TestAppContext,
) -> (WindowHandle<BattleBookView>, Entity<LedgerView>) {
    cx.update(gpui_kit::init);
    let (book, timings) = (
        UltraBook::bundled().unwrap(),
        TimingBook::bundled().unwrap(),
    );
    let settings = Some(settings.to_path_buf());
    let window =
        cx.add_window(|window, cx| BattleBookView::new(&book, &timings, settings, window, cx));
    let ledger = window
        .update(cx, |view, _, cx| {
            view.show(Section::Ledger, cx);
            view.ledger().clone()
        })
        .unwrap();
    cx.run_until_parked();
    (window, ledger)
}

/// Runs a change on the page and draws the result.
macro_rules! on_page {
    ($window:expr, $ledger:expr, $cx:expr, |$l:ident, $w:ident, $c:ident| $body:expr) => {{
        let out = $window
            .update($cx, |_, window, cx| {
                $ledger.update(cx, |$l, $c| {
                    let $w = &mut *window;
                    $body
                })
            })
            .unwrap();
        $cx.run_until_parked();
        out
    }};
}

fn row(ledger: &LedgerView, parent: &str, item: &str) -> usize {
    let plan = ledger.plan().unwrap();
    plan.rows
        .iter()
        .position(|r| r.item == item && r.parent.is_some_and(|p| plan.rows[p].item == parent))
        .unwrap_or_else(|| panic!("no {item} under {parent}"))
}

#[gpui_kit::test]
fn the_app_opens_without_item_data_and_finds_it_later(cx: &mut TestAppContext) {
    let folder = Folder::new("missing");
    let (window, ledger) = open(&folder.file("app.json"), cx);
    ledger.read_with(cx, |l, _| {
        assert_eq!(l.data(), &ItemData::Missing);
        assert!(l.plan().is_none() && l.problem().is_none());
    });
    assert!(!folder.file("ledger.json").exists(), "nothing to save yet");

    std::fs::write(folder.file(ITEM_FILE), "{\"schema\": 99}").unwrap();
    on_page!(window, ledger, cx, |l, w, c| l.reload(w, c));
    ledger.read_with(cx, |l, _| {
        let ItemData::Broken(why) = l.data() else {
            panic!("{:?}", l.data())
        };
        assert!(why.contains("layout 99"), "{why}");
    });

    std::fs::write(folder.file(ITEM_FILE), ITEMS).unwrap();
    on_page!(window, ledger, cx, |l, w, c| l.reload(w, c));
    ledger.read_with(cx, |l, _| {
        assert!(matches!(l.data(), ItemData::Loaded(_)));
        assert_eq!(l.suggestions(""), ["sword", "aura", "armor"]);
        assert_eq!(l.suggestions("test a"), ["aura", "armor"]);
        // The essence is in the crawl's list, but it's only sold in a shop.
        assert_eq!(l.suggestions("essence"), ["essence"]);
        assert!(
            l.suggestions("unread").is_empty(),
            "an item without a page is no goal"
        );
    });
}

#[gpui_kit::test]
fn a_goal_opens_in_both_layouts_and_a_big_one_stays_an_outline(cx: &mut TestAppContext) {
    let folder = Folder::with_items("layouts");
    let (window, ledger) = open(&folder.file("app.json"), cx);
    on_page!(window, ledger, cx, |l, w, c| l.add_goal("sword", w, c));
    ledger.read_with(cx, |l, _| {
        assert_eq!(l.layout(), LedgerLayout::Outline);
        assert_eq!(l.outline_rows().len(), 3, "only the top parts at first");
        assert_eq!(l.selected().unwrap().name, "Test Blade");
    });
    on_page!(window, ledger, cx, |l, _w, c| l.unfold_all(c));
    ledger.read_with(cx, |l, _| assert_eq!(l.outline_rows().len(), 6));

    on_page!(window, ledger, cx, |l, w, c| l.set_layout(
        LedgerLayout::Map,
        w,
        c
    ));
    ledger.read_with(cx, |l, _| assert_eq!(l.layout(), LedgerLayout::Map));
    // Every row's detail draws, in both layouts.
    let rows = ledger.read_with(cx, |l, _| l.plan().unwrap().rows.len());
    for layout in [LedgerLayout::Map, LedgerLayout::Outline] {
        on_page!(window, ledger, cx, |l, w, c| l.set_layout(layout, w, c));
        for i in 0..rows {
            on_page!(window, ledger, cx, |l, w, c| l.select(i, w, c));
        }
    }

    on_page!(window, ledger, cx, |l, w, c| {
        l.set_layout(LedgerLayout::Map, w, c);
        l.add_goal("armor", w, c);
    });
    ledger.read_with(cx, |l, _| {
        assert!(l.plan().unwrap().goal().children.len() > MAP_LIMIT);
        assert_eq!(l.layout(), LedgerLayout::Outline);
    });
    // The picked layout comes back with a goal that fits it.
    on_page!(window, ledger, cx, |l, w, c| l.open_goal("sword", w, c));
    ledger.read_with(cx, |l, _| assert_eq!(l.layout(), LedgerLayout::Map));
}

#[gpui_kit::test]
fn counts_are_set_handed_in_and_kept_between_runs(cx: &mut TestAppContext) {
    let folder = Folder::with_items("counts");
    let settings = folder.file("app.json");
    let (window, ledger) = open(&settings, cx);
    on_page!(window, ledger, cx, |l, w, c| {
        l.add_goal("sword", w, c);
        l.select(row(l, "aura", "essence"), w, c);
        l.mark_done(w, c);
        l.select(row(l, "aura", "test-quests#rune"), w, c);
        l.set_have(4, w, c);
    });
    let aura = ledger.read_with(cx, |l, _| {
        let aura = row(l, "sword", "aura");
        assert!(l.plan().unwrap().rows[aura].ready);
        aura
    });
    on_page!(window, ledger, cx, |l, w, c| l.hand_in(aura, w, c));
    ledger.read_with(cx, |l, _| {
        assert_eq!(l.state().have("aura"), 5);
        assert_eq!(l.state().have("essence"), 0);
        assert_eq!(l.state().have("test-quests#rune"), 1);
    });
    // One count for all the auras: 800 for the sword and 100 for its blade.
    on_page!(window, ledger, cx, |l, w, c| {
        l.select(aura, w, c);
        l.mark_done(w, c);
    });
    ledger.read_with(cx, |l, _| assert_eq!(l.state().have("aura"), 900));

    let saved = LedgerState::load(&folder.file("ledger.json")).unwrap();
    assert_eq!(saved.goals, ["sword"]);
    let (_, again) = open(&settings, cx);
    again.read_with(cx, |l, _| {
        assert_eq!(l.state(), &saved);
        assert_eq!(l.plan().unwrap().goal().item, "sword");
    });
}

#[gpui_kit::test]
fn picking_another_way_redraws_the_goal(cx: &mut TestAppContext) {
    let folder = Folder::with_items("ways");
    let (window, ledger) = open(&folder.file("app.json"), cx);
    on_page!(window, ledger, cx, |l, w, c| {
        l.add_goal("sword", w, c);
        l.select(row(l, "sword", "heart"), w, c);
        l.pick_way("sword", "merge:1", w, c);
    });
    ledger.read_with(cx, |l, _| {
        let plan = l.plan().unwrap();
        assert_eq!(plan.rows.len(), 2);
        let heart = l.selected().unwrap();
        assert_eq!((heart.item.as_str(), heart.need), ("heart", 9));
        assert_eq!(heart.kind, WayKind::Drop);
    });
}

#[gpui_kit::test]
fn a_damaged_ledger_is_reported_and_never_written_over(cx: &mut TestAppContext) {
    let folder = Folder::with_items("damaged");
    let ledger_file = folder.file("ledger.json");
    std::fs::write(&ledger_file, "{\"goals\": [\"sword\"").unwrap();
    let (window, ledger) = open(&folder.file("app.json"), cx);
    on_page!(window, ledger, cx, |l, w, c| l.add_goal("aura", w, c));
    ledger.read_with(cx, |l, _| {
        assert!(l.problem().unwrap().contains("aren't saved"));
        assert_eq!(l.state().goals, ["aura"]);
    });
    assert_eq!(
        std::fs::read_to_string(&ledger_file).unwrap(),
        "{\"goals\": [\"sword\""
    );
}

#[gpui_kit::test]
fn a_goal_the_new_data_lacks_is_kept(cx: &mut TestAppContext) {
    let folder = Folder::with_items("gone");
    let state = LedgerState {
        goals: vec!["old-item".into(), "sword".into()],
        ..LedgerState::default()
    };
    state.save(&folder.file("ledger.json")).unwrap();
    let (window, ledger) = open(&folder.file("app.json"), cx);
    ledger.read_with(cx, |l, _| {
        assert!(l.plan().is_none());
        assert_eq!(l.state().goals.len(), 2);
    });
    on_page!(window, ledger, cx, |l, w, c| l
        .remove_goal("old-item", w, c));
    ledger.read_with(cx, |l, _| {
        assert_eq!(l.plan().unwrap().goal().item, "sword");
    });
}

#[gpui_kit::test]
fn the_page_draws_in_every_theme(cx: &mut TestAppContext) {
    let folder = Folder::with_items("themes");
    let (window, ledger) = open(&folder.file("app.json"), cx);
    on_page!(window, ledger, cx, |l, w, c| {
        l.add_goal("sword", w, c);
        l.set_hide_done(true, c);
    });
    for theme in AppTheme::ALL {
        window
            .update(cx, |view, _, cx| view.set_theme(theme, cx))
            .unwrap();
        cx.run_until_parked();
    }
}
