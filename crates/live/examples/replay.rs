//! Replays a saved probe log through the fight-state parser and prints what
//! it read, to check the parser against a new capture:
//!
//! ```text
//! cargo run -p battlebook-live --example replay -- battlebook-probe-123.txt
//! ```
//!
//! It also prints each attempt's damage per second. To save that as a DPS
//! log, add `--dps-out <file>`; players are written as `player1`, `player2`
//! and so on unless you add `--real-names`. `--ultra <id>` sets the card id
//! the log names (default `unknown`).
//!
//! It only reads the probe log. Keep logs in `captures/` (ignored by git).

use battlebook_core::timeline::Event;
use battlebook_live::dps::DpsLogger;
use battlebook_live::fight::{FightConfig, HitKind, Parser, Update, read_probe_log};
use std::collections::BTreeMap;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut path = None;
    let mut dps_out = None;
    let mut ultra = "unknown".to_string();
    let mut real_names = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dps-out" => dps_out = args.next(),
            "--ultra" => ultra = args.next().unwrap_or(ultra),
            "--real-names" => real_names = true,
            _ => path = Some(arg),
        }
    }
    let Some(path) = path else {
        eprintln!("usage: replay <probe log> [--dps-out <file>] [--ultra <id>] [--real-names]");
        std::process::exit(2);
    };
    let log = match std::fs::read_to_string(&path) {
        Ok(log) => log,
        Err(err) => {
            eprintln!("can't read {path}: {err}");
            std::process::exit(1);
        }
    };
    let lines = read_probe_log(&log);
    let mut parser = Parser::new(FightConfig::default());
    let mut events: BTreeMap<&str, u32> = BTreeMap::new();
    let mut hits: BTreeMap<String, u32> = BTreeMap::new();
    let mut deaths: BTreeMap<String, u32> = BTreeMap::new();
    let mut taunts = 0;
    let mut skills: BTreeMap<String, u32> = BTreeMap::new();
    let mut dps = DpsLogger::default();
    for line in &lines {
        let updates = parser.feed(line.at, line.direction, &line.text);
        dps.feed(&updates, parser.state());
        for update in updates {
            match update {
                Update::Event(e) => {
                    *events.entry(kind(&e.event)).or_default() += 1;
                    match e.event {
                        Event::Death { player } => *deaths.entry(player).or_default() += 1,
                        Event::Taunt { .. } => taunts += 1,
                        _ => {}
                    }
                }
                Update::Hit(hit) => {
                    let name = match hit.kind {
                        HitKind::Other(other) => format!("other ({other})"),
                        kind => format!("{kind:?}"),
                    };
                    *hits.entry(name).or_default() += 1;
                }
                Update::Skill(skill) => *skills.entry(skill.slot).or_default() += 1,
            }
        }
    }
    let state = parser.state();
    println!("{} messages read", lines.len());
    println!("events: {events:?}");
    println!("taunts: {taunts}");
    println!("deaths: {deaths:?}");
    println!("hits: {hits:?}");
    println!("own skills by slot: {skills:?}");
    println!("boss damage: {:?}", state.boss_damage);
    println!("aura entries with no name: {}", state.unnamed_auras);
    println!("not read: {:?}", state.unread);
    let mut log = dps.log(&ultra);
    if !real_names {
        log = log.anonymized();
    }
    for attempt in &log.attempts {
        println!(
            "attempt {}: {} damage over {:.1}s, {:.0} DPS{}",
            attempt.attempt,
            attempt.damage,
            attempt.clock,
            attempt.dps,
            if attempt.reset {
                ", ended by a reset"
            } else {
                ""
            }
        );
        for player in &attempt.players {
            println!(
                "  {}: {} damage, {:.0} DPS, {:.1}%",
                player.player,
                player.damage,
                player.dps,
                player.share * 100.0
            );
        }
    }
    if let Some(out) = dps_out {
        if let Err(err) = std::fs::write(&out, log.to_jsonl()) {
            eprintln!("can't write {out}: {err}");
            std::process::exit(1);
        }
        println!("DPS log saved to {out}");
    }
}

fn kind(event: &Event) -> &'static str {
    match event {
        Event::BossHp { .. } => "BossHp",
        Event::PhaseChanged { .. } => "PhaseChanged",
        Event::AuraOn { .. } => "AuraOn",
        Event::AuraOff { .. } => "AuraOff",
        Event::Taunt { .. } => "Taunt",
        Event::TauntMissed { .. } => "TauntMissed",
        Event::BossCast { .. } => "BossCast",
        Event::Death { .. } => "Death",
        Event::ZoneOwner { .. } => "ZoneOwner",
        Event::Moved { .. } => "Moved",
        Event::Action { .. } => "Action",
        Event::Line { .. } => "Line",
        Event::MonsterHp { .. } => "MonsterHp",
        Event::MonsterTaunt { .. } => "MonsterTaunt",
        Event::MonsterReset { .. } => "MonsterReset",
        Event::Zone { .. } => "Zone",
        Event::Class { .. } => "Class",
        Event::Pressed { .. } => "Pressed",
    }
}
