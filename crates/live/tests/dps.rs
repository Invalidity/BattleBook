//! The DPS logger against made-up fights: every name, ID and number here is
//! invented, and no capture log is read. Tests named `inferred_*` lean on
//! our reading that only a reset brings the boss back to full HP (see the
//! `dps` module docs).

use battlebook_live::dps::{DEFAULT_WINDOW, DpsLog, DpsLogError, DpsLogger, FORMAT, VERSION};
use battlebook_live::fight::{FightConfig, Parser};
use battlebook_live::session::Direction;

fn ct(o: &str) -> String {
    format!(r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"ct",{o}}}}}}}"#)
}

fn xt(o: &str) -> String {
    format!(r#"{{"t":"xt","b":{{"r":-1,"o":{o}}}}}"#)
}

/// A fight with a 1,000,000 HP boss as `m:1` and two players, `alpha`
/// (entity 101) and `bravo` (entity 102).
struct Fight {
    parser: Parser,
    logger: DpsLogger,
    boss_hp: u64,
}

impl Fight {
    fn new() -> Self {
        let mut fight = Self {
            parser: Parser::new(FightConfig {
                boss: Some("1".into()),
                boss_max_hp: Some(1_000_000),
                phase_starts: vec![],
            }),
            logger: DpsLogger::default(),
            boss_hp: 1_000_000,
        };
        fight.feed(
            0.0,
            &xt(
                r#"{"cmd":"who","users":{"101":{"ID":9001,"sName":"alpha"},"102":{"ID":9002,"sName":"bravo"}}}"#,
            ),
        );
        fight.feed(0.0, &ct(r#""m":{"1":{"intHP":1000000}}"#));
        fight
    }

    fn feed(&mut self, at: f64, text: &str) {
        let updates = self.parser.feed(at, Direction::In, text);
        self.logger.feed(&updates, self.parser.state());
    }

    /// A player result in `sara`, with the boss's HP going down by it.
    fn result(&mut self, at: f64, entity: u32, kind: &str, hp: i64) {
        if kind != "miss" && kind != "dodge" && hp > 0 {
            self.boss_hp = self.boss_hp.saturating_sub(hp as u64);
        }
        let field = if kind == "tick" {
            r#""typ":"d""#.to_string()
        } else {
            format!(r#""type":"{kind}""#)
        };
        let text = ct(&format!(
            r#""m":{{"1":{{"intHP":{}}}}},"sara":[{{"iRes":1,"actionResult":{{{field},"hp":{hp},"cInf":"p:{entity}","tInf":"m:1"}}}}]"#,
            self.boss_hp
        ));
        self.feed(at, &text);
    }

    fn hit(&mut self, at: f64, entity: u32, hp: i64) {
        self.result(at, entity, "hit", hp);
    }

    fn reset(&mut self, at: f64) {
        self.boss_hp = 1_000_000;
        self.feed(
            at,
            &xt(r#"{"cmd":"mtls","id":1,"o":{"intHP":1000000,"intState":1}}"#),
        );
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn damage_to_the_boss_adds_up_per_player() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 1000);
    fight.result(2.0, 101, "crit", 3000);
    fight.result(3.0, 102, "tick", 500);
    fight.result(3.5, 102, "miss", 0);
    fight.result(4.0, 102, "dodge", 0);
    let meter = fight.logger.meter();
    assert_eq!(meter.attempt, 1);
    assert_eq!(meter.damage, 4500);
    assert_eq!(meter.players[0].player, "alpha");
    assert_eq!(meter.players[0].damage, 4000);
    assert_eq!(meter.players[1].player, "bravo");
    assert_eq!(meter.players[1].damage, 500);
    // The same damage the parser keeps.
    let state = fight.parser.state();
    assert_eq!(state.boss_damage["alpha"], 4000);
    assert_eq!(state.boss_damage["bravo"], 500);
}

#[test]
fn heals_adds_and_damage_taken_do_not_count() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 2000);
    // An add with less HP than the boss, hit by bravo.
    fight.feed(
        2.0,
        &ct(
            r#""m":{"2":{"intHP":5000}},"sara":[{"iRes":1,"actionResult":{"type":"hit","hp":900,"cInf":"p:102","tInf":"m:2"}}]"#,
        ),
    );
    // A heal-over-time tick on a player, and the boss hitting a player.
    fight.feed(
        3.0,
        &ct(
            r#""sara":[{"iRes":1,"actionResult":{"typ":"d","hp":-400,"cInf":"p:102","tInf":"p:102"}},{"iRes":1,"actionResult":{"type":"hit","hp":1500,"cInf":"m:1","tInf":"p:101"}}]"#,
        ),
    );
    let meter = fight.logger.meter();
    assert_eq!(meter.damage, 2000);
    assert_eq!(meter.players.len(), 1);
}

#[test]
fn averages_run_from_the_first_damage() {
    let mut fight = Fight::new();
    // Nobody hits for the first 10 seconds.
    fight.hit(10.0, 101, 1000);
    fight.hit(20.0, 101, 1000);
    fight.hit(20.0, 102, 2000);
    let meter = fight.logger.meter();
    assert!(close(meter.clock, 10.0));
    assert!(close(meter.average_dps, 400.0));
    // A tie in damage goes by name.
    let names: Vec<&str> = meter.players.iter().map(|p| p.player.as_str()).collect();
    assert_eq!(names, ["alpha", "bravo"]);
    for player in &meter.players {
        assert!(close(player.average_dps, 200.0));
        assert!(close(player.share, 0.5));
    }
}

#[test]
fn the_first_hit_does_not_read_as_a_huge_dps() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 50_000);
    let meter = fight.logger.meter();
    // One second at least, not 50,000 over zero.
    assert!(close(meter.clock, 1.0));
    assert!(close(meter.average_dps, 50_000.0));
    assert!(close(meter.rolling_dps, 50_000.0));
}

#[test]
fn the_rolling_dps_looks_back_over_the_window() {
    assert!(close(DEFAULT_WINDOW, 5.0));
    let mut fight = Fight::new();
    for second in 0..20 {
        fight.hit(second as f64, 101, 1000);
    }
    // alpha stops; bravo bursts in the last two seconds.
    fight.hit(19.0, 102, 10_000);
    fight.hit(20.0, 102, 10_000);
    let meter = fight.logger.meter();
    assert!(close(meter.at, 20.0));
    // The window is (15, 20]: alpha's hits at 16 to 19, bravo's two.
    let bravo = meter.players.iter().find(|p| p.player == "bravo").unwrap();
    let alpha = meter.players.iter().find(|p| p.player == "alpha").unwrap();
    assert!(close(bravo.rolling_dps, 4000.0));
    assert!(close(alpha.rolling_dps, 800.0));
    assert!(close(meter.rolling_dps, 4800.0));
    // Stepping back in time leaves out the later hits.
    let earlier = fight.logger.meter_at(10.0);
    assert_eq!(earlier.damage, 11_000);
    assert!(earlier.players.iter().all(|p| p.player == "alpha"));
}

#[test]
fn a_short_attempt_uses_the_time_since_its_first_damage() {
    let mut fight = Fight::new();
    fight.hit(100.0, 101, 1000);
    fight.hit(102.0, 101, 1000);
    let meter = fight.logger.meter();
    // Two seconds into the attempt, not five.
    assert!(close(meter.rolling_dps, 1000.0));
}

#[test]
fn documented_a_wipe_starts_a_new_attempt() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 5000);
    fight.hit(2.0, 102, 3000);
    fight.reset(30.0);
    assert_eq!(fight.logger.attempts().len(), 2);
    assert_eq!(fight.logger.current().number, 2);
    // The new attempt starts empty.
    let meter = fight.logger.meter();
    assert_eq!(meter.attempt, 2);
    assert_eq!(meter.damage, 0);
    assert!(close(meter.average_dps, 0.0));
    fight.hit(40.0, 102, 7000);
    fight.hit(42.0, 102, 1000);
    let meter = fight.logger.meter();
    assert_eq!(meter.damage, 8000);
    assert!(close(meter.clock, 2.0));
    let log = fight.logger.log("ultratest");
    assert_eq!(log.attempts.len(), 2);
    assert!(log.attempts[0].reset);
    assert_eq!(log.attempts[0].damage, 8000);
    assert!(!log.attempts[1].reset);
    assert_eq!(log.attempts[1].attempt, 2);
    assert_eq!(log.attempts[1].damage, 8000);
}

#[test]
fn a_reset_before_any_damage_is_the_same_attempt() {
    let mut fight = Fight::new();
    fight.reset(5.0);
    fight.hit(6.0, 101, 1000);
    assert_eq!(fight.logger.attempts().len(), 1);
}

#[test]
fn inferred_a_heal_short_of_full_is_not_a_reset() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 100_000);
    // The boss heals some of it back.
    fight.feed(2.0, &ct(r#""m":{"1":{"intHP":990000}}"#));
    assert_eq!(fight.logger.attempts().len(), 1);
    // Back to full after damage: a reset.
    fight.feed(3.0, &ct(r#""m":{"1":{"intHP":1000000}}"#));
    assert_eq!(fight.logger.attempts().len(), 2);
}

#[test]
fn inferred_a_card_hp_above_the_real_hp_still_finds_the_reset() {
    // The card says 1,200,000, but the boss has 1,000,000.
    let mut parser = Parser::new(FightConfig {
        boss: Some("1".into()),
        boss_max_hp: Some(1_200_000),
        phase_starts: vec![],
    });
    let mut logger = DpsLogger::default();
    let mut feed = |parser: &mut Parser, at: f64, text: &str| {
        let updates = parser.feed(at, Direction::In, text);
        logger.feed(&updates, parser.state());
    };
    feed(&mut parser, 0.0, &ct(r#""m":{"1":{"intHP":1000000}}"#));
    feed(
        &mut parser,
        1.0,
        &ct(
            r#""m":{"1":{"intHP":990000}},"sara":[{"iRes":1,"actionResult":{"type":"hit","hp":10000,"cInf":"p:101","tInf":"m:1"}}]"#,
        ),
    );
    feed(
        &mut parser,
        9.0,
        &xt(r#"{"cmd":"mtls","id":1,"o":{"intHP":1000000,"intState":1}}"#),
    );
    assert_eq!(logger.attempts().len(), 2);
}

#[test]
fn a_new_attempt_by_hand() {
    let mut fight = Fight::new();
    fight.logger.new_attempt(0.5);
    assert_eq!(fight.logger.attempts().len(), 1, "nothing to end yet");
    fight.hit(1.0, 101, 1000);
    fight.logger.new_attempt(5.0);
    assert_eq!(fight.logger.attempts().len(), 2);
    assert!(close(fight.logger.current().began, 5.0));
}

#[test]
fn the_log_sums_each_attempt() {
    let mut fight = Fight::new();
    fight.hit(10.0, 101, 1000);
    fight.result(10.5, 101, "crit", 4000);
    fight.result(11.2, 102, "tick", 300);
    fight.result(11.9, 102, "tick", 300);
    fight.result(12.0, 102, "miss", 0);
    fight.hit(14.0, 102, 2400);
    let log = fight.logger.log("ultratest");
    assert_eq!(log.ultra, "ultratest");
    let attempt = &log.attempts[0];
    assert!(close(attempt.start, 10.0));
    assert!(close(attempt.end, 14.0));
    assert!(close(attempt.clock, 4.0));
    assert_eq!(attempt.damage, 8000);
    assert!(close(attempt.dps, 2000.0));
    let alpha = &attempt.players[0];
    assert_eq!(alpha.player, "alpha");
    assert_eq!((alpha.hits, alpha.crits, alpha.ticks), (1, 1, 0));
    assert_eq!(alpha.biggest_hit, 4000);
    assert!(close(alpha.share, 0.625));
    assert!(close(alpha.first_hit, 0.0));
    assert_eq!(alpha.per_second, [5000, 0, 0, 0, 0]);
    let bravo = &attempt.players[1];
    assert_eq!((bravo.hits, bravo.ticks, bravo.misses), (1, 2, 1));
    assert!(close(bravo.first_hit, 1.2));
    assert_eq!(bravo.per_second, [0, 600, 0, 0, 2400]);
    let graph: u64 = attempt
        .players
        .iter()
        .flat_map(|p| &p.per_second)
        .copied()
        .sum();
    assert_eq!(graph, attempt.damage);
}

#[test]
fn an_attempt_with_no_hits_is_left_out_of_the_log() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 1000);
    fight.reset(10.0);
    let log = fight.logger.log("ultratest");
    assert_eq!(log.attempts.len(), 1);
    assert!(log.attempts[0].reset);
}

#[test]
fn the_log_round_trips_through_its_file() {
    let mut fight = Fight::new();
    fight.hit(1.0, 101, 1000);
    fight.result(1.5, 102, "crit", 2500);
    fight.reset(20.0);
    fight.hit(25.0, 102, 900);
    let log = fight.logger.log("ultratest");
    let text = log.to_jsonl();
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!(r#"{{"format":"{FORMAT}","version":{VERSION},"ultra":"ultratest"}}"#)
    );
    assert_eq!(lines.count(), 2);
    assert_eq!(DpsLog::from_jsonl(&text).unwrap(), log);
    // Blank lines are fine.
    assert_eq!(DpsLog::from_jsonl(&format!("\n{text}\n\n")).unwrap(), log);
}

#[test]
fn a_bad_file_is_refused_with_its_line() {
    assert_eq!(DpsLog::from_jsonl(""), Err(DpsLogError::Empty));
    assert_eq!(
        DpsLog::from_jsonl(r#"{"format":"battlebook-timeline","version":1,"ultra":"x"}"#),
        Err(DpsLogError::NotADpsLog)
    );
    assert_eq!(
        DpsLog::from_jsonl(r#"{"format":"battlebook-dps","version":99,"ultra":"x"}"#),
        Err(DpsLogError::NewerVersion(99))
    );
    let bad = "{\"format\":\"battlebook-dps\",\"version\":1,\"ultra\":\"x\"}\n{\"attempt\":1}\n";
    assert!(matches!(
        DpsLog::from_jsonl(bad),
        Err(DpsLogError::BadLine { line: 2, .. })
    ));
}

#[test]
fn the_anonymized_log_numbers_players_by_first_hit() {
    let mut fight = Fight::new();
    // bravo hits first, alpha does more damage.
    fight.hit(1.0, 102, 100);
    fight.hit(2.0, 101, 9000);
    fight.reset(10.0);
    // A player the parser hasn't named yet shows by entity ID.
    fight.hit(12.0, 103, 500);
    fight.hit(13.0, 101, 700);
    let log = fight.logger.log("ultratest").anonymized();
    let first: Vec<&str> = log.attempts[0]
        .players
        .iter()
        .map(|p| p.player.as_str())
        .collect();
    // Sorted by damage, named by first hit.
    assert_eq!(first, ["player2", "player1"]);
    let second: Vec<&str> = log.attempts[1]
        .players
        .iter()
        .map(|p| p.player.as_str())
        .collect();
    assert_eq!(second, ["player2", "player3"]);
    let text = log.to_jsonl();
    for name in ["alpha", "bravo", "p:103"] {
        assert!(!text.contains(name), "the log still holds {name}");
    }
}
