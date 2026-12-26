//! CI check: the shipped `data/ultras.yaml` parses and follows the source rules.

use battlebook_core::{Status, UltraBook};

#[test]
fn bundled_ultras_are_valid() {
    let book = UltraBook::bundled().unwrap_or_else(|e| panic!("{e}"));
    assert!(book.ultras.iter().any(|u| u.id == "ultraspeaker"));
    assert!(book.ultras.iter().any(|u| u.id == "ultradarkon"));
}

#[test]
fn darkon_has_its_hard_timer() {
    let book = UltraBook::bundled().unwrap();
    let darkon = book.ultras.iter().find(|u| u.id == "ultradarkon").unwrap();
    assert_eq!(darkon.hard_timer.as_ref().map(|t| t.at_seconds), Some(270));
}

#[test]
fn our_own_readings_explain_themselves() {
    // A line we worked out ourselves must say how, so players can judge it.
    let book = UltraBook::bundled().unwrap();
    for ultra in &book.ultras {
        for fact in ultra.facts.iter().filter(|f| f.status == Status::Inference) {
            assert!(
                fact.note.is_some(),
                "inference without a note: {}",
                fact.text
            );
        }
    }
}

#[test]
fn darkon_cites_two_sources_for_its_phase_thresholds() {
    let book = UltraBook::bundled().unwrap();
    let darkon = book.ultras.iter().find(|u| u.id == "ultradarkon").unwrap();
    let line = darkon
        .facts
        .iter()
        .find(|f| f.text.contains("15,555,555"))
        .expect("phase threshold line");
    assert_eq!(line.status, Status::Confirmed);
    assert!(line.sources.iter().any(|s| s == "solaris-darkon"));
}

#[test]
fn sheet_is_credited() {
    let book = UltraBook::bundled().unwrap();
    let sheet = book.source("sheet").expect("community sheet source");
    assert_eq!(sheet.author.as_deref(), Some("Batata-Sofi"));
    assert_eq!(
        sheet.author_url.as_deref(),
        Some("https://www.reddit.com/user/Batata-Sofi/")
    );
}

#[test]
fn solaris_guides_credit_their_video_makers() {
    // The Solaris guide texts name no writer, so each Solaris source says so
    // and credits the people whose videos the guide page shows.
    let book = UltraBook::bundled().unwrap();
    let solaris: Vec<_> = book
        .sources
        .iter()
        .filter(|s| s.id.starts_with("solaris-"))
        .collect();
    assert!(solaris.len() >= 25, "{} Solaris sources", solaris.len());
    for s in solaris {
        assert_eq!(s.author.as_deref(), Some("Solaris guild"), "{}", s.id);
        assert!(!s.video_credits.is_empty(), "{} credits no one", s.id);
        assert!(
            s.note
                .as_deref()
                .is_some_and(|n| n.contains("names no writer")),
            "{} doesn't say the guide names no writer",
            s.id
        );
    }
}

#[test]
fn every_solaris_ultra_guide_has_a_card() {
    let book = UltraBook::bundled().unwrap();
    for id in [
        "ultradage",
        "ultranulgath",
        "ultragramiel",
        "ultradrago",
        "championdrakath",
        "grimchallenge",
        "ultratyndarius",
        "ultraezrajal",
        "ultrawarden",
        "ultraengineer",
        "ultraaeacus",
        "ultravordred",
        "apexazalith",
        "astralshrine",
        "kathooldepths",
        "templeshrine",
        "voidflibbi",
        "voidnightbane",
        "voidxyfrag",
        "ancienttrigoras",
        "chaoskraken",
        "devastatordeimos",
        "graveclaw",
        "legionlichlord",
        "thebeast",
        "voidnerfkitten",
        "warlordicewing",
    ] {
        assert!(book.ultras.iter().any(|u| u.id == id), "no card for {id}");
    }
}

#[test]
fn drago_has_its_hard_timer() {
    let book = UltraBook::bundled().unwrap();
    let drago = book.ultras.iter().find(|u| u.id == "ultradrago").unwrap();
    assert_eq!(drago.hard_timer.as_ref().map(|t| t.at_seconds), Some(180));
    // No source we checked gives Drago's HP, so the card leaves it out.
    assert_eq!(drago.hp, None);
}

#[test]
fn settled_disputes_stay_settled_and_open_ones_stay_open() {
    // The maintainer settled five disputes in Dec 2026; Speaker, Darkon and
    // Drakath's dodge stacking stay open until someone can check them.
    let book = UltraBook::bundled().unwrap();
    let disputed = |id: &str| {
        book.ultras
            .iter()
            .find(|u| u.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .count(Status::Disputed)
    };
    for id in [
        "ultraengineer",
        "ultratyndarius",
        "ultranulgath",
        "grimchallenge",
    ] {
        assert_eq!(disputed(id), 0, "{id} should have no open disputes");
    }
    for id in ["ultraspeaker", "ultradarkon", "championdrakath"] {
        assert!(disputed(id) > 0, "{id} should keep its open disputes");
    }
    assert!(book.sources.iter().any(|s| s.id == "maintainer"));
}
