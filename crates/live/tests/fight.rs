//! The fight-state parser against sample messages.
//!
//! Tests named `documented_*` use message shapes from
//! docs/wiki/Live-capture-plan.md, the samples in `tests/probe.rs`, and a
//! daily run saved with launcher 2.2.0 (rebuilt here with made-up names,
//! IDs and numbers; the log itself isn't in the repo). Tests named
//! `inferred_*` lean on a reading the captures don't settle yet (see the
//! `fight` module docs).

use battlebook_core::timeline::{Event, Target, Timeline};
use battlebook_live::clean::clean;
use battlebook_live::fight::{
    Actor, FightConfig, Hit, HitKind, Parser, TAUNT_AURA, Update, read_probe_log,
};
use battlebook_live::packet::{build_ipv4_frame, linktype};
use battlebook_live::report;
use battlebook_live::session::{Direction, Session};
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};

fn ct(o: &str) -> String {
    format!(r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"ct",{o}}}}}}}"#)
}

fn xt(o: &str) -> String {
    format!(r#"{{"t":"xt","b":{{"r":-1,"o":{o}}}}}"#)
}

fn boss_hp(hp: u64) -> String {
    ct(&format!(r#""m":{{"1":{{"intHP":{hp}}}}}"#))
}

fn feed_in(parser: &mut Parser, at: f64, text: &str) -> Vec<Event> {
    events(parser.feed(at, Direction::In, text))
}

fn events(updates: Vec<Update>) -> Vec<Event> {
    updates
        .into_iter()
        .filter_map(|u| match u {
            Update::Event(e) => Some(e.event),
            Update::Skill(_) | Update::Hit(_) => None,
        })
        .collect()
}

/// The `who` list and the JSON `uotls`, as in the probe tests.
fn learn_party(parser: &mut Parser) {
    parser.feed(
        0.0,
        Direction::In,
        &xt(
            r#"{"cmd":"who","users":{"272474":{"ID":90000001,"sName":"player1","sClass":"Void Highlord","iLvl":100}}}"#,
        ),
    );
    parser.feed(
        0.0,
        Direction::In,
        &xt(
            r#"{"cmd":"uotls","unm":"player2","o":{"uoName":"player2","ID":90000002,"entType":"p","entID":271281}}"#,
        ),
    );
}

fn aura(cmd: &str, target: &str, caster: &str, name: &str, dur: Option<u32>) -> String {
    let aura = match dur {
        Some(d) => format!(r#"{{"nam":"{name}","dur":{d}}}"#),
        None => format!(r#"{{"nam":"{name}"}}"#),
    };
    ct(&format!(
        r#""a":[{{"cmd":"{cmd}","tInf":"{target}","cInf":"{caster}","auras":[{aura}]}}]"#
    ))
}

#[test]
fn documented_boss_hp_and_phases_from_card_thresholds() {
    // A Darkon-like card: 10M HP, phase 2 at 70%, phase 3 at 20%.
    let mut parser = Parser::new(FightConfig {
        boss: None,
        boss_max_hp: Some(10_000_000),
        phase_starts: vec![7_000_000, 2_000_000],
    });
    assert_eq!(
        feed_in(&mut parser, 10.0, &boss_hp(10_000_000)),
        [Event::BossHp {
            hp: 10_000_000,
            max_hp: 10_000_000
        }]
    );
    assert_eq!(parser.state().phase, 1);
    // The same HP again changes nothing.
    assert!(feed_in(&mut parser, 10.5, &boss_hp(10_000_000)).is_empty());
    assert_eq!(
        feed_in(&mut parser, 12.0, &boss_hp(6_900_000)),
        [
            Event::BossHp {
                hp: 6_900_000,
                max_hp: 10_000_000
            },
            Event::PhaseChanged { phase: 2 }
        ]
    );
    // A heal never takes the phase back.
    feed_in(&mut parser, 13.0, &boss_hp(9_000_000));
    assert_eq!(parser.state().phase, 2);
    let late = feed_in(&mut parser, 20.0, &boss_hp(1_500_000));
    assert_eq!(late[1], Event::PhaseChanged { phase: 3 });
    assert_eq!(parser.state().boss_hp, Some(1_500_000));
}

#[test]
fn documented_fight_clock_starts_at_the_first_combat_tick() {
    let mut parser = Parser::new(FightConfig::default());
    // A move in town before the fight only updates the state.
    let before = parser.feed(
        3.0,
        Direction::In,
        "%xt%uotls%-1%player1%tx:239,ty:327,sp:8,strFrame:Enter%",
    );
    assert!(before.is_empty());
    assert_eq!(
        parser.state().players["player1"].position,
        Some((239.0, 327.0))
    );
    feed_in(&mut parser, 100.0, &boss_hp(1_000_000));
    feed_in(&mut parser, 104.5, &boss_hp(900_000));
    let times: Vec<f64> = parser.events().iter().map(|e| e.at).collect();
    assert_eq!(times, [0.0, 4.5]);
    // Without a card, max HP is the most the boss has had.
    assert_eq!(parser.state().boss_max_hp, Some(1_000_000));
}

#[test]
fn documented_moves_during_the_fight_are_events() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(&mut parser, 1.0, &boss_hp(500));
    let moved = feed_in(
        &mut parser,
        2.0,
        "%xt%uotls%-1%player1%tx:239,ty:327,sp:8,strFrame:Enter%",
    );
    assert_eq!(
        moved,
        [Event::Moved {
            player: "player1".into(),
            x: 239.0,
            y: 327.0
        }]
    );
    // A uotls without a position, such as a frame change, is no move.
    assert!(feed_in(&mut parser, 3.0, "%xt%uotls%-1%player1%strFrame:r2%").is_empty());
}

#[test]
fn documented_the_boss_is_the_monster_with_the_most_hp() {
    let mut parser = Parser::new(FightConfig::default());
    let events = feed_in(
        &mut parser,
        0.0,
        &ct(r#""m":{"1":{"intHP":400},"2":{"intHP":7500000},"3":{"intHP":400}}"#),
    );
    assert_eq!(parser.state().boss.as_deref(), Some("2"));
    assert_eq!(
        events[0],
        Event::BossHp {
            hp: 7_500_000,
            max_hp: 7_500_000
        }
    );
    // With more than one, each one's HP also comes under its number.
    assert_eq!(events.len(), 4);
    // A crystal losing HP isn't the boss.
    assert_eq!(
        feed_in(&mut parser, 1.0, &ct(r#""m":{"1":{"intHP":300}}"#)),
        [Event::MonsterHp {
            monster: "1".into(),
            hp: 300
        }]
    );
    assert_eq!(parser.state().monsters["1"], 300);
}

#[test]
fn documented_a_set_boss_wins_over_the_biggest_monster() {
    let mut parser = Parser::new(FightConfig {
        boss: Some("1".into()),
        ..FightConfig::default()
    });
    let events = feed_in(
        &mut parser,
        0.0,
        &ct(r#""m":{"1":{"intHP":400},"2":{"intHP":7500000}}"#),
    );
    assert_eq!(
        events[0],
        Event::BossHp {
            hp: 400,
            max_hp: 400
        }
    );
}

#[test]
fn documented_player_hp_at_zero_is_one_death() {
    let mut parser = Parser::new(FightConfig::default());
    let hp = |n: u32| ct(&format!(r#""p":{{"player1":{{"intHP":{n}}}}}"#));
    assert!(feed_in(&mut parser, 0.0, &hp(3000)).is_empty());
    assert_eq!(
        feed_in(&mut parser, 1.0, &hp(0)),
        [Event::Death {
            player: "player1".into()
        }]
    );
    assert!(feed_in(&mut parser, 2.0, &hp(0)).is_empty());
    assert!(!parser.state().players["player1"].alive);
    // Revived, then dead again.
    feed_in(&mut parser, 3.0, &hp(1500));
    assert_eq!(feed_in(&mut parser, 4.0, &hp(0)).len(), 1);
}

#[test]
fn documented_own_skill_uses_come_from_gar() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(&mut parser, 5.0, &boss_hp(1000));
    let updates = parser.feed(
        6.25,
        Direction::Out,
        "%xt%zm%gar%1%0%a1>p:198090,a1>p:198180%wvz%",
    );
    let [Update::Skill(skill), Update::Event(pressed)] = updates.as_slice() else {
        panic!("expected one skill use: {updates:?}");
    };
    // The class's first skill is on key 2; 1 is the auto attack.
    assert_eq!(pressed.event, Event::Pressed { key: 2 });
    assert_eq!(skill.slot, "a1");
    assert_eq!(skill.targets, ["p:198090", "p:198180"]);
    assert!((skill.at - 1.25).abs() < 1e-9);
}

#[test]
fn documented_unread_commands_are_counted_and_dropped() {
    let mut parser = Parser::new(FightConfig::default());
    for text in [
        "%xt%zm%moveToCell%1%Enter%Spawn%",
        "%xt%zm%moveToCell%1%r2%Left%",
    ] {
        assert!(parser.feed(0.0, Direction::Out, text).is_empty());
    }
    parser.feed(
        0.0,
        Direction::In,
        &xt(r#"{"cmd":"updateQuest","iIndex":3}"#),
    );
    // System messages and broken text are skipped without a count.
    parser.feed(0.0, Direction::In, "<msg t='sys'><body action='x'/></msg>");
    parser.feed(0.0, Direction::In, "{not json");
    let unread = &parser.state().unread;
    assert_eq!(unread.get("moveToCell"), Some(&2));
    assert_eq!(unread.get("updateQuest"), Some(&1));
    assert_eq!(unread.len(), 2);
    assert!(parser.events().is_empty());
}

#[test]
fn the_last_unread_command_is_named_until_the_next_message() {
    let mut parser = Parser::new(FightConfig::default());
    parser.feed(0.0, Direction::Out, "%xt%zm%moveToCell%1%Enter%Spawn%");
    assert_eq!(parser.last_unread(), Some("moveToCell"));
    parser.feed(0.0, Direction::In, "%xt%uotls%-1%player1%tx:1,ty:2%");
    assert_eq!(parser.last_unread(), None);
}

#[test]
fn documented_joining_a_map_names_it() {
    // Cut down from a `moveToArea` in the Dec 17 run (made-up IDs).
    let mut parser = Parser::new(FightConfig::default());
    parser.feed(
        0.0,
        Direction::In,
        &xt(r#"{"cmd":"moveToArea","areaId":741644,"areaName":"ultranulgath-1","strMapName":"ultranulgath"}"#),
    );
    assert_eq!(parser.state().map.as_deref(), Some("ultranulgath"));
    assert_eq!(parser.last_unread(), None);
}

#[test]
fn documented_an_aura_entry_with_no_aura_command_changes_nothing() {
    // The entry shape from the probe tests: target and caster only.
    let mut parser = Parser::new(FightConfig::default());
    let events = feed_in(
        &mut parser,
        0.0,
        &ct(r#""a":[{"tInf":"p:271281","cInf":"m:1"}]"#),
    );
    assert!(events.is_empty());
    assert!(parser.state().player_auras.is_empty());
}

#[test]
fn documented_focus_on_the_boss_is_a_taunt_by_its_caster() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 10.0, &boss_hp(1_000_000));
    let on = feed_in(
        &mut parser,
        11.0,
        &aura("aura+", "m:1", "p:271281", TAUNT_AURA, Some(6)),
    );
    assert_eq!(
        on,
        [
            Event::AuraOn {
                target: Target::Boss,
                name: TAUNT_AURA.into(),
                duration: Some(6.0),
                from_monster: false
            },
            Event::Taunt {
                by: "player2".into()
            }
        ]
    );
    let taunt = parser.state().taunt.clone().expect("a taunt is up");
    assert_eq!(taunt.by, "player2");
    assert!((taunt.at - 1.0).abs() < 1e-9);
    let off = feed_in(
        &mut parser,
        17.0,
        &aura("aura-", "m:1", "p:271281", TAUNT_AURA, None),
    );
    assert_eq!(
        off,
        [Event::AuraOff {
            target: Target::Boss,
            name: TAUNT_AURA.into()
        }]
    );
    assert!(parser.state().taunt.is_none());
    // Any player's Focus counts, known name or not: there's no class list.
    let other = feed_in(
        &mut parser,
        20.0,
        &aura("aura+", "m:1", "p:999", TAUNT_AURA, Some(6)),
    );
    assert_eq!(other.last(), Some(&Event::Taunt { by: "p:999".into() }));
}

#[test]
fn inferred_player_auras_stack_and_end() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    let truth = || aura("aura+", "p:272474", "m:1", "Truth", Some(18));
    feed_in(&mut parser, 0.0, &truth());
    feed_in(&mut parser, 2.0, &truth());
    let state = &parser.state().player_auras["player1"]["Truth"];
    assert_eq!(state.stacks, 2);
    assert_eq!(state.duration, Some(18.0));
    let off = feed_in(
        &mut parser,
        20.0,
        &aura("aura-", "p:272474", "m:1", "Truth", None),
    );
    assert_eq!(
        off,
        [Event::AuraOff {
            target: Target::Player("player1".into()),
            name: "Truth".into()
        }]
    );
    // Removing an aura that isn't on is not an event.
    assert!(
        feed_in(
            &mut parser,
            21.0,
            &aura("aura-", "p:272474", "m:1", "Truth", None)
        )
        .is_empty()
    );
}

#[test]
fn inferred_one_aura_object_and_unknown_players() {
    let mut parser = Parser::new(FightConfig::default());
    let events = feed_in(
        &mut parser,
        0.0,
        &ct(r#""a":[{"cmd":"aura+","tInf":"p:999","cInf":"m:1","aura":{"nam":"Stun","dur":"6"}}]"#),
    );
    assert_eq!(
        events,
        [Event::AuraOn {
            target: Target::Player("p:999".into()),
            name: "Stun".into(),
            duration: Some(6.0),
            from_monster: true
        }]
    );
    // Once the name turns up, the player's auras move over to it.
    parser.feed(1.0, Direction::In, "%xt%exitArea%-1%999%player3%");
    assert!(parser.state().player_auras.contains_key("player3"));
    assert!(!parser.state().player_auras.contains_key("p:999"));
    // An entry with no aura name is counted.
    feed_in(
        &mut parser,
        2.0,
        &ct(r#""a":[{"cmd":"aura+","tInf":"p:999","cInf":"m:1"}]"#),
    );
    assert_eq!(parser.state().unnamed_auras, 1);
}

#[test]
fn inferred_auras_on_adds_are_not_boss_auras() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(
        &mut parser,
        0.0,
        &ct(r#""m":{"1":{"intHP":7500000},"2":{"intHP":400}}"#),
    );
    let events = feed_in(
        &mut parser,
        1.0,
        &aura("aura+", "m:2", "p:1", "Reflect", Some(5)),
    );
    assert!(events.is_empty());
    assert!(parser.state().boss_auras.is_empty());
}

#[test]
fn documented_a_wipe_resets_hp_phases_and_boss_auras() {
    let mut parser = Parser::new(FightConfig {
        boss: None,
        boss_max_hp: Some(10_000_000),
        phase_starts: vec![7_000_000],
    });
    feed_in(&mut parser, 0.0, &boss_hp(10_000_000));
    feed_in(&mut parser, 5.0, &boss_hp(6_000_000));
    feed_in(
        &mut parser,
        6.0,
        &aura("aura+", "m:1", "m:1", "Elegy", Some(8)),
    );
    let reset = feed_in(
        &mut parser,
        30.0,
        &xt(r#"{"cmd":"mtls","id":1,"o":{"intHP":10000000,"intState":1}}"#),
    );
    assert_eq!(
        reset,
        [
            Event::MonsterReset {
                monster: "1".into()
            },
            Event::AuraOff {
                target: Target::Boss,
                name: "Elegy".into()
            },
            Event::BossHp {
                hp: 10_000_000,
                max_hp: 10_000_000
            },
            Event::PhaseChanged { phase: 1 }
        ]
    );
    assert_eq!(parser.state().phase, 1);
}

#[test]
fn documented_hp_alone_in_mtls_is_a_change_mid_fight() {
    let mut parser = Parser::new(FightConfig {
        boss: None,
        boss_max_hp: Some(22_222_222),
        phase_starts: vec![15_555_555, 4_444_444],
    });
    feed_in(&mut parser, 0.0, &boss_hp(22_222_222));
    feed_in(&mut parser, 50.0, &boss_hp(4_300_000));
    assert_eq!(parser.state().phase, 3);
    feed_in(
        &mut parser,
        50.5,
        &aura("aura+", "m:1", "m:1", "Elegy", Some(8)),
    );
    // Darkon's second bar: the fight goes on in the same phase.
    let events = feed_in(
        &mut parser,
        51.0,
        &xt(r#"{"cmd":"mtls","id":1,"o":{"intHP":19999999}}"#),
    );
    assert_eq!(
        events,
        [Event::BossHp {
            hp: 19_999_999,
            max_hp: 22_222_222
        }]
    );
    assert_eq!(parser.state().phase, 3);
    assert!(parser.state().boss_auras.contains_key("Elegy"));
}

#[test]
fn documented_a_monsters_move_is_one_event_for_all_it_hits() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    let events = feed_in(
        &mut parser,
        2.0,
        &ct(concat!(
            r#""anims":[{"animStr":"Attack2","cInf":"m:1","tInf":"p:271281","msg":"Behold!"},"#,
            r#"{"animStr":"Attack2","cInf":"m:1","tInf":"p:271340","msg":"Behold!"},"#,
            r#"{"animStr":"Fall","cInf":"p:271281","tInf":"m:1"}]"#
        )),
    );
    let [Event::Action { monster, anim, on }, rest @ ..] = events.as_slice() else {
        panic!("expected a move first: {events:?}");
    };
    assert_eq!((monster.as_str(), anim.as_str()), ("1", "Attack2"));
    assert_eq!(on.len(), 2);
    // The line comes once, whoever it was sent with.
    let lines = rest
        .iter()
        .filter(|e| matches!(e, Event::Line { text } if text == "Behold!"))
        .count();
    assert_eq!(lines, 1);
}

#[test]
fn documented_classes_come_from_user_data_and_class_changes() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    let change = |class: &str| {
        xt(&format!(
            r#"{{"cmd":"updateClass","uid":271281,"sClassName":"{class}"}}"#
        ))
    };
    // Before the fight it's known but isn't an event yet.
    assert!(feed_in(&mut parser, 0.0, &change("Legion Revenant")).is_empty());
    feed_in(&mut parser, 1.0, &boss_hp(1000));
    let events = feed_in(&mut parser, 2.0, &change("Lord of Order"));
    let [Event::Class { player, class }] = events.as_slice() else {
        panic!("expected a class change: {events:?}");
    };
    assert_eq!(class, "Lord of Order");
    assert_eq!(parser.state().classes[player], "Lord of Order");
    // It goes with the player to the next map.
    let next = parser.for_next_map(FightConfig::default());
    assert_eq!(next.state().classes[player], "Lord of Order");
}

#[test]
fn documented_a_taunt_on_another_monster_and_the_rooms_zone() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(
        &mut parser,
        0.0,
        &ct(r#""m":{"1":{"intHP":7500000},"2":{"intHP":400}}"#),
    );
    let events = feed_in(
        &mut parser,
        1.0,
        &aura("aura+", "m:2", "p:271281", "Focus", Some(6)),
    );
    let [
        Event::MonsterTaunt {
            monster, duration, ..
        },
    ] = events.as_slice()
    else {
        panic!("expected a taunt on monster 2: {events:?}");
    };
    assert_eq!(monster, "2");
    assert_eq!(*duration, Some(6.0));
    let zone = |z: &str| xt(&format!(r#"{{"cmd":"event","args":{{"zoneSet":"{z}"}}}}"#));
    assert_eq!(
        feed_in(&mut parser, 2.0, &zone("A")),
        [Event::Zone { zone: "A".into() }]
    );
    assert_eq!(
        feed_in(&mut parser, 5.0, &zone("")),
        [Event::Zone {
            zone: String::new()
        }]
    );
}

#[test]
fn documented_player_death_names_the_dead_by_character_id() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    // Killed by monster 1: `did` is the `who` list's `ID`, `monPad` the
    // monster. `userID` matches no player and is ignored.
    let died = feed_in(
        &mut parser,
        3.0,
        &xt(r#"{"cmd":"playerDeath","userID":50000001,"did":90000001,"monPad":1,"entType":"m"}"#),
    );
    assert_eq!(
        died,
        [Event::Death {
            player: "player1".into()
        }]
    );
    // HP 0 for the same death right after doesn't count again.
    assert!(feed_in(&mut parser, 3.1, &ct(r#""p":{"player1":{"intHP":0}}"#)).is_empty());
    // Back up, then killed by a player (`kid`): a second death.
    feed_in(&mut parser, 20.0, &ct(r#""p":{"player1":{"intHP":3000}}"#));
    let again = feed_in(
        &mut parser,
        30.0,
        &xt(
            r#"{"cmd":"playerDeath","userID":50000002,"kid":90000001,"did":90000001,"monPad":50000002,"entType":"p"}"#,
        ),
    );
    assert_eq!(again.len(), 1);
    // Someone not in the `who` list yet waits for an HP 0 to name them,
    // then shows by character ID.
    let unknown = feed_in(
        &mut parser,
        31.0,
        &xt(r#"{"cmd":"playerDeath","userID":1,"did":42,"monPad":1,"entType":"m"}"#),
    );
    assert!(unknown.is_empty());
    assert_eq!(
        feed_in(&mut parser, 33.5, &boss_hp(900_000))
            .into_iter()
            .filter(|e| matches!(e, Event::Death { .. }))
            .collect::<Vec<_>>(),
        [Event::Death {
            player: "id:42".into()
        }]
    );
}

#[test]
fn inferred_a_player_who_joins_late_is_named_from_uotls() {
    // Recorded session: player56 joined after the `who` list, came with
    // `ID` and `intHPMax` in a `uotls`, and died 14 s later.
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    feed_in(
        &mut parser,
        1.0,
        &xt(
            r#"{"cmd":"uotls","unm":"player56","o":{"uoName":"player56","ID":90000056,"entType":"p","entID":386090,"intHP":2300,"intHPMax":2300}}"#,
        ),
    );
    assert_eq!(parser.state().players["player56"].max_hp, Some(2300));
    let died = feed_in(
        &mut parser,
        15.0,
        &xt(r#"{"cmd":"playerDeath","userID":99000056,"did":90000056,"monPad":1,"entType":"m"}"#),
    );
    assert_eq!(
        died,
        [Event::Death {
            player: "player56".into()
        }]
    );
}

#[test]
fn documented_aura_stacks_trailing_spaces_and_standalone_removal() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    // `stk` gives the stacks; a refresh at a new count sets it.
    let first = ct(
        r#""a":[{"cmd":"aura+","tInf":"p:272474","cInf":"p:272474","auras":[{"nam":"Arcane Flux","dur":6,"t":"s","stk":2,"isNew":true}]}]"#,
    );
    let later = ct(
        r#""a":[{"cmd":"aura+","tInf":"p:272474","cInf":"p:272474","auras":[{"nam":"Arcane Flux","dur":6,"t":"s","stk":5}]}]"#,
    );
    feed_in(&mut parser, 1.0, &first);
    feed_in(&mut parser, 2.0, &later);
    assert_eq!(
        parser.state().player_auras["player1"]["Arcane Flux"].stacks,
        5
    );
    // A monster's own buff comes as `aura++`, with a trailing space in its
    // name, and leaves as `aura--`.
    let on = feed_in(
        &mut parser,
        3.0,
        &ct(
            r#""a":[{"cmd":"aura++","tInf":"m:1","cInf":"m:1","auras":[{"nam":"Evasive Maneuvers ","dur":30,"t":"s","val":1,"isNew":true}]}]"#,
        ),
    );
    assert_eq!(
        on,
        [Event::AuraOn {
            target: Target::Boss,
            name: "Evasive Maneuvers".into(),
            duration: Some(30.0),
            from_monster: true
        }]
    );
    let off = feed_in(
        &mut parser,
        4.0,
        &ct(r#""a":[{"cmd":"aura--","tInf":"m:1","aura":{"nam":"Evasive Maneuvers "}}]"#),
    );
    assert_eq!(off.len(), 1);
    // A standalone `aura-` message has the entry's shape with a list.
    let gone = feed_in(
        &mut parser,
        5.0,
        &xt(r#"{"cmd":"aura-","tInf":"p:272474","auras":[{"nam":"Arcane Flux"}]}"#),
    );
    assert_eq!(
        gone,
        [Event::AuraOff {
            target: Target::Player("player1".into()),
            name: "Arcane Flux".into()
        }]
    );
    // Passive auras on equip and the standalone skill result are known,
    // not unread.
    parser.feed(
        6.0,
        Direction::In,
        &xt(r#"{"cmd":"aura+p","tInf":"p:272474","auras":[{"nam":"Dragonhide","e":[{"id":1,"typ":"+","sta":"cmi","val":-0.2}]}]}"#),
    );
    parser.feed(
        6.0,
        Direction::In,
        &xt(r#"{"cmd":"sars","cInf":"p:272474","a":[],"actID":9,"iRes":0}"#),
    );
    assert!(parser.state().unread.is_empty());
    assert!(!parser.state().player_auras["player1"].contains_key("Dragonhide"));
}

fn hits(updates: Vec<Update>) -> Vec<Hit> {
    updates
        .into_iter()
        .filter_map(|u| match u {
            Update::Hit(h) => Some(h),
            _ => None,
        })
        .collect()
}

#[test]
fn documented_hits_crits_and_misses() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    // The player's own results, with the skill slot.
    let own = hits(parser.feed(
        1.0,
        Direction::In,
        &ct(
            r#""m":{"1":{"intHP":990000}},"sarsa":[{"cInf":"p:272474","a":[{"type":"crit","hp":8000,"actRef":"aa","tInf":"m:1"},{"type":"hit","hp":2000,"actRef":"aa","tInf":"m:1"}],"actID":1,"iRes":1}]"#,
        ),
    ));
    assert_eq!(own.len(), 2);
    assert_eq!(own[0].by, Actor::Player("player1".into()));
    assert_eq!(own[0].target, Actor::Monster("1".into()));
    assert_eq!(own[0].kind, HitKind::Crit);
    assert_eq!(own[0].amount, 8000);
    assert_eq!(own[0].skill.as_deref(), Some("aa"));
    // A potion on yourself: `none`, no damage.
    let potion = hits(parser.feed(
        2.0,
        Direction::In,
        &ct(
            r#""sarsa":[{"cInf":"p:272474","a":[{"type":"none","hp":0,"actRef":"i1","tInf":"p:272474"}],"actID":2,"iRes":1}]"#,
        ),
    ));
    assert_eq!(potion[0].kind, HitKind::NoDamage);
    // A skill that failed sends no results.
    assert!(
        hits(parser.feed(
            2.5,
            Direction::In,
            &ct(r#""sarsa":[{"cInf":"p:272474","a":[],"actID":3,"iRes":0}]"#),
        ))
        .is_empty()
    );
    // Everyone else's: the boss hits a player, a player dodges.
    let others = hits(parser.feed(
        3.0,
        Direction::In,
        &ct(
            r#""sara":[{"iRes":1,"actionResult":{"type":"hit","hp":1100,"cInf":"m:1","tInf":"p:271281"}},{"iRes":1,"actionResult":{"type":"dodge","hp":0,"cInf":"m:1","tInf":"p:272474"}}]"#,
        ),
    ));
    assert_eq!(others[0].by, Actor::Monster("1".into()));
    assert_eq!(others[0].target, Actor::Player("player2".into()));
    assert_eq!(others[1].kind, HitKind::Dodge);
    assert_eq!(parser.state().boss_damage["player1"], 10_000);
}

#[test]
fn inferred_a_result_with_typ_d_is_a_tick() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    let ticks = hits(parser.feed(
        1.0,
        Direction::In,
        &ct(
            r#""sara":[{"iRes":1,"actionResult":{"tInf":"m:1","cInf":"p:271281","typ":"d","hp":1800}},{"iRes":1,"actionResult":{"tInf":"p:271281","cInf":"p:271281","typ":"d","hp":-400}}]"#,
        ),
    ));
    assert_eq!(ticks[0].kind, HitKind::Tick);
    assert_eq!(ticks[1].amount, -400);
    // Heals don't count as boss damage.
    assert_eq!(parser.state().boss_damage["player2"], 1800);
}

#[test]
fn documented_zones_boss_lines_and_animations() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    parser.feed(
        1.0,
        Direction::In,
        &xt(r#"{"cmd":"event","args":{"zoneSet":"A"}}"#),
    );
    assert_eq!(parser.state().zone.as_deref(), Some("A"));
    parser.feed(
        5.0,
        Direction::In,
        &xt(r#"{"cmd":"event","args":{"zoneSet":""}}"#),
    );
    assert_eq!(parser.state().zone, None);
    parser.feed(
        6.0,
        Direction::In,
        &xt(r#"{"cmd":"umsg","s":"Queen Iona is protected from massive damage!"}"#),
    );
    let line = parser.state().boss_line.clone().expect("a boss line");
    assert_eq!(line.text, "Queen Iona is protected from massive damage!");
    assert!((line.at - 6.0).abs() < 1e-9);
    feed_in(
        &mut parser,
        7.0,
        &ct(r#""anims":[{"cInf":"m:1","tInf":"p:1","animStr":"Attack1"}]"#),
    );
    assert_eq!(
        parser.state().boss_anim.as_ref().map(|a| a.text.as_str()),
        Some("Attack1")
    );
    // A monster's line can also come in `anims[].msg`.
    feed_in(
        &mut parser,
        8.0,
        &ct(
            r#""anims":[{"cInf":"m:1","tInf":"m:1","animStr":"Buff","strFrame":"Enter","fx":"m","msg":"The boss is resisting magical damage!"}]"#,
        ),
    );
    assert_eq!(
        parser.state().boss_line.as_ref().map(|l| l.text.as_str()),
        Some("The boss is resisting magical damage!")
    );
}

#[test]
fn the_events_make_a_valid_timeline_file() {
    let mut parser = Parser::new(FightConfig {
        boss: None,
        boss_max_hp: Some(1_000_000),
        phase_starts: vec![500_000],
    });
    learn_party(&mut parser);
    feed_in(&mut parser, 50.0, &boss_hp(1_000_000));
    feed_in(
        &mut parser,
        51.0,
        &aura("aura+", "m:1", "p:271281", TAUNT_AURA, Some(6)),
    );
    feed_in(&mut parser, 53.0, &boss_hp(400_000));
    // A message from before the fight's last event can't move time back.
    feed_in(&mut parser, 52.0, &ct(r#""p":{"player1":{"intHP":0}}"#));
    let timeline = parser.timeline("queeniona");
    let read = Timeline::from_jsonl(&timeline.to_jsonl()).expect("reads back");
    assert_eq!(read, timeline);
    let names: Vec<_> = timeline
        .anonymized()
        .events
        .into_iter()
        .filter_map(|e| match e.event {
            Event::Taunt { by } => Some(by),
            Event::Death { player } => Some(player),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["player1", "player2"]);
}

const PC: &str = "192.168.1.20:51000";
const GAME: &str = "203.0.113.7:5591";

fn addr(s: &str) -> SocketAddr {
    s.parse().unwrap()
}

#[test]
fn a_saved_probe_log_replays_through_the_parser() {
    let local: HashSet<IpAddr> = [addr(PC).ip()].into_iter().collect();
    let mut session = Session::new(100.0, local);
    let mut out_seq = 10;
    let mut in_seq = 5000;
    let lines = [
        (
            100.5,
            false,
            xt(r#"{"cmd":"who","users":{"272474":{"ID":1,"sName":"TestHero"}}}"#),
        ),
        (101.0, false, boss_hp(1_000_000)),
        (102.0, true, "%xt%zm%gar%1%0%a1>m:1%wvz%".to_string()),
        (102.5, false, ct(r#""p":{"TestHero":{"intHP":0}}"#)),
        (103.0, false, boss_hp(900_000)),
    ];
    for (at, outgoing, text) in &lines {
        let (src, dst, seq) = if *outgoing {
            (PC, GAME, &mut out_seq)
        } else {
            (GAME, PC, &mut in_seq)
        };
        let mut payload = text.as_bytes().to_vec();
        payload.push(0);
        session.add_frame(
            *at,
            linktype::ETHERNET,
            &build_ipv4_frame(addr(src), addr(dst), *seq, 0, &payload),
        );
        *seq += payload.len() as u32;
    }
    session.mark(102.2);
    let cleaned = clean(&session.messages, &["TestHero".to_string()]);
    let log = report::render(&session, &cleaned, "2026-12-15 20:00 UTC");
    assert!(!log.contains("TestHero"), "{log}");

    let read = read_probe_log(&log);
    assert_eq!(read.len(), 5, "{log}");
    assert_eq!(read[2].direction, Direction::Out);

    let mut parser = Parser::new(FightConfig::default());
    let mut skills = 0;
    for line in &read {
        for update in parser.feed(line.at, line.direction, &line.text) {
            if let Update::Skill(_) = update {
                skills += 1;
            }
        }
    }
    assert_eq!(skills, 1);
    let kinds: Vec<_> = parser.events().iter().map(|e| e.event.clone()).collect();
    assert_eq!(
        kinds,
        [
            Event::BossHp {
                hp: 1_000_000,
                max_hp: 1_000_000
            },
            Event::Pressed { key: 2 },
            Event::Death {
                player: "player1".into()
            },
            Event::BossHp {
                hp: 900_000,
                max_hp: 1_000_000
            }
        ]
    );
}

#[test]
fn documented_an_aura_keeps_its_icon_symbols() {
    let mut parser = Parser::new(FightConfig::default());
    learn_party(&mut parser);
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    feed_in(
        &mut parser,
        1.0,
        &ct(
            r#""a":[{"cmd":"aura+","tInf":"m:1","cInf":"p:271281","auras":[{"nam":"Focus","dur":4,"t":"s","icon":"i,i,i,i,i,KingEchoa1"}]}]"#,
        ),
    );
    assert_eq!(
        parser.state().boss_auras["Focus"].icon.as_deref(),
        Some("i,i,i,i,i,KingEchoa1")
    );
    assert_eq!(parser.state().boss_auras["Focus"].duration, Some(4.0));
}

#[test]
fn documented_your_name_comes_from_tfer_and_mana_from_ct() {
    let mut parser = Parser::new(FightConfig::default());
    parser.feed(
        0.0,
        Direction::Out,
        "%xt%zm%cmd%1%tfer%player10%ultradage-34971%",
    );
    assert_eq!(parser.state().me.as_deref(), Some("player10"));
    feed_in(
        &mut parser,
        1.0,
        &ct(r#""p":{"player10":{"intHP":2945,"intMP":60,"intSP":100}}"#),
    );
    let me = &parser.state().players["player10"];
    assert_eq!((me.mp, me.max_mp, me.sp), (Some(60), Some(60), Some(100)));
    feed_in(&mut parser, 2.0, &ct(r#""p":{"player10":{"intMP":100}}"#));
    assert_eq!(parser.state().players["player10"].max_mp, Some(100));
}

/// Two recorded sessions joined Icewing without a `who` list:
/// players already in the room were named only in `moveToArea`'s
/// `uoBranch` and in `initUserDatas`, and taunts showed as `p:<entity ID>`.
#[test]
fn documented_a_room_without_a_who_list_names_players_from_uobranch_and_init_user_datas() {
    let mut parser = Parser::new(FightConfig::default());
    parser.feed(
        0.0,
        Direction::In,
        &xt(
            r#"{"cmd":"moveToArea","strMapName":"icewing","uoBranch":[{"uoName":"player3","entType":"p","entID":418593,"strUsername":"player3","intHP":5660}]}"#,
        ),
    );
    parser.feed(
        0.5,
        Direction::In,
        &xt(
            r#"{"cmd":"initUserDatas","a":[{"uid":419768,"data":{"strUsername":"player4","strClassName":"King's Echo"}}]}"#,
        ),
    );
    feed_in(&mut parser, 1.0, &boss_hp(1_000_000));
    let by = |events: Vec<Event>| {
        events.into_iter().find_map(|e| match e {
            Event::Taunt { by } => Some(by),
            _ => None,
        })
    };
    let first = feed_in(
        &mut parser,
        2.0,
        &aura("aura+", "m:1", "p:418593", TAUNT_AURA, Some(6)),
    );
    assert_eq!(by(first).as_deref(), Some("player3"));
    let second = feed_in(
        &mut parser,
        9.0,
        &aura("aura+", "m:1", "p:419768", TAUNT_AURA, Some(6)),
    );
    assert_eq!(by(second).as_deref(), Some("player4"));
}

/// After a respawn the server sends the player's HP in a `uotls`, and no
/// `ct` until the next hit.
#[test]
fn documented_a_respawned_player_is_alive_from_the_uotls() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    let player_hp = |hp: u64| ct(&format!(r#""p":{{"player2":{{"intHP":{hp}}}}}"#));
    let uotls = |hp: u64| {
        xt(&format!(
            r#"{{"cmd":"uotls","unm":"player2","o":{{"intState":1,"intHP":{hp}}}}}"#
        ))
    };
    let death = [Event::Death {
        player: "player2".into(),
    }];
    feed_in(&mut parser, 1.0, &player_hp(1481));
    assert_eq!(feed_in(&mut parser, 2.0, &player_hp(0)), death);

    assert!(feed_in(&mut parser, 2.1, &uotls(0)).is_empty());
    assert!(!parser.state().players["player2"].alive);

    assert!(feed_in(&mut parser, 12.0, &uotls(3635)).is_empty());
    let player = &parser.state().players["player2"];
    assert!(player.alive);
    assert_eq!(player.hp, Some(3635));

    // Dying to the first hit after that is a second death.
    assert_eq!(feed_in(&mut parser, 20.0, &player_hp(0)), death);
}

#[test]
fn documented_init_user_data_gives_the_character_id_for_player_death() {
    let mut parser = Parser::new(FightConfig::default());
    parser.feed(
        0.0,
        Direction::In,
        &xt(
            r#"{"cmd":"initUserData","uid":420006,"data":{"strUsername":"player6","CharID":90000006}}"#,
        ),
    );
    feed_in(&mut parser, 1.0, &boss_hp(1_000_000));
    let died = feed_in(
        &mut parser,
        5.0,
        &xt(r#"{"cmd":"playerDeath","userID":99000006,"did":90000006,"monPad":1,"entType":"m"}"#),
    );
    assert_eq!(
        died,
        [Event::Death {
            player: "player6".into()
        }]
    );
}

/// In a recorded session a `playerDeath` for a player who was in the room
/// before you came with a character ID nothing named, and the `ct` with
/// their HP 0 came in the same batch. That was one death counted twice,
/// once as `id:<character ID>`.
#[test]
fn documented_an_unknown_character_id_is_named_by_the_hp_0_that_follows() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    let player_hp = |hp: u64| ct(&format!(r#""p":{{"player5":{{"intHP":{hp}}}}}"#));
    feed_in(&mut parser, 0.5, &player_hp(2075));
    let death =
        xt(r#"{"cmd":"playerDeath","userID":99000005,"did":90000005,"monPad":1,"entType":"m"}"#);
    let mut seen = feed_in(&mut parser, 13.8, &death);
    seen.extend(feed_in(&mut parser, 13.8, &player_hp(0)));
    assert_eq!(
        seen,
        [Event::Death {
            player: "player5".into()
        }]
    );
    // Back up, then dead again: now the ID alone names them.
    feed_in(&mut parser, 30.0, &player_hp(2075));
    let again = feed_in(&mut parser, 74.9, &death);
    assert_eq!(
        again,
        [Event::Death {
            player: "player5".into()
        }]
    );
}

#[test]
fn documented_an_unknown_death_no_hp_0_claims_shows_its_character_id() {
    let mut parser = Parser::new(FightConfig::default());
    feed_in(&mut parser, 0.0, &boss_hp(1_000_000));
    let death = xt(r#"{"cmd":"playerDeath","userID":1,"did":555,"monPad":1,"entType":"m"}"#);
    assert!(feed_in(&mut parser, 5.0, &death).is_empty());
    let later = feed_in(&mut parser, 8.0, &boss_hp(900_000));
    assert!(later.contains(&Event::Death {
        player: "id:555".into()
    }));
}
