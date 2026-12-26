//! Your team's plan for the Ultra Helper: who takes each step, the other
//! players' names and Dage's Chaos Avenger plan. Kept on your PC in
//! `helper.json` beside the overlay's settings
//! (`%APPDATA%\BattleBook\helper.json`). A missing file means no plan, and
//! the helper then goes by what it sees.

use battlebook_core::helper::HelperSettings;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The plan as the Live Mode panel sets it and the running overlay reads
/// it.
#[derive(Clone, Default)]
pub struct SharedPlan(Rc<RefCell<HelperSettings>>);

impl SharedPlan {
    pub fn new(plan: HelperSettings) -> Self {
        Self(Rc::new(RefCell::new(plan)))
    }

    pub fn get(&self) -> HelperSettings {
        self.0.borrow().clone()
    }

    /// Changes the plan and gives it back, to save it.
    pub fn change(&self, change: impl FnOnce(&mut HelperSettings)) -> HelperSettings {
        change(&mut self.0.borrow_mut());
        self.get()
    }
}

/// `helper.json` in the same folder as the overlay's `overlay.json`.
pub fn default_path() -> Result<PathBuf, String> {
    let overlay = crate::widgets::settings::OverlaySettings::default_path()?;
    Ok(overlay.with_file_name("helper.json"))
}

/// Reads the file, or gives an empty plan when there is none. A file that
/// doesn't parse is an error, so a typo is never overwritten.
pub fn load(path: &Path) -> Result<HelperSettings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("{} doesn't parse: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HelperSettings::default()),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    }
}

pub fn save(plan: &HelperSettings, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(plan).expect("a plan always serializes");
    std::fs::write(path, text + "\n").map_err(|e| format!("can't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::{load, save};
    use battlebook_core::helper::{DagePlan, HelperSettings, Slot};

    #[test]
    fn a_plan_round_trips_and_a_typo_is_an_error() {
        let dir = std::env::temp_dir().join(format!("battlebook-helper-{}", std::process::id()));
        let path = dir.join("helper.json");
        assert_eq!(load(&path).unwrap(), HelperSettings::default());

        let mut plan = HelperSettings {
            dage_plan: DagePlan::Flux,
            mates: ["player2".into(), String::new(), String::new()],
            ..HelperSettings::default()
        };
        plan.set_slot("ultraspeaker", "s1", Slot::You);
        plan.set_slot("ultraspeaker", "s2", Slot::P2);
        plan.set_slot("ultraspeaker", "s2", Slot::Auto);
        save(&plan, &path).unwrap();
        let back = load(&path).unwrap();
        assert_eq!(back, plan);
        assert_eq!(back.slot("ultraspeaker", "s1"), Slot::You);
        assert_eq!(back.slot("ultraspeaker", "s2"), Slot::Auto);

        std::fs::write(&path, r#"{"dage_plan": "fluxx"}"#).unwrap();
        assert!(load(&path).unwrap_err().contains("fluxx"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
