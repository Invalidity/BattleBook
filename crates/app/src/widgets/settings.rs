//! The overlay's settings file: the lock/edit hotkey, the hold-to-peek key,
//! which programs count as the game, how the widgets look, and where each
//! widget was last placed.
//!
//! It lives in `%APPDATA%\BattleBook\overlay.json` (on other systems,
//! `$XDG_CONFIG_HOME/battlebook/overlay.json` or `~/.config/...`). A missing
//! file means the defaults. A file that doesn't parse is an error, so a typo
//! never gets overwritten by the defaults.

use super::layout::Placement;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OverlaySettings {
    /// Switches the widgets between locked and edit, like `Ctrl+Shift+B`.
    pub hotkey: String,
    /// Executable names whose windows count as the game. The widgets only
    /// show while one of these is the foreground window.
    pub game_processes: Vec<String>,
    /// Where each widget sits, by widget id. Widgets not listed use their
    /// default place.
    pub widgets: BTreeMap<String, Placement>,
    /// Held down, it shows full names and aura names. `Alt`, `Ctrl`,
    /// `Shift`, a letter, a digit or F1 to F24.
    pub peek_key: String,
    /// How see-through the panels are, 0.2 to 1.0.
    pub opacity: f32,
    pub style: Style,
    /// Shows every aura, not only the tracked ones.
    pub show_all_auras: bool,
    /// Draws each party row on two lines, with every tracked aura, in place
    /// of the one-line rows (aura columns when the Ultra's card watches some
    /// auras, else the most important chips and a count).
    pub party_two_lines: bool,
    /// Set when you play with AQW's Hide UI on. The boss strip then shows
    /// an HP bar and the Your bars widget shows your HP, mana and skill
    /// points, since the game hides its own.
    pub aqw_hide_ui: bool,
    /// Puts the boss strip, party and your bars outside the game window's
    /// frame when there is room on the screen; they move back inside when
    /// there isn't, such as when AQW is maximized.
    pub docked: bool,
    /// Where each widget sits while docked, by widget id.
    pub docked_widgets: BTreeMap<String, Placement>,
}

/// How the widgets are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// See-through panels behind the text.
    Compact,
    /// No panels: outlined text, bars and chips only.
    Minimal,
}

/// The lowest opacity the slider and the file allow, so the widgets never
/// vanish.
pub const MIN_OPACITY: f32 = 0.2;

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Shift+B".into(),
            game_processes: vec!["Artix Game Launcher.exe".into()],
            widgets: BTreeMap::new(),
            peek_key: "Alt".into(),
            opacity: 0.55,
            style: Style::Compact,
            show_all_auras: false,
            party_two_lines: false,
            aqw_hide_ui: false,
            docked: false,
            docked_widgets: BTreeMap::new(),
        }
    }
}

impl OverlaySettings {
    /// The usual place for the settings file.
    pub fn default_path() -> Result<PathBuf, String> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
        if cfg!(windows) {
            let appdata = var("APPDATA").ok_or("APPDATA isn't set")?;
            return Ok(PathBuf::from(appdata)
                .join("BattleBook")
                .join("overlay.json"));
        }
        let config = var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".config")))
            .ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
        Ok(config.join("battlebook").join("overlay.json"))
    }

    /// Loads the settings from [`Self::default_path`], with that path.
    pub fn load_default() -> Result<(Self, PathBuf), String> {
        let path = Self::default_path()?;
        Ok((Self::load(&path)?, path))
    }

    /// Reads the file, or gives the defaults when there is none. The hotkey
    /// is checked here so a bad one is reported before any window opens.
    pub fn load(path: &Path) -> Result<Self, String> {
        let settings: Self = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("{} doesn't parse: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(format!("can't read {}: {e}", path.display())),
        };
        Hotkey::parse(&settings.hotkey)
            .map_err(|e| format!("{}: hotkey {:?}: {e}", path.display(), settings.hotkey))?;
        peek_key(&settings.peek_key)
            .map_err(|e| format!("{}: peek_key {:?}: {e}", path.display(), settings.peek_key))?;
        if !(MIN_OPACITY..=1.0).contains(&settings.opacity) {
            return Err(format!(
                "{}: opacity {} isn't between {MIN_OPACITY} and 1",
                path.display(),
                settings.opacity
            ));
        }
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("can't create {}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(self).expect("settings always serialize");
        std::fs::write(path, text + "\n")
            .map_err(|e| format!("can't write {}: {e}", path.display()))
    }
}

/// The Windows virtual-key code of a hold-to-peek key: `Alt`, `Ctrl`,
/// `Shift`, a letter, a digit or F1 to F24. Only read while the game is in
/// front, and never taken from the game.
pub fn peek_key(text: &str) -> Result<u32, String> {
    let upper = text.trim().to_ascii_uppercase();
    match upper.as_str() {
        "ALT" => return Ok(0x12),
        "CTRL" | "CONTROL" => return Ok(0x11),
        "SHIFT" => return Ok(0x10),
        _ => {}
    }
    if upper.len() == 1 && upper.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(upper.as_bytes()[0] as u32);
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=24).contains(&n)
    {
        return Ok(0x70 + n - 1);
    }
    Err(format!(
        "{text:?} isn't Alt, Ctrl, Shift, a letter, a digit or F1 to F24"
    ))
}

/// A key with modifiers, as Windows' `RegisterHotKey` takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The Windows virtual-key code.
    pub key: u32,
}

impl Hotkey {
    /// Parses names like `Ctrl+Shift+B`, `Alt+F9` or `ScrollLock`. Letters
    /// and digits need Ctrl or Alt, or typing in the game's chat would hit
    /// them.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut hotkey = Hotkey {
            ctrl: false,
            shift: false,
            alt: false,
            key: 0,
        };
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key, modifiers) = parts.split_last().ok_or("it's empty")?;
        for m in modifiers {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hotkey.ctrl = true,
                "shift" => hotkey.shift = true,
                "alt" => hotkey.alt = true,
                _ => return Err(format!("{m:?} isn't Ctrl, Shift or Alt")),
            }
        }
        let upper = key.to_ascii_uppercase();
        let typed = upper.len() == 1 && upper.chars().all(|c| c.is_ascii_alphanumeric());
        hotkey.key = if typed {
            upper.as_bytes()[0] as u32
        } else if upper == "SCROLLLOCK" {
            0x91
        } else if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
            && (1..=24).contains(&n)
        {
            0x70 + n - 1
        } else {
            return Err(format!(
                "{key:?} isn't a letter, a digit, F1 to F24 or ScrollLock"
            ));
        };
        if typed && !hotkey.ctrl && !hotkey.alt {
            return Err("a letter or digit needs Ctrl or Alt with it".into());
        }
        Ok(hotkey)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hotkey, OverlaySettings, Style, peek_key};
    use crate::widgets::layout::{Edge, Placement};

    #[test]
    fn the_default_hotkey_parses() {
        let key = Hotkey::parse(&OverlaySettings::default().hotkey).unwrap();
        assert_eq!(
            key,
            Hotkey {
                ctrl: true,
                shift: true,
                alt: false,
                key: b'B' as u32
            }
        );
        assert_eq!(Hotkey::parse("alt + f9").unwrap().key, 0x78);
        assert_eq!(Hotkey::parse("ScrollLock").unwrap().key, 0x91);
    }

    #[test]
    fn peek_keys_parse() {
        assert_eq!(peek_key(&OverlaySettings::default().peek_key), Ok(0x12));
        assert_eq!(peek_key("shift"), Ok(0x10));
        assert_eq!(peek_key("Q"), Ok(b'Q' as u32));
        assert_eq!(peek_key("F2"), Ok(0x71));
        assert!(peek_key("Win").is_err());
        assert!(peek_key("Ctrl+Q").is_err());
    }

    #[test]
    fn bad_hotkeys_say_what_is_wrong() {
        assert!(
            Hotkey::parse("Shift+B")
                .unwrap_err()
                .contains("needs Ctrl or Alt")
        );
        assert!(Hotkey::parse("Ctrl+Win+B").unwrap_err().contains("\"Win\""));
        assert!(Hotkey::parse("Ctrl+F25").is_err());
        assert!(Hotkey::parse("Ctrl+").is_err());
    }

    #[test]
    fn settings_round_trip_and_a_typo_is_an_error() {
        let dir = std::env::temp_dir().join(format!("battlebook-overlay-{}", std::process::id()));
        let path = dir.join("overlay.json");
        assert_eq!(
            OverlaySettings::load(&path).unwrap(),
            OverlaySettings::default()
        );

        let mut settings = OverlaySettings::default();
        settings.widgets.insert(
            "taunt".into(),
            Placement {
                x: Edge::Middle,
                y: Edge::End,
                dx: 0,
                dy: -140,
            },
        );
        settings.save(&path).unwrap();
        assert_eq!(OverlaySettings::load(&path).unwrap(), settings);

        std::fs::write(&path, r#"{"hotkye": "Ctrl+B"}"#).unwrap();
        assert!(OverlaySettings::load(&path).unwrap_err().contains("hotkye"));
        std::fs::write(&path, r#"{"hotkey": "B"}"#).unwrap();
        assert!(
            OverlaySettings::load(&path)
                .unwrap_err()
                .contains("needs Ctrl or Alt")
        );
        std::fs::write(&path, r#"{"opacity": 0.05}"#).unwrap();
        assert!(
            OverlaySettings::load(&path)
                .unwrap_err()
                .contains("opacity")
        );
        std::fs::write(&path, r#"{"peek_key": "Win"}"#).unwrap();
        assert!(
            OverlaySettings::load(&path)
                .unwrap_err()
                .contains("peek_key")
        );
        // A file from before these settings still loads, with the defaults.
        std::fs::write(&path, r#"{"hotkey": "Ctrl+Shift+B"}"#).unwrap();
        let old = OverlaySettings::load(&path).unwrap();
        assert_eq!(old.style, Style::Compact);
        assert_eq!(old.opacity, 0.55);
        std::fs::remove_dir_all(&dir).ok();
    }
}
