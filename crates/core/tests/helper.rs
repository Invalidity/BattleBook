//! The Ultra Helper against trimmed recordings (`fixtures/`): real fights
//! with the players' names swapped for player1 to player4, kept to the
//! boss's moves, his HP, taunts and the auras the helper reads.

use battlebook_core::helper::{
    CellKind, DagePlan, Helper, HelperBook, HelperSettings, HelperView, Mood, PanelView, Side, Slot,
};
use battlebook_core::timeline::{Event, Target, TimedEvent, Timeline};
use battlebook_core::turns::{Follower, Step};
use battlebook_core::{FightBoard, UltraBook};

const DAGE: &str = include_str!("fixtures/dage.timeline.jsonl");
const DARKON: &str = include_str!("fixtures/darkon.timeline.jsonl");
const GRAMIEL: &str = include_str!("fixtures/gramiel.timeline.jsonl");
const SPEAKER: &str = include_str!("fixtures/speaker.timeline.jsonl");

fn helper(id: &str) -> Helper {
    let book = HelperBook::bundled().unwrap();
    Helper::new(book.boss(id).unwrap().clone())
}

fn board(id: &str) -> FightBoard {
    let cards = UltraBook::bundled().unwrap();
    let card = cards.ultras.iter().find(|u| u.id == id).unwrap();
    FightBoard::new(card).with_helper(helper(id))
}

/// A fight on the board, seen by one player with one plan.
struct Replay {
    board: FightBoard,
    events: std::vec::IntoIter<TimedEvent>,
    held: Option<TimedEvent>,
}

impl Replay {
    fn new(file: &str, me: &str, plan: HelperSettings) -> Self {
        Self::of(Timeline::from_jsonl(file).unwrap(), me, plan)
    }

    fn of(timeline: Timeline, me: &str, plan: HelperSettings) -> Self {
        let mut board = board(&timeline.ultra);
        for n in 1..=4 {
            board.set_player_hp(&format!("player{n}"), 3000, 3000);
        }
        board.set_me(me);
        board.helper_mut().unwrap().set_settings(&plan);
        Self {
            board,
            events: timeline.events.into_iter(),
            held: None,
        }
    }

    /// What shows at `at` seconds.
    fn at(&mut self, at: f64) -> HelperView {
        while let Some(e) = self.held.take().or_else(|| self.events.next()) {
            if e.at > at {
                self.held = Some(e);
                break;
            }
            self.board.apply(&e);
        }
        self.board.tick(at);
        self.board.view().helper.unwrap()
    }

    /// The first moment from `from` on when `is` holds, looking every tenth
    /// of a second.
    fn find(&mut self, from: f64, is: impl Fn(&HelperView) -> bool) -> (f64, HelperView) {
        for tick in 0..4000 {
            let at = from + f64::from(tick) * 0.1;
            let view = self.at(at);
            if is(&view) {
                return (at, view);
            }
        }
        panic!("it never came up after {from}");
    }
}

fn plan(boss: &str, steps: &[(&str, Slot)]) -> HelperSettings {
    let mut plan = HelperSettings {
        mates: ["player1".into(), "player2".into(), String::new()],
        ..HelperSettings::default()
    };
    for (step, slot) in steps {
        plan.set_slot(boss, step, *slot);
    }
    plan
}

/// When it was said, whose order, and every move with its time.
type Said = (f64, usize, Vec<(usize, f64)>);

#[test]
fn the_built_in_orders_hold_together() {
    let book = HelperBook::bundled().unwrap();
    let problems = book.validate(&UltraBook::bundled().unwrap());
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn speakers_chart_is_the_order_his_cooldowns_give() {
    let book = HelperBook::bundled().unwrap();
    let boss = book.boss("ultraspeaker").unwrap();
    let mut f = Follower::new(boss.actors[0].clone());
    assert_eq!(f.action(0.0, "Shadowflame"), Step::Pull);
    let order: Vec<String> = f
        .forecast(0.0, 400.0)
        .iter()
        .filter_map(|t| t.mv.map(|m| f.mv(m).code.clone()))
        .collect();
    assert!(order.len() > 60);
    let back_to = boss.chart_loop.unwrap();
    for (n, code) in order.iter().enumerate() {
        let len = boss.chart.len();
        let step = if n < len {
            n
        } else {
            back_to + (n - back_to) % (len - back_to)
        };
        assert_eq!(code, &boss.chart[step].label, "turn {n}");
    }
}

/// Every move of a recording against the order, and how far off the big
/// ones' times were when said 5 seconds before.
#[test]
fn the_order_fits_the_recordings() {
    for file in [DAGE, DARKON, GRAMIEL, SPEAKER] {
        let timeline = Timeline::from_jsonl(file).unwrap();
        let ultra = &timeline.ultra;
        let mut helper = helper(ultra);
        let mut said: Vec<Said> = Vec::new();
        let (mut moves, mut surprises) = (0, 0);
        for e in &timeline.events {
            if let Event::Action { monster, anim, .. } = &e.event {
                helper.tick(e.at);
                for (n, f) in helper.followers().iter().enumerate() {
                    if !f.actor().monsters.contains(monster) {
                        continue;
                    }
                    let mut after = f.clone();
                    match after.action(e.at, anim) {
                        Step::Nothing | Step::Pull => continue,
                        Step::Surprise => {
                            surprises += 1;
                            continue;
                        }
                        Step::Expected | Step::CaughtUp { .. } => moves += 1,
                    }
                    let turn = after.last().unwrap();
                    let Some(mv) = turn.mv else { continue };
                    // Moves he makes at an HP mark have no time to say.
                    if f.mv(mv).every.is_none() {
                        continue;
                    }
                    let then = said
                        .iter()
                        .rev()
                        .find(|(at, who, _)| *who == n && *at <= turn.at - 5.0);
                    if let Some((_, _, then)) = then {
                        let off = then
                            .iter()
                            .filter(|(m, _)| *m == mv)
                            .map(|(_, at)| (at - turn.at).abs())
                            .fold(f64::INFINITY, f64::min);
                        assert!(
                            off < 2.6,
                            "{ultra}: {} at {:.1} was {off:.1} s off",
                            f.mv(mv).id,
                            turn.at
                        );
                    }
                }
            }
            helper.apply(e.at, &e.event);
            for (n, f) in helper.followers().iter().enumerate() {
                let ahead = f.forecast(e.at, 20.0);
                let ahead = ahead.iter().filter_map(|t| Some((t.mv?, t.at))).collect();
                said.push((e.at, n, ahead));
            }
        }
        assert!(moves > 25, "{ultra}: {moves}");
        // Gramiel's last crystal does something of its own once it's alone.
        let allowed = u32::from(ultra == "ultragramiel");
        assert!(surprises <= allowed, "{ultra}: {surprises} surprises");
    }
}

#[test]
fn a_missed_move_is_filled_in_and_said() {
    let mut timeline = Timeline::from_jsonl(DAGE).unwrap();
    // The second attack after the first Decay never arrives.
    let decay = timeline
        .events
        .iter()
        .position(|e| matches!(&e.event, Event::Action { anim, .. } if anim == "Attack2"))
        .unwrap();
    let gone = decay
        + 1
        + timeline.events[decay + 1..]
            .iter()
            .position(|e| matches!(&e.event, Event::Action { anim, .. } if anim == "Attack1"))
            .unwrap();
    let at = timeline.events[gone].at;
    timeline.events.remove(gone);
    let mut replay = Replay::of(timeline, "player1", HelperSettings::default());
    assert_eq!(replay.at(at - 0.5).strip.unsure, None);
    let missed = replay.at(at + 1.3).strip;
    assert_eq!(missed.now, "Auto?");
    assert_eq!(missed.now_sub, "not seen");
    assert!(missed.unsure.unwrap().contains("Counting on the clock"));
    assert!(missed.count.starts_with('~'), "{}", missed.count);
    // The next plain attack fits, but only a big move settles it.
    let filled = replay.at(at + 2.6).strip.unsure.unwrap();
    assert!(filled.contains("Filled in 1 missed move"), "{filled}");
    let (_, sure) = replay.find(at + 2.6, |v| v.strip.unsure.is_none());
    assert_eq!(sure.strip.now, "Platform");
}

#[test]
fn a_boss_that_goes_quiet_is_called_lost() {
    let mut board = board("ultradage");
    let hit = |board: &mut FightBoard, at: f64| {
        board.apply(&TimedEvent {
            at,
            event: Event::BossHp {
                hp: 6_000_000,
                max_hp: 6_500_000,
            },
        });
        board.apply(&TimedEvent {
            at,
            event: Event::Action {
                monster: "1".into(),
                anim: "Attack1".into(),
                on: Vec::new(),
            },
        });
    };
    hit(&mut board, 0.0);
    hit(&mut board, 2.0);
    board.tick(14.0);
    let strip = board.view().helper.unwrap().strip;
    assert_eq!(strip.now, "?");
    assert_eq!(strip.count, "");
    assert!(strip.unsure.unwrap().contains("Lost his order"));
    // Long after, his next move is a new pull.
    hit(&mut board, 60.0);
    let strip = board.view().helper.unwrap().strip;
    assert_eq!((strip.now.as_str(), strip.unsure), ("Auto", None));
}

#[test]
fn a_reset_starts_the_order_again() {
    let mut replay = Replay::new(SPEAKER, "player1", HelperSettings::default());
    replay.at(60.0);
    let reset = TimedEvent {
        at: 61.0,
        event: Event::MonsterReset {
            monster: "1".into(),
        },
    };
    replay.board.apply(&reset);
    let helper = replay.board.helper_mut().unwrap();
    assert!(!helper.followers()[0].started());
}

#[test]
fn speaker_says_whose_turn_it_is() {
    use Slot::{P2, P3, You};
    let steps = [("s1", P3), ("s2", You), ("s3", P2), ("s4", You), ("s5", P2)];
    let mut replay = Replay::new(SPEAKER, "player4", plan("ultraspeaker", &steps));
    let early = replay.at(1.0);
    assert_eq!(early.strip.kicker, "YOUR TAUNT IN");
    assert_eq!(early.strip.main, "Listen");
    assert!(
        early.strip.next.starts_with("Truth, player2 in"),
        "{:?}",
        early.strip
    );
    let Some(PanelView::Speaker { queue, .. }) = early.panel else {
        panic!("no Speaker panel");
    };
    let who: Vec<_> = queue
        .iter()
        .map(|q| (q.code.as_str(), q.who.as_str()))
        .collect();
    assert_eq!(
        who,
        [
            ("T", "player2"),
            ("L", "You"),
            ("Z", "player1"),
            ("T", "You"),
            ("L", "player1")
        ]
    );

    let (_, soon) = replay.find(8.0, |v| v.strip.mood == Mood::Soon);
    assert_eq!(soon.strip.kicker, "YOUR TAUNT IN");
    let (at, zone) = replay.find(9.0, |v| v.strip.mood == Mood::Danger);
    assert_eq!(zone.strip.kicker, "NOT YOUR ZONE");
    assert_eq!(zone.strip.main, "Step out");
    assert!((13.0..16.0).contains(&at), "{at}");
}

#[test]
fn speaker_flags_a_player_who_still_has_burn() {
    // Everybody on player2, who took the first Truth in the recording's
    // later turns too.
    let all: Vec<(String, Slot)> = (1..=20).map(|n| (format!("s{n}"), Slot::P3)).collect();
    let steps: Vec<(&str, Slot)> = all.iter().map(|(s, w)| (s.as_str(), *w)).collect();
    let mut replay = Replay::new(SPEAKER, "player4", plan("ultraspeaker", &steps));
    let (_, view) = replay.find(0.0, |v| {
        matches!(
            &v.panel,
            Some(PanelView::Speaker {
                warning: Some(_),
                ..
            })
        )
    });
    let Some(PanelView::Speaker {
        queue,
        no_truth,
        warning,
        ..
    }) = view.panel
    else {
        unreachable!()
    };
    assert!(warning.unwrap().starts_with("player2 still has"));
    assert!(queue.iter().any(|q| q.blocked));
    assert!(no_truth.contains("player2 (Burn)"), "{no_truth}");
}

#[test]
fn dage_shows_the_side_and_times_a_chaos_avengers_taunts() {
    let mut replay = Replay::new(DAGE, "player2", HelperSettings::default());
    let (at, move_now) = replay.find(0.0, |v| v.strip.mood == Mood::Danger);
    assert!((13.0..18.0).contains(&at), "{at}");
    assert_eq!(move_now.strip.kicker, "EVERYONE · MOVE");
    assert!(["Go left", "Go right"].contains(&move_now.strip.main.as_str()));
    // After a 6 s scroll comes skill 3, after a 4 s skill 3 the scroll.
    let (_, scroll) = replay.find(at + 4.0, |v| v.strip.kicker == "SCROLL OF ENRAGE IN");
    let focus = scroll.strip.focus.unwrap();
    assert_eq!(focus.name, "You");
    assert!(focus.left <= 4.0);
    let (_, skill) = replay.find(at + 6.0, |v| v.strip.kicker == "SKILL 3 IN");
    assert!(skill.strip.focus.unwrap().left > 3.0);
}

#[test]
fn dages_flux_plan_presses_after_each_decay() {
    let flux = HelperSettings {
        dage_plan: DagePlan::Flux,
        ..HelperSettings::default()
    };
    let mut replay = Replay::new(DAGE, "player2", flux.clone());
    let (at, press) = replay.find(4.0, |v| v.strip.kicker == "YOU · PRESS NOW");
    assert_eq!(press.strip.main, "Skill 3");
    assert!((8.5..11.0).contains(&at), "{at}");
    let Some(PanelView::Timers { track, .. }) = press.panel else {
        panic!("no timers");
    };
    let kinds: Vec<CellKind> = track.iter().map(|c| c.kind).collect();
    for pair in kinds.windows(2) {
        assert_eq!(
            pair[0] == CellKind::Decay,
            pair[1] == CellKind::Press,
            "{kinds:?}"
        );
    }
    // Another class has no use for it.
    let mut other = Replay::new(DAGE, "player1", flux);
    let Some(PanelView::Timers { track, .. }) = other.at(9.0).panel else {
        panic!("no timers");
    };
    assert!(track.is_empty());
}

#[test]
fn darkon_says_wait_on_the_other_taunters_mouth() {
    // player3 and player4 take his mouths in turns.
    let mut replay = Replay::new(DARKON, "player4", HelperSettings::default());
    let (at, wait) = replay.find(40.0, |v| v.strip.mood == Mood::Wait);
    assert!(
        wait.strip.kicker.starts_with("WAIT · PLAYER"),
        "{:?}",
        wait.strip
    );
    let (_, mine) = replay.find(at, |v| v.strip.kicker == "YOU · TAUNT NOW");
    assert_eq!(mine.strip.main, "until the mouth");
    let Some(PanelView::Darkon { act, rows, .. }) = mine.panel else {
        panic!("no Darkon panel");
    };
    assert!((1..=2).contains(&act));
    assert_eq!(rows[0].name, "Next mouth");
    assert!(rows[0].value.starts_with("You, "), "{}", rows[0].value);
}

#[test]
fn darkons_lord_of_order_holds_skill_5_for_the_last_act() {
    let mut replay = Replay::new(DARKON, "player3", HelperSettings::default());
    let (held_at, hold) = replay.find(0.0, |v| v.strip.cue.is_some());
    let cue = hold.strip.cue.unwrap();
    assert_eq!(cue.text, "Hold skill 5");
    assert!(cue.detail.ends_with("HP to go"), "{}", cue.detail);
    let (at, now) = replay.find(held_at, |v| {
        v.strip.cue.as_ref().is_some_and(|c| c.mood == Mood::Now)
    });
    let cue = now.strip.cue.unwrap();
    assert_eq!(
        (cue.text.as_str(), cue.detail.as_str()),
        ("Skill 5 now", "damage reduction")
    );
    // It comes before the act changes, not with it.
    let act = Timeline::from_jsonl(DARKON)
        .unwrap()
        .events
        .iter()
        .find(|e| e.event == Event::PhaseChanged { phase: 3 })
        .unwrap()
        .at;
    assert!(
        (0.5..5.0).contains(&(act - at)),
        "act at {act}, cue at {at}"
    );
    // Pressed, it goes away.
    replay.board.apply(&TimedEvent {
        at: at + 0.1,
        event: Event::Pressed { key: 5 },
    });
    assert_eq!(replay.at(at + 0.2).strip.cue, None);
    // Nobody else sees it.
    let mut other = Replay::new(DARKON, "player4", HelperSettings::default());
    assert_eq!(other.at(at).strip.cue, None);
}

#[test]
fn gramiels_panel_goes_from_the_crystals_to_him() {
    let mut replay = Replay::new(GRAMIEL, "player1", HelperSettings::default());
    let (_, crystals) = replay.find(30.0, |v| {
        matches!(&v.panel, Some(PanelView::Crystals { sides, .. })
            if sides.iter().all(|s| s.fraction > 0.0 && s.who != "anyone"))
    });
    let Some(PanelView::Crystals { sides, shatter, .. }) = crystals.panel else {
        unreachable!()
    };
    assert_eq!([sides[0].side, sides[1].side], ["Left", "Right"]);
    assert!(shatter.starts_with("Shatter"));

    let (at, last) = replay.find(60.0, |v| v.strip.main == "Kill it now");
    assert_eq!(last.strip.mood, Mood::Danger);
    let (_, hold) = replay.find(at, |v| v.strip.mood == Mood::Wait);
    assert_eq!(hold.strip.kicker, "HOLD · NO DAMAGE GOES IN");
    let Some(PanelView::Gramiel { marks, order, .. }) = hold.panel else {
        panic!("no Gramiel panel");
    };
    let labels: Vec<&str> = marks.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["70%", "40%", "10%"]);
    assert_eq!(order.len(), 4);
}

#[test]
fn gramiel_names_who_isnt_tagged_before_a_mark() {
    let mut replay = Replay::new(GRAMIEL, "player1", HelperSettings::default());
    let (_, view) = replay.find(90.0, |v| v.strip.cue.is_some());
    let cue = view.strip.cue.unwrap();
    assert_eq!(cue.mood, Mood::Danger);
    assert!(
        cue.detail.starts_with("not tagged: player") || cue.text == "You're not tagged",
        "{cue:?}"
    );
}

/// A board with a fight at one moment, for bosses with no fixture.
fn at_hp(ultra: &str, class: &str, max_hp: u64, hps: &[(f64, u64)]) -> FightBoard {
    let mut board = board(ultra);
    board.set_player_hp("player1", 3000, 3000);
    board.set_me("player1");
    board.helper_mut().unwrap().set_class("player1", class);
    for (at, hp) in hps {
        board.apply(&TimedEvent {
            at: *at,
            event: Event::BossHp { hp: *hp, max_hp },
        });
    }
    board
}

#[test]
fn drakath_counts_down_to_his_next_mark() {
    let mut board = at_hp(
        "championdrakath",
        "Legion Revenant",
        20_000_000,
        &[(0.0, 20_000_000), (1.0, 19_900_000)],
    );
    board.helper_mut().unwrap().set_settings(&plan(
        "championdrakath",
        &[("m18", Slot::P2), ("m16", Slot::You), ("m8", Slot::You)],
    ));
    let hit = |board: &mut FightBoard, at: f64, hp: u64| {
        let events = [
            Event::BossHp {
                hp,
                max_hp: 20_000_000,
            },
            Event::Action {
                monster: "1".into(),
                anim: "Attack1".into(),
                on: vec!["player1".into()],
            },
        ];
        for event in events {
            board.apply(&TimedEvent { at, event });
        }
        board.view().helper.unwrap().strip
    };
    let first = hit(&mut board, 2.0, 19_800_000);
    assert_eq!(
        (first.kicker.as_str(), first.count.as_str()),
        ("PLAYER1 TAUNTS AT 18M", "1.8M")
    );
    assert_eq!(first.next, "16M, You");
    let mine = hit(&mut board, 4.0, 16_150_000);
    assert_eq!(
        (mine.mood, mine.kicker.as_str()),
        (Mood::Now, "YOU · TAUNT NOW")
    );
    // From 8M his hits do 3,500, more than this player has.
    let low = hit(&mut board, 6.0, 8_300_000);
    let cue = low.cue.unwrap();
    assert_eq!(cue.text, "Don't take his next hit");
    assert_eq!(cue.detail, "it does 3,500, you have 3000");
    assert_eq!(hit(&mut board, 8.0, 17_000_000).cue, None);
}

#[test]
fn a_skill_to_avoid_says_so_and_one_to_use_comes_later() {
    let hps = [(0.0, 60_000_000), (5.0, 46_000_000)];
    let mut board = at_hp("grimchallenge", "Legendary Hero", 60_000_000, &hps);
    let cue = |board: &FightBoard| board.view().helper.unwrap().strip.cue;
    assert_eq!(cue(&board).unwrap().text, "Don't press 5");
    let mut to = |at: f64, hp: u64| {
        board.apply(&TimedEvent {
            at,
            event: Event::BossHp {
                hp,
                max_hp: 60_000_000,
            },
        });
        cue(&board)
    };
    let mark = to(40.0, 44_900_000).unwrap();
    assert_eq!(
        (mark.mood, mark.text.as_str()),
        (Mood::Danger, "Don't press 5")
    );
    assert_eq!(to(80.0, 40_000_000), None);
    let next = to(200.0, 30_400_000).unwrap();
    assert_eq!((next.mood, next.text.as_str()), (Mood::Now, "Skill 5 now"));
}

#[test]
fn a_boss_with_no_order_shows_the_taunt_and_what_the_card_says() {
    let cards = UltraBook::bundled().unwrap();
    let card = cards
        .ultras
        .iter()
        .find(|u| u.id == "ultraezrajal")
        .unwrap();
    let mut board = FightBoard::new(card).with_helper(Helper::plain(&card.id));
    let mut apply = |at: f64, event: Event| {
        board.apply(&TimedEvent { at, event });
        board.view().helper.unwrap()
    };
    apply(0.0, Event::BossHp { hp: 9, max_hp: 10 });
    let held = apply(
        1.0,
        Event::Taunt {
            by: "player2".into(),
        },
    );
    assert_eq!(
        (held.strip.kicker.as_str(), held.strip.main.as_str()),
        ("FOCUS", "player2")
    );
    assert_eq!(held.panel, None);
    assert_eq!(held.party_side, Side::Left);
    let dropped = apply(
        8.0,
        Event::Line {
            text: "You will fall.".into(),
        },
    );
    assert_eq!(dropped.strip.kicker, "TAUNT DROPPED");
    assert_eq!(dropped.strip.now, "You will fall.");
}

#[test]
fn his_lines_place_him_when_no_moves_come_in() {
    let mut timeline = Timeline::from_jsonl(SPEAKER).unwrap();
    timeline
        .events
        .retain(|e| matches!(e.event, Event::BossHp { .. } | Event::Line { .. }));
    let mut replay = Replay::of(timeline, "player4", HelperSettings::default());
    let zones: Vec<f64> = Timeline::from_jsonl(SPEAKER)
        .unwrap()
        .events
        .iter()
        .filter(|e| matches!(&e.event, Event::Action { anim, .. } if anim == "PowerUp"))
        .map(|e| e.at)
        .collect();
    // Before the second zone it says when, and that it goes by the clock.
    let view = replay.at(zones[1] - 5.0);
    assert!(!view.strip.focus_known);
    assert!(view.strip.unsure.is_none());
    let Some(PanelView::Speaker { queue, .. }) = view.panel else {
        panic!("no Speaker panel");
    };
    let zone = queue.iter().find(|q| q.code == "Z").unwrap();
    let said: f64 = zone.at.parse().unwrap();
    assert!((said - 5.0).abs() < 1.0, "{said}");
}

#[test]
fn the_party_moves_aside_for_a_boss_on_the_left() {
    let view = |id: &str| board(id).view().helper.unwrap().party_side;
    assert_eq!(view("ultranulgath"), Side::Right);
    assert_eq!(view("ultradage"), Side::Left);
}

#[test]
fn drago_checks_the_seal_before_denes_hit() {
    let mut board = at_hp("ultradrago", "ArchPaladin", 5_000_000, &[(0.0, 4_900_000)]);
    let mut apply = |at: f64, event: Event| {
        board.apply(&TimedEvent { at, event });
        board.view().helper.unwrap().strip.cue
    };
    let swing = || Event::Action {
        monster: "1".into(),
        anim: "Attack1".into(),
        on: vec!["player1".into()],
    };
    for n in 0..8 {
        apply(f64::from(n) * 2.05, swing());
    }
    let press = apply(16.4, swing()).unwrap();
    assert_eq!(
        (press.mood, press.text.as_str()),
        (Mood::Now, "Skill 4 now")
    );
    let up = apply(
        16.5,
        Event::AuraOn {
            target: Target::Boss,
            name: "Righteous Seal".into(),
            duration: Some(7.0),
            from_monster: false,
        },
    )
    .unwrap();
    assert_eq!(
        (up.mood, up.text.as_str()),
        (Mood::Calm, "Seal up, don't break it")
    );
}
