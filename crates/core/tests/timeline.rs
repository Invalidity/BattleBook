use battlebook_core::timeline::{FORMAT, VERSION};
use battlebook_core::{Event, Target, TimedEvent, Timeline, TimelineError};

fn at(at: f64, event: Event) -> TimedEvent {
    TimedEvent { at, event }
}

fn darkon_fight() -> Timeline {
    Timeline {
        ultra: "ultradarkon".into(),
        events: vec![
            at(
                0.0,
                Event::BossHp {
                    hp: 15_555_555,
                    max_hp: 15_555_555,
                },
            ),
            at(
                4.5,
                Event::Taunt {
                    by: "TestHero".into(),
                },
            ),
            at(
                5.0,
                Event::AuraOn {
                    target: Target::Player("Batata".into()),
                    name: "Truth".into(),
                    duration: Some(7.0),
                    from_monster: false,
                },
            ),
            at(
                5.0,
                Event::AuraOn {
                    target: Target::Boss,
                    name: "Focus".into(),
                    duration: None,
                    from_monster: false,
                },
            ),
            at(
                9.25,
                Event::Taunt {
                    by: "Batata".into(),
                },
            ),
            at(12.0, Event::PhaseChanged { phase: 2 }),
            at(
                13.0,
                Event::Death {
                    player: "TestHero".into(),
                },
            ),
        ],
    }
}

#[test]
fn a_timeline_survives_the_file_format() {
    let fight = darkon_fight();
    let text = fight.to_jsonl();
    assert_eq!(Timeline::from_jsonl(&text), Ok(fight));
}

#[test]
fn the_file_is_a_header_then_one_event_per_line() {
    let text = darkon_fight().to_jsonl();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 8);
    assert_eq!(
        lines[0],
        format!(r#"{{"format":"{FORMAT}","version":{VERSION},"ultra":"ultradarkon"}}"#)
    );
    assert_eq!(lines[2], r#"{"at":4.5,"type":"taunt","by":"TestHero"}"#);
    assert_eq!(
        lines[3],
        r#"{"at":5.0,"type":"aura_on","target":{"player":"Batata"},"name":"Truth","duration":7.0}"#
    );
    // No duration means no duration field.
    assert_eq!(
        lines[4],
        r#"{"at":5.0,"type":"aura_on","target":"boss","name":"Focus"}"#
    );
}

#[test]
fn anonymizing_numbers_players_in_order_of_appearance() {
    let anon = darkon_fight().anonymized();
    let text = anon.to_jsonl();
    assert!(!text.contains("TestHero"), "{text}");
    assert!(!text.contains("Batata"), "{text}");
    assert_eq!(
        anon.events[1].event,
        Event::Taunt {
            by: "player1".into()
        }
    );
    assert_eq!(
        anon.events[2].event,
        Event::AuraOn {
            target: Target::Player("player2".into()),
            name: "Truth".into(),
            duration: Some(7.0),
            from_monster: false,
        }
    );
    assert_eq!(
        anon.events[4].event,
        Event::Taunt {
            by: "player2".into()
        }
    );
    assert_eq!(
        anon.events[6].event,
        Event::Death {
            player: "player1".into()
        }
    );
    // The boss and the timings don't change.
    assert_eq!(anon.events[3], darkon_fight().events[3]);
}

#[test]
fn reading_names_the_line_that_is_wrong() {
    let header = format!(r#"{{"format":"{FORMAT}","version":{VERSION},"ultra":"ultradarkon"}}"#);
    let bad_event = format!(
        "{header}\n{{\"at\":1.0,\"type\":\"taunt\",\"by\":\"p\"}}\n\n{{\"at\":2.0,\"type\":\"dance\"}}\n"
    );
    match Timeline::from_jsonl(&bad_event) {
        Err(TimelineError::BadLine { line: 4, message }) => {
            assert!(message.contains("dance"), "{message}")
        }
        other => panic!("expected a bad line 4, got {other:?}"),
    }

    let backwards = format!(
        "{header}\n{{\"at\":3.0,\"type\":\"taunt\",\"by\":\"p\"}}\n{{\"at\":2.0,\"type\":\"taunt\",\"by\":\"p\"}}\n"
    );
    assert_eq!(
        Timeline::from_jsonl(&backwards),
        Err(TimelineError::OutOfOrder { line: 3, at: 2.0 })
    );
}

#[test]
fn other_files_and_newer_versions_are_refused() {
    assert_eq!(Timeline::from_jsonl("  \n"), Err(TimelineError::Empty));
    assert_eq!(
        Timeline::from_jsonl("%xt%zm%moveToCell%\n"),
        Err(TimelineError::NotATimeline)
    );
    assert_eq!(
        Timeline::from_jsonl(r#"{"format":"something-else","version":1,"ultra":"x"}"#),
        Err(TimelineError::NotATimeline)
    );
    let newer = format!(
        r#"{{"format":"{FORMAT}","version":{},"ultra":"x"}}"#,
        VERSION + 1
    );
    assert_eq!(
        Timeline::from_jsonl(&newer),
        Err(TimelineError::NewerVersion(VERSION + 1))
    );
}
