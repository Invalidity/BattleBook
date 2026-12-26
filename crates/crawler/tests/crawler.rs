//! Offline tests for the crawler: page parsing on trimmed wiki pages in
//! `tests/fixtures` (CC BY-SA 3.0, see the README there), and the crawl loop
//! against a fake fetcher, so no test touches the network.

use std::collections::HashMap;
use std::time::Duration;

use battlebook_core::ItemBook;
use battlebook_crawler::crawl::{self, Options};
use battlebook_crawler::fetch::{FetchError, Fetched, Fetcher};
use battlebook_crawler::parse::{self, Kind, Parsed};
use battlebook_crawler::polite::{Clock, MIN_DELAY, Pacer, Slug};
use battlebook_crawler::store::{LICENSE, Store, Tier};
use battlebook_crawler::{export, seeds, tree};

const FIXTURES: &[(&str, &str)] = &[
    (
        "necrotic-sword-of-doom-sword",
        include_str!("fixtures/necrotic-sword-of-doom-sword.html"),
    ),
    ("void-aura", include_str!("fixtures/void-aura.html")),
    ("doom-heart", include_str!("fixtures/doom-heart.html")),
    ("braeus-quests", include_str!("fixtures/braeus-quests.html")),
    (
        "necrotic-sword-of-doom-shop",
        include_str!("fixtures/necrotic-sword-of-doom-shop.html"),
    ),
    (
        "blinding-light-of-destiny",
        include_str!("fixtures/blinding-light-of-destiny.html"),
    ),
    (
        "legion-revenant-class",
        include_str!("fixtures/legion-revenant-class.html"),
    ),
];

fn fixture(slug: &str) -> &'static str {
    FIXTURES
        .iter()
        .find(|(s, _)| *s == slug)
        .map(|(_, h)| *h)
        .expect("fixture exists")
}

fn slug(s: &str) -> Slug {
    Slug::parse(s).expect("valid slug")
}

fn page(s: &str) -> (parse::Page, Parsed) {
    let page = parse::extract(&slug(s), fixture(s)).expect("page extracts");
    let parsed = parse::parse(&page);
    (page, parsed)
}

/// Serves the fixtures; every other page is "not found". Records each fetch.
#[derive(Default)]
struct FakeWiki {
    log: Vec<String>,
    fail_once: Vec<String>,
}

impl Fetcher for FakeWiki {
    fn fetch(&mut self, slug: &Slug) -> Result<Fetched, FetchError> {
        self.log.push(slug.to_string());
        if let Some(i) = self.fail_once.iter().position(|s| s == slug.as_str()) {
            self.fail_once.remove(i);
            return Err(FetchError("connection reset".into()));
        }
        Ok(FIXTURES
            .iter()
            .find(|(s, _)| *s == slug.as_str())
            .map(|(_, h)| Fetched::Page(h.to_string()))
            .unwrap_or(Fetched::NotFound))
    }
}

fn seeds_yaml() -> (&'static str, &'static str) {
    (
        "farmed:\n  - slug: necrotic-sword-of-doom-sword\nniche:\n  - slug: legion-revenant-class\n",
        "requests:\n  - slug: blinding-light-of-destiny\n    requested_by: test\n",
    )
}

fn seeded_store() -> Store {
    let mut store = Store::open_in_memory().unwrap();
    let (s, r) = seeds_yaml();
    let plan = seeds::plan(s, r).unwrap();
    seeds::queue(&mut store, &plan).unwrap();
    store
}

fn opts(max_fetches: usize) -> Options {
    Options {
        max_fetches,
        ..Options::default()
    }
}

fn quiet(_: &str) {}

#[test]
fn item_page_merges_locations_and_credit() {
    let (page, parsed) = page("necrotic-sword-of-doom-sword");
    assert_eq!(page.title, "Necrotic Sword of Doom (Sword)");
    assert_eq!(page.kind, Kind::Item);
    assert!(page.tags.iter().any(|t| t == "mergeitem"));
    assert_eq!(
        page.credits.as_deref(),
        Some("Thanks to crook, rickyb20 and Shiraiy")
    );
    let Parsed::Item(info) = parsed else {
        panic!("not an item")
    };
    assert_eq!(info.recipes.len(), 2, "two ways to merge it");
    let first: Vec<(&str, Option<u32>)> = info.recipes[0]
        .iter()
        .map(|l| (l.slug.as_str(), l.qty))
        .collect();
    assert_eq!(
        first,
        [
            ("necrotic-sword-s-blade", Some(1)),
            ("necrotic-sword-s-hilt", Some(1)),
            ("necrotic-sword-s-aura", Some(1)),
            ("void-aura", Some(800)),
            ("doom-heart", Some(1)),
        ]
    );
    assert_eq!(
        info.recipes[1][0].slug.as_str(),
        "dual-necrotic-swords-of-doom"
    );
    assert_eq!(
        info.locations[0].place.slug.as_str(),
        "necrotic-sword-of-doom-shop"
    );
    assert_eq!(info.locations[0].map.as_ref().unwrap().name, "Shadowfall");
    assert_eq!(info.rarity.as_deref(), Some("Champion Rarity"));
    assert!(info.reward_from.is_empty() && info.dropped_by.is_empty());
}

#[test]
fn quest_rewards_and_drops() {
    let Parsed::Item(aura) = page("void-aura").1 else {
        panic!()
    };
    let quests: Vec<&str> = aura.reward_from.iter().map(|q| q.quest.as_str()).collect();
    assert_eq!(
        quests,
        [
            "Commanding Shadow Essences",
            "Gathering Unstable Essences",
            "Glimpse Into The Dark (Daily)",
            "Retrieve Void Auras",
            "The Encroaching Shadows (Daily)",
        ]
    );
    assert!(
        aura.reward_from
            .iter()
            .all(|q| q.page.as_str() == "braeus-quests")
    );
    assert!(
        aura.recipes.is_empty(),
        "the friendship reward is not a merge or a quest"
    );

    let Parsed::Item(heart) = page("doom-heart").1 else {
        panic!()
    };
    assert_eq!(heart.dropped_by.len(), 1);
    assert_eq!(heart.dropped_by[0].slug.as_str(), "ultra-sepulchure");
    assert_eq!(heart.dropped_by[0].name, "ULTRA Sepulchure");

    let Parsed::Item(lr) = page("legion-revenant-class").1 else {
        panic!()
    };
    assert_eq!(lr.reward_from[0].page.as_str(), "legion-revenant-s-quests");
    assert_eq!(lr.reward_from[0].quest, "Legion Fealty 4");
}

#[test]
fn quest_page() {
    let (p, parsed) = page("braeus-quests");
    assert_eq!(p.kind, Kind::Quests);
    assert_eq!(
        p.credits.as_deref(),
        Some("Thanks to rickyb20; Thanks to irredeemable_insults")
    );
    let Parsed::Quests(quests) = parsed else {
        panic!()
    };
    let first = &quests[0];
    assert_eq!(first.name, "Retrieve Void Auras");
    assert_eq!(
        first.requirements.as_deref(),
        Some("Must have Rank 10 Evil.")
    );
    assert_eq!(first.required.len(), 10);
    assert_eq!(first.required[0].slug.as_str(), "astral-ephemerite-essence");
    assert!(first.required.iter().all(|l| l.qty == Some(20)));
    assert!(first.rewards.iter().all(|l| l.slug.as_str() == "void-aura"));
    assert!(first.random.is_empty() && first.loose.is_empty());

    // A Legend quest opens with a badge, so its requirements aren't in a <p>.
    assert_eq!(quests[1].name, "Gathering Unstable Essences");
    assert_eq!(
        quests[1].requirements.as_deref(),
        Some("Must have Rank 10 Evil.")
    );

    // Its daily gives 50 auras every time and a scroll only sometimes.
    let daily = &quests[3];
    assert_eq!(daily.name, "The Encroaching Shadows (Daily)");
    assert_eq!(
        (daily.rewards[0].slug.as_str(), daily.rewards[0].qty),
        ("void-aura", Some(50))
    );
    assert_eq!(daily.random[0].slug.as_str(), "necro-scroll-of-dark-arts");

    // A drop that only exists during the quest has no page to link.
    let badge = quests
        .iter()
        .find(|q| q.loose.iter().any(|l| l.name == "Arcane Parchment"))
        .expect("the badge quest's parchment is read");
    assert!(badge.required.is_empty());
    assert_eq!(badge.loose[0].qty, Some(1));
    let monsters: Vec<&str> = badge.loose[0]
        .dropped_by
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(
        monsters,
        [
            "Big Jack Sprat (Level 5) (Version 1)",
            "Skeletal Warrior (Level 3) (Version 1)"
        ]
    );
    assert!(
        quests
            .iter()
            .any(|q| q.name == "Find the Doom Blade's Hilt" && !q.required.is_empty())
    );
}

#[test]
fn shop_and_disambiguation_pages() {
    let (p, parsed) = page("necrotic-sword-of-doom-shop");
    assert_eq!(p.kind, Kind::Shop);
    let Parsed::Shop(rows) = parsed else { panic!() };
    let nsod = rows
        .iter()
        .find(|r| r.item.slug.as_str() == "necrotic-sword-of-doom-sword")
        .unwrap();
    assert!(
        nsod.cost
            .iter()
            .any(|c| c.slug.as_str() == "void-aura" && c.qty == Some(800))
    );

    let (d, parsed) = page("blinding-light-of-destiny");
    assert_eq!(d.kind, Kind::Disambiguation);
    assert_eq!(parsed, Parsed::Nothing);
}

#[test]
fn no_images_or_image_links_are_kept() {
    for (s, html) in FIXTURES {
        assert!(
            html.contains("<img"),
            "{s}: fixture should have images to strip"
        );
        let p = parse::extract(&slug(s), html).unwrap();
        for banned in ["<img", "<script", "<iframe", "example.invalid", ".png"] {
            assert!(!p.content.contains(banned), "{s}: kept {banned}");
        }
    }
}

#[test]
fn crawl_order_farmed_then_niche_then_requests() {
    let mut store = seeded_store();
    let mut wiki = FakeWiki::default();
    let report = crawl::run(
        &mut store,
        &mut wiki,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    assert!(!report.stopped_at_limit);

    let pos = |s: &str| {
        wiki.log
            .iter()
            .position(|x| x == s)
            .unwrap_or_else(|| panic!("{s} not fetched"))
    };
    // The farmed seed and everything it needs come before the niche seed...
    assert_eq!(pos("necrotic-sword-of-doom-sword"), 0);
    for prereq in [
        "void-aura",
        "doom-heart",
        "braeus-quests",
        "astral-ephemerite-essence",
        "ultra-sepulchure",
    ] {
        assert!(
            pos(prereq) < pos("legion-revenant-class"),
            "{prereq} should come before the niche seed"
        );
    }
    // ...the niche seed and its quest page before the request.
    assert!(pos("legion-revenant-s-quests") < pos("blinding-light-of-destiny"));
    assert_eq!(
        wiki.log.last().map(String::as_str),
        Some("blinding-light-of-destiny")
    );
    // Every page is fetched once, and the shop page isn't followed.
    let mut seen = std::collections::HashSet::new();
    assert!(
        wiki.log.iter().all(|s| seen.insert(s.clone())),
        "a page was fetched twice: {:?}",
        wiki.log
    );
    assert!(!wiki.log.iter().any(|s| s == "necrotic-sword-of-doom-shop"));
    // Only the quests the item asked for are followed: "Find the Doom Blade's
    // Hilt" needs items no wanted quest needs.
    let Parsed::Quests(quests) = page("braeus-quests").1 else {
        panic!()
    };
    let hilt = quests
        .iter()
        .find(|q| q.name == "Find the Doom Blade's Hilt")
        .unwrap();
    let wanted: Vec<_> = quests
        .iter()
        .filter(|q| q.name != hilt.name)
        .flat_map(|q| &q.required)
        .map(|l| l.slug.to_string())
        .collect();
    for l in &hilt.required {
        assert!(
            wanted.contains(&l.slug.to_string()) || !wiki.log.contains(&l.slug.to_string()),
            "followed {}",
            l.slug
        );
    }
}

#[test]
fn crawl_resumes_and_cache_saves_requests() {
    let mut store = seeded_store();
    let mut first = FakeWiki::default();
    let r1 = crawl::run(&mut store, &mut first, &opts(3), &|| 1_000_000, &mut quiet).unwrap();
    assert!(r1.stopped_at_limit);
    assert_eq!(first.log.len(), 3);

    // A new run (as after Ctrl+C) carries on without fetching those three again.
    let mut second = FakeWiki::default();
    let r2 = crawl::run(
        &mut store,
        &mut second,
        &opts(1000),
        &|| 1_000_100,
        &mut quiet,
    )
    .unwrap();
    assert!(!r2.stopped_at_limit);
    assert!(
        first.log.iter().all(|s| !second.log.contains(s)),
        "refetched a page"
    );

    let mut fresh = FakeWiki::default();
    let mut all_at_once = seeded_store();
    crawl::run(
        &mut all_at_once,
        &mut fresh,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    let mut both: Vec<String> = first.log.iter().chain(&second.log).cloned().collect();
    both.sort();
    fresh.log.sort();
    assert_eq!(
        both, fresh.log,
        "a stopped crawl ends up with the same pages"
    );

    // Refresh within max-age: everything comes from the cache.
    store.requeue_all().unwrap();
    let mut third = FakeWiki::default();
    let r3 = crawl::run(
        &mut store,
        &mut third,
        &opts(1000),
        &|| 1_000_200,
        &mut quiet,
    )
    .unwrap();
    assert!(third.log.is_empty(), "fetched {:?}", third.log);
    assert!(r3.from_cache > 0);

    // Past max-age, stored pages are fetched again (missing ones too).
    store.requeue_all().unwrap();
    let mut fourth = FakeWiki::default();
    let later = 1_000_200 + Options::default().max_age;
    crawl::run(&mut store, &mut fourth, &opts(1000), &|| later, &mut quiet).unwrap();
    assert!(fourth.log.contains(&"void-aura".to_string()));
}

#[test]
fn refresh_reparses_cached_pages_without_fetching() {
    let mut store = seeded_store();
    let mut wiki = FakeWiki::default();
    crawl::run(
        &mut store,
        &mut wiki,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();

    // Stand in for rows an older parser saved: the page is cached, its merges aren't.
    let (nsod, _) = page("necrotic-sword-of-doom-sword");
    store.put_page(&nsod, &Parsed::Nothing, 1_000_000).unwrap();
    let before = tree::render(&tree::build(&store, "necrotic-sword-of-doom-sword", 12).unwrap());
    assert!(!before.contains("Void Aura x800"), "{before}");

    store.requeue_all().unwrap();
    let mut again = FakeWiki::default();
    crawl::run(
        &mut store,
        &mut again,
        &opts(1000),
        &|| 1_000_100,
        &mut quiet,
    )
    .unwrap();
    assert!(again.log.is_empty(), "fetched {:?}", again.log);
    let after = tree::render(&tree::build(&store, "necrotic-sword-of-doom-sword", 12).unwrap());
    assert!(after.contains("Void Aura x800"), "{after}");
}

#[test]
fn a_quest_wanted_after_its_page_was_read_is_followed() {
    let mut store = seeded_store();
    let mut wiki = FakeWiki::default();
    crawl::run(
        &mut store,
        &mut wiki,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();

    // No seed asks for the hilt quest, so its own materials were never queued.
    let Parsed::Quests(quests) = page("braeus-quests").1 else {
        panic!()
    };
    let others: Vec<String> = quests
        .iter()
        .filter(|q| q.name != "Find the Doom Blade's Hilt")
        .flat_map(|q| &q.required)
        .map(|l| l.slug.to_string())
        .collect();
    let hilt_only: Vec<String> = quests
        .iter()
        .find(|q| q.name == "Find the Doom Blade's Hilt")
        .unwrap()
        .required
        .iter()
        .map(|l| l.slug.to_string())
        .filter(|s| !others.contains(s))
        .collect();
    assert!(!hilt_only.is_empty());
    assert!(hilt_only.iter().all(|s| !wiki.log.contains(s)));

    // As when an item found later is rewarded by that quest: the page is
    // read again from the cache and the quest's materials are fetched.
    store
        .want_quest(&slug("braeus-quests"), "Find the Doom Blade's Hilt")
        .unwrap();
    let mut again = FakeWiki::default();
    crawl::run(
        &mut store,
        &mut again,
        &opts(1000),
        &|| 1_000_100,
        &mut quiet,
    )
    .unwrap();
    assert!(!again.log.contains(&"braeus-quests".to_string()));
    for s in &hilt_only {
        assert!(again.log.contains(s), "{s} not followed: {:?}", again.log);
    }
}

#[test]
fn failed_fetches_are_retried_then_given_up() {
    let mut store = seeded_store();
    let mut wiki = FakeWiki {
        fail_once: vec!["void-aura".into()],
        ..Default::default()
    };
    crawl::run(
        &mut store,
        &mut wiki,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    assert_eq!(wiki.log.iter().filter(|s| *s == "void-aura").count(), 2);
    assert!(store.cached(&slug("void-aura")).unwrap().is_some());

    let mut store = seeded_store();
    let mut wiki = FakeWiki {
        fail_once: vec!["doom-heart".into(); 5],
        ..Default::default()
    };
    let report = crawl::run(
        &mut store,
        &mut wiki,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    assert_eq!(report.failed, 1);
    assert_eq!(
        wiki.log.iter().filter(|s| *s == "doom-heart").count(),
        Options::default().max_attempts as usize
    );
    let problems = store.problems().unwrap();
    assert!(
        problems
            .iter()
            .any(|(s, state, _)| s == "doom-heart" && state == "failed")
    );
}

#[test]
fn max_depth_limits_prerequisites() {
    let mut store = seeded_store();
    let mut wiki = FakeWiki::default();
    let o = Options {
        max_depth: 1,
        ..opts(1000)
    };
    crawl::run(&mut store, &mut wiki, &o, &|| 1_000_000, &mut quiet).unwrap();
    assert!(wiki.log.contains(&"void-aura".to_string()));
    assert!(
        !wiki.log.contains(&"braeus-quests".to_string()),
        "depth 2 should not be crawled"
    );
}

#[test]
fn tree_shows_merges_quests_and_drops() {
    let mut store = seeded_store();
    crawl::run(
        &mut store,
        &mut FakeWiki::default(),
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    let text = tree::render(&tree::build(&store, "necrotic-sword-of-doom-sword", 12).unwrap());
    assert!(
        text.starts_with("Necrotic Sword of Doom (Sword)\n"),
        "{text}"
    );
    for want in [
        "merge (one way):",
        "Void Aura x800",
        "quest 'Retrieve Void Auras' (braeus-quests)",
        "requires: Must have Rank 10 Evil.",
        "Astral Ephemerite Essence x20  (not crawled yet)",
        "Doom Heart x1",
        "dropped by ULTRA Sepulchure",
        "Dual Necrotic Swords of Doom x1  (not crawled yet)",
    ] {
        assert!(text.contains(want), "missing {want:?} in:\n{text}");
    }
    // Each quest is broken down once, however often its item comes up.
    assert_eq!(
        text.matches("quest 'Retrieve Void Auras'").count(),
        1,
        "{text}"
    );
}

#[test]
fn database_carries_the_license_and_credits() {
    let mut store = seeded_store();
    crawl::run(
        &mut store,
        &mut FakeWiki::default(),
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    assert_eq!(store.meta("license").unwrap().as_deref(), Some(LICENSE));
    assert!(
        store
            .meta("notice")
            .unwrap()
            .unwrap()
            .contains("CC BY-SA 3.0")
    );
    let credits = store.credits().unwrap();
    assert!(
        credits
            .iter()
            .any(|(url, _, c)| url == "https://aqwwiki.wikidot.com/void-aura"
                && c.as_deref() == Some("Thanks to Apus"))
    );
    assert_eq!(
        store.disambiguations().unwrap(),
        ["blinding-light-of-destiny"]
    );
}

/// The sample database's item file, as `export` writes it.
fn exported() -> ItemBook {
    let mut store = seeded_store();
    crawl::run(
        &mut store,
        &mut FakeWiki::default(),
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    export::build(&store, 2_000_000).unwrap()
}

#[test]
fn the_export_has_what_the_ledger_needs() {
    let book = exported();
    // What the app would do with the file.
    let book = ItemBook::from_json(&book.to_json()).expect("the app can load it");
    assert_eq!(
        book.goals,
        ["necrotic-sword-of-doom-sword", "legion-revenant-class"],
        "seeds in crawl order, without the disambiguation page"
    );
    let nsod = book.item("necrotic-sword-of-doom-sword").unwrap();
    assert_eq!(nsod.merges.len(), 2);
    assert_eq!(nsod.places[0].map.as_deref(), Some("Shadowfall"));
    assert_eq!(nsod.price, None, "N/A isn't a price");

    // Counts are per turn-in, with what one turn-in gives back.
    let aura = book.item("void-aura").unwrap();
    assert!(aura.ac && !aura.legend);
    assert_eq!(aura.fetched_at, Some(1_000_000));
    let retrieve = aura
        .quests
        .iter()
        .find(|q| q.name == "Retrieve Void Auras")
        .unwrap();
    assert_eq!((retrieve.gives_min, retrieve.gives_max), (5, 7));
    assert_eq!(retrieve.needs.len(), 10);
    assert!(retrieve.needs.iter().all(|n| n.qty == 20));
    assert_eq!(
        retrieve.requirements.as_deref(),
        Some("Must have Rank 10 Evil.")
    );
    let daily = aura
        .quests
        .iter()
        .find(|q| q.name == "The Encroaching Shadows (Daily)")
        .unwrap();
    assert_eq!((daily.gives_min, daily.gives_max), (50, 50));
    assert_eq!(book.item("doom-heart").unwrap().drops, ["ULTRA Sepulchure"]);

    // Items the crawl has no page for are still named, and reported.
    let essence = book.item("astral-ephemerite-essence").unwrap();
    assert_eq!(essence.name, "Astral Ephemerite Essence");
    assert_eq!(essence.fetched_at, None);
    assert!(export::unread(&book).contains(&"astral-ephemerite-essence"));
}

#[test]
fn the_export_carries_the_license_and_no_page_text() {
    let book = exported();
    assert_eq!(book.license, LICENSE);
    assert!(book.notice.contains("credits list"), "{}", book.notice);
    let aura = book
        .credits
        .iter()
        .find(|c| c.title == "Void Aura")
        .unwrap();
    assert_eq!(aura.url, "https://aqwwiki.wikidot.com/void-aura");
    assert_eq!(aura.editors.as_deref(), Some("Thanks to Apus"));
    let text = book.to_json();
    for banned in ["<p>", "<li>", "<img", ".png"] {
        assert!(!text.contains(banned), "the export has {banned}");
    }
}

#[test]
fn a_quest_only_drop_reaches_the_tree_and_the_export() {
    // An item rewarded by the badge quest, whose parchment has no page.
    let mut store = seeded_store();
    crawl::run(
        &mut store,
        &mut FakeWiki::default(),
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    let Parsed::Quests(quests) = page("braeus-quests").1 else {
        panic!()
    };
    let quest = quests.iter().find(|q| !q.loose.is_empty()).unwrap();
    let (mut heart, _) = page("doom-heart");
    heart.slug = slug("test-badge");
    heart.title = "Test Badge".into();
    let info = parse::ItemInfo {
        reward_from: vec![parse::QuestRef {
            page: slug("braeus-quests"),
            quest: quest.name.clone(),
        }],
        ..Default::default()
    };
    store
        .put_page(&heart, &Parsed::Item(Box::new(info)), 1_000_000)
        .unwrap();

    let text = tree::render(&tree::build(&store, "test-badge", 12).unwrap());
    assert!(text.contains("Arcane Parchment x1\n"), "{text}");
    assert!(text.contains("dropped by Skeletal Warrior"), "{text}");

    let book = export::build(&store, 2_000_000).unwrap();
    book.validate().unwrap();
    let way = &book.item("test-badge").unwrap().quests[0];
    assert_eq!(way.needs[0].item, "braeus-quests#arcane-parchment");
    let parchment = book.item(&way.needs[0].item).unwrap();
    assert_eq!(parchment.name, "Arcane Parchment");
    assert_eq!(parchment.drops.len(), 2);
}

/// Two made-up pages in the wiki's layout: a gem whose page names only the
/// quest page, and that quest page, with one quest that gives the gem.
struct GemWiki(Vec<String>);

impl Fetcher for GemWiki {
    fn fetch(&mut self, slug: &Slug) -> Result<Fetched, FetchError> {
        self.0.push(slug.to_string());
        let quest = |needs: &str, gives: &str| {
            format!(
                "<div>\n<p><strong>Items Required:</strong></p>\n<ul>\n\
                 <li><a href=\"/{needs}\">{needs}</a> x4</li>\n</ul>\n\
                 <p><strong>Rewards:</strong></p>\n<ul>\n\
                 <li><a href=\"/{gives}\">{gives}</a> x3</li>\n</ul>\n</div>\n"
            )
        };
        let (title, body) = match slug.as_str() {
            "gem" => (
                "Gem",
                "<p><strong>Price:</strong> N/A</p>\n<ul>\n\
                 <li>Reward from the following quests:\n<ul>\n\
                 <li><a href=\"/bo-s-quests\">Bo's Quests</a></li>\n\
                 <li>'<a href=\"/unread-quests\">Far Away</a>'</li>\n</ul>\n</li>\n\
                 <li>Merge the following to make 10 Gems:\n<ul>\n\
                 <li><a href=\"/dust\">Dust</a> x50</li>\n</ul>\n</li>\n</ul>\n\
                 <p><strong>Sellback:</strong> 0 AC</p>"
                    .to_string(),
            ),
            "bo-s-quests" => (
                "Bo's Quests",
                format!(
                    "<div class=\"yui-navset\">\n<ul class=\"yui-nav\">\n\
                     <li><a><em>Shiny</em></a></li>\n<li><a><em>Other</em></a></li>\n</ul>\n\
                     <div class=\"yui-content\">\n{}{}</div>\n</div>",
                    quest("shard", "gem"),
                    quest("twig", "hat")
                ),
            ),
            _ => return Ok(Fetched::NotFound),
        };
        Ok(Fetched::Page(format!(
            "<html><body><div id=\"page-title\">{title}</div>\
             <div id=\"page-content\">{body}</div></body></html>"
        )))
    }
}

#[test]
fn a_page_that_only_names_the_quest_page_gets_the_quests_that_give_it() {
    let mut store = Store::open_in_memory().unwrap();
    store.enqueue(&slug("gem"), Tier::Farmed, 0, None).unwrap();
    let mut wiki = GemWiki(Vec::new());
    crawl::run(
        &mut store,
        &mut wiki,
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    assert!(wiki.0.contains(&"shard".into()), "{:?}", wiki.0);
    assert!(!wiki.0.contains(&"twig".into()), "that quest gives a hat");

    let book = export::build(&store, 2_000_000).unwrap();
    book.validate().unwrap();
    let gem = book.item("gem").unwrap();
    assert_eq!(gem.quests.len(), 2);
    assert_eq!(gem.quests[0].name, "Shiny");
    assert_eq!((gem.quests[0].gives_min, gem.quests[0].gives_max), (3, 3));
    assert_eq!(gem.quests[0].needs[0].item, "shard");
    assert!(gem.quests[1].needs.is_empty());
    assert_eq!(
        export::unread_quests(&store, &book).unwrap(),
        ["unread-quests"]
    );
    assert_eq!((gem.merges[0].gives, gem.merges[0].needs[0].qty), (10, 50));

    let text = tree::render(&tree::build(&store, "gem", 12).unwrap());
    assert!(text.contains("merge, gives 10:"), "{text}");
    assert!(text.contains("quest 'Shiny' (bo-s-quests)"), "{text}");
}

#[test]
fn reparse_updates_rows_from_the_cache_and_leaves_the_queue_alone() {
    let mut store = seeded_store();
    crawl::run(
        &mut store,
        &mut FakeWiki::default(),
        &opts(1000),
        &|| 1_000_000,
        &mut quiet,
    )
    .unwrap();
    let queue = store.queue_counts().unwrap();
    let want = export::build(&store, 5).unwrap();
    // Stand in for rows saved by an older parser.
    let (quests, _) = page("braeus-quests");
    store
        .put_page(&quests, &Parsed::Nothing, 1_000_000)
        .unwrap();
    assert_ne!(export::build(&store, 5).unwrap(), want);
    assert_eq!(store.reparse().unwrap() as i64, store.page_count().unwrap());
    assert_eq!(export::build(&store, 5).unwrap(), want);
    assert_eq!(store.queue_counts().unwrap(), queue);
}

#[test]
fn only_one_crawler_per_database() {
    let path = std::env::temp_dir().join(format!(
        "battlebook-crawler-lock-{}.sqlite",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let first = Store::open(&path).unwrap();
    assert!(
        Store::open(&path).is_err(),
        "a second crawler opened the same file"
    );
    drop(first);
    assert!(Store::open(&path).is_ok());
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
}

#[test]
fn requests_queue_after_seeds_and_tiers_only_move_up() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .enqueue(&slug("asked-for"), Tier::Request, 0, None)
        .unwrap();
    store
        .enqueue(&slug("farmed-one"), Tier::Farmed, 0, None)
        .unwrap();
    assert_eq!(
        store.next_job().unwrap().unwrap().slug.as_str(),
        "farmed-one"
    );
    store
        .enqueue(&slug("asked-for"), Tier::Farmed, 0, None)
        .unwrap();
    store
        .enqueue(&slug("asked-for"), Tier::Request, 0, None)
        .unwrap();
    store.finish(&slug("farmed-one"), "done", None).unwrap();
    let job = store.next_job().unwrap().unwrap();
    assert_eq!((job.slug.as_str(), job.tier), ("asked-for", Tier::Farmed));
}

#[test]
fn builtin_seed_lists_are_valid() {
    let plan =
        seeds::plan(seeds::BUILTIN_SEEDS, seeds::BUILTIN_REQUESTS).expect("seed lists parse");
    assert!(
        plan.iter().filter(|(_, t)| *t == Tier::Farmed).count() >= 10,
        "list the most-farmed items"
    );
    assert!(plan.iter().any(|(_, t)| *t == Tier::Niche));
    // Farmed before niche before requests, as the crawl runs them.
    assert!(plan.windows(2).all(|w| w[0].1 <= w[1].1));
    assert!(
        seeds::plan("farmed:\n  - slug: a-b\n  - slug: A-B\n", "").is_err(),
        "duplicates refused"
    );
    assert!(
        seeds::plan("farmed:\n  - slug: x.png\n", "").is_err(),
        "files refused"
    );
}

struct FakeClock {
    now: Duration,
    slept: Vec<Duration>,
}

impl Clock for FakeClock {
    fn elapsed(&self) -> Duration {
        self.now
    }
    fn sleep(&mut self, d: Duration) {
        self.slept.push(d);
        self.now += d;
    }
}

#[test]
fn pacer_spaces_requests_and_never_goes_below_the_floor() {
    let mut p = Pacer::new(
        FakeClock {
            now: Duration::ZERO,
            slept: vec![],
        },
        Duration::from_millis(10),
    );
    assert_eq!(p.delay(), MIN_DELAY);
    p.wait();
    p.wait();
    p.wait();
    assert_eq!(p.clock().slept, [MIN_DELAY, MIN_DELAY]);
    p.slow_to(Duration::from_secs(1));
    assert_eq!(p.delay(), MIN_DELAY, "slow_to never speeds up");
    p.slow_to(Duration::from_secs(9));
    p.wait();
    assert_eq!(p.clock().slept.last(), Some(&Duration::from_secs(9)));
    p.back_off(Duration::from_secs(100_000));
    assert_eq!(
        p.clock().slept.last(),
        Some(&battlebook_crawler::polite::MAX_BACKOFF)
    );
}

#[test]
fn fixture_slugs_are_unique() {
    let m: HashMap<_, _> = FIXTURES.iter().copied().collect();
    assert_eq!(m.len(), FIXTURES.len());
}
