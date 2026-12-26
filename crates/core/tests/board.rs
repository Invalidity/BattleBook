//! The overlay board, driven by synthetic events.

use battlebook_core::board::{AuraKind, FightBoard, aura_code, clock, short_hp};
use battlebook_core::timeline::{Event, Target, TimedEvent, Timeline};
use battlebook_core::{Status, UltraBook};

fn at(at: f64, event: Event) -> TimedEvent {
    TimedEvent { at, event }
}

fn darkon_board() -> FightBoard {
    let book = UltraBook::bundled().unwrap();
    let darkon = book.ultras.iter().find(|u| u.id == "ultradarkon").unwrap();
    FightBoard::new(darkon)
}

#[test]
fn darkon_card_gives_phase_names_and_thresholds() {
    let book = UltraBook::bundled().unwrap();
    let darkon = book.ultras.iter().find(|u| u.id == "ultradarkon").unwrap();
    assert_eq!(darkon.phase_starts(), vec![15_555_555, 4_444_444]);
    assert_eq!(darkon.phase(3).unwrap().name, "Aria");
    assert_eq!(darkon.phase(2).unwrap().status, Status::Confirmed);
}

#[test]
fn hp_and_phase_follow_the_events() {
    let mut board = darkon_board();
    assert_eq!(board.view().hp, None);
    assert_eq!(board.view().phase, None);

    board.apply(&at(
        1.0,
        Event::BossHp {
            hp: 22_222_222,
            max_hp: 22_222_222,
        },
    ));
    let view = board.view();
    assert_eq!(view.title, "Ultra Darkon");
    assert_eq!(view.hp.unwrap().text, "22,222,222 / 22,222,222 (100%)");
    let phase = view.phase.unwrap();
    assert_eq!(phase.text, "Phase 1: Overture");
    assert_eq!(phase.next.as_deref(), Some("Next phase at 15,555,555"));

    board.apply(&at(
        40.0,
        Event::BossHp {
            hp: 15_000_000,
            max_hp: 22_222_222,
        },
    ));
    board.apply(&at(40.0, Event::PhaseChanged { phase: 2 }));
    let view = board.view();
    let hp = view.hp.unwrap();
    assert_eq!(hp.text, "15,000,000 / 22,222,222 (68%)");
    assert!((hp.fraction - 0.675).abs() < 0.001);
    let phase = view.phase.unwrap();
    assert_eq!(phase.text, "Phase 2: Recitative");
    assert_eq!(phase.next.as_deref(), Some("Next phase at 4,444,444"));
    // The timer starts at the first damage, here at 0:40.
    assert_eq!(view.clock, "0:00");
    board.tick(65.0);
    assert_eq!(board.view().clock, "0:25");

    board.apply(&at(90.0, Event::PhaseChanged { phase: 3 }));
    let phase = board.view().phase.unwrap();
    assert_eq!(phase.text, "Phase 3: Aria");
    assert_eq!(phase.next, None);
}

#[test]
fn taunt_counts_down_and_drops() {
    let mut board = darkon_board();
    board.apply(&at(
        10.0,
        Event::AuraOn {
            target: Target::Boss,
            name: "Focus".into(),
            duration: Some(6.0),
            from_monster: false,
        },
    ));
    board.apply(&at(
        10.0,
        Event::Taunt {
            by: "player1".into(),
        },
    ));
    board.tick(11.5);
    let taunt = board.view().taunt.unwrap();
    assert!(taunt.holding);
    assert_eq!(taunt.text, "Taunt: player1, 5s left");
    // Focus is the taunt, not an aura line.
    assert!(board.view().boss_auras.is_empty());

    board.tick(16.5);
    let taunt = board.view().taunt.unwrap();
    assert!(!taunt.holding);
    assert_eq!(taunt.text, "Taunt dropped: player1");
}

#[test]
fn focus_removed_early_ends_the_taunt() {
    let mut board = darkon_board();
    board.apply(&at(
        10.0,
        Event::Taunt {
            by: "player1".into(),
        },
    ));
    board.apply(&at(
        12.0,
        Event::AuraOff {
            target: Target::Boss,
            name: "Focus".into(),
        },
    ));
    board.tick(12.5);
    assert!(!board.view().taunt.unwrap().holding);
}

#[test]
fn old_focus_leaving_doesnt_end_the_new_taunt() {
    let mut board = darkon_board();
    board.apply(&at(10.0, Event::Taunt { by: "a".into() }));
    board.apply(&at(15.0, Event::Taunt { by: "b".into() }));
    board.apply(&at(
        15.0,
        Event::AuraOff {
            target: Target::Boss,
            name: "Focus".into(),
        },
    ));
    let taunt = board.view().taunt.unwrap();
    assert!(taunt.holding);
    assert_eq!(taunt.by, "b");
    assert!(!taunt.twice_in_a_row);
}

#[test]
fn same_taunter_twice_is_flagged() {
    let mut board = darkon_board();
    board.apply(&at(10.0, Event::Taunt { by: "a".into() }));
    board.apply(&at(16.0, Event::Taunt { by: "a".into() }));
    assert!(board.view().taunt.unwrap().twice_in_a_row);
}

#[test]
fn auras_stack_expire_and_list_newest_first() {
    let mut board = darkon_board();
    let on = |t: f64, target: Target, name: &str, duration| {
        at(
            t,
            Event::AuraOn {
                target,
                name: name.into(),
                duration,
                from_monster: true,
            },
        )
    };
    board.apply(&on(1.0, Target::Boss, "Haste", None));
    board.apply(&on(2.0, Target::Boss, "Crit Up", Some(10.0)));
    board.apply(&on(3.0, Target::Boss, "Crit Up", Some(10.0)));
    board.apply(&on(
        3.0,
        Target::Player("player2".into()),
        "Truth",
        Some(7.0),
    ));
    board.tick(4.2);

    let view = board.view();
    let boss: Vec<&str> = view.boss_auras.iter().map(|a| a.text.as_str()).collect();
    // Haste is in the card's lines, so it goes before Crit Up though older.
    assert_eq!(boss, ["Haste", "Crit Up x2 9s"]);
    assert!(view.boss_auras.iter().all(|a| a.kind == AuraKind::Boss));
    let party: Vec<&str> = view.party[0]
        .auras
        .iter()
        .map(|a| a.text.as_str())
        .collect();
    assert_eq!(party, ["player2: Truth 6s"]);

    // The live parser knows the real stack count from `stk`.
    board.set_stacks(&Target::Boss, "Crit Up", 5);
    let crit_up = board
        .view()
        .boss_auras
        .into_iter()
        .find(|a| a.name == "Crit Up")
        .unwrap();
    assert_eq!(crit_up.stacks, 5);

    board.tick(10.5);
    assert!(board.view().party[0].auras.is_empty(), "Truth has run out");
    board.apply(&at(
        11.0,
        Event::AuraOff {
            target: Target::Boss,
            name: "Haste".into(),
        },
    ));
    let names: Vec<String> = board
        .view()
        .boss_auras
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(names, ["Crit Up"]);
}

#[test]
fn a_dead_player_greys_out_in_their_row_and_comes_back_with_hp() {
    let mut board = darkon_board();
    board.set_player_hp("player3", 1_500, 2_000);
    board.apply(&at(
        5.0,
        Event::AuraOn {
            target: Target::Player("player3".into()),
            name: "Truth".into(),
            duration: Some(7.0),
            from_monster: true,
        },
    ));
    board.tick(5.0);
    let row = &board.view().party[0];
    assert_eq!(row.hp_text, "75%");
    assert!(!row.dead);

    board.apply(&at(
        6.0,
        Event::Death {
            player: "player3".into(),
        },
    ));
    board.tick(13.0);
    let row = &board.view().party[0];
    assert!(row.dead);
    assert_eq!(row.hp_text, "dead 7s");
    assert_eq!(row.hp, Some(0.0));
    assert!(row.auras.is_empty(), "a death clears the player's auras");

    board.set_player_hp("player3", 400, 2_000);
    let row = &board.view().party[0];
    assert!(!row.dead);
    assert_eq!(row.hp_text, "20%");
}

#[test]
fn taunters_come_first_and_the_holder_shows_focus_time() {
    let mut board = darkon_board();
    board.set_player_hp("healer", 2_000, 2_000);
    board.set_player_hp("dps", 2_000, 2_000);
    board.apply(&at(10.0, Event::Taunt { by: "tank2".into() }));
    board.apply(&at(16.0, Event::Taunt { by: "tank1".into() }));
    board.tick(17.2);
    let view = board.view();
    let names: Vec<&str> = view.party.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["tank2", "tank1", "healer", "dps"]);
    assert!(view.party[0].taunter && view.party[1].taunter && !view.party[2].taunter);
    assert_eq!(view.party[1].focus_left, Some(5));
    assert_eq!(view.party[0].focus_left, None);
    // A player whose name hasn't come yet gets no row.
    board.set_player_hp("p:123", 10, 10);
    assert_eq!(board.view().party.len(), 4);
}

#[test]
fn chips_say_who_cast_them_and_untimed_buffs_are_untracked() {
    let mut board = darkon_board();
    let on = |name: &str, duration, from_monster| {
        at(
            1.0,
            Event::AuraOn {
                target: Target::Player("player1".into()),
                name: name.into(),
                duration,
                from_monster,
            },
        )
    };
    board.apply(&on("Chaos Fury", None, true));
    board.apply(&on("Hymn of Light", Some(15.0), false));
    board.apply(&on("Empowerment", None, false));
    let row = board.view().party[0].clone();
    let chip = |name: &str| row.auras.iter().find(|a| a.name == name).unwrap().clone();
    assert_eq!(chip("Chaos Fury").kind, AuraKind::Harmful);
    assert!(chip("Chaos Fury").tracked);
    assert_eq!(chip("Hymn of Light").kind, AuraKind::Buff);
    assert!(chip("Hymn of Light").tracked);
    assert_eq!(chip("Empowerment").code, "Em");
    assert!(!chip("Empowerment").tracked);
}

#[test]
fn aura_codes_and_short_hp() {
    assert_eq!(aura_code("Chaos Fury"), "CF");
    assert_eq!(aura_code("Skill Locked"), "SL");
    assert_eq!(aura_code("Empowerment"), "Em");
    assert_eq!(aura_code("hymn of light"), "HO");
    assert_eq!(aura_code("X"), "X");
    assert_eq!(short_hp(15_555_555), "15.6M");
    assert_eq!(short_hp(850_000), "850K");
    assert_eq!(short_hp(900), "900");
}

#[test]
fn phase_changes_and_the_hard_timer_alert_for_three_seconds() {
    let mut board = darkon_board();
    board.apply(&at(
        1.0,
        Event::BossHp {
            hp: 22_222_222,
            max_hp: 22_222_222,
        },
    ));
    let view = board.view();
    assert_eq!(view.alert, None);
    // Not hit yet, so the hard timer hasn't started.
    assert_eq!(view.next, ["Curtain Call in 4:30", "Phase 2 at 15.6M"]);
    board.apply(&at(
        1.0,
        Event::BossHp {
            hp: 22_000_000,
            max_hp: 22_222_222,
        },
    ));

    board.apply(&at(40.0, Event::PhaseChanged { phase: 2 }));
    board.tick(42.0);
    assert_eq!(board.view().alert.as_deref(), Some("Phase 2: Recitative"));
    board.tick(43.5);
    assert_eq!(board.view().alert, None);

    // Darkon's Curtain Call comes at 4:30 after the first hit.
    board.tick(261.0);
    assert_eq!(board.view().alert.as_deref(), Some("Curtain Call in 10s"));
    board.tick(264.0);
    assert_eq!(board.view().alert, None);
    board.tick(272.0);
    assert_eq!(board.view().next, ["Phase 3 at 4.4M"]);
}

#[test]
fn the_taunt_bar_knows_how_long_ago_it_dropped() {
    let mut board = darkon_board();
    board.apply(&at(10.0, Event::Taunt { by: "a".into() }));
    board.tick(13.0);
    let t = board.view().taunt.unwrap();
    assert!((t.fraction - 0.5).abs() < 0.01);
    assert_eq!(t.dropped_ago, None);
    board.tick(18.0);
    let t = board.view().taunt.unwrap();
    assert_eq!(t.dropped_ago, Some(2.0));
    assert_eq!(t.left, 0.0);
}

#[test]
fn a_card_without_phases_numbers_them() {
    let mut board = FightBoard::untitled("ultrasomething");
    board.apply(&at(1.0, Event::PhaseChanged { phase: 2 }));
    let phase = board.view().phase.unwrap();
    assert_eq!(phase.text, "Phase 2");
    assert_eq!(phase.status, None);
    assert_eq!(board.view().title, "ultrasomething");
}

#[test]
fn clock_reads_minutes_and_seconds() {
    assert_eq!(clock(0.0), "0:00");
    assert_eq!(clock(65.9), "1:05");
    assert_eq!(clock(-3.0), "0:00");
}

#[test]
fn the_sample_timeline_plays_through() {
    let text = include_str!("../../../docs/samples/ultradarkon-synthetic.timeline.jsonl");
    let timeline = Timeline::from_jsonl(text).expect("sample timeline reads");
    assert_eq!(timeline.ultra, "ultradarkon");
    let mut board = darkon_board();
    for e in &timeline.events {
        board.apply(e);
    }
    let view = board.view();
    assert_eq!(view.phase.unwrap().number, 3);
    assert!(view.hp.unwrap().hp < 4_444_444);
}

#[test]
fn the_fight_timer_restarts_on_a_reset_a_kill_or_a_wipe() {
    let mut board = darkon_board();
    let hp = |t: f64, hp: u64| {
        at(
            t,
            Event::BossHp {
                hp,
                max_hp: 22_222_222,
            },
        )
    };
    board.apply(&hp(0.0, 22_222_222));
    board.tick(30.0);
    assert_eq!(board.view().clock, "0:00", "no damage, no timer");
    board.apply(&hp(30.0, 20_000_000));
    board.tick(90.0);
    assert_eq!(board.view().clock, "1:00");

    // Back to full: a reset.
    board.apply(&hp(90.0, 22_222_222));
    assert_eq!(board.view().clock, "0:00");
    board.apply(&hp(100.0, 21_000_000));
    board.tick(110.0);
    assert_eq!(board.view().clock, "0:10");

    // Killed.
    board.apply(&hp(110.0, 0));
    assert_eq!(board.view().clock, "0:00");
    board.apply(&hp(120.0, 21_000_000));
    board.tick(125.0);
    assert_eq!(board.view().clock, "0:05");

    // Everyone in the party dead: a wipe.
    board.set_player_hp("a", 100, 100);
    board.set_player_hp("b", 100, 100);
    board.apply(&at(126.0, Event::Death { player: "a".into() }));
    assert_eq!(board.view().clock, "0:06");
    board.apply(&at(127.0, Event::Death { player: "b".into() }));
    assert_eq!(board.view().clock, "0:00");
}

#[test]
fn one_player_named_in_two_cases_is_one_row() {
    // The game writes a name lower case in `ct` and with capitals in `who`.
    let mut board = darkon_board();
    board.set_player_hp("daichiiii", 1_000, 2_000);
    board.apply(&at(
        1.0,
        Event::AuraOn {
            target: Target::Player("Daichiiii".into()),
            name: "Hymn of Light".into(),
            duration: Some(15.0),
            from_monster: false,
        },
    ));
    board.apply(&at(
        2.0,
        Event::Taunt {
            by: "Daichiiii".into(),
        },
    ));
    board.tick(3.0);
    let view = board.view();
    assert_eq!(view.party.len(), 1);
    let row = &view.party[0];
    assert_eq!(row.name, "Daichiiii");
    assert_eq!(row.hp_text, "50%");
    assert_eq!(row.auras.len(), 1);
    assert!(row.taunter);
    assert_eq!(row.focus_left, Some(5));
    board.apply(&at(
        4.0,
        Event::AuraOff {
            target: Target::Player("daichiiii".into()),
            name: "Hymn of Light".into(),
        },
    ));
    assert!(board.view().party[0].auras.is_empty());
}

#[test]
fn the_card_and_the_boss_own_auras_beat_the_party_debuffs() {
    let mut board = darkon_board();
    let on = |t: f64, name: &str, from_monster| {
        at(
            t,
            Event::AuraOn {
                target: Target::Boss,
                name: name.into(),
                duration: Some(30.0),
                from_monster,
            },
        )
    };
    // A 7-player room: six party debuffs land after the boss's own buff.
    board.apply(&on(1.0, "Evasive Maneuvers", true));
    for (i, name) in ["Burn", "Weaken", "Expose", "Shred", "Daze", "Sunder"]
        .iter()
        .enumerate()
    {
        board.apply(&on(2.0 + i as f64, name, false));
    }
    board.apply(&on(9.0, "The Cycle's End", false));
    let names: Vec<String> = board
        .view()
        .boss_auras
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(
        names,
        [
            "The Cycle's End",
            "Evasive Maneuvers",
            "Sunder",
            "Daze",
            "Shred"
        ]
    );
}

#[test]
fn a_four_second_focus_counts_down_four_seconds() {
    // King's Echo and Chaos Avenger taunts carry "dur":4, the scroll "dur":6.
    let mut board = darkon_board();
    let focus = |t: f64, dur: f64| {
        at(
            t,
            Event::AuraOn {
                target: Target::Boss,
                name: "Focus".into(),
                duration: Some(dur),
                from_monster: false,
            },
        )
    };
    board.apply(&focus(10.8, 4.0));
    board.apply(&at(10.8, Event::Taunt { by: "a".into() }));
    board.tick(12.8);
    let t = board.view().taunt.unwrap();
    assert!((t.left - 2.0).abs() < 1e-9);
    assert!((t.fraction - 0.5).abs() < 1e-6);
    board.tick(14.9);
    assert!(!board.view().taunt.unwrap().holding);

    board.apply(&focus(20.0, 6.0));
    board.apply(&at(20.0, Event::Taunt { by: "b".into() }));
    board.tick(25.0);
    assert!((board.view().taunt.unwrap().left - 1.0).abs() < 1e-9);
}

#[test]
fn your_bars_follow_the_player_the_parser_says_is_you() {
    let mut board = darkon_board();
    assert_eq!(board.view().me, None);
    board.set_player_hp("daichiiii", 2_000, 2_945);
    board.set_player_mana("daichiiii", Some((40, 100)), Some((100, 100)));
    board.set_me("Daichiiii");
    let me = board.view().me.unwrap();
    assert_eq!(me.name, "Daichiiii");
    assert_eq!(me.hp.unwrap().now, 2_000);
    assert!((me.mp.unwrap().fraction - 0.4).abs() < 1e-6);
    assert_eq!(me.sp.unwrap().max, 100);
    // Still one party row for you.
    assert_eq!(board.view().party.len(), 1);
}

fn player_aura(t: f64, name: &str, duration: Option<f64>, from_monster: bool) -> TimedEvent {
    at(
        t,
        Event::AuraOn {
            target: Target::Player("player1".into()),
            name: name.into(),
            duration,
            from_monster,
        },
    )
}

#[test]
fn party_auras_put_watched_and_harmful_ones_before_buffs() {
    let mut board = darkon_board().with_watch(vec![
        vec!["Elegy of Madness".into()],
        vec!["Seed Planted".into()],
        vec!["Dirge of Astravia".into()],
    ]);
    board.apply(&player_aura(1.0, "Stinging", Some(10.0), true));
    board.apply(&player_aura(2.0, "Elegy of Madness", Some(8.0), true));
    board.apply(&player_aura(3.0, "Stance", None, false));
    board.apply(&player_aura(4.0, "Empowerment", Some(15.0), false));
    board.apply(&player_aura(5.0, "Clarity", Some(15.0), false));
    let names: Vec<String> = board.view().party[0]
        .auras
        .iter()
        .map(|a| a.name.clone())
        .collect();
    assert_eq!(
        names,
        [
            "Elegy of Madness",
            "Stinging",
            "Clarity",
            "Empowerment",
            "Stance"
        ]
    );
}

#[test]
fn the_watched_auras_follow_darkons_acts() {
    let mut board = darkon_board().with_watch(vec![
        vec!["Elegy of Madness".into(), "Melancholic Melodies".into()],
        vec!["Seed Planted".into()],
        vec!["Dirge of Astravia".into()],
    ]);
    assert_eq!(
        board.view().party_watch,
        ["Elegy of Madness", "Melancholic Melodies"],
        "before the pull, act 1's"
    );
    board.apply(&at(
        40.0,
        Event::BossHp {
            hp: 15_000_000,
            max_hp: 22_222_222,
        },
    ));
    board.apply(&at(40.0, Event::PhaseChanged { phase: 2 }));
    assert_eq!(board.view().party_watch, ["Seed Planted"]);
}

#[test]
fn watch_lists_that_dont_match_the_cards_phases_are_joined() {
    let book = UltraBook::bundled().unwrap();
    let card = book.ultras.iter().find(|u| u.id == "ultragramiel").unwrap();
    let board = FightBoard::new(card).with_watch(vec![
        vec!["Grace Drained".into(), "Death's Door".into()],
        vec![
            "Death's Door".into(),
            "Celestial Ruin".into(),
            "Celestial Reckoning".into(),
        ],
    ]);
    assert_eq!(
        board.view().party_watch,
        ["Grace Drained", "Death's Door", "Celestial Ruin"]
    );
    assert!(darkon_board().view().party_watch.is_empty());
}
