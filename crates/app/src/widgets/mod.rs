//! The Ultra Helper overlay as separate widgets: the boss strip with the
//! boss's own panel, the party list, the turn strip and one alert lane. Each
//! is its own small window with its own anchor on the game window, like
//! HunterPie's widgets. Their default places are the parts of AQW's screen
//! the game leaves free, so they stay off the fight, the target frame and
//! your own auras.
//!
//! Two modes, switched by the hotkey in the settings (`Ctrl+Shift+B` by
//! default):
//! - **Locked:** clicks pass through to the game, nothing looks clickable,
//!   and a widget with nothing to show draws nothing. A widget that hasn't
//!   changed for [`IDLE_AFTER`] dims, and holding the peek key (`Alt` by
//!   default) shows full names and aura names.
//! - **Edit:** every widget shows a gold border and its name, and can be
//!   dragged. A shaded layer marks AQW's own UI, the fight and the free
//!   space. Dropping a widget near an edge or the centre line of the game
//!   window snaps it there. Positions are saved to the settings file.
//!
//! On Windows the widgets follow the game window and are hidden whenever it
//! isn't the foreground window (behind another window or minimized). Other
//! systems have no game to follow, so the widgets sit on the primary
//! display; that's only for building and testing.

mod helper;
pub mod layout;
pub mod settings;
#[cfg(windows)]
mod win;

use crate::fight_overlay::{FightClock, FightFeed};
use crate::icons::IconLibrary;
use battlebook_core::Status;
use battlebook_core::board::{AuraKind, AuraView, BoardView, FightBoard, PartyRow, aura_code};
use battlebook_core::helper::PanelView;
#[cfg(windows)]
use battlebook_core::helper::Side;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use layout::{Edge, Placement};
use settings::{OverlaySettings, Style};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetKind {
    Boss,
    Party,
    /// What the boss does now, whose turn it is and what comes next, with
    /// who holds Focus.
    Turns,
    Alert,
    /// Your HP, mana and skill points, for AQW's Hide UI.
    Me,
}

impl WidgetKind {
    pub const ALL: [Self; 5] = [Self::Boss, Self::Party, Self::Turns, Self::Alert, Self::Me];

    /// The key in the settings file. New keys for the reworked widgets, so
    /// places saved for the old boss card, taunt box and taunt bar don't
    /// carry over.
    pub fn id(self) -> &'static str {
        match self {
            Self::Boss => "boss_strip",
            Self::Party => "party",
            Self::Turns => "turn_strip",
            Self::Alert => "alerts",
            Self::Me => "your_bars",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Boss => "Boss",
            Self::Party => "Party",
            Self::Turns => "Turn strip",
            Self::Alert => "Alerts",
            Self::Me => "Your bars",
        }
    }

    /// The window. Larger than the panel, which sizes to what it shows, so
    /// the peek view and the edit label fit.
    fn size(self) -> Size<Pixels> {
        match self {
            Self::Boss => size(px(200.), px(300.)),
            Self::Party => size(px(308.), px(340.)),
            Self::Turns => size(px(300.), px(170.)),
            Self::Alert => size(px(188.), px(44.)),
            Self::Me => size(px(208.), px(88.)),
        }
    }

    /// Where a widget goes until it's moved, on AQW's free space (game
    /// area about 960 by 580): the boss strip top right above the boss's
    /// name, the party down the free left column, the turn strip under the
    /// Music button and the alerts under the strip.
    pub fn default_placement(self) -> Placement {
        let (x, y, dx, dy) = match self {
            Self::Boss => (Edge::End, Edge::Start, -6, 40),
            Self::Party => (Edge::Start, Edge::Start, 6, 202),
            Self::Turns => (Edge::Middle, Edge::Start, 125, 88),
            Self::Alert => (Edge::Middle, Edge::Start, 69, 238),
            // Where the game's own portrait is, which Hide UI hides.
            Self::Me => (Edge::Start, Edge::Start, 6, 40),
        };
        Placement { x, y, dx, dy }
    }

    /// The party's place when the boss stands on the left: under the boss
    /// strip on the right, so the list isn't on top of him.
    pub fn right_placement(self) -> Option<Placement> {
        (self == Self::Party).then_some(Placement {
            x: Edge::End,
            y: Edge::Start,
            dx: -6,
            dy: 176,
        })
    }

    /// Where a widget goes when docked: just outside the game window's
    /// frame, the boss strip on the right and the party and your bars on
    /// the left. The turn strip and alerts stay inside, near the fight.
    pub fn docked_placement(self) -> Option<Placement> {
        let w = f32::from(self.size().width) as i32;
        let (x, y, dx, dy) = match self {
            Self::Boss => (Edge::End, Edge::Start, w + 8, 40),
            Self::Me => (Edge::Start, Edge::Start, -w - 8, 40),
            Self::Party => (Edge::Start, Edge::Start, -w - 8, 140),
            Self::Turns | Self::Alert => return None,
        };
        Some(Placement { x, y, dx, dy })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Locked,
    Edit,
}

/// How long a widget can go unchanged before it dims.
pub const IDLE_AFTER: Duration = Duration::from_secs(4);
/// A dimmed widget's opacity.
pub const IDLE_OPACITY: f32 = 0.4;

const GOLD: u32 = 0xf2b544;
const RED: u32 = 0xe0574a;
const BLUE: u32 = 0x4c8df6;
const GREEN: u32 = 0x5bd07a;
const CYAN: u32 = 0x5cc8d7;
const INK: u32 = 0x1a1406;
const TEXT: u32 = 0xe7ecf3;
const DIM: u32 = 0x9aa6b8;
const SOFT: u32 = 0xc9d2df;
const TRACK: u32 = 0x263042;
const PANEL: u32 = 0x0c0e14;
/// The party list's width with two-line rows.
const PARTY_WIDTH: f32 = 210.;
/// The party list's width with one-line rows.
const PARTY_ONE_LINE_WIDTH: f32 = 254.;
/// One-line party rows: the name column, wide enough for 11 letters, and
/// the HP column.
const PARTY_NAME: f32 = 84.;
const PARTY_HP: f32 = 40.;
/// How many pixels larger the party list's text is than the other widgets'.
/// It's the one read mid-fight for four players at once.
const PARTY_TEXT_UP: f32 = 3.;
/// How wide the party list's letter chips are, so the larger "MM" fits.
const PARTY_CHIP: f32 = 22.;
/// Two-line party rows: the most players shown, so the list fits the party
/// widget, and the most chips on a row.
const TWO_LINE_ROWS: usize = 4;
const TWO_LINE_CHIPS: usize = 8;
const OUTLINE: u32 = 0x000000;

/// What the controller passes every widget: the settings that change how
/// they look, and whether the peek key is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub opacity: f32,
    pub style: Style,
    pub show_all_auras: bool,
    pub party_two_lines: bool,
    pub aqw_hide_ui: bool,
    pub peeking: bool,
}

impl Look {
    fn from_settings(s: &OverlaySettings) -> Self {
        Self {
            opacity: s.opacity,
            style: s.style,
            show_all_auras: s.show_all_auras,
            party_two_lines: s.party_two_lines,
            aqw_hide_ui: s.aqw_hide_ui,
            peeking: false,
        }
    }
}

/// Text with a one-pixel black outline, so it reads over any part of the
/// game without a solid panel behind it.
fn outlined(text: impl Into<SharedString>, color: u32) -> Div {
    let text: SharedString = text.into();
    let copy = |dx: f32, dy: f32| {
        div()
            .absolute()
            .left(px(dx))
            .top(px(dy))
            .whitespace_nowrap()
            .text_color(rgb(OUTLINE))
            .child(text.clone())
    };
    div()
        .relative()
        .whitespace_nowrap()
        .child(copy(-1., 0.))
        .child(copy(1., 0.))
        .child(copy(0., -1.))
        .child(copy(0., 1.))
        .child(div().relative().text_color(rgb(color)).child(text.clone()))
}

/// A thin bar, `fraction` full.
fn bar(width: Pixels, fraction: f32, color: u32) -> Div {
    div().w(width).h(px(3.)).rounded_sm().bg(rgb(TRACK)).child(
        div()
            .h_full()
            .w(relative(fraction.clamp(0.0, 1.0)))
            .rounded_sm()
            .bg(rgb(color)),
    )
}

fn chip_colors(kind: AuraKind) -> (u32, u32) {
    match kind {
        AuraKind::Boss => (GOLD, INK),
        AuraKind::Harmful => (RED, 0xffffff),
        AuraKind::Buff => (BLUE, 0xffffff),
    }
}

/// An 18 px aura chip: the game's own icon when it could be drawn from the
/// player's AQW files, else its two-letter code; coloured by kind, with
/// stacks in the corner and seconds left under it. `text_up` makes its text
/// that many pixels larger, and `width` is the letter chip's.
fn chip(a: &AuraView, icons: Option<&IconLibrary>, width: f32, text_up: f32) -> Div {
    let (bg, fg) = chip_colors(a.kind);
    let icon = a.icon.as_deref().and_then(|field| icons?.get(field));
    let face = match icon {
        Some(path) => div()
            .size(px(18.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(bg))
            .overflow_hidden()
            .child(img(path).size_full()),
        None => div()
            .w(px(width))
            .h(px(18.))
            .rounded(px(4.))
            .bg(rgb(bg))
            .text_color(rgb(fg))
            .text_size(px(9. + text_up.min(2.)))
            .font_weight(FontWeight::BOLD)
            .flex()
            .items_center()
            .justify_center()
            .child(a.code.clone()),
    };
    v_flex()
        .items_center()
        .w(px(width.max(20.)))
        .child(div().relative().child(face).when(a.stacks > 1, |el| {
            el.child(
                div()
                    .absolute()
                    .right(px(-4.))
                    .top(px(-5.))
                    .px(px(2.))
                    .rounded(px(5.))
                    .bg(rgb(PANEL))
                    .text_color(rgb(0xffffff))
                    .text_size(px(8. + text_up))
                    .child(a.stacks.to_string()),
            )
        }))
        .child(
            div().text_size(px(8. + text_up)).child(outlined(
                // An aura that lasts for hours needs no countdown.
                a.left
                    .filter(|l| *l < 1000.0)
                    .map(|l| format!("{}", l.ceil() as u32))
                    .unwrap_or_default(),
                TEXT,
            )),
        )
}

fn shown(auras: &[AuraView], look: Look) -> impl Iterator<Item = &AuraView> {
    auras
        .iter()
        .filter(move |a| a.tracked || look.show_all_auras)
}

fn status_note(status: Option<Status>) -> Option<&'static str> {
    match status? {
        Status::Confirmed => None,
        other => Some(other.label()),
    }
}

/// Cuts a long name short with an ellipsis.
fn short_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    name.chars().take(max - 1).chain(['…']).collect()
}

fn boss(view: &BoardView, look: Look, icons: Option<&IconLibrary>) -> Option<AnyElement> {
    let phase = view.phase.as_ref()?;
    let head = if look.peeking {
        phase.text.clone()
    } else {
        format!("Ph {}", phase.number)
    };
    let hp = view.hp.as_ref().filter(|_| look.aqw_hide_ui);
    let panel = view.helper.as_ref().and_then(|h| h.panel.as_ref());
    // Darkon's and Gramiel's panels count down to the next phase already.
    let panel_has_phases = matches!(
        panel,
        Some(PanelView::Darkon { .. } | PanelView::Gramiel { .. })
    );
    Some(
        v_flex()
            .w(px(184.))
            .gap(px(4.))
            .child(
                h_flex()
                    .justify_between()
                    .items_baseline()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .child(outlined(short_name(&view.title, 16), TEXT)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .child(outlined(format!("{} · {head}", view.clock), SOFT)),
                    ),
            )
            .when_some(
                status_note(phase.status).filter(|_| look.peeking),
                |el, note| el.child(div().text_size(px(10.)).child(outlined(note, DIM))),
            )
            .when_some(hp, |el, hp| {
                el.child(
                    v_flex()
                        .gap(px(1.))
                        .child(div().text_size(px(10.)).child(outlined(
                            format!("{}%", (hp.fraction * 100.0).round() as u32),
                            SOFT,
                        )))
                        .child(bar(px(184.), hp.fraction, RED)),
                )
            })
            .children(panel.map(helper::panel))
            .children(
                view.next
                    .iter()
                    .filter(|n| !(panel_has_phases && n.starts_with("Phase ")))
                    .take(2)
                    .map(|n| div().text_size(px(10.)).child(outlined(n.clone(), CYAN))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(shown(&view.boss_auras, look).map(|a| chip(a, icons, 18., 0.))),
            )
            .into_any_element(),
    )
}

fn party_row(
    row: &PartyRow,
    watch: &[String],
    look: Look,
    icons: Option<&IconLibrary>,
) -> AnyElement {
    let hp_color = match row.hp {
        _ if row.dead => DIM,
        Some(f) if f > 0.6 => GREEN,
        Some(f) if f > 0.3 => GOLD,
        Some(_) => RED,
        None => DIM,
    };
    let name_color = if row.dead { DIM } else { TEXT };
    if look.peeking {
        let auras: Vec<String> = shown(&row.auras, look)
            .map(|a| {
                let mut t = a.name.clone();
                if a.stacks > 1 {
                    t.push_str(&format!(" x{}", a.stacks));
                }
                if let Some(left) = a.left {
                    t.push_str(&format!(" {}s", left.ceil() as u32));
                }
                t
            })
            .collect();
        let mut tag = String::new();
        if row.taunter {
            tag.push_str("taunter");
        }
        if let Some(f) = row.focus_left {
            tag.push_str(&format!(", Focus {f}s"));
        }
        return v_flex()
            .gap(px(1.))
            .when(row.dead, |el| el.opacity(0.6))
            .child(
                h_flex()
                    .justify_between()
                    .text_size(px(11. + PARTY_TEXT_UP))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(outlined(row.name.clone(), name_color))
                            .child(outlined(tag, GOLD)),
                    )
                    .child(outlined(row.hp_text.clone(), hp_color)),
            )
            .child(div().text_size(px(10. + PARTY_TEXT_UP)).child(outlined(
                if auras.is_empty() {
                    "No tracked auras".to_string()
                } else {
                    auras.join(", ")
                },
                SOFT,
            )))
            .into_any_element();
    }
    if look.party_two_lines {
        return v_flex()
            .gap(px(2.))
            .when(row.dead, |el| el.opacity(0.6))
            .child(
                h_flex()
                    .gap(px(5.))
                    .items_center()
                    .child(taunt_tag(row))
                    .child(
                        div().flex_1().text_size(px(10. + PARTY_TEXT_UP)).child(
                            outlined(short_name(&row.name, 20), name_color)
                                .when(row.dead, |el| el.line_through()),
                        ),
                    )
                    .child(
                        div()
                            .text_size(px(9. + PARTY_TEXT_UP))
                            .child(outlined(row.hp_text.clone(), hp_color)),
                    ),
            )
            .when_some(row.hp, |el, f| el.child(bar(px(PARTY_WIDTH), f, hp_color)))
            .child(
                h_flex().gap(px(3.)).children(
                    shown(&row.auras, look)
                        .take(TWO_LINE_CHIPS)
                        .map(|a| chip(a, icons, PARTY_CHIP, PARTY_TEXT_UP)),
                ),
            )
            .into_any_element();
    }
    let shown_auras: Vec<&AuraView> = shown(&row.auras, look).collect();
    let watched = |a: &AuraView| watch.iter().any(|w| w.eq_ignore_ascii_case(&a.name));
    let (chips, more): (Vec<AnyElement>, usize) = if watch.is_empty() {
        (
            shown_auras
                .iter()
                .take(3)
                .map(|a| chip(a, icons, PARTY_CHIP, PARTY_TEXT_UP).into_any_element())
                .collect(),
            shown_auras.len().saturating_sub(3),
        )
    } else {
        (
            watch
                .iter()
                .map(
                    |w| match row.auras.iter().find(|a| a.name.eq_ignore_ascii_case(w)) {
                        Some(a) => chip(a, icons, PARTY_CHIP, PARTY_TEXT_UP).into_any_element(),
                        None => empty_cell().into_any_element(),
                    },
                )
                .collect(),
            shown_auras.iter().filter(|a| !watched(a)).count(),
        )
    };
    h_flex()
        .gap(px(5.))
        .min_h(px(36.))
        .items_center()
        .when(row.dead, |el| el.opacity(0.6))
        .child(taunt_tag(row))
        .child(
            div()
                .w(px(PARTY_NAME))
                .flex_shrink_0()
                .text_size(px(10. + PARTY_TEXT_UP))
                .child(
                    outlined(short_name(&row.name, 11), name_color)
                        .when(row.dead, |el| el.line_through()),
                ),
        )
        .child(
            v_flex()
                .w(px(PARTY_HP))
                .flex_shrink_0()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(9. + PARTY_TEXT_UP))
                        .child(outlined(row.hp_text.clone(), hp_color)),
                )
                .when_some(row.hp, |el, f| el.child(bar(px(PARTY_HP), f, hp_color))),
        )
        .child(h_flex().gap(px(3.)).children(chips))
        .when(more > 0, |el| {
            el.child(
                div()
                    .text_size(px(9. + PARTY_TEXT_UP))
                    .child(outlined(format!("+{more}"), SOFT)),
            )
        })
        .into_any_element()
}

/// The square before a party row's name: Focus seconds on the player
/// holding the taunt, "T" on a taunter who doesn't, empty otherwise.
fn taunt_tag(row: &PartyRow) -> Div {
    let (tag, tag_bg) = match (row.dead, row.focus_left, row.taunter) {
        (true, _, _) => (String::new(), None),
        (false, Some(f), _) => (f.to_string(), Some(GOLD)),
        (false, None, true) => ("T".to_string(), Some(0x8a6d2e)),
        (false, None, false) => (String::new(), None),
    };
    // Three digits only fit the square at a smaller size.
    let text = if tag.len() > 2 {
        8.
    } else {
        9. + PARTY_TEXT_UP
    };
    div()
        .size(px(16.))
        .flex_shrink_0()
        .rounded(px(3.))
        .when_some(tag_bg, |el, bg| el.bg(rgb(bg)))
        .text_color(rgb(INK))
        .text_size(px(text))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(tag)
}

/// A watched aura's column on a row that doesn't have it: an outline the
/// size of a chip, so the columns stay lined up.
fn empty_cell() -> Div {
    v_flex().w(px(PARTY_CHIP)).h(px(36.)).items_center().child(
        div()
            .w(px(PARTY_CHIP))
            .h(px(18.))
            .rounded(px(4.))
            .border_1()
            .border_color(Hsla::from(rgb(0xffffff)).opacity(0.18)),
    )
}

fn party(view: &BoardView, look: Look, icons: Option<&IconLibrary>) -> Option<AnyElement> {
    if view.party.is_empty() {
        return None;
    }
    let columns = !look.peeking && !look.party_two_lines && !view.party_watch.is_empty();
    let width = match (look.peeking, look.party_two_lines) {
        (true, _) => 292.,
        (false, true) => PARTY_WIDTH,
        (false, false) => PARTY_ONE_LINE_WIDTH,
    };
    let rows = if look.party_two_lines && !look.peeking {
        TWO_LINE_ROWS
    } else {
        usize::MAX
    };
    let hidden = view.party.len().saturating_sub(rows);
    Some(
        v_flex()
            .w(px(width))
            .gap(px(4.))
            .child(
                h_flex()
                    .justify_between()
                    .text_size(px(10. + PARTY_TEXT_UP))
                    .child(outlined("Party", DIM))
                    .child(outlined(
                        if look.peeking {
                            "full view"
                        } else {
                            "taunters first"
                        },
                        DIM,
                    )),
            )
            .when(columns, |el| {
                // One code over each watched aura's column, lined up with
                // the rows below: tag, name and HP widths, then the chips.
                el.child(
                    h_flex()
                        .gap(px(5.))
                        .text_size(px(8. + PARTY_TEXT_UP))
                        .child(div().w(px(16.)).flex_shrink_0())
                        .child(div().w(px(PARTY_NAME)).flex_shrink_0())
                        .child(div().w(px(PARTY_HP)).flex_shrink_0())
                        .child(
                            h_flex()
                                .gap(px(3.))
                                .children(view.party_watch.iter().map(|w| {
                                    div()
                                        .w(px(PARTY_CHIP))
                                        .flex()
                                        .justify_center()
                                        .child(outlined(aura_code(w), DIM))
                                })),
                        ),
                )
            })
            .children(
                view.party
                    .iter()
                    .take(rows)
                    .map(|r| party_row(r, &view.party_watch, look, icons)),
            )
            .when(hidden > 0, |el| {
                el.child(
                    div()
                        .text_size(px(9. + PARTY_TEXT_UP))
                        .child(outlined(format!("+{hidden} more in the party"), DIM)),
                )
            })
            .into_any_element(),
    )
}

/// One labelled bar of the Your bars widget.
fn me_bar(
    label: &'static str,
    value: Option<battlebook_core::board::Bar>,
    color: u32,
) -> Option<Div> {
    let value = value?;
    Some(
        v_flex()
            .gap(px(1.))
            .child(
                h_flex()
                    .justify_between()
                    .text_size(px(10.))
                    .child(outlined(label, DIM))
                    .child(outlined(group(value.now), TEXT)),
            )
            .child(bar(px(194.), value.fraction, color)),
    )
}

/// A number with thousands separators, "2,945".
fn group(n: u64) -> String {
    battlebook_core::ultras::group_thousands(n)
}

fn me(view: &BoardView, look: Look) -> Option<AnyElement> {
    let me = view.me.as_ref().filter(|_| look.aqw_hide_ui)?;
    if me.hp.is_none() && me.mp.is_none() && me.sp.is_none() {
        return None;
    }
    Some(
        v_flex()
            .w(px(194.))
            .gap(px(3.))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .child(outlined(short_name(&me.name, 22), TEXT)),
            )
            .children(me_bar("HP", me.hp, RED))
            .children(me_bar("Mana", me.mp, BLUE))
            .children(me_bar("SP", me.sp, GREEN))
            .into_any_element(),
    )
}

fn alert(view: &BoardView) -> Option<AnyElement> {
    let text = view.alert.as_ref()?;
    Some(
        div()
            .w(px(172.))
            .text_size(px(12.))
            .font_weight(FontWeight::BOLD)
            .child(outlined(short_name(text, 26), GOLD))
            .into_any_element(),
    )
}

/// What counts as a change for idle dimming: countdowns and HP ticks
/// don't, so a widget only lights up again when something new happens.
fn idle_key(kind: WidgetKind, view: &BoardView) -> String {
    let auras = |list: &[AuraView]| {
        list.iter()
            .map(|a| format!("{}x{}", a.name, a.stacks))
            .collect::<Vec<_>>()
            .join(",")
    };
    match kind {
        WidgetKind::Boss => format!(
            "{:?}|{}|{}",
            view.phase.as_ref().map(|p| p.number),
            auras(&view.boss_auras),
            view.next.len()
        ),
        WidgetKind::Party => view
            .party
            .iter()
            .map(|r| {
                format!(
                    "{}:{}:{}:{}:{}",
                    r.name,
                    r.dead,
                    r.taunter,
                    r.focus_left.is_some(),
                    auras(&r.auras)
                )
            })
            .collect::<Vec<_>>()
            .join("|"),
        WidgetKind::Turns => helper::strip_shown(view)
            .map(|s| format!("{:?}|{}|{}", s.mood, s.kicker, s.main))
            .unwrap_or_default(),
        WidgetKind::Alert => view.alert.clone().unwrap_or_default(),
        // Your own HP ticks don't count, as for the party.
        WidgetKind::Me => view.me.as_ref().map(|m| m.name.clone()).unwrap_or_default(),
    }
}

/// One widget's window content.
pub struct WidgetView {
    kind: WidgetKind,
    clock: Entity<FightClock>,
    mode: Mode,
    look: Look,
    /// Draws aura icons from the player's AQW files; `None` keeps letter
    /// chips.
    icons: Option<IconLibrary>,
    hotkey: SharedString,
    last_key: String,
    changed_at: Instant,
    /// Docked outside the game window, where the desktop shows through a
    /// see-through panel.
    docked: bool,
    /// Placed on the right by itself, so its panel hangs from that edge.
    on_right: bool,
    _redraw: Subscription,
}

impl WidgetView {
    pub fn new(
        kind: WidgetKind,
        clock: Entity<FightClock>,
        hotkey: SharedString,
        look: Look,
        icons: Option<IconLibrary>,
        cx: &mut Context<Self>,
    ) -> Self {
        let redraw = cx.observe(&clock, |_, _, cx| cx.notify());
        Self {
            kind,
            clock,
            mode: Mode::Locked,
            look,
            icons,
            hotkey,
            last_key: String::new(),
            changed_at: Instant::now(),
            docked: false,
            on_right: false,
            _redraw: redraw,
        }
    }

    pub fn kind(&self) -> WidgetKind {
        self.kind
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn look(&self) -> Look {
        self.look
    }

    /// True when the widget has something to show in locked mode.
    pub fn has_content(&self, cx: &App) -> bool {
        self.body(cx).is_some()
    }

    /// True when the widget is dimmed for being unchanged. The strip and the
    /// boss's panel don't dim while they count something down.
    pub fn idle(&self, cx: &App) -> bool {
        let counts = matches!(self.kind, WidgetKind::Turns | WidgetKind::Boss)
            && helper::counting(self.clock.read(cx).view());
        !counts
            && !self.solid()
            && self.mode == Mode::Locked
            && !self.look.peeking
            && self.changed_at.elapsed() >= IDLE_AFTER
    }

    /// Drawn on a solid panel that never dims, whatever the opacity
    /// setting: when docked, and for your bars, which stand in for AQW's
    /// own solid portrait.
    pub fn solid(&self) -> bool {
        self.docked || self.kind == WidgetKind::Me
    }

    pub fn set_docked(&mut self, docked: bool, cx: &mut Context<Self>) {
        if self.docked != docked {
            self.docked = docked;
            cx.notify();
        }
    }

    pub fn set_on_right(&mut self, on_right: bool, cx: &mut Context<Self>) {
        if self.on_right != on_right {
            self.on_right = on_right;
            cx.notify();
        }
    }

    fn body(&self, cx: &App) -> Option<AnyElement> {
        let view = self.clock.read(cx).view();
        match self.kind {
            WidgetKind::Boss => boss(view, self.look, self.icons.as_ref()),
            WidgetKind::Party => party(view, self.look, self.icons.as_ref()),
            WidgetKind::Turns => helper::strip(view),
            WidgetKind::Alert => alert(view),
            WidgetKind::Me => me(view, self.look),
        }
    }

    fn note_changes(&mut self, cx: &App) {
        let key = idle_key(self.kind, self.clock.read(cx).view());
        if key != self.last_key {
            self.last_key = key;
            self.changed_at = Instant::now();
        }
    }
}

impl Render for WidgetView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.note_changes(cx);
        let body = self.body(cx);
        let show_body = body.is_some();
        let editing = self.mode == Mode::Edit;
        let look = self.look;
        let strip = (self.kind == WidgetKind::Turns)
            .then(|| self.clock.read(cx).view())
            .and_then(helper::strip_shown);
        // A dashed frame while the strip goes by the clock.
        let unsure = strip.is_some_and(|s| s.unsure.is_some());
        let solid = self.solid();
        let panel_bg = match look.style {
            _ if solid => Some(Hsla::from(rgb(PANEL))),
            Style::Compact => Some(Hsla::from(rgb(PANEL)).opacity(look.opacity)),
            Style::Minimal => None,
        };
        let panel = v_flex()
            .gap_1()
            .px(px(7.))
            .py(px(5.))
            .rounded(px(7.))
            .text_color(rgb(TEXT))
            .when_some(panel_bg, |el, bg| el.bg(bg))
            .map(|el| match (editing, look.style) {
                (true, _) => {
                    el.border_1()
                        .border_color(rgb(GOLD))
                        .child(div().text_size(px(10.)).child(outlined(
                            format!("{} · {} locks", self.kind.name(), self.hotkey),
                            GOLD,
                        )))
                }
                (false, _) if unsure => el.border_1().border_dashed().border_color(rgb(0xffcf70)),
                (false, _) if solid => el
                    .border_1()
                    .border_color(Hsla::from(rgb(0xffffff)).opacity(0.08)),
                (false, Style::Compact) => el
                    .border_1()
                    .border_color(Hsla::from(rgb(0xffffff)).opacity(0.08)),
                (false, Style::Minimal) => el,
            })
            .map(|el| match body {
                Some(body) => el.child(body),
                None => el.child(
                    div()
                        .text_size(px(10.))
                        .child(outlined("Nothing to show yet", DIM)),
                ),
            });
        let show = editing || show_body;
        let opacity = if self.idle(cx) { IDLE_OPACITY } else { 1.0 };
        div()
            .id("widget")
            .size_full()
            .flex()
            .flex_col()
            .map(|el| {
                if self.on_right {
                    el.items_end()
                } else {
                    el.items_start()
                }
            })
            .opacity(opacity)
            .when(editing, |el| {
                el.cursor_move()
                    .window_control_area(WindowControlArea::Drag)
            })
            .when(show, |el| el.child(panel))
    }
}

/// The game area the zone map was measured on, in pixels.
const ZONE_REF: (f32, f32) = (960.0, 585.0);

#[derive(Clone, Copy)]
enum ZoneKind {
    /// AQW's own UI: keep widgets off it.
    Game,
    /// Where the fight happens.
    Fight,
    /// Free for widgets.
    Free,
}

/// AQW's screen layout, measured on 2026-12-17 screenshots of Ultra
/// Ezrajal at about 960 by 585. Approximate: other maps and window sizes
/// move things a little.
const ZONES: [(f32, f32, f32, f32, &str, ZoneKind); 11] = [
    (270., 212., 630., 318., "Fight", ZoneKind::Fight),
    (5., 38., 212., 160., "Your frame and auras", ZoneKind::Game),
    (
        248.,
        58.,
        204.,
        154.,
        "Target frame and boss auras",
        ZoneKind::Game,
    ),
    (440., 64., 84., 22., "Music", ZoneKind::Game),
    (0., 415., 300., 130., "Chat", ZoneKind::Game),
    (342., 526., 272., 59., "Skill bar", ZoneKind::Game),
    (636., 546., 324., 39., "Menu", ZoneKind::Game),
    (5., 202., 236., 208., "Free: left column", ZoneKind::Free),
    (760., 38., 198., 74., "Free: top right", ZoneKind::Free),
    (452., 86., 306., 124., "Free: under Music", ZoneKind::Free),
    (612., 480., 100., 46., "Free", ZoneKind::Free),
];

/// The edit-mode layer over the whole game window: AQW's UI in red, the
/// fight in amber and the free space in green, so widgets can be placed off
/// the game's own UI.
pub struct ZonesView;

impl Render for ZonesView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (rw, rh) = ZONE_REF;
        div()
            .size_full()
            .relative()
            .children(ZONES.iter().map(|&(x, y, w, h, label, kind)| {
                let (border, fill, tag_bg, tag_fg) = match kind {
                    ZoneKind::Game => (
                        RED,
                        Some(pattern_slash(Hsla::from(rgb(RED)).opacity(0.28), 6., 12.)),
                        RED,
                        0xffffff,
                    ),
                    ZoneKind::Fight => (GOLD, None, GOLD, INK),
                    ZoneKind::Free => (
                        GREEN,
                        Some(Background::from(Hsla::from(rgb(GREEN)).opacity(0.10))),
                        GREEN,
                        0x0b1a10,
                    ),
                };
                div()
                    .absolute()
                    .left(relative(x / rw))
                    .top(relative(y / rh))
                    .w(relative(w / rw))
                    .h(relative(h / rh))
                    .rounded(px(4.))
                    .border_2()
                    .border_color(rgb(border))
                    .when(!matches!(kind, ZoneKind::Game), |el| el.border_dashed())
                    .when_some(fill, |el, fill| el.bg(fill))
                    .child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(2.))
                            .px(px(4.))
                            .rounded(px(3.))
                            .bg(rgb(tag_bg))
                            .text_color(rgb(tag_fg))
                            .text_size(px(9.))
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .child(label),
                    )
            }))
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
struct Widget {
    kind: WidgetKind,
    view: Entity<WidgetView>,
    #[cfg(windows)]
    hwnd: isize,
    #[cfg(windows)]
    shown: bool,
    /// Where the controller last put the window, to tell a drag from a move
    /// that followed the game.
    #[cfg(windows)]
    placed: Option<layout::Rect>,
    /// Whether it sits at its docked place, so a drop saves to the right
    /// set of places.
    #[cfg(windows)]
    docked: bool,
}

/// Keeps the widgets on the game window, switches modes and saves
/// positions.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct OverlayController {
    clock: Entity<FightClock>,
    settings: OverlaySettings,
    path: PathBuf,
    mode: Mode,
    widgets: Vec<Widget>,
    #[cfg(windows)]
    hotkey: win::HotkeyListener,
    #[cfg(windows)]
    hotkey_problem: Option<String>,
    #[cfg(windows)]
    game: Option<isize>,
    /// The last foreground window checked, and whether it was the game's.
    #[cfg(windows)]
    checked: Option<(isize, bool)>,
    /// The edit-mode zones window and whether it's showing.
    #[cfg(windows)]
    zones: (isize, bool),
    #[cfg(windows)]
    peek_key: u32,
    look: Look,
    _ticker: Option<Task<()>>,
}

/// Keeps the controller alive for as long as the app runs.
struct Overlay {
    _controller: Entity<OverlayController>,
}
impl Global for Overlay {}

/// How often the widgets catch up with the game window.
#[cfg(windows)]
const FOLLOW_EVERY: std::time::Duration = std::time::Duration::from_millis(33);

fn widget_options(bounds: Bounds<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("battlebook-overlay".into()),
        ..Default::default()
    }
}

/// Opens the widgets for a fight and keeps them running until the app quits.
/// They start locked. The task finishes once every widget window is open.
pub fn open(
    board: FightBoard,
    feed: impl FightFeed,
    speed: f64,
    settings: OverlaySettings,
    path: PathBuf,
    cx: &mut App,
) -> Task<Result<Entity<OverlayController>, String>> {
    let clock = cx.new(|cx| FightClock::new(board, feed, speed, cx));
    let screen = cx
        .primary_display()
        .map(|d| d.bounds())
        .unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), size(px(1280.), px(720.))));
    cx.spawn(async move |cx| {
        let hotkey: SharedString = settings.hotkey.clone().into();
        let look = Look::from_settings(&settings);
        let icons = IconLibrary::start_default();
        // Opened first so the widgets, opened after it, sit above it.
        #[cfg(windows)]
        let zones = {
            let handle = cx
                .update(|cx| cx.open_window(widget_options(screen), |_, cx| cx.new(|_| ZonesView)))
                .await
                .map_err(|e| format!("couldn't open the edit-mode zones: {e}"))?;
            let hwnd = handle
                .update(cx, |_, window, _| win::hwnd_of(window))
                .map_err(|e| e.to_string())??;
            win::show(hwnd, false);
            win::remove_shadow(hwnd)?;
            win::set_click_through(hwnd, true)?;
            hwnd
        };
        // On Windows the first follow moves the widgets onto the game; other
        // systems keep them on the primary display.
        let screen_rect = layout::Rect {
            x: f32::from(screen.origin.x) as i32,
            y: f32::from(screen.origin.y) as i32,
            w: f32::from(screen.size.width) as i32,
            h: f32::from(screen.size.height) as i32,
        };
        let mut widgets = Vec::new();
        for kind in WidgetKind::ALL {
            let s = kind.size();
            let placement = settings
                .widgets
                .get(kind.id())
                .copied()
                .unwrap_or(kind.default_placement());
            let (x, y) = layout::place(
                placement,
                screen_rect,
                f32::from(s.width) as i32,
                f32::from(s.height) as i32,
            );
            let bounds = Bounds {
                origin: point(px(x as f32), px(y as f32)),
                size: s,
            };
            let clock = clock.clone();
            let hotkey = hotkey.clone();
            let icons = icons.clone();
            let handle = cx
                .update(|cx| {
                    cx.open_window(widget_options(bounds), move |_, cx| {
                        cx.new(|cx| WidgetView::new(kind, clock, hotkey, look, icons, cx))
                    })
                })
                .await
                .map_err(|e| format!("couldn't open the {} widget: {e}", kind.name()))?;
            let view = handle
                .update(cx, |_, _, cx| cx.entity())
                .map_err(|e| e.to_string())?;
            #[cfg(windows)]
            let hwnd = {
                let hwnd = handle
                    .update(cx, |_, window, _| win::hwnd_of(window))
                    .map_err(|e| e.to_string())??;
                // Hidden until the game is in front.
                win::show(hwnd, false);
                win::remove_shadow(hwnd)?;
                win::set_click_through(hwnd, true)?;
                hwnd
            };
            widgets.push(Widget {
                kind,
                view,
                #[cfg(windows)]
                hwnd,
                #[cfg(windows)]
                shown: false,
                #[cfg(windows)]
                placed: None,
                #[cfg(windows)]
                docked: false,
            });
        }

        #[cfg(windows)]
        let hotkey = win::HotkeyListener::new(settings::Hotkey::parse(&settings.hotkey)?)?;
        #[cfg(windows)]
        let peek_key = settings::peek_key(&settings.peek_key)?;
        let controller = cx.update(|cx| {
            cx.new(|_| OverlayController {
                clock,
                settings,
                path,
                mode: Mode::Locked,
                widgets,
                #[cfg(windows)]
                hotkey,
                #[cfg(windows)]
                hotkey_problem: None,
                #[cfg(windows)]
                game: None,
                #[cfg(windows)]
                checked: None,
                #[cfg(windows)]
                zones: (zones, false),
                #[cfg(windows)]
                peek_key,
                look,
                _ticker: None,
            })
        });
        cx.update(|cx| {
            #[cfg(windows)]
            controller.update(cx, |c, cx| {
                c._ticker = Some(cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(FOLLOW_EVERY).await;
                        if this.update(cx, |c, cx| c.follow(cx)).is_err() {
                            break;
                        }
                    }
                }));
            });
            cx.set_global(Overlay {
                _controller: controller.clone(),
            });
        });
        Ok(controller)
    })
}

impl OverlayController {
    pub fn clock(&self) -> &Entity<FightClock> {
        &self.clock
    }

    pub fn widgets(&self) -> impl Iterator<Item = &Entity<WidgetView>> {
        self.widgets.iter().map(|w| &w.view)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn settings(&self) -> &OverlaySettings {
        &self.settings
    }

    /// Sets how see-through the panels are, and saves it when `save` is
    /// set (on letting go of the slider, not on every step of a drag).
    pub fn set_opacity(&mut self, opacity: f32, save: bool, cx: &mut Context<Self>) {
        self.settings.opacity = opacity.clamp(settings::MIN_OPACITY, 1.0);
        self.look.opacity = self.settings.opacity;
        self.push_look(cx);
        if save && let Err(e) = self.settings.save(&self.path) {
            eprintln!("battlebook overlay: opacity not saved: {e}");
        }
    }

    /// Turns docking outside the game window on or off, and saves it.
    pub fn set_docked(&mut self, docked: bool) {
        self.settings.docked = docked;
        if let Err(e) = self.settings.save(&self.path) {
            eprintln!("battlebook overlay: docking not saved: {e}");
        }
    }

    /// Says whether AQW's Hide UI is on, which adds the boss HP bar and
    /// your bars, and saves it.
    pub fn set_hide_ui(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.aqw_hide_ui = on;
        self.look.aqw_hide_ui = on;
        self.push_look(cx);
        if let Err(e) = self.settings.save(&self.path) {
            eprintln!("battlebook overlay: Hide UI setting not saved: {e}");
        }
    }

    /// Switches the party list between one-line and two-line rows, and
    /// saves it.
    pub fn set_party_two_lines(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.party_two_lines = on;
        self.look.party_two_lines = on;
        self.push_look(cx);
        if let Err(e) = self.settings.save(&self.path) {
            eprintln!("battlebook overlay: party rows setting not saved: {e}");
        }
    }

    /// Shows or hides the full view, as holding the peek key does.
    pub fn set_peeking(&mut self, peeking: bool, cx: &mut Context<Self>) {
        if self.look.peeking != peeking {
            self.look.peeking = peeking;
            self.push_look(cx);
        }
    }

    fn push_look(&self, cx: &mut Context<Self>) {
        let look = self.look;
        for w in &self.widgets {
            w.view.update(cx, |view, cx| {
                view.look = look;
                cx.notify();
            });
        }
    }

    /// Switches every widget between locked and edit.
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        for w in &self.widgets {
            #[cfg(windows)]
            if let Err(e) = win::set_click_through(w.hwnd, mode == Mode::Locked) {
                eprintln!("battlebook overlay: {e}");
            }
            w.view.update(cx, |view, cx| {
                view.mode = mode;
                cx.notify();
            });
        }
        #[cfg(windows)]
        if mode == Mode::Locked
            && let Some(game) = self.game
        {
            win::focus(game);
        }
    }

    #[cfg(windows)]
    fn is_game(&mut self, hwnd: isize) -> bool {
        if let Some((checked, is_game)) = self.checked
            && checked == hwnd
        {
            return is_game;
        }
        let is_game = win::program_of(hwnd).is_some_and(|program| {
            self.settings
                .game_processes
                .iter()
                .any(|g| g.eq_ignore_ascii_case(&program))
        });
        self.checked = Some((hwnd, is_game));
        is_game
    }

    /// One step of following the game window: finds it, shows or hides the
    /// widgets, handles the hotkey and settles widgets dropped in edit mode.
    #[cfg(windows)]
    fn follow(&mut self, cx: &mut Context<Self>) {
        let ours: Vec<isize> = self.widgets.iter().map(|w| w.hwnd).collect();
        let front = win::foreground();
        if let Some(f) = front
            && !ours.contains(&f)
            && self.is_game(f)
        {
            self.game = Some(f);
        }
        let in_front = front.is_some_and(|f| Some(f) == self.game || ours.contains(&f));

        match self.hotkey.set_active(in_front) {
            Ok(()) => self.hotkey_problem = None,
            Err(e) => {
                let e = format!("hotkey {}: {e}", self.settings.hotkey);
                if self.hotkey_problem.as_ref() != Some(&e) {
                    eprintln!("battlebook overlay: {e}");
                    self.hotkey_problem = Some(e);
                }
            }
        }
        if self.hotkey.take_presses() % 2 == 1 && in_front {
            let next = match self.mode {
                Mode::Locked => Mode::Edit,
                Mode::Edit => Mode::Locked,
            };
            self.set_mode(next, cx);
        }

        let game = self.game.and_then(win::client_rect).filter(|_| in_front);
        let peeking = game.is_some() && self.mode == Mode::Locked && win::key_down(self.peek_key);
        self.set_peeking(peeking, cx);

        let (zones, zones_shown) = self.zones;
        match game.filter(|_| self.mode == Mode::Edit) {
            Some(game) => {
                if win::window_rect(zones) != Some(game) {
                    win::set_bounds(zones, game);
                }
                if !zones_shown {
                    win::show(zones, true);
                    for w in &self.widgets {
                        win::raise(w.hwnd);
                    }
                    self.zones.1 = true;
                }
            }
            None if zones_shown => {
                win::show(zones, false);
                self.zones.1 = false;
            }
            None => {}
        }

        let dragging = self.mode == Mode::Edit && win::left_button_down();
        let screen = self.game.and_then(win::work_area);
        let party_right = self
            .clock
            .read(cx)
            .view()
            .helper
            .as_ref()
            .is_some_and(|h| h.party_side == Side::Right);
        let mut dropped = false;
        for w in &mut self.widgets {
            let visible = game.is_some();
            if w.shown != visible {
                win::show(w.hwnd, visible);
                w.shown = visible;
            }
            let (Some(game), false) = (game, dragging) else {
                continue;
            };
            let Some(now) = win::window_rect(w.hwnd) else {
                continue;
            };
            if self.mode == Mode::Edit && w.placed.is_some_and(|p| p != now) {
                let placement = layout::settle(now, game);
                let places = if w.docked {
                    &mut self.settings.docked_widgets
                } else {
                    &mut self.settings.widgets
                };
                places.insert(w.kind.id().into(), placement);
                dropped = true;
            }
            let moved = self.settings.widgets.get(w.kind.id()).copied();
            // A place you picked stays, whichever side the boss is on.
            let right = w
                .kind
                .right_placement()
                .filter(|_| party_right && moved.is_none());
            let inside = moved.or(right).unwrap_or(w.kind.default_placement());
            let docked = w
                .kind
                .docked_placement()
                .filter(|_| self.settings.docked)
                .map(|p| {
                    self.settings
                        .docked_widgets
                        .get(w.kind.id())
                        .copied()
                        .unwrap_or(p)
                });
            let (x, y, is_docked) =
                layout::choose(docked, inside, game, screen.unwrap_or(game), now.w, now.h);
            let on_right = right.is_some() && !is_docked;
            w.view
                .update(cx, |view, cx| view.set_on_right(on_right, cx));
            if w.docked != is_docked {
                w.docked = is_docked;
                w.view.update(cx, |view, cx| view.set_docked(is_docked, cx));
            }
            if (x, y) != (now.x, now.y) {
                win::move_to(w.hwnd, x, y);
            }
            w.placed = Some(layout::Rect { x, y, ..now });
        }
        if dropped && let Err(e) = self.settings.save(&self.path) {
            eprintln!("battlebook overlay: positions not saved: {e}");
        }
    }
}
