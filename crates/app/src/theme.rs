//! The main window's themes. Tome is the default; the other seven are picked
//! in Settings. A theme sets the window's colours, including the
//! gpui-kit components (the table, inputs, buttons) through their theme,
//! and the font of its headings. The colours and fonts come from the look
//! mockups settled on 2026-12-17. Body text keeps the system font.
//!
//! The heading fonts are bundled from Google Fonts under the SIL Open Font
//! License; their licence texts are beside them in `assets/fonts`.
//!
//! The choice is kept in `app.json` beside the overlay's settings
//! (`%APPDATA%\BattleBook\app.json`). A missing file means Tome.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// The heading fonts, embedded in the program.
const FONTS: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/Fraunces.ttf"),
    include_bytes!("../assets/fonts/ChakraPetch-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Cinzel.ttf"),
    include_bytes!("../assets/fonts/Lora.ttf"),
    include_bytes!("../assets/fonts/SpaceGrotesk.ttf"),
    include_bytes!("../assets/fonts/Oswald.ttf"),
];

/// Makes the heading fonts available to the app's text. Call once at start.
pub fn load_fonts(cx: &App) -> Result<(), String> {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect())
        .map_err(|e| format!("couldn't load the theme fonts: {e}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppTheme {
    #[default]
    Tome,
    NightRaid,
    FieldGuide,
    Grimoire,
    Verdant,
    Frostbound,
    Forge,
    HighContrast,
}

/// One theme's colours, as `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// The window behind the panels.
    pub bg: u32,
    /// The sidebar.
    pub side: u32,
    pub side_fg: u32,
    pub side_muted: u32,
    /// The selected sidebar item.
    pub nav_bg: u32,
    pub nav_fg: u32,
    /// Panels and cards.
    pub panel: u32,
    pub border: u32,
    /// Body text.
    pub ink: u32,
    pub muted: u32,
    /// Headings.
    pub head: u32,
    /// Small labels and code chips.
    pub chip: u32,
    pub chip_fg: u32,
    /// Bars and the main accent.
    pub bar: u32,
    /// The second accent, for timings.
    pub accent: u32,
    /// Row lines and empty bar tracks.
    pub track: u32,
    /// "Working" and success.
    pub ok: u32,
}

impl AppTheme {
    pub const ALL: [Self; 8] = [
        Self::Tome,
        Self::NightRaid,
        Self::FieldGuide,
        Self::Grimoire,
        Self::Verdant,
        Self::Frostbound,
        Self::Forge,
        Self::HighContrast,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Tome => "Tome",
            Self::NightRaid => "Night Raid",
            Self::FieldGuide => "Field Guide",
            Self::Grimoire => "Grimoire",
            Self::Verdant => "Verdant",
            Self::Frostbound => "Frostbound",
            Self::Forge => "Forge",
            Self::HighContrast => "High Contrast",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Tome => "Default. Parchment, deep red and gold, like the icon.",
            Self::NightRaid => "Dark slate with amber and cyan. Easy on the eyes at night.",
            Self::FieldGuide => "Light and plain, like a desktop tool.",
            Self::Grimoire => "Deep violet with lilac and teal.",
            Self::Verdant => "Forest green and moss on a pale ground.",
            Self::Frostbound => "Cool blue and white. Crisp in daylight.",
            Self::Forge => "Charcoal and molten orange.",
            Self::HighContrast => "Black, white and yellow. Easiest to read.",
        }
    }

    /// The font family for headings, or `None` for the system font.
    pub fn heading_font(self) -> Option<&'static str> {
        match self {
            Self::Tome => Some("Fraunces"),
            Self::NightRaid => Some("Chakra Petch"),
            Self::Grimoire => Some("Cinzel"),
            Self::Verdant => Some("Lora"),
            Self::Frostbound => Some("Space Grotesk"),
            Self::Forge => Some("Oswald"),
            Self::FieldGuide | Self::HighContrast => None,
        }
    }

    pub fn palette(self) -> Palette {
        let p = |dark, c: [u32; 17]| Palette {
            dark,
            bg: c[0],
            side: c[1],
            side_fg: c[2],
            side_muted: c[3],
            nav_bg: c[4],
            nav_fg: c[5],
            panel: c[6],
            border: c[7],
            ink: c[8],
            muted: c[9],
            head: c[10],
            chip: c[11],
            chip_fg: c[12],
            bar: c[13],
            accent: c[14],
            track: c[15],
            ok: c[16],
        };
        match self {
            Self::Tome => p(
                false,
                [
                    0xf4ede1, 0x6e1e24, 0xf6e9d2, 0xebd3ac, 0xe2b65c, 0x3a1a0e, 0xfffbf4, 0xe3d6c1,
                    0x2a1d17, 0x6b5a4e, 0x6e1e24, 0xf1e4cc, 0x5a3d12, 0x7a2128, 0x1e6f78, 0xefe3d0,
                    0x2f7a4a,
                ],
            ),
            Self::NightRaid => p(
                true,
                [
                    0x10141c, 0x151b26, 0xe7ecf3, 0x9aa6b8, 0xf2b544, 0x1a1406, 0x171d29, 0x263042,
                    0xe7ecf3, 0x9aa6b8, 0xf5c565, 0x1f2738, 0xc9d3e2, 0xf2b544, 0x5cc8d7, 0x263042,
                    0x7fd8a6,
                ],
            ),
            Self::FieldGuide => p(
                false,
                [
                    0xf6f7f9, 0xffffff, 0x15171c, 0x5b6270, 0xeef2fc, 0x1e3f9e, 0xffffff, 0xe2e5ea,
                    0x15171c, 0x5b6270, 0x15171c, 0xeef0f3, 0x3e4550, 0xa3262e, 0x2f5bd3, 0xe2e5ea,
                    0x1d8a4a,
                ],
            ),
            Self::Grimoire => p(
                true,
                [
                    0x14111f, 0x1d1830, 0xece6fa, 0xa89cc8, 0xb79cff, 0x1a1030, 0x1c1730, 0x2f2748,
                    0xece6fa, 0xa89cc8, 0xd9c8ff, 0x2a2242, 0xd6ccf2, 0xb79cff, 0x6fe0c8, 0x2f2748,
                    0x6fe0c8,
                ],
            ),
            Self::Verdant => p(
                false,
                [
                    0xeef1e8, 0x233b2c, 0xeaf2e3, 0xb9cdb0, 0xc8e27a, 0x1c2a10, 0xfbfcf8, 0xd6decb,
                    0x1c261e, 0x556352, 0x233b2c, 0xe2ebd6, 0x2e4a22, 0x2f6b45, 0x8a5a12, 0xe2e8d8,
                    0x2f7a4a,
                ],
            ),
            Self::Frostbound => p(
                false,
                [
                    0xeaf0f6, 0xdce6f0, 0x142233, 0x4a5e75, 0x1f4e79, 0xffffff, 0xffffff, 0xd3dee9,
                    0x142233, 0x4a5e75, 0x1f4e79, 0xe3ecf5, 0x1f4e79, 0x1f4e79, 0x0f7c8c, 0xdde6ef,
                    0x1d8a4a,
                ],
            ),
            Self::Forge => p(
                true,
                [
                    0x161311, 0x1f1a16, 0xf2e8de, 0xb3a496, 0xff7a2f, 0x1f0e03, 0x1f1a16, 0x342b24,
                    0xf2e8de, 0xb3a496, 0xff9a5c, 0x2e2620, 0xf0c9a8, 0xff7a2f, 0xffc44d, 0x342b24,
                    0x7fd8a6,
                ],
            ),
            Self::HighContrast => p(
                true,
                [
                    0x000000, 0x000000, 0xffffff, 0xe0e0e0, 0xffe600, 0x000000, 0x0a0a0a, 0xffffff,
                    0xffffff, 0xe0e0e0, 0xffe600, 0x1a1a1a, 0xffffff, 0xffe600, 0x00e5ff, 0x333333,
                    0x00ff6a,
                ],
            ),
        }
    }

    /// Sets gpui-kit's theme to this one's colours, so its components
    /// follow, and redraws the windows.
    pub fn apply(self, cx: &mut App) {
        let p = self.palette();
        let c = |v: u32| Hsla::from(rgb(v));
        let theme = Theme::global_mut(cx);
        theme.mode = if p.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let t = &mut theme.colors;
        t.background = c(p.bg);
        t.foreground = c(p.ink);
        t.border = c(p.border);
        t.input = c(p.border);
        t.ring = c(p.bar);
        t.muted = c(p.chip);
        t.muted_foreground = c(p.muted);
        t.primary = c(p.bar);
        t.primary_foreground = c(p.panel);
        t.secondary = c(p.chip);
        t.secondary_foreground = c(p.chip_fg);
        t.accent = c(p.chip);
        t.accent_foreground = c(p.ink);
        t.link = c(p.accent);
        t.popover = c(p.panel);
        t.list = c(p.panel);
        t.list_even = c(p.bg);
        t.list_head = c(p.chip);
        t.table = c(p.panel);
        t.table_even = c(p.bg);
        t.table_head = c(p.chip);
        t.table_head_foreground = c(p.chip_fg);
        t.table_hover = c(p.track);
        t.table_active = Hsla::from(rgb(p.bar)).opacity(0.15);
        t.table_row_border = c(p.track);
        t.selection = Hsla::from(rgb(p.accent)).opacity(0.3);
        t.caret = c(p.ink);
        t.scrollbar = c(p.bg);
        t.scrollbar_thumb = c(p.border);
        t.sidebar = c(p.side);
        t.sidebar_foreground = c(p.side_fg);
        t.sidebar_border = c(p.side);
        t.sidebar_accent = c(p.nav_bg);
        t.sidebar_accent_foreground = c(p.nav_fg);
        t.sidebar_primary = c(p.nav_bg);
        t.title_bar = c(p.side);
        t.title_bar_border = c(p.border);
        t.success = c(p.ok);
        t.info = c(p.accent);
        cx.refresh_windows();
    }
}

/// The main app's own settings file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppSettings {
    pub theme: AppTheme,
}

impl AppSettings {
    /// `app.json` in the same folder as the overlay's `overlay.json`.
    pub fn default_path() -> Result<PathBuf, String> {
        let overlay = crate::widgets::settings::OverlaySettings::default_path()?;
        Ok(overlay.with_file_name("app.json"))
    }

    /// Reads the file, or gives the defaults when there is none. A file that
    /// doesn't parse is an error, so a typo isn't overwritten.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("{} doesn't parse: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("can't read {}: {e}", path.display())),
        }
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

#[cfg(test)]
mod tests {
    // Not `super::*`: that would bring in gpui's own `test` attribute.
    use super::{AppSettings, AppTheme, FONTS};
    use std::path::Path;

    /// WCAG relative luminance of `0xRRGGBB`.
    fn luminance(c: u32) -> f64 {
        let ch = |v: u32| {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c >> 16 & 0xff) + 0.7152 * ch(c >> 8 & 0xff) + 0.0722 * ch(c & 0xff)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn body_text_reads_on_every_theme() {
        for theme in AppTheme::ALL {
            let p = theme.palette();
            for (what, fg, bg) in [
                ("ink on panel", p.ink, p.panel),
                ("ink on background", p.ink, p.bg),
                ("muted on panel", p.muted, p.panel),
                ("sidebar text", p.side_fg, p.side),
                ("selected item", p.nav_fg, p.nav_bg),
                ("chip text", p.chip_fg, p.chip),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{}: {what} is {ratio:.2}:1", theme.name());
            }
        }
    }

    #[test]
    fn the_bundled_fonts_are_truetype_with_their_licences() {
        for font in FONTS {
            assert_eq!(&font[..4], [0, 1, 0, 0]);
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
        for name in [
            "Fraunces",
            "ChakraPetch",
            "Cinzel",
            "Lora",
            "SpaceGrotesk",
            "Oswald",
        ] {
            let licence = std::fs::read_to_string(dir.join(format!("{name}-OFL.txt"))).unwrap();
            assert!(licence.contains("SIL Open Font License"), "{name}");
        }
    }

    #[test]
    fn tome_is_the_default_and_the_file_round_trips() {
        assert_eq!(AppSettings::default().theme, AppTheme::Tome);
        let dir = std::env::temp_dir().join(format!("battlebook-app-{}", std::process::id()));
        let path = dir.join("app.json");
        assert_eq!(AppSettings::load(&path).unwrap(), AppSettings::default());
        let settings = AppSettings {
            theme: AppTheme::NightRaid,
        };
        settings.save(&path).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("night_raid")
        );
        assert_eq!(AppSettings::load(&path).unwrap(), settings);
        std::fs::write(&path, r#"{"theme": "neon"}"#).unwrap();
        assert!(AppSettings::load(&path).unwrap_err().contains("neon"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
