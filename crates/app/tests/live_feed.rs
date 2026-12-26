//! The live module's feed: a made-up log (shaped like `report::render`
//! writes one, with placeholder names and IDs), and a recording filled by
//! hand, played through the parser into the overlay's board.
#![cfg(feature = "live")]

use battlebook_app::fight_overlay::FightFeed;
use battlebook_app::live_feed::{LEAD_IN, LiveSource, ParsedFeed};
use battlebook_core::UltraBook;
use battlebook_core::board::FightBoard;
use battlebook_live::fight::{FightConfig, read_probe_log};
use battlebook_live::recorder;
use battlebook_live::session::{Direction, Message, Session};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

fn ct(o: &str) -> String {
    format!(r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"ct",{o}}}}}}}"#)
}

fn boss_hp(hp: u64) -> String {
    ct(&format!(r#""m":{{"1":{{"intHP":{hp}}}}}"#))
}

fn aura(target: &str, caster: &str, name: &str, dur: u32, stk: Option<u32>) -> String {
    let stk = stk.map(|s| format!(r#","stk":{s}"#)).unwrap_or_default();
    ct(&format!(
        r#""a":[{{"cmd":"aura+","tInf":"{target}","cInf":"{caster}","auras":[{{"nam":"{name}","dur":{dur}{stk}}}]}}]"#
    ))
}

/// A synthetic Darkon log: a minute in town, then the fight.
fn log() -> String {
    let who = r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"who","users":{"272474":{"ID":90000001,"sName":"player1","sClass":"Void Highlord","iLvl":100}}}}}"#;
    let lines = [
        (0.5, "in ", who.to_string()),
        (
            1.0,
            "in ",
            "%xt%uotls%-1%player1%tx:239,ty:327,sp:8,strFrame:Enter%".to_string(),
        ),
        (60.0, "in ", boss_hp(22_222_222)),
        (61.0, "in ", aura("m:1", "p:272474", "Focus", 6, None)),
        (62.0, "in ", aura("m:1", "m:1", "Haste", 30, Some(4))),
        (70.0, "in ", boss_hp(15_000_000)),
        (80.0, "in ", boss_hp(4_000_000)),
    ];
    let mut out = String::from(
        "BattleBook probe log (synthetic)\n\nMessages (seconds since Start; out = to the server, in = from it)\n",
    );
    for (at, dir, text) in lines {
        out.push_str(&format!("{at:>9.3}s  {dir}  {text}\n"));
    }
    out
}

fn darkon_feed() -> (FightBoard, ParsedFeed) {
    let book = UltraBook::bundled().unwrap();
    let darkon = book.ultras.iter().find(|u| u.id == "ultradarkon").unwrap();
    let config = FightConfig::for_card(darkon);
    assert_eq!(config.boss_max_hp, Some(22_222_222));
    assert_eq!(config.phase_starts, [15_555_555, 4_444_444]);
    let lines = read_probe_log(&log());
    assert_eq!(lines.len(), 7);
    let board = FightBoard::new(darkon);
    (board, ParsedFeed::log(lines, book.clone(), Some(darkon)))
}

/// A join message as the server sends it, cut down to the map name.
fn join(map: &str) -> String {
    format!(
        r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"moveToArea","areaName":"{map}-1","strMapName":"{map}"}}}}}}"#
    )
}

fn message(at: f64, text: String) -> Message {
    Message {
        at,
        direction: Direction::In,
        text,
        terminated: true,
    }
}

#[test]
fn the_clock_starts_just_before_the_fight() {
    let (mut board, mut feed) = darkon_feed();
    assert_eq!(feed.length(), 80.0 - (60.0 - LEAD_IN));
    feed.advance(LEAD_IN - 0.5, &mut board);
    assert_eq!(board.view().hp, None, "nothing before the first boss HP");
    feed.advance(LEAD_IN, &mut board);
    let view = board.view();
    assert_eq!(view.hp.unwrap().text, "22,222,222 / 22,222,222 (100%)");
    assert_eq!(view.phase.unwrap().text, "Phase 1: Overture");
}

#[test]
fn taunts_auras_and_phases_reach_the_board() {
    let (mut board, mut feed) = darkon_feed();
    // Probe time 62.5 is fight time 2.5.
    feed.advance(62.5 - 58.0, &mut board);
    let view = board.view();
    // The boss is still at full HP, so the timer hasn't started.
    assert_eq!(view.clock, "0:00");
    assert_eq!(view.taunt.unwrap().text, "Taunt: player1, 5s left");
    // The parser's `stk` count, not the board's own count of one.
    assert_eq!(view.boss_auras[0].text, "Haste x4 30s");

    feed.advance(70.0 - 58.0, &mut board);
    let view = board.view();
    assert_eq!(view.phase.unwrap().text, "Phase 2: Recitative");
    assert!(!view.taunt.unwrap().holding);

    feed.advance(1_000.0, &mut board);
    assert!(feed.finished());
    assert_eq!(board.view().phase.unwrap().text, "Phase 3: Aria");
    // The parser keeps the taunt until its `aura-`; the board counts it down.
    assert!(feed.parser().state().taunt.is_some());
    assert!(!board.view().taunt.unwrap().holding);
}

#[test]
fn joining_an_ultra_picks_its_card() {
    let book = UltraBook::bundled().unwrap();
    let lines = read_probe_log(&format!(
        "Messages (x)\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n",
        1.0,
        join("battleon"),
        5.0,
        join("ultradarkon"),
        6.0,
        boss_hp(15_000_000)
    ));
    assert_eq!(lines.len(), 3);
    let mut board = FightBoard::untitled("");
    let mut feed = ParsedFeed::log(lines, book, None);
    feed.advance(1_000.0, &mut board);
    let view = board.view();
    assert_eq!(view.phase.unwrap().text, "Phase 2: Recitative");
    assert!(
        view.hp
            .unwrap()
            .text
            .starts_with("15,000,000 / 22,222,222 ")
    );
}

#[test]
fn a_map_with_no_card_shows_nothing() {
    let book = UltraBook::bundled().unwrap();
    let lines = read_probe_log(&format!(
        "Messages (x)\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n",
        1.0,
        join("battleon"),
        2.0,
        boss_hp(5_000)
    ));
    let mut board = FightBoard::untitled("");
    let mut feed = ParsedFeed::log(lines, book, None);
    feed.advance(1_000.0, &mut board);
    let view = board.view();
    assert_eq!(view.hp, None);
    assert_eq!(view.phase, None);
}

#[test]
fn a_live_feed_reads_the_recording_as_it_fills_and_clears_on_stop() {
    let book = UltraBook::bundled().unwrap();
    let session = Arc::new(Mutex::new(Session::new(recorder::now(), HashSet::new())));
    let source = LiveSource::default();
    let mut board = FightBoard::untitled("");
    let mut feed = ParsedFeed::live(source.clone(), book);

    feed.advance(0.0, &mut board);
    assert_eq!(board.view().hp, None, "nothing before Start");

    source.set(Some(session.clone()));
    session.lock().unwrap().messages.extend([
        message(0.1, join("ultradarkon")),
        message(0.2, boss_hp(22_222_222)),
    ]);
    feed.advance(0.0, &mut board);
    assert_eq!(board.view().phase.unwrap().text, "Phase 1: Overture");

    session
        .lock()
        .unwrap()
        .messages
        .push(message(0.3, boss_hp(4_000_000)));
    feed.advance(0.0, &mut board);
    assert_eq!(board.view().phase.unwrap().text, "Phase 3: Aria");
    assert!(!feed.finished(), "a live feed waits for more");

    source.set(None);
    feed.advance(0.0, &mut board);
    assert_eq!(board.view().hp, None, "Stop clears the board");
}

#[test]
fn the_party_gets_hp_from_the_parser_and_harmful_auras_from_monsters() {
    let book = UltraBook::bundled().unwrap();
    let who = r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"who","users":{"272474":{"ID":90000001,"sName":"player1","sClass":"Void Highlord","iLvl":100}}}}}"#;
    let uotls = r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"uotls","unm":"player1","o":{"uoName":"player1","ID":90000001,"entID":272474,"intHPMax":2000}}}}"#;
    let lines = read_probe_log(&format!(
        "Messages (x)\n{:>9.3}s  in   {}\n{:>9.3}s  in   {who}\n{:>9.3}s  in   {uotls}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n",
        1.0,
        join("ultradarkon"),
        1.5,
        2.0,
        5.0,
        boss_hp(22_222_222),
        6.0,
        ct(r#""p":{"player1":{"intHP":1500}}"#),
        7.0,
        aura("p:272474", "m:1", "Truth", 7, None),
    ));
    let mut board = FightBoard::untitled("");
    let mut feed = ParsedFeed::log(lines, book, None);
    // The fight starts at probe time 5.0 and the feed 2 s before it, so
    // this is fight time 8: Truth has 6 s left.
    feed.advance(10.0, &mut board);
    let view = board.view();
    let row = view.party.iter().find(|r| r.name == "player1").unwrap();
    assert_eq!(row.hp_text, "75%");
    let truth = row.auras.iter().find(|a| a.name == "Truth").unwrap();
    assert_eq!(truth.kind, battlebook_core::board::AuraKind::Harmful);
}

#[test]
fn a_players_max_hp_from_town_still_counts_in_the_ultras_room() {
    let book = UltraBook::bundled().unwrap();
    let uotls = |max: u64| {
        format!(
            r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"uotls","unm":"player1","o":{{"intHPMax":{max},"intHP":{max}}}}}}}}}"#
        )
    };
    let hp = |hp: u64| ct(&format!(r#""p":{{"player1":{{"intHP":{hp}}}}}"#));
    // The server sends your max HP in town and not again when you join the
    // Ultra, so the first HP seen there is already missing a hit.
    let lines = read_probe_log(&format!(
        "Messages (x)\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n{:>9.3}s  in   {}\n",
        1.0,
        join("battleon"),
        2.0,
        uotls(4000),
        10.0,
        join("ultradarkon"),
        15.0,
        boss_hp(22_222_222),
        16.0,
        hp(3000),
        17.0,
        hp(1000),
        20.0,
        uotls(2000),
    ));
    let mut board = FightBoard::untitled("");
    let mut feed = ParsedFeed::log(lines, book, None);
    // The feed starts 2 s before the first event, the boss HP at 15.0.
    let mut hp_text = |at: f64| {
        feed.advance(at - 13.0, &mut board);
        let view = board.view();
        view.party
            .iter()
            .find(|r| r.name == "player1")
            .map(|r| r.hp_text.clone())
    };
    // Someone only seen in town gets no row until they show up here.
    assert_eq!(hp_text(15.0), None);
    assert_eq!(hp_text(17.0).as_deref(), Some("25%"));
    // A new max, as after a class change, replaces the one from town.
    assert_eq!(hp_text(20.0).as_deref(), Some("50%"));
}
