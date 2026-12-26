//! The item data file and the goal plans the Ledger page draws.

use battlebook_core::items::{
    ITEM_LICENSE, ITEM_SCHEMA, Item, ItemBook, ItemFileError, Merge, Need, PageCredit, QuestWay,
    wiki_url,
};
use battlebook_core::ledger::{LedgerLayout, LedgerState, Plan, Row, Shown, WayKind, ways};

fn need(item: &str, qty: u32) -> Need {
    Need {
        item: item.into(),
        qty,
    }
}

fn merge(gives: u32, needs: Vec<Need>) -> Merge {
    Merge { gives, needs }
}

fn item(name: &str) -> Item {
    Item {
        name: name.into(),
        fetched_at: Some(1_000_000),
        ..Item::default()
    }
}

fn quest(name: &str, gives: (u32, u32), needs: Vec<Need>) -> QuestWay {
    QuestWay {
        page: "some-quests".into(),
        name: name.into(),
        requirements: None,
        gives_min: gives.0,
        gives_max: gives.1,
        random: false,
        needs,
    }
}

/// A made-up goal shaped like the real long farms: a sword merged from a
/// blade, auras and a heart; the blade is merged from auras too; a quest
/// gives 5 to 7 auras for 20 of each of two essences.
fn book() -> ItemBook {
    let mut items = std::collections::BTreeMap::new();
    let mut sword = item("Sword");
    sword.merges = vec![
        merge(
            1,
            vec![need("blade", 1), need("aura", 800), need("heart", 1)],
        ),
        merge(1, vec![need("twin-swords", 1)]),
    ];
    let mut blade = item("Blade");
    blade.merges = vec![merge(1, vec![need("aura", 100)])];
    let mut aura = item("Aura");
    aura.quests = vec![
        QuestWay {
            requirements: Some("Must have the Armor in your inventory.".into()),
            ..quest("Commanding", (5, 7), vec![need("essence-a", 50)])
        },
        quest("Daily Aura (Daily)", (50, 50), vec![need("essence-a", 1)]),
        quest(
            "Retrieve",
            (5, 7),
            vec![need("essence-a", 20), need("essence-b", 20)],
        ),
    ];
    let mut heart = item("Heart");
    heart.drops = vec!["Big Boss".into()];
    let mut twins = item("Twin Swords");
    twins.merges = vec![merge(1, vec![need("sword", 1), need("heart", 2)])];
    for (key, it) in [
        ("sword", sword),
        ("blade", blade),
        ("aura", aura),
        ("heart", heart),
        ("twin-swords", twins),
        ("essence-a", item("Essence A")),
        ("essence-b", item("Essence B")),
    ] {
        items.insert(key.to_string(), it);
    }
    ItemBook {
        schema: ITEM_SCHEMA,
        license: ITEM_LICENSE.into(),
        license_url: "https://creativecommons.org/licenses/by-sa/3.0/".into(),
        source: "test".into(),
        notice: "test data".into(),
        exported_at: 1_000_000,
        goals: vec!["sword".into()],
        items,
        credits: vec![PageCredit {
            title: "Aura".into(),
            url: "https://aqwwiki.wikidot.com/aura".into(),
            editors: Some("Thanks to someone".into()),
        }],
    }
}

fn plan(state: &LedgerState) -> Plan {
    Plan::build(&book(), state, "sword").unwrap()
}

/// The row for `item` whose parent is `parent`.
fn row<'a>(plan: &'a Plan, parent: &str, item: &str) -> &'a Row {
    plan.rows
        .iter()
        .find(|r| r.item == item && r.parent.is_some_and(|p| plan.rows[p].item == parent))
        .unwrap_or_else(|| panic!("no {item} under {parent}"))
}

#[test]
fn a_goal_is_laid_out_with_per_turn_in_counts() {
    let p = plan(&LedgerState::default());
    let top: Vec<(&str, u32)> = p.rows[0]
        .children
        .iter()
        .map(|&i| (p.rows[i].name.as_str(), p.rows[i].need))
        .collect();
    assert_eq!(top, [("Blade", 1), ("Aura", 800), ("Heart", 1)]);

    // The aura is broken down where it's nearest the goal, with what one
    // turn-in takes, not 160 turn-ins' worth.
    let aura = row(&p, "sword", "aura");
    assert_eq!((aura.kind, aura.shown), (WayKind::Quest, Shown::Here));
    assert_eq!(row(&p, "aura", "essence-a").need, 20);
    assert_eq!(row(&p, "aura", "essence-b").need, 20);
    let blade_aura = row(&p, "blade", "aura");
    assert_eq!(blade_aura.shown, Shown::Elsewhere);
    assert!(blade_aura.children.is_empty());
    assert_eq!(p.rows[p.breakdown_of("aura").unwrap()].need, 800);
    assert_eq!(row(&p, "sword", "heart").kind, WayKind::Drop);
    assert_eq!(p.needed_in_all("aura"), 900);
    assert_eq!(p.parts(), (0, 6));
}

#[test]
fn the_default_quest_is_the_one_with_the_fewest_strings() {
    let book = book();
    let aura = book.item("aura").unwrap();
    let state = LedgerState::default();
    assert_eq!(ways(aura).len(), 3);
    assert_eq!(state.way("aura", aura).unwrap().label, "Retrieve");
}

#[test]
fn a_picked_way_changes_the_plan_and_an_unknown_one_is_ignored() {
    let book = book();
    let mut state = LedgerState::default();
    let id = ways(book.item("aura").unwrap())[1].id.clone();
    state.ways.insert("aura".into(), id);
    let p = plan(&state);
    assert_eq!(row(&p, "aura", "essence-a").need, 1);
    assert!(!p.rows.iter().any(|r| r.item == "essence-b"));

    state.ways.insert("aura".into(), "quest:gone:Gone".into());
    assert_eq!(row(&plan(&state), "aura", "essence-a").need, 20);
}

#[test]
fn an_item_made_from_its_own_product_stops() {
    let mut state = LedgerState::default();
    state.ways.insert("sword".into(), "merge:1".into());
    let p = plan(&state);
    let again = row(&p, "twin-swords", "sword");
    assert_eq!(again.shown, Shown::Loop);
    assert!(again.children.is_empty());
}

#[test]
fn one_count_is_shared_out_deepest_first() {
    let mut state = LedgerState::default();
    state.set_have("aura", 300);
    let p = plan(&state);
    assert_eq!(row(&p, "blade", "aura").have, 100);
    assert_eq!(row(&p, "sword", "aura").have, 200);
    assert!(row(&p, "sword", "blade").ready, "100 auras make the blade");
    assert!(!p.goal().ready);

    // With the blade made, its auras aren't needed and all 300 go up.
    state.set_have("blade", 1);
    let p = plan(&state);
    assert!(row(&p, "blade", "aura").covered && row(&p, "blade", "aura").done());
    assert_eq!(row(&p, "sword", "aura").have, 300);
    assert_eq!(p.needed_in_all("aura"), 800);
}

#[test]
fn progress_counts_the_steps_below_and_never_rounds_up_to_done() {
    let mut state = LedgerState::default();
    assert_eq!(plan(&state).goal().percent(), 0);
    state.set_have("aura", 50);
    let p = plan(&state);
    assert_eq!(row(&p, "sword", "blade").percent(), 50);
    assert_eq!(p.goal().percent(), 16, "half of one part in three");

    state.set_have("aura", 899);
    state.set_have("heart", 1);
    let p = plan(&state);
    assert_eq!(row(&p, "sword", "aura").percent(), 99);
    assert!(!p.goal().ready);
    assert_eq!(p.goal().percent(), 99);
}

#[test]
fn handing_in_moves_the_counts() {
    let book = book();
    let mut state = LedgerState::default();
    state.set_have("essence-a", 25);
    assert!(!state.hand_in(&book, "aura"), "20 of B are missing");
    assert_eq!(state.have("essence-a"), 25);

    state.set_have("essence-b", 20);
    assert!(row(&plan(&state), "sword", "aura").ready);
    assert!(state.hand_in(&book, "aura"));
    assert_eq!(state.have("aura"), 5, "the least the quest gives");
    assert_eq!((state.have("essence-a"), state.have("essence-b")), (5, 0));
    assert!(!state.have.contains_key("essence-b"));

    assert!(!state.hand_in(&book, "heart"), "a drop isn't handed in");
}

#[test]
fn a_merge_can_give_several() {
    let mut book = book();
    book.items.get_mut("blade").unwrap().merges[0].gives = 10;
    book.items.get_mut("sword").unwrap().merges[0].needs[0].qty = 40;
    assert_eq!(ItemBook::from_json(&book.to_json()).unwrap(), book);

    let mut state = LedgerState::default();
    state.set_have("aura", 100);
    let p = Plan::build(&book, &state, "sword").unwrap();
    let blade = row(&p, "sword", "blade");
    assert!(blade.ready);
    assert_eq!(blade.percent(), 25, "one merge gives 10 of the 40");
    assert!(state.hand_in(&book, "blade"));
    assert_eq!((state.have("blade"), state.have("aura")), (10, 0));
}

#[test]
fn the_default_is_a_way_with_something_to_track() {
    let mut heart = item("Heart");
    heart.quests = vec![
        quest("Not Crawled", (1, 1), vec![]),
        quest("Crawled", (1, 1), vec![need("essence-a", 1)]),
    ];
    heart.drops = vec!["Big Boss".into()];
    let state = LedgerState::default();
    assert_eq!(state.way("heart", &heart).unwrap().label, "Crawled");
    heart.quests.pop();
    assert_eq!(state.way("heart", &heart).unwrap().kind, WayKind::Drop);
    heart.drops.clear();
    assert_eq!(state.way("heart", &heart).unwrap().label, "Not Crawled");
}

#[test]
fn a_finished_goal_is_all_done() {
    let mut state = LedgerState::default();
    state.set_have("sword", 1);
    let p = plan(&state);
    assert!(p.goal().done());
    assert_eq!(p.goal().percent(), 100);
    let (done, all) = p.parts();
    assert_eq!(done, all);
}

#[test]
fn goals_are_added_once_and_removing_one_keeps_the_bag() {
    let mut state = LedgerState::default();
    state.add_goal("sword");
    state.add_goal("blade");
    state.add_goal("sword");
    assert_eq!(state.goals, ["sword", "blade"]);
    assert_eq!(state.open.as_deref(), Some("sword"));
    state.set_have("aura", 7);
    state.remove_goal("sword");
    assert_eq!(state.open.as_deref(), Some("blade"));
    assert_eq!(state.have("aura"), 7);
}

#[test]
fn the_ledger_is_saved_and_a_broken_file_is_an_error() {
    let dir = std::env::temp_dir().join(format!("battlebook-ledger-{}", std::process::id()));
    let path = dir.join("ledger.json");
    assert_eq!(LedgerState::load(&path).unwrap(), LedgerState::default());
    let mut state = LedgerState {
        layout: LedgerLayout::Map,
        ..LedgerState::default()
    };
    state.add_goal("sword");
    state.set_have("aura", 12);
    state.save(&path).unwrap();
    state.set_have("aura", 13);
    state.save(&path).unwrap();
    assert_eq!(LedgerState::load(&path).unwrap(), state);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temp file");
    std::fs::write(&path, "{").unwrap();
    assert!(LedgerState::load(&path).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_data_file_round_trips() {
    let book = book();
    assert_eq!(ItemBook::from_json(&book.to_json()).unwrap(), book);
}

#[test]
fn a_data_file_without_its_credit_or_with_holes_is_refused() {
    let refuse = |change: &dyn Fn(&mut ItemBook)| {
        let mut b = book();
        change(&mut b);
        ItemBook::from_json(&b.to_json()).expect_err("should be refused")
    };
    assert!(matches!(
        refuse(&|b| b.credits.clear()),
        ItemFileError::License
    ));
    assert!(matches!(
        refuse(&|b| b.license = "MIT".into()),
        ItemFileError::License
    ));
    assert!(matches!(
        refuse(&|b| b.schema = 1),
        ItemFileError::Schema(1)
    ));
    assert!(matches!(
        refuse(&|b| drop(b.items.remove("heart"))),
        ItemFileError::UnknownItem(_, k) if k == "heart"
    ));
    assert!(matches!(
        refuse(&|b| b.items.get_mut("blade").unwrap().merges[0].needs[0].qty = 0),
        ItemFileError::ZeroCount(_)
    ));
    assert!(matches!(
        refuse(&|b| b.items.get_mut("blade").unwrap().merges[0].gives = 0),
        ItemFileError::ZeroCount(_)
    ));
    // A newer layout says so, whatever else is in it.
    let newer = ItemBook::from_json(r#"{"schema": 9, "new": true}"#).unwrap_err();
    assert!(newer.to_string().contains("layout 9"), "{newer}");
}

#[test]
fn only_plain_page_names_become_links() {
    assert_eq!(
        wiki_url("void-aura").as_deref(),
        Some("https://aqwwiki.wikidot.com/void-aura")
    );
    for bad in ["", "a#b", "../x", "x.example.com/", "A", "a b"] {
        assert_eq!(wiki_url(bad), None, "{bad}");
    }
}
