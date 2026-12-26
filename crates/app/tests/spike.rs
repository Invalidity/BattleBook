//! Headless checks for the main window: the Ultra cards build from the
//! bundled data, picking rows and tabs moves the selection, and themes
//! apply. Runs on GPUI's test platform, so CI needs no display or GPU.

use battlebook_app::theme::AppTheme;
use battlebook_app::ultra_cards::{axis_labels, list_name};
use battlebook_app::{BattleBookView, Section};
use battlebook_core::timings::Role;
use battlebook_core::{TimingBook, UltraBook};
use gpui_kit::{TestAppContext, VisualTestContext, px, size};
use jiff::Timestamp;

fn data() -> (UltraBook, TimingBook) {
    (
        UltraBook::bundled().unwrap(),
        TimingBook::bundled().unwrap(),
    )
}

#[gpui_kit::test]
fn a_card_opens_on_its_first_big_hit_and_a_row_pick_lights_its_tips(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (book, timings) = data();
    let window = cx.add_window(|window, cx| BattleBookView::new(&book, &timings, None, window, cx));
    window
        .update(cx, |view, _, cx| {
            view.cards().clone().update(cx, |cards, cx| {
                assert_eq!(cards.boss_id(), "ultraspeaker");
                assert_eq!(cards.selected().as_deref(), Some("zone"));

                assert!(cards.pick_boss("ultradarkon", cx));
                cards.pick_phase(2, cx);
                assert_eq!(cards.selected().as_deref(), Some("symphony"));
                cards.pick_role(Role::Support, cx);
                let tips = cards.shown_tips();
                assert!(
                    tips.iter()
                        .all(|(t, _)| matches!(t.role, Role::All | Role::Support))
                );
                assert!(
                    tips.iter()
                        .any(|(t, lit)| *lit && t.mechs.contains(&"symphony".into()))
                );

                // Picking the selected row again clears it.
                cards.pick_mech("symphony", cx);
                assert_eq!(cards.selected(), None);
                assert!(!cards.pick_boss("notacard", cx));
            });
        })
        .unwrap();
}

#[test]
fn the_list_drops_the_ultra_prefix_and_tracks_label_their_axis() {
    let (book, timings) = data();
    let speaker = book.ultras.iter().find(|u| u.id == "ultraspeaker").unwrap();
    assert_eq!(list_name(speaker), "Speaker");
    let drakath = book
        .ultras
        .iter()
        .find(|u| u.id == "championdrakath")
        .unwrap();
    assert_eq!(list_name(drakath), "Champion Drakath");

    let hp = &timings.boss("championdrakath").unwrap().phases[0];
    let labels = axis_labels(hp);
    assert_eq!(labels.first().unwrap(), "100%");
    assert_eq!(labels.last().unwrap(), "0%");
    assert_eq!(labels.len(), 11);
    let speaker = &timings.boss("ultraspeaker").unwrap().phases[0];
    assert_eq!(
        axis_labels(speaker),
        ["0", "25", "50", "75", "100", "125", "150 s"]
    );
}

#[test]
fn credits_name_the_sheet_owner_and_the_solaris_video_makers() {
    let book = UltraBook::bundled().unwrap();
    let credits = battlebook_app::credits_line(&book);
    assert!(credits.contains("Batata-Sofi"), "{credits}");
    assert!(credits.contains("Guide videos by"), "{credits}");
    assert!(credits.contains("MrGoon"), "{credits}");
}

#[gpui_kit::test]
fn a_bad_data_file_opens_the_error_window(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let path = std::env::temp_dir().join("battlebook-bad-ultras.yaml");
    std::fs::write(&path, "schema: 2\nlicense: x\nsources: []\nultras: []\n").unwrap();
    let err = UltraBook::from_path(&path).expect_err("schema 2 is rejected");
    std::fs::remove_file(&path).ok();

    let window = cx.add_window(|_, _| battlebook_app::LoadErrorView::new(err.to_string()));
    let message = window
        .update(cx, |view, _, _| view.message().clone())
        .unwrap();
    assert!(
        message.contains("unsupported schema version 2"),
        "{message}"
    );
}

#[gpui_kit::test]
fn tome_is_the_default_and_a_picked_theme_is_applied_and_saved(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (book, timings) = data();
    let dir = std::env::temp_dir().join(format!("battlebook-theme-{}", std::process::id()));
    let path = dir.join("app.json");
    let settings = Some(path.clone());
    let window =
        cx.add_window(|window, cx| BattleBookView::new(&book, &timings, settings, window, cx));
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.theme(), AppTheme::Tome);
            assert_eq!(view.section(), Section::Ultras);
            let tome = AppTheme::Tome.palette();
            assert_eq!(
                gpui_kit::component::Theme::global(cx).background,
                gpui_kit::rgb(tome.bg).into()
            );
            view.show(Section::Settings, cx);
            view.set_theme(AppTheme::NightRaid, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.section(), Section::Settings);
            let theme = gpui_kit::component::Theme::global(cx);
            assert!(theme.is_dark());
            assert_eq!(
                theme.background,
                gpui_kit::rgb(AppTheme::NightRaid.palette().bg).into()
            );
        })
        .unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("night_raid")
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[gpui_kit::test]
fn ticks_are_saved_and_clear_at_each_ultras_reset(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (book, timings) = data();
    let dir = std::env::temp_dir().join(format!("battlebook-resets-{}", std::process::id()));
    let settings = Some(dir.join("app.json"));
    // Saturday noon in New York, Dec 26, 2026.
    let saturday: Timestamp = "2026-12-26T17:00:00Z".parse().unwrap();
    let sunday: Timestamp = "2026-12-27T05:00:00Z".parse().unwrap();
    let friday: Timestamp = "2027-01-01T05:01:00Z".parse().unwrap();
    let open = |cx: &mut TestAppContext| {
        let settings = settings.clone();
        cx.add_window(|window, cx| BattleBookView::new(&book, &timings, settings, window, cx))
    };
    let window = open(cx);
    window
        .update(cx, |view, _, cx| {
            view.show(Section::Resets, cx);
            view.resets().clone().update(cx, |resets, cx| {
                for id in ["ultraspeaker", "ultratyndarius", "ultraezrajal"] {
                    resets.set_done(id, true, saturday, cx);
                }
                resets.set_done("ultraezrajal", false, saturday, cx);
                assert_eq!(resets.problem(), None);
            });
        })
        .unwrap();
    // The page draws.
    cx.run_until_parked();

    // A second start reads the same ticks.
    open(cx)
        .update(cx, |view, _, cx| {
            let resets = view.resets().read(cx);
            assert!(resets.is_done("ultraspeaker", saturday));
            assert!(resets.is_done("ultratyndarius", saturday));
            assert!(!resets.is_done("ultraezrajal", saturday));
            // Midnight clears the daily, Friday the weekly.
            assert!(!resets.is_done("ultratyndarius", sunday));
            assert!(resets.is_done("ultraspeaker", sunday));
            assert!(!resets.is_done("ultraspeaker", friday));
        })
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
}

#[gpui_kit::test]
fn a_checklist_file_that_doesnt_parse_is_left_alone(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (book, timings) = data();
    let dir = std::env::temp_dir().join(format!("battlebook-bad-resets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ticks = dir.join("resets.json");
    std::fs::write(&ticks, "not json").unwrap();
    let settings = Some(dir.join("app.json"));
    let window =
        cx.add_window(|window, cx| BattleBookView::new(&book, &timings, settings, window, cx));
    window
        .update(cx, |view, _, cx| {
            view.resets().clone().update(cx, |resets, cx| {
                assert!(resets.problem().unwrap().contains("doesn't parse"));
                // A tick still works for this run.
                let now = Timestamp::now();
                resets.set_done("ultraspeaker", true, now, cx);
                assert!(resets.is_done("ultraspeaker", now));
                assert!(resets.problem().is_some());
            });
        })
        .unwrap();
    assert_eq!(std::fs::read_to_string(&ticks).unwrap(), "not json");
    std::fs::remove_dir_all(&dir).ok();
}

#[gpui_kit::test]
fn the_reset_lists_give_every_name_room_at_any_window_width(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (book, timings) = data();
    let window = cx.add_window(|window, cx| {
        let mut view = BattleBookView::new(&book, &timings, None, window, cx);
        view.show(Section::Resets, cx);
        view
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    // Whether the daily panel is under the weekly one, and how many columns
    // its list has.
    for (width, stacked, columns) in [
        (1180., false, 2),
        (900., false, 2),
        (860., true, 2),
        (760., true, 2),
        (500., true, 1),
    ] {
        cx.simulate_resize(size(px(width), px(680.)));
        cx.run_until_parked();
        let weekly = cx.debug_bounds("resets-weekly").unwrap();
        let daily = cx.debug_bounds("resets-daily").unwrap();
        assert_eq!(daily.top() >= weekly.bottom(), stacked, "{width}");
        assert!(
            weekly.right() <= px(width) && daily.right() <= px(width),
            "{width}"
        );

        let rows = [
            "ultratyndarius",
            "ultraezrajal",
            "kathooldepths",
            "warlordicewing",
        ];
        let rows = rows.map(|id| {
            let selector: &'static str = format!("reset-row-{id}").leak();
            let row = cx.debug_bounds(selector).unwrap();
            // The longest names take about 125 px with their box.
            assert!(row.size.width >= px(135.), "{id} at {width}: {row:?}");
            assert!(row.right() <= daily.right(), "{id} at {width}: {row:?}");
            row
        });
        let same_line = rows[0].top() == rows[1].top();
        assert_eq!(same_line, columns == 2, "{width}");
    }
}
