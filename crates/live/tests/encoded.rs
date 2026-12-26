//! Large messages that arrive as one base64 run of compressed data.
//!
//! Every sample here is made up. Real runs from a daily-run log were only
//! kept as lengths, so the compressed format is inferred (see the
//! `encoded` module docs); these tests cover each format it tries.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use battlebook_live::clean::clean;
use battlebook_live::encoded::{header, looks_encoded, open, unwrap};
use battlebook_live::fight::{FightConfig, Parser, Update};
use battlebook_live::session::{Direction, Message};
use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use std::io::Write;

/// A combat update past 512 bytes, with made-up names and numbers.
fn big_ct() -> String {
    let anims: Vec<String> = (0..8)
        .map(|i| {
            format!(
                r#"{{"cInf":"m:1","tInf":"p:27100{i}","animStr":"Attack1,Attack2","strFrame":"Enter","fx":"m"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"ct","m":{{"1":{{"intHP":1200000}}}},"p":{{"Mossy Lantern":{{"intHP":1800}},"Quiet Farmer":{{"intHP":950}}}},"anims":[{}]}}}}}}"#,
        anims.join(",")
    )
}

fn zlib(text: &str) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    e.write_all(text.as_bytes()).unwrap();
    e.finish().unwrap()
}

fn gzip(text: &str) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), Compression::default());
    e.write_all(text.as_bytes()).unwrap();
    e.finish().unwrap()
}

fn deflate(text: &str) -> Vec<u8> {
    let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
    e.write_all(text.as_bytes()).unwrap();
    e.finish().unwrap()
}

fn incoming(text: &str) -> Message {
    Message {
        at: 1.0,
        direction: Direction::In,
        text: text.to_string(),
        terminated: true,
    }
}

#[test]
fn zlib_gzip_and_raw_deflate_all_open() {
    let message = big_ct();
    assert!(message.len() > 512);
    for bytes in [zlib(&message), gzip(&message), deflate(&message)] {
        assert_eq!(unwrap(&STANDARD.encode(&bytes)).as_deref(), Some(&*message));
        // Runs with no trailing = open too, as in the daily-run log.
        assert_eq!(
            unwrap(&STANDARD_NO_PAD.encode(&bytes)).as_deref(),
            Some(&*message)
        );
    }
}

#[test]
fn plain_text_in_base64_opens() {
    let message = "%xt%zm%getQuests%576538%7890%9091%";
    assert_eq!(unwrap(&STANDARD.encode(message)).as_deref(), Some(message));
}

#[test]
fn tokens_and_keys_never_open() {
    for token in [
        "Zx81kQ0pLm3vR7tY2wB9nC4d",
        "c2Vzc2lvbi1rZXktbm90LWdhbWUtZGF0YQ==",
        "eJyrVkrLz1eyUkpKLFKqBQAdegQ0+aB/c3Rv=",
        "0f8c2e4b6a1d3c5e7f9a0b1c2d3e4f5a6b7c8d9e",
    ] {
        assert_eq!(unwrap(token), None, "{token}");
    }
    // Words, short runs and messages with other characters aren't runs.
    assert!(!looks_encoded("eJyrVkrLz1ey"));
    assert!(!looks_encoded("%xt%zm%gar%1%0%aa>m:1%wvz%"));
    assert!(!looks_encoded("eJyrVkrLz1eyUkpKLFKqBQAdegQ0 eJyr"));
}

#[test]
fn compressed_data_that_isnt_a_game_message_stays_closed() {
    let run = STANDARD.encode(zlib("account notes, not a game message"));
    assert_eq!(unwrap(&run), None);
    assert_eq!(header(&run).as_deref(), Some("78 9c"));
}

#[test]
fn a_huge_inflated_message_is_refused() {
    // Five megabytes of spaces compress to a few kilobytes.
    let bomb = format!(
        "{{\"cmd\":\"ct\",\"x\":\"{}\"}}",
        " ".repeat(5 * 1024 * 1024)
    );
    assert_eq!(unwrap(&STANDARD.encode(zlib(&bomb))), None);
}

#[test]
fn the_scrubber_opens_compressed_messages_and_cleans_them() {
    let run = STANDARD.encode(zlib(&big_ct()));
    let cleaned = clean(
        &[
            incoming(&run),
            incoming(r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"stu","sta":{"$cao":1.9}}}}"#),
        ],
        &[],
    );
    assert_eq!(cleaned.decoded, 1);
    let all: Vec<&str> = cleaned.messages.iter().map(|m| m.text.as_str()).collect();
    let all = all.join("\n");
    assert!(!all.contains("hidden message"), "{all}");
    assert!(!all.contains("Mossy Lantern"), "{all}");
    assert!(!all.contains("Quiet Farmer"), "{all}");
    assert!(all.contains(r#""cmd":"ct""#), "{all}");
    assert!(all.contains(r#""intHP":1200000"#), "{all}");
    assert!(all.contains("Attack1,Attack2"), "{all}");
    assert!(all.contains("p:271007"), "{all}");
}

#[test]
fn a_compressed_login_is_still_dropped() {
    let login =
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"loginResponse","sToken":"made-up-token-value"}}}"#;
    let cleaned = clean(&[incoming(&STANDARD.encode(zlib(login)))], &[]);
    assert_eq!(cleaned.decoded, 1);
    assert!(cleaned.messages.is_empty());
    assert_eq!(cleaned.dropped.get("login"), Some(&1));
}

#[test]
fn a_run_that_wont_open_shows_its_format_bytes() {
    let run = STANDARD.encode(zlib("account notes, not a game message"));
    let cleaned = clean(&[incoming(&run)], &[]);
    assert_eq!(cleaned.decoded, 0);
    let text = &cleaned.messages[0].text;
    assert!(!text.contains(&run), "{text}");
    assert!(text.starts_with("[hidden message: "), "{text}");
    assert!(text.ends_with("; starts 78 9c as base64]"), "{text}");
}

#[test]
fn the_fight_parser_reads_a_compressed_combat_update() {
    let plain = big_ct();
    let run = STANDARD.encode(zlib(&plain));
    let mut a = Parser::new(FightConfig::default());
    let mut b = Parser::new(FightConfig::default());
    let from_plain: Vec<Update> = a.feed(1.0, Direction::In, &plain);
    let from_run: Vec<Update> = b.feed(1.0, Direction::In, &run);
    assert_eq!(format!("{from_plain:?}"), format!("{from_run:?}"));
    assert_eq!(a.state(), b.state());
    assert_eq!(b.state().boss_hp, Some(1_200_000));
}

/// A player load with made-up gear and account details.
const PLAYER_LOAD: &str = r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"initUserDatas","a":[{"uid":271007,"strFrame":"Enter","data":{"strUsername":"Mossy Lantern","strEmail":"mossy@example.com","dLastLogin":"2026-12-15T10:00:00","strNote":"backup is mossy.alt@mail.example.org","eqp":{"Weapon":{"sFile":"items/swords/MadeUpBlade.swf","ItemID":90001},"ar":{"sFile":"classes/MadeUpClass.swf","ItemID":90002}}}}]}}}"#;

#[test]
fn a_player_load_keeps_its_gear_and_hides_emails() {
    for text in [PLAYER_LOAD.to_string(), STANDARD.encode(zlib(PLAYER_LOAD))] {
        let cleaned = clean(&[incoming(&text)], &[]);
        assert!(cleaned.dropped.is_empty(), "{:?}", cleaned.dropped);
        let all = &cleaned.messages[0].text;
        for gone in [
            "mossy@example.com",
            "mossy.alt@mail.example.org",
            "Mossy Lantern",
        ] {
            assert!(!all.contains(gone), "{gone} survived:\n{all}");
        }
        for kept in [
            "items/swords/MadeUpBlade.swf",
            "classes/MadeUpClass.swf",
            "90001",
            "90002",
            "\"cmd\":\"initUserDatas\"",
        ] {
            assert!(all.contains(kept), "{kept} should stay:\n{all}");
        }
        assert!(all.contains("[email hidden]"), "{all}");
    }
}

#[test]
fn json_chat_and_logins_are_still_dropped_by_their_values() {
    let cleaned = clean(
        &[
            incoming(r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"chatm","msg":"hi"}}}"#),
            incoming(r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"loginResponse","bSuccess":1}}}"#),
        ],
        &[],
    );
    assert!(cleaned.messages.is_empty());
    assert_eq!(cleaned.dropped.get("chat"), Some(&1));
    assert_eq!(cleaned.dropped.get("login"), Some(&1));
}

/// In the Dec 17 logs every hidden run was one character too long for
/// base64 (length mod 4 = 1). Which end holds the extra character is
/// unknown, so both are covered. The extra characters here are made up.
#[test]
fn a_run_with_one_extra_character_at_either_end_opens() {
    let message = big_ct();
    let run = STANDARD.encode(zlib(&message));
    assert_eq!(run.len() % 4, 0);
    for (text, how) in [
        (format!("A{run}"), "zlib, first character dropped"),
        (format!("{run}A"), "zlib, last character dropped"),
    ] {
        assert_eq!(text.len() % 4, 1);
        let opened = open(&text).expect("should open");
        assert_eq!(opened.text, message);
        assert_eq!(opened.how, how);
    }
    assert_eq!(open(&run).unwrap().how, "zlib");
}

#[test]
fn the_scrubber_counts_how_each_run_opened() {
    let run = STANDARD.encode(zlib(&big_ct()));
    let cleaned = clean(
        &[
            incoming(&format!("A{run}")),
            incoming(&format!("B{run}")),
            incoming(&run),
        ],
        &[],
    );
    assert_eq!(cleaned.decoded, 3);
    let how: Vec<(&str, u32)> = cleaned
        .decoded_how
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(how, [("zlib", 1), ("zlib, first character dropped", 2)]);
}

#[test]
fn a_run_with_an_extra_character_that_wont_open_shows_both_guesses() {
    let run = STANDARD.encode(zlib("account notes, not a game message"));
    let text = format!("A{run}");
    assert_eq!(unwrap(&text), None);
    let head = header(&text).unwrap();
    assert!(
        head.starts_with("78 9c (first character dropped), "),
        "{head}"
    );
    assert!(head.ends_with(" (last character dropped)"), "{head}");
}

#[test]
fn only_long_hidden_runs_show_their_ends() {
    let long: Vec<u8> = (0..=255u8).cycle().take(300).collect();
    let long = STANDARD.encode(long);
    let short = "Zx81kQ0pLm3vR7tY2wB9nC4d";
    let cleaned = clean(&[incoming(&long), incoming(short)], &[]);
    let long_line = &cleaned.messages[0].text;
    let begins = format!("; begins {}, ends {}]", &long[..6], &long[long.len() - 6..]);
    assert!(long_line.ends_with(&begins), "{long_line}");
    assert!(!long_line.contains(&long[6..30]), "{long_line}");
    let short_line = &cleaned.messages[1].text;
    assert!(!short_line.contains("begins"), "{short_line}");
    assert!(!short_line.contains("Zx81"), "{short_line}");
}
