//! The Ultra card timings file against the card data it names.

use battlebook_core::UltraBook;
use battlebook_core::timings::{Axis, MechKind, Role, TimingBook};

fn bundled() -> (TimingBook, UltraBook) {
    (
        TimingBook::bundled().expect("bundled timings load"),
        UltraBook::bundled().expect("bundled cards load"),
    )
}

#[test]
fn bundled_timings_name_real_cards_and_fit_their_tracks() {
    let (timings, cards) = bundled();
    assert_eq!(timings.validate(&cards), Vec::<String>::new());
    for id in [
        "ultradage",
        "ultranulgath",
        "ultradrago",
        "ultradarkon",
        "championdrakath",
        "ultraspeaker",
        "ultragramiel",
        "devastatordeimos",
        "warlordicewing",
    ] {
        assert!(timings.boss(id).is_some(), "{id} has timings");
    }
}

#[test]
fn darkon_has_three_acts_and_a_fight_wide_cycles_end() {
    let (timings, _) = bundled();
    let darkon = timings.boss("ultradarkon").unwrap();
    let acts: Vec<&str> = darkon.phases.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(
        acts,
        ["Act 1 · Overture", "Act 2 · Recitative", "Act 3 · Aria"]
    );
    let whole = darkon
        .fight_wide
        .as_ref()
        .expect("Cycle's End runs across acts");
    assert_eq!(whole.mechs[0].id, "fool");
}

#[test]
fn drakath_runs_on_hp_with_a_big_hit_every_10_percent_to_20() {
    let (timings, _) = bundled();
    let phase = &timings.boss("championdrakath").unwrap().phases[0];
    assert_eq!(phase.axis, Axis::Hp);
    let mut steps: Vec<f32> = phase
        .mechs
        .iter()
        .filter(|m| m.kind == MechKind::Big && m.id != "meteor")
        .flat_map(|m| m.segs.iter().filter_map(|s| s.hp))
        .collect();
    steps.sort_by(f32::total_cmp);
    assert_eq!(steps, [20., 30., 40., 60., 70., 80., 90.]);
}

#[test]
fn validation_catches_a_wrong_axis_an_unknown_card_and_a_dangling_tip() {
    let (_, cards) = bundled();
    let text = r#"
schema: 1
bosses:
  - id: notacard
    hp: "1"
    beat: "b"
    from: "f"
    phases:
      - id: p
        label: "P"
        sub: "s"
        from: "seconds"
        span: 30
        mechs:
          - id: m
            name: "M"
            kind: big
            every: "e"
            on: "o"
            act: "a"
            segs:
              - { hp: 50 }
              - { at: 31 }
    tips:
      - { role: all, do: "d", sign: "s", when: "w", mechs: [gone] }
"#;
    let book = TimingBook::from_yaml(text).unwrap();
    let problems = book.validate(&cards);
    assert_eq!(problems.len(), 4, "{problems:#?}");
    assert!(problems[0].contains("no card"));
    assert!(problems.iter().any(|p| p.contains("mechanic gone")));
}

#[test]
fn a_typo_in_a_field_name_is_an_error_not_a_silent_default() {
    let text =
        "schema: 1\nbosses:\n  - id: x\n    hp: a\n    beat: b\n    from: c\n    phase: []\n";
    assert!(TimingBook::from_yaml(text).is_err());
}

#[test]
fn everyone_tips_show_under_every_role_filter() {
    assert!(Role::All.shows_under(Role::Taunt));
    assert!(Role::Taunt.shows_under(Role::All));
    assert!(Role::Taunt.shows_under(Role::Taunt));
    assert!(!Role::Damage.shows_under(Role::Support));
}

#[test]
fn a_watch_list_names_known_debuffs_and_fits_the_party_list() {
    let (_, cards) = bundled();
    let text = r#"
schema: 1
bosses:
  - id: ultradage
    hp: "1"
    beat: "b"
    from: "f"
    phases:
      - id: p
        label: "P"
        sub: "s"
        from: "seconds"
        watch: ["Noxious Decay", "Typo Decay", "Aeterna Nox", "Noxious Decay"]
        mechs: []
    debuffs:
      - { name: "Noxious Decay", dur: "11 s" }
      - { name: "Aeterna Nox", dur: "11 s" }
"#;
    let book = TimingBook::from_yaml(text).unwrap();
    let problems = book.validate(&cards);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(problems[0].contains("room for 3"));
    assert!(problems[1].contains("Typo Decay"));
    assert_eq!(
        TimingBook::bundled().unwrap().watch_lists("ultradarkon")[1],
        ["Seed Planted", "Grown", "Realm of the Arcana"]
    );
}
