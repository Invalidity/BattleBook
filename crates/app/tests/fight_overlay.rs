//! Headless checks for the overlay widgets, replaying the synthetic Darkon
//! timeline in `docs/samples`. Runs on GPUI's test platform.

use battlebook_app::fight_overlay::{FightFeed, TimelineFeed, board_for};
use battlebook_app::widgets::{self, Mode, WidgetKind, settings::OverlaySettings};
use battlebook_core::{Timeline, UltraBook};
use gpui_kit::TestAppContext;

const SAMPLE: &str = include_str!("../../../docs/samples/ultradarkon-synthetic.timeline.jsonl");

#[test]
fn the_feed_applies_events_only_once_they_are_due() {
    let book = UltraBook::bundled().unwrap();
    let timeline = Timeline::from_jsonl(SAMPLE).unwrap();
    let mut board = board_for(&book, &timeline.ultra);
    let mut feed = TimelineFeed::new(&timeline);
    assert!(feed.length() > 180.0);

    feed.advance(5.0, &mut board);
    let view = board.view();
    assert_eq!(view.hp.unwrap().text, "21,762,222 / 22,222,222 (98%)");
    assert_eq!(view.phase.unwrap().text, "Phase 1: Overture");
    assert_eq!(view.taunt, None);
    assert!(!feed.finished());

    feed.advance(7.0, &mut board);
    assert_eq!(board.view().taunt.unwrap().text, "Taunt: player2, 5s left");

    feed.advance(1_000.0, &mut board);
    assert!(feed.finished());
    assert_eq!(board.view().phase.unwrap().text, "Phase 3: Aria");
}

#[test]
fn an_ultra_with_no_card_still_gets_a_board() {
    let book = UltraBook::bundled().unwrap();
    let board = board_for(&book, "not-a-card");
    assert_eq!(board.view().title, "not-a-card");
}

#[gpui_kit::test]
// On Windows `widgets::open` needs each window's native handle for
// click-through and following the game, and GPUI's test windows have none.
#[cfg_attr(
    windows,
    ignore = "test windows have no native handle; check the overlay on a live AQW window"
)]
async fn the_widgets_follow_the_replay_and_switch_modes(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let book = UltraBook::bundled().unwrap();
    let timeline = Timeline::from_jsonl(SAMPLE).unwrap();
    let board = board_for(&book, &timeline.ultra);
    let feed = TimelineFeed::new(&timeline);
    let path = std::env::temp_dir().join("battlebook-widgets-test.json");
    let controller = cx
        .update(|cx| widgets::open(board, feed, 1.0, OverlaySettings::default(), path, cx))
        .await
        .unwrap();

    let (clock, views) = cx.read(|cx| {
        let c = controller.read(cx);
        (c.clock().clone(), c.widgets().cloned().collect::<Vec<_>>())
    });
    let kinds: Vec<WidgetKind> = cx.read(|cx| views.iter().map(|v| v.read(cx).kind()).collect());
    assert_eq!(kinds, WidgetKind::ALL);

    // At the start nothing has happened, so locked widgets draw nothing.
    cx.read(|cx| assert!(views.iter().all(|v| !v.read(cx).has_content(cx))));

    let view = clock.update(cx, |clock, _| clock.advance_to(70.0));
    assert_eq!(view.title, "Ultra Darkon");
    // The boss first takes damage at 0:02.
    assert_eq!(view.clock, "1:08");
    assert_eq!(view.phase.unwrap().text, "Phase 2: Recitative");
    assert!(view.taunt.unwrap().holding);
    assert!(view.boss_auras.iter().any(|a| a.name == "Haste"));
    let player3 = view.party.iter().find(|r| r.name == "player3").unwrap();
    assert!(player3.auras.iter().any(|a| a.name == "Crit Down"));
    // Taunters come first in the party list.
    assert!(view.party[0].taunter);
    cx.read(|cx| {
        for v in &views {
            let v = v.read(cx);
            // The phase changed at 0:58, so its alert is long gone by 1:10,
            // and Your bars needs Hide UI and live data.
            assert_eq!(
                v.has_content(cx),
                !matches!(v.kind(), WidgetKind::Alert | WidgetKind::Me),
                "{:?}",
                v.kind()
            );
        }
    });

    controller.update(cx, |c, cx| c.set_peeking(true, cx));
    cx.read(|cx| assert!(views.iter().all(|v| v.read(cx).look().peeking)));
    controller.update(cx, |c, cx| c.set_opacity(0.8, false, cx));
    cx.read(|cx| assert!(views.iter().all(|v| v.read(cx).look().opacity == 0.8)));

    controller.update(cx, |c, cx| c.set_mode(Mode::Edit, cx));
    cx.read(|cx| assert!(views.iter().all(|v| v.read(cx).mode() == Mode::Edit)));
    cx.run_until_parked();
}
