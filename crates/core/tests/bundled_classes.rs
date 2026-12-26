//! CI check: the shipped `data/classes/*.json` files parse and follow the
//! source rules.

use battlebook_core::{ClassBook, Status, UltraBook};

fn book() -> ClassBook {
    ClassBook::bundled().unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn bundled_classes_are_valid() {
    let book = book();
    for id in [
        "chaos-avenger",
        "kings-echo",
        "frostval-barbarian",
        "legion-revenant",
        "lord-of-order",
        "archpaladin",
        "stonecrusher",
    ] {
        assert!(book.get(id).is_some(), "no file for {id}");
    }
}

#[test]
fn rotations_point_at_real_ultra_cards() {
    let ultras = UltraBook::bundled().unwrap();
    let errors = book().check_ultras(&ultras);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn players_short_names_find_their_class() {
    let book = book();
    assert_eq!(
        book.find("CAV").map(|c| c.id.as_str()),
        Some("chaos-avenger")
    );
    assert_eq!(
        book.find("CaV").map(|c| c.id.as_str()),
        Some("chaos-avenger")
    );
    assert_eq!(book.find("K.E").map(|c| c.id.as_str()), Some("kings-echo"));
    assert_eq!(
        book.find("FB").map(|c| c.id.as_str()),
        Some("frostval-barbarian")
    );
    for (short, id) in [
        ("LR", "legion-revenant"),
        ("LoO", "lord-of-order"),
        ("AP", "archpaladin"),
        ("SC", "stonecrusher"),
    ] {
        assert_eq!(book.find(short).map(|c| c.id.as_str()), Some(id));
    }
}

#[test]
fn taunts_match_the_maintainers_notes() {
    // Dec 2026: CaV and K.E apply Focus; Frostval Barbarian no longer does,
    // though older lists still say it taunts.
    let book = book();
    let focus = |id: &str| -> Vec<String> {
        book.get(id)
            .unwrap()
            .focus_skills()
            .map(|s| s.slot.clone())
            .collect()
    };
    assert_eq!(focus("chaos-avenger"), ["a2"]);
    assert_eq!(focus("kings-echo"), ["a3"]);
    assert!(focus("frostval-barbarian").is_empty());
    // The wiki gives no Focus on any LR, LoO, AP or SC skill.
    for id in [
        "legion-revenant",
        "lord-of-order",
        "archpaladin",
        "stonecrusher",
    ] {
        assert!(focus(id).is_empty(), "{id}");
    }
    let fb = book.get("frostval-barbarian").unwrap();
    assert_eq!(fb.taunt.as_ref().map(|t| t.applies), Some(false));
}

#[test]
fn chaos_avenger_taunt_stays_unconfirmed_until_checked() {
    // The wiki alone names Flux and its 4 seconds.
    let book = book();
    let flux = book.get("chaos-avenger").unwrap().skill("a2").unwrap();
    let focus = flux.focus.as_ref().unwrap();
    assert_eq!(focus.status, Status::Unconfirmed);
    assert_eq!(focus.seconds, Some(4.0));
}

#[test]
fn shared_sources_match_ultras_yaml() {
    // Each class file carries its own copy of the sources it cites. Where an
    // id is also in ultras.yaml, it must be the same source.
    let ultras = UltraBook::bundled().unwrap();
    for class in &book().classes {
        for ours in &class.sources {
            if let Some(theirs) = ultras.source(&ours.id) {
                let at = format!("{} source `{}`", class.id, ours.id);
                assert_eq!(ours.title, theirs.title, "{at}");
                assert_eq!(ours.author, theirs.author, "{at}");
                assert_eq!(ours.url, theirs.url, "{at}");
                assert_eq!(ours.video_credits, theirs.video_credits, "{at}");
            }
        }
    }
}
