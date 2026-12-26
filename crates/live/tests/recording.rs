//! Saving a recording: the cleaned log and the unread-commands log, from
//! made-up messages.

use battlebook_live::clean::clean;
use battlebook_live::fight::read_probe_log;
use battlebook_live::recorder::{self, save};
use battlebook_live::report::render_unread;
use battlebook_live::session::{Direction, Message, Session};
use std::collections::HashSet;

fn message(at: f64, direction: Direction, text: &str) -> Message {
    Message {
        at,
        direction,
        text: text.to_string(),
        terminated: true,
    }
}

fn messages() -> Vec<Message> {
    vec![
        message(1.0, Direction::Out, "%xt%zm%moveToCell%1%Enter%Spawn%"),
        message(2.0, Direction::Out, "%xt%zm%moveToCell%1%r2%Left%"),
        message(
            3.0,
            Direction::In,
            r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"updateClass","uid":271281,"unm":"Mossy Lantern","sClassName":"Legion Revenant"}}}"#,
        ),
        message(
            4.0,
            Direction::In,
            r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"ct","m":{"1":{"intHP":1200000}}}}}"#,
        ),
    ]
}

#[test]
fn unread_commands_are_listed_by_count_with_scrubbed_examples() {
    let cleaned = clean(&messages(), &[]);
    let text = render_unread(&cleaned, "2026-12-17 00:00:00 UTC");
    let counts = text.find("  moveToCell: 2").expect(&text);
    let other = text.find("  updateClass: 1").expect(&text);
    assert!(counts < other, "most often first:\n{text}");
    assert!(
        text.contains("    1.000s  out  %xt%zm%moveToCell%1%Enter%Spawn%"),
        "{text}"
    );
    assert!(
        !text.contains("Mossy Lantern"),
        "names are swapped:\n{text}"
    );
    assert!(
        !text.contains("cmd\":\"ct"),
        "read commands stay out:\n{text}"
    );
}

#[test]
fn a_session_with_nothing_unread_says_so() {
    let cleaned = clean(&messages()[3..], &[]);
    assert!(render_unread(&cleaned, "x").ends_with("None.\n"));
}

#[test]
fn saving_writes_both_logs_and_the_log_reads_back() {
    let started = recorder::now();
    let mut session = Session::new(started, HashSet::new());
    session.messages = messages();
    let dir =
        std::env::temp_dir().join(format!("battlebook-recording-test-{}", std::process::id()));
    let saved = save(&session, &[], &dir).unwrap();
    let stem = format!("battlebook-session-{}", started as u64);
    assert_eq!(saved.log, dir.join(format!("{stem}.txt")));
    assert_eq!(saved.unread, dir.join(format!("{stem}-unread.txt")));
    let log = std::fs::read_to_string(&saved.log).unwrap();
    assert!(log.starts_with("BattleBook session log\n"), "{log}");
    assert_eq!(read_probe_log(&log).len(), 4);
    let unread = std::fs::read_to_string(&saved.unread).unwrap();
    assert!(
        unread.starts_with("BattleBook unread commands\n"),
        "{unread}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
