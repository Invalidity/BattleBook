//! Headless checks for the Ultra Helper's block on the Live Mode page.

use battlebook_app::helper_settings;
use battlebook_app::plan::PlanPanel;
use battlebook_core::UltraBook;
use battlebook_core::helper::{DagePlan, Slot};
use gpui_kit::{TestAppContext, WindowHandle};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("battlebook-plan-{name}-{}", std::process::id()))
}

fn open(path: PathBuf, cx: &mut TestAppContext) -> WindowHandle<PlanPanel> {
    cx.update(gpui_kit::init);
    let book = UltraBook::bundled().unwrap();
    cx.add_window(|window, cx| PlanPanel::new(&book, Some(path), window, cx))
}

#[gpui_kit::test]
fn a_click_gives_a_step_to_the_next_player_and_saves_it(cx: &mut TestAppContext) {
    let dir = folder("steps");
    let path = dir.join("helper.json");
    let window = open(path.clone(), cx);
    window
        .update(cx, |panel, _, cx| {
            panel.show("ultraspeaker", cx);
            panel.next_slot("s1", cx);
            panel.next_slot("s2", cx);
            panel.next_slot("s2", cx);
            panel.set_dage_plan(DagePlan::Flux, cx);
        })
        .unwrap();
    cx.run_until_parked();
    let saved = helper_settings::load(&path).unwrap();
    assert_eq!(saved.slot("ultraspeaker", "s1"), Slot::You);
    assert_eq!(saved.slot("ultraspeaker", "s2"), Slot::P2);
    assert_eq!(saved.dage_plan, DagePlan::Flux);

    window
        .update(cx, |panel, _, cx| {
            // The overlay reads the same plan the panel changes.
            let plan = panel.plan();
            panel.clear(cx);
            assert_eq!(plan.get().slot("ultraspeaker", "s1"), Slot::Auto);
            assert_eq!(plan.get().dage_plan, DagePlan::Flux);
        })
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
}

#[gpui_kit::test]
fn a_file_with_a_typo_is_left_alone(cx: &mut TestAppContext) {
    let dir = folder("typo");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("helper.json");
    let typo = r#"{"dage_plan": "fluxx"}"#;
    std::fs::write(&path, typo).unwrap();
    let window = open(path.clone(), cx);
    window
        .update(cx, |panel, _, cx| {
            panel.show("ultranulgath", cx);
            panel.next_slot("behold", cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), typo);
    std::fs::remove_dir_all(&dir).ok();
}
