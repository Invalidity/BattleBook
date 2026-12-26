//! Headless checks for the main window: the Ultra cards build from the
//! bundled data, picking rows and tabs moves the selection, and themes
//! apply. Runs on GPUI's test platform, so CI needs no display or GPU.

use battlebook_app::theme::AppTheme;
use battlebook_app::ultra_cards::{axis_labels, list_name};
use battlebook_app::{BattleBookView, Section};
use battlebook_core::timings::Role;
use battlebook_core::{TimingBook, UltraBook};
use gpui_kit::TestAppContext;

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
