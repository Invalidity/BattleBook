//! Prints what the Ultra Helper's strip and panel would have said through a
//! saved session log, a line each time the words change:
//!
//! ```text
//! cargo run -p battlebook-live --example strip -- <map> <session log> [--panel] [--flux]
//! ```
//!
//! `--panel` adds the boss's panel, `--flux` sets Dage's advanced plan. It
//! only reads the log. Keep logs in `captures/` (ignored by git).

use battlebook_core::helper::{DagePlan, Helper, HelperBook, HelperSettings};
use battlebook_core::{FightBoard, UltraBook};
use battlebook_live::fight::{FightConfig, Parser, Update, read_probe_log};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [want, path, rest @ ..] = args.as_slice() else {
        eprintln!("usage: strip <map> <session log> [--panel] [--flux]");
        std::process::exit(2);
    };
    let cards = UltraBook::bundled().expect("built-in cards load");
    let book = HelperBook::bundled().expect("built-in orders load");
    let log = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut parser = Parser::default();
    let mut board = FightBoard::untitled("");
    let mut map = None;
    let mut me: Option<String> = None;
    let mut last = String::new();
    let mut next_look = 0.0;
    for line in read_probe_log(&log) {
        let mut updates = parser.feed(line.at, line.direction, &line.text);
        if let Some(name) = &parser.state().me {
            me = Some(name.clone());
        }
        if parser.state().map != map {
            map = parser.state().map.clone();
            let card = cards.ultras.iter().find(|u| Some(&u.join) == map.as_ref());
            parser = parser.for_next_map(card.map(FightConfig::for_card).unwrap_or_default());
            next_look = 0.0;
            board = match card {
                Some(card) => FightBoard::new(card).with_helper(match book.boss(&card.id) {
                    Some(boss) => Helper::new(boss.clone()),
                    None => Helper::plain(&card.id),
                }),
                None => FightBoard::untitled(""),
            };
            updates = parser.feed(line.at, line.direction, &line.text);
        }
        if map.as_deref() != Some(want) {
            continue;
        }
        for update in updates {
            let Update::Event(e) = update else { continue };
            // What it says just before each half second.
            while next_look < e.at {
                board.tick(next_look);
                let view = board.view();
                if let Some(h) = &view.helper {
                    let s = &h.strip;
                    let cue = s
                        .cue
                        .as_ref()
                        .map(|c| format!(" [{:?} {}: {}]", c.mood, c.text, c.detail));
                    let words = format!(
                        "{:?} {} | {} / {} | next {}{}{}",
                        s.mood,
                        s.now,
                        s.kicker,
                        s.main,
                        s.next,
                        cue.unwrap_or_default(),
                        s.unsure
                            .as_ref()
                            .map(|u| format!(" ({u})"))
                            .unwrap_or_default()
                    );
                    let bare: String = words
                        .chars()
                        .filter(|c| !c.is_ascii_digit() && *c != '.')
                        .collect();
                    if bare != last {
                        println!("{next_look:>7.1} {:>5} {words}", s.count);
                        if rest.iter().any(|a| a == "--panel") {
                            println!("              {:?}", h.panel);
                        }
                        last = bare;
                    }
                }
                next_look += 0.5;
            }
            board.apply(&e);
        }
        let state = parser.state();
        for (name, p) in &state.players {
            if let Some(hp) = p.hp {
                board.set_player_hp(name, hp, p.max_hp.unwrap_or(hp));
            }
        }
        if let Some(helper) = board.helper_mut() {
            if rest.iter().any(|a| a == "--flux") {
                helper.set_settings(&HelperSettings {
                    dage_plan: DagePlan::Flux,
                    ..HelperSettings::default()
                });
            }
            for (name, class) in &state.classes {
                helper.set_class(name, class);
            }
        }
        if let Some(me) = &me {
            board.set_me(me);
        }
    }
}
