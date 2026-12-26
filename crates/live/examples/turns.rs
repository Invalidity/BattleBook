//! Checks the Ultra Helper's boss orders against a saved session log: how
//! often the next move was the one it said, and how far off its times were.
//!
//! ```text
//! cargo run -p battlebook-live --example turns -- <session log> [more logs]
//! ```
//!
//! For each Ultra with an order it prints, per monster, the moves seen, the
//! ones the game's messages dropped (filled in from the order), the ones it
//! got wrong, and for each big move how early or late it came against what
//! was said 5 and 10 seconds before.
//!
//! `--moves` lists every move. `--lines-only` leaves out the
//! animations, auras and taunts, to check how well his lines alone place him.
//!
//! It only reads the log. Keep logs in `captures/` (ignored by git).

use battlebook_core::UltraBook;
use battlebook_core::helper::{Helper, HelperBook};
use battlebook_core::timeline::Event;
use battlebook_core::turns::{Follower, Step};
use battlebook_live::fight::{FightConfig, Parser, Update, read_probe_log};
use std::collections::BTreeMap;

#[derive(Default)]
struct Tally {
    pulls: u32,
    expected: u32,
    surprise: Vec<String>,
    caught_up: u32,
    filled: u32,
    /// Move id to how far off it was, said 5 and 10 seconds ahead.
    off: BTreeMap<String, [Vec<f64>; 2]>,
    /// How often there was something said that long before the move.
    asked: BTreeMap<String, [u32; 2]>,
}

/// Whose order, when it was said, and every move with its time.
type Said = (String, f64, Vec<(String, f64)>);

fn main() {
    let verbose = std::env::args().any(|a| a == "--moves");
    let lines_only = std::env::args().any(|a| a == "--lines-only");
    let paths: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    if paths.is_empty() {
        eprintln!("usage: turns <session log> [more logs] [--moves] [--lines-only]");
        std::process::exit(2);
    }
    let cards = UltraBook::bundled().expect("built-in cards load");
    let book = HelperBook::bundled().expect("built-in orders load");
    let mut tallies: BTreeMap<(String, String), Tally> = BTreeMap::new();
    for path in &paths {
        let log = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut parser = Parser::default();
        let mut map = None;
        let mut helper: Option<Helper> = None;
        // What each follower said: when it was said, and every move with its
        // time.
        let mut said: Vec<Said> = Vec::new();
        let mut next_look = 0.0;
        for line in read_probe_log(&log) {
            let mut updates = parser.feed(line.at, line.direction, &line.text);
            if parser.state().map != map {
                map = parser.state().map.clone();
                let card = cards.ultras.iter().find(|u| Some(&u.join) == map.as_ref());
                parser = parser.for_next_map(card.map(FightConfig::for_card).unwrap_or_default());
                helper = card
                    .and_then(|c| book.boss(&c.id))
                    .cloned()
                    .map(Helper::new);
                said.clear();
                next_look = 0.0;
                updates = parser.feed(line.at, line.direction, &line.text);
            }
            let Some(helper) = &mut helper else { continue };
            for update in updates {
                let Update::Event(e) = update else { continue };
                if let Event::Action { monster, anim, .. } = &e.event {
                    helper.tick(e.at);
                    for f in helper.followers() {
                        if !f.actor().monsters.contains(monster) {
                            continue;
                        }
                        let key = (helper.boss().id.clone(), f.actor().id.clone());
                        let tally = tallies.entry(key).or_default();
                        let mut after: Follower = f.clone();
                        let (step, name, began) = if lines_only {
                            let started = f
                                .actor()
                                .moves
                                .iter()
                                .find(|m| m.anims.iter().any(|a| a == anim));
                            let Some(m) = started else { continue };
                            (Step::Expected, m.id.clone(), e.at)
                        } else {
                            let step = after.action(e.at, anim);
                            let last = after.last();
                            let name = last
                                .and_then(|t| t.mv)
                                .map_or("plain".to_string(), |m| after.mv(m).id.clone());
                            (step, name, last.map_or(e.at, |t| t.at))
                        };
                        if verbose && step != Step::Nothing {
                            println!("{:>8.2} {:<9} {name:<10} {step:?}", e.at, f.actor().id);
                        }
                        match step {
                            Step::Pull => tally.pulls += 1,
                            Step::Expected => tally.expected += 1,
                            Step::CaughtUp { missed } => {
                                tally.caught_up += 1;
                                tally.filled += missed;
                            }
                            Step::Surprise => {
                                tally.surprise.push(format!("{} at {:.1}", name, e.at))
                            }
                            Step::Nothing => continue,
                        }
                        for (i, ahead) in [5.0, 10.0].into_iter().enumerate() {
                            // The latest thing said at least that long ago.
                            let Some((.., told)) = said
                                .iter()
                                .rev()
                                .find(|(a, when, _)| *a == f.actor().id && *when <= began - ahead)
                            else {
                                continue;
                            };
                            tally.asked.entry(name.clone()).or_default()[i] += 1;
                            let nearest = told
                                .iter()
                                .filter(|(m, _)| *m == name && name != "plain")
                                .map(|(_, at)| began - at)
                                .min_by(|a, b| a.abs().total_cmp(&b.abs()));
                            if let Some(off) = nearest {
                                tally.off.entry(name.clone()).or_default()[i].push(off);
                            }
                        }
                    }
                }
                let passes = matches!(
                    e.event,
                    Event::BossHp { .. } | Event::PhaseChanged { .. } | Event::Line { .. }
                );
                if passes || !lines_only {
                    helper.apply(e.at, &e.event);
                }
                if e.at >= next_look {
                    next_look = e.at + 0.5;
                    for f in helper.followers() {
                        let told = f
                            .forecast(e.at, 30.0)
                            .into_iter()
                            .filter_map(|t| Some((f.mv(t.mv?).id.clone(), t.at)))
                            .collect();
                        said.push((f.actor().id.clone(), e.at, told));
                    }
                }
            }
        }
    }
    for ((boss, actor), t) in tallies {
        let seen = t.expected + t.caught_up + t.surprise.len() as u32;
        if lines_only {
            println!("{boss}/{actor}: {seen} moves worth a call");
        } else {
            println!(
                "{boss}/{actor}: {} pulls, {seen} moves after the first; right {} ({:.0}%), \
             {} missing from the log and filled in",
                t.pulls,
                t.expected + t.caught_up,
                100.0 * f64::from(t.expected + t.caught_up) / f64::from(seen.max(1)),
                t.filled
            );
        }
        if !t.surprise.is_empty() {
            println!("  not expected: {}", t.surprise.join(", "));
        }
        for (mv, [five, ten]) in t.off {
            let [a, b] = t.asked[&mv];
            println!(
                "  {mv}: 5 s ahead {} of {a}; 10 s ahead {} of {b}",
                spread(five),
                spread(ten)
            );
        }
    }
}

/// "off by 0.1 s (most 0.4), 7" (of so many moves).
fn spread(mut off: Vec<f64>) -> String {
    if off.is_empty() {
        return "never said".into();
    }
    let n = off.len();
    for o in &mut off {
        *o = o.abs();
    }
    off.sort_by(f64::total_cmp);
    format!("off by {:.1} s (most {:.1}), {n}", off[n / 2], off[n - 1])
}
