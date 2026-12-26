//! Draws the Ultra Helper: the turn strip under Music, and the boss's own
//! panel inside the boss widget. The words come from
//! [`battlebook_core::helper`]; this only lays them out.

use super::{CYAN, DIM, GOLD, INK, SOFT, TEXT, bar, outlined, short_name};
use battlebook_core::board::BoardView;
use battlebook_core::helper::{
    CellKind, CrystalView, CueView, FactRow, Mood, OrderCell, PanelView, QueueRow, StripView,
    TimerRow, TrackCell,
};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The strip's width inside its panel.
pub const STRIP_WIDTH: f32 = 282.;
/// The boss panel's width.
const PANEL_WIDTH: f32 = 184.;
/// The countdowns' font: its digits are easy to tell apart at a glance.
const DIGITS: &str = "Chakra Petch";

const LIGHT_GOLD: u32 = 0xffd98a;
const DEEP_RED: u32 = 0xa3262b;
const TEAL: u32 = 0x1c606c;
/// Speaker's three moves: Truth, Listen and Zone.
const TRUTH: u32 = 0xffa89b;
const LISTEN: u32 = 0x8fe3ee;
const ZONE: u32 = 0xd9b8ff;

/// One look per mood. The words always differ too, so colour never carries
/// it alone.
struct Paint {
    bg: Hsla,
    border: u32,
    dashed: bool,
    text: u32,
    kicker: u32,
    bar: u32,
    /// Drawn on a solid colour, so its text needs no outline.
    solid: bool,
}

fn paint(mood: Mood) -> Paint {
    let clear = |color: u32, a: f32| Hsla::from(rgb(color)).opacity(a);
    match mood {
        Mood::Calm => Paint {
            bg: clear(0xffffff, 0.08),
            border: 0x596273,
            dashed: false,
            text: TEXT,
            kicker: SOFT,
            bar: GOLD,
            solid: false,
        },
        Mood::Soon => Paint {
            bg: clear(GOLD, 0.2),
            border: GOLD,
            dashed: false,
            text: LIGHT_GOLD,
            kicker: TEXT,
            bar: GOLD,
            solid: false,
        },
        Mood::Now => Paint {
            bg: rgb(GOLD).into(),
            border: 0xffe7b0,
            dashed: false,
            text: INK,
            kicker: 0x4a2a0a,
            bar: 0x6e1e24,
            solid: true,
        },
        Mood::Wait => Paint {
            bg: clear(TEAL, 0.62),
            border: LISTEN,
            dashed: true,
            text: 0xddf8fc,
            kicker: 0xbdeaf1,
            bar: LISTEN,
            solid: false,
        },
        Mood::Danger => Paint {
            bg: rgb(DEEP_RED).into(),
            border: 0xffc2b8,
            dashed: false,
            text: 0xffffff,
            kicker: 0xffe1db,
            bar: 0xffffff,
            solid: true,
        },
    }
}

fn mood_text(mood: Mood) -> u32 {
    match mood {
        Mood::Calm => TEXT,
        Mood::Soon | Mood::Now => LIGHT_GOLD,
        Mood::Wait => LISTEN,
        Mood::Danger => TRUTH,
    }
}

fn mood_bar(mood: Mood) -> u32 {
    match mood {
        Mood::Calm => CYAN,
        Mood::Soon | Mood::Now => GOLD,
        Mood::Wait => LISTEN,
        Mood::Danger => 0xff7a6b,
    }
}

fn words(text: impl Into<SharedString>, color: u32, solid: bool) -> Div {
    if solid {
        div()
            .whitespace_nowrap()
            .text_color(rgb(color))
            .child(text.into())
    } else {
        outlined(text, color)
    }
}

/// The strip, once the fight is on or the boss's order is known.
pub fn strip_shown(view: &BoardView) -> Option<&StripView> {
    let helper = view.helper.as_ref()?;
    view.hp.as_ref().map(|_| &helper.strip)
}

/// True while the strip or the panel counts something down, when it stays
/// at full strength instead of dimming.
pub fn counting(view: &BoardView) -> bool {
    view.helper
        .as_ref()
        .is_some_and(|h| h.panel.is_some() || h.strip.focus.is_some() || !h.strip.count.is_empty())
}

pub fn strip(view: &BoardView) -> Option<AnyElement> {
    let s = strip_shown(view)?;
    Some(
        v_flex()
            .w(px(STRIP_WIDTH))
            .gap(px(5.))
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_stretch()
                    .when(!s.now.is_empty(), |el| el.child(now_cell(s)))
                    .child(big_cell(s)),
            )
            .children(s.cue.as_ref().map(cue_row))
            .map(|el| match &s.unsure {
                Some(why) => el.child(
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(rgb(0xffcf70))
                        .text_color(rgb(INK))
                        .text_size(px(11.))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(why.clone()),
                ),
                None => el.when(!s.next.is_empty(), |el| {
                    el.child(
                        h_flex()
                            .gap(px(5.))
                            .items_baseline()
                            .overflow_hidden()
                            .child(small_caps("NEXT"))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .child(outlined(short_name(&s.next, 44), TEXT)),
                            ),
                    )
                }),
            })
            .child(focus_row(s))
            .into_any_element(),
    )
}

fn small_caps(text: &'static str) -> Div {
    div()
        .text_size(px(10.))
        .font_weight(FontWeight::BOLD)
        .child(outlined(text, SOFT))
}

fn now_cell(s: &StripView) -> Div {
    v_flex()
        .w(px(82.))
        .flex_shrink_0()
        .justify_center()
        .gap(px(1.))
        .overflow_hidden()
        .child(small_caps("NOW"))
        .child(
            // A long name such as "Dene's big hit" goes over two lines.
            div()
                .text_size(px(13.))
                .line_height(px(15.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT))
                .child(s.now.clone()),
        )
        .when(!s.now_sub.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(11.))
                    .child(outlined(s.now_sub.clone(), SOFT)),
            )
        })
}

fn big_cell(s: &StripView) -> Div {
    let p = paint(s.mood);
    div()
        .relative()
        .flex_1()
        .min_h(px(50.))
        .px(px(9.))
        .pt(px(4.))
        .pb(px(7.))
        .rounded(px(7.))
        .overflow_hidden()
        .bg(p.bg)
        .border_1()
        .border_color(rgb(p.border))
        .when(p.dashed, |el| el.border_dashed())
        .child(
            v_flex()
                .when(!s.kicker.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .child(words(s.kicker.clone(), p.kicker, p.solid)),
                    )
                })
                .child(
                    h_flex()
                        .gap(px(7.))
                        .items_baseline()
                        .min_h(px(28.))
                        .when(!s.count.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(DIGITS)
                                    .text_size(px(24.))
                                    .line_height(px(27.))
                                    .child(words(s.count.clone(), p.text, p.solid)),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .child(words(s.main.clone(), p.text, p.solid)),
                        ),
                ),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .h(px(3.))
                .w(relative(s.fraction.clamp(0.0, 1.0)))
                .bg(rgb(p.bar)),
        )
}

fn cue_row(cue: &CueView) -> Div {
    let p = paint(cue.mood);
    h_flex()
        .justify_between()
        .gap(px(8.))
        .px(px(8.))
        .py(px(2.))
        .rounded(px(6.))
        .text_size(px(12.))
        .bg(p.bg)
        .border_1()
        .border_color(rgb(p.border))
        .overflow_hidden()
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(words(cue.text.clone(), p.text, p.solid)),
        )
        .child(words(cue.detail.clone(), p.kicker, p.solid))
}

fn focus_row(s: &StripView) -> Div {
    let (name, color) = match (&s.focus, &s.dropped) {
        (Some(f), _) => (format!("Focus: {}", f.name), TEXT),
        (None, Some(who)) => (format!("Focus dropped: {who}"), TRUTH),
        (None, None) if !s.focus_known => ("Focus: not known".to_string(), DIM),
        (None, None) => ("Focus: nobody".to_string(), DIM),
    };
    let fraction = s.focus.as_ref().map_or(0.0, |f| f.fraction);
    h_flex()
        .gap(px(6.))
        .items_center()
        .text_size(px(11.))
        .child(outlined(name, color))
        .child(
            div()
                .flex_1()
                .h(px(4.))
                .rounded(px(2.))
                .bg(Hsla::from(rgb(0xffffff)).opacity(0.18))
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction))
                        .rounded(px(2.))
                        .bg(rgb(GOLD)),
                ),
        )
        .child(
            div().w(px(32.)).font_family(DIGITS).child(outlined(
                s.focus
                    .as_ref()
                    .map(|f| format!("{:.1} s", f.left))
                    .unwrap_or_default(),
                TEXT,
            )),
        )
}

// ------------------------------------------------------------- the panels

pub fn panel(panel: &PanelView) -> AnyElement {
    let el = v_flex().w(px(PANEL_WIDTH)).gap(px(4.));
    match panel {
        PanelView::Timers { rows, track } => el
            .children(rows.iter().map(timer_row))
            .when(!track.is_empty(), |el| {
                el.child(h_flex().gap(px(2.)).children(track.iter().map(track_cell)))
            }),
        PanelView::Speaker {
            queue,
            no_truth,
            no_zone,
            warning,
        } => el
            .child(
                v_flex()
                    .gap(px(1.))
                    .children(queue.iter().enumerate().map(|(n, q)| queue_row(q, n == 0))),
            )
            .child(divider())
            .child(
                div()
                    .text_size(px(10.))
                    .child(outlined("Can't take the next", DIM)),
            )
            .child(cannot("Truth", TRUTH, no_truth))
            .child(cannot("Zone", ZONE, no_zone))
            .children(warning.as_ref().map(|w| warn(w))),
        PanelView::Crystals {
            shatter,
            sides,
            even,
        } => el
            .child(line(shatter, LIGHT_GOLD, 12.))
            .child(
                h_flex()
                    .gap(px(5.))
                    .items_stretch()
                    .children(sides.iter().map(crystal)),
            )
            .when(!even.is_empty(), |el| el.child(line(even, TEXT, 11.))),
        PanelView::Gramiel {
            fraction,
            marks,
            to_go,
            order,
            warning,
        } => el
            .child(
                div()
                    .relative()
                    .h(px(30.))
                    .w_full()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(4.))
                            .w_full()
                            .h(px(9.))
                            .rounded(px(3.))
                            .overflow_hidden()
                            .bg(Hsla::from(rgb(0xffffff)).opacity(0.2))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fraction.clamp(0.0, 1.0)))
                                    .bg(rgb(0xd9483b)),
                            ),
                    )
                    .children(marks.iter().map(|m| {
                        let x = m.at * PANEL_WIDTH;
                        let color = match (m.passed, m.next) {
                            (true, _) => DIM,
                            (_, true) => LIGHT_GOLD,
                            _ => TEXT,
                        };
                        div()
                            .absolute()
                            .left(px(x))
                            .top_0()
                            .child(div().w(px(2.)).h(px(17.)).bg(rgb(TEXT)))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(-10.))
                                    .top(px(16.))
                                    .text_size(px(10.))
                                    .child(outlined(m.label.clone(), color)),
                            )
                    })),
            )
            .child(line(to_go, LIGHT_GOLD, 12.))
            .when(!order.is_empty(), |el| {
                el.child(
                    h_flex()
                        .gap(px(4.))
                        .children(order.iter().enumerate().map(|(n, c)| order_cell(n, c))),
                )
            })
            .children(warning.as_ref().map(|w| warn(w))),
        PanelView::Darkon { act, rows, rule } => el
            .child(
                h_flex().gap(px(4.)).children(
                    [
                        ("Act I", "to 70%"),
                        ("Act II", "to 20%"),
                        ("Act III", "bar 2"),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(n, (name, sub))| act_tab(name, sub, n as u32 + 1 == *act)),
                ),
            )
            .children(rows.iter().map(fact_row))
            .when_some(rule.as_ref(), |el, (rule, mood)| {
                el.child(divider()).child(match mood {
                    Mood::Danger => warn(rule),
                    _ => line(rule, SOFT, 10.),
                })
            }),
    }
    .into_any_element()
}

fn line(text: &str, color: u32, size: f32) -> Div {
    div()
        .text_size(px(size))
        .child(outlined(text.to_string(), color))
}

fn divider() -> Div {
    div()
        .h(px(1.))
        .w_full()
        .bg(Hsla::from(rgb(0xffffff)).opacity(0.2))
}

/// A red box that wraps.
fn warn(text: &str) -> Div {
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(rgb(DEEP_RED))
        .text_color(rgb(0xffffff))
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .child(text.to_string())
}

fn timer_row(row: &TimerRow) -> Div {
    v_flex()
        .gap(px(2.))
        .child(
            h_flex()
                .justify_between()
                .text_size(px(12.))
                .child(outlined(row.name.clone(), TEXT))
                .child(
                    div()
                        .font_family(DIGITS)
                        .child(outlined(row.at.clone(), LIGHT_GOLD)),
                ),
        )
        .child(bar(px(PANEL_WIDTH), row.fraction, mood_bar(row.mood)))
}

fn track_cell(cell: &TrackCell) -> Div {
    let (bg, fg) = match cell.kind {
        CellKind::Press => (GOLD, INK),
        CellKind::Platform => (DEEP_RED, 0xffffff),
        CellKind::Decay => (0x2f6a74, 0xffffff),
        CellKind::Auto => (0x281818, 0xffffff),
    };
    div()
        .flex_1()
        .h(px(20.))
        .rounded(px(4.))
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .map(|el| match (cell.missed, cell.now) {
            (true, _) => el.border_color(rgb(0xffcf70)).border_dashed(),
            (false, true) => el.border_color(rgb(TEXT)),
            _ => el.border_color(Hsla::from(rgb(0xffffff)).opacity(0.2)),
        })
        .when(cell.past, |el| el.opacity(0.55))
        .child(cell.code.clone())
}

fn queue_row(row: &QueueRow, first: bool) -> Div {
    let color = match row.code.as_str() {
        "T" => TRUTH,
        "L" => LISTEN,
        _ => ZONE,
    };
    h_flex()
        .gap(px(6.))
        .h(px(20.))
        .px(px(4.))
        .items_center()
        .rounded(px(4.))
        .text_size(px(12.))
        .when(first, |el| el.bg(Hsla::from(rgb(0xffffff)).opacity(0.16)))
        .child(
            div()
                .size(px(15.))
                .flex_shrink_0()
                .rounded(px(3.))
                .bg(rgb(color))
                .text_color(rgb(INK))
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(row.code.clone()),
        )
        .child(
            div()
                .w(px(38.))
                .flex_shrink_0()
                .child(outlined(row.name.clone(), TEXT)),
        )
        .child(
            h_flex()
                .flex_1()
                .gap(px(3.))
                .when(row.you, |el| el.font_weight(FontWeight::BOLD))
                .child(outlined(
                    row.who.clone(),
                    if row.you { LIGHT_GOLD } else { TEXT },
                ))
                .when(row.blocked, |el| el.child(outlined("!", 0xff8a7c))),
        )
        .child(
            div()
                .font_family(DIGITS)
                .child(outlined(row.at.clone(), TEXT)),
        )
}

fn cannot(what: &'static str, color: u32, who: &str) -> Div {
    h_flex()
        .gap(px(5.))
        .text_size(px(11.))
        .items_start()
        .child(
            div()
                .w(px(32.))
                .flex_shrink_0()
                .font_weight(FontWeight::BOLD)
                .child(outlined(what, color)),
        )
        // This one can be long, so it wraps instead of having an outline.
        .child(div().flex_1().text_color(rgb(TEXT)).child(who.to_string()))
}

fn crystal(c: &CrystalView) -> Div {
    v_flex()
        .flex_1()
        .px(px(5.))
        .py(px(4.))
        .gap(px(2.))
        .rounded(px(6.))
        .overflow_hidden()
        .bg(Hsla::from(rgb(0xffffff)).opacity(0.06))
        .border_1()
        .map(|el| {
            if c.you {
                el.border_color(rgb(GOLD))
            } else {
                el.border_color(Hsla::from(rgb(0xffffff)).opacity(0.2))
            }
        })
        .when(c.down, |el| el.opacity(0.55))
        .child(line(&c.side.to_uppercase(), SOFT, 10.))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::BOLD)
                .child(outlined(
                    short_name(&c.who, 10),
                    if c.you { LIGHT_GOLD } else { TEXT },
                )),
        )
        .child(line(&short_name(&c.then, 13), SOFT, 10.))
        .child(bar(px(74.), c.fraction, LISTEN))
        .child(line(&c.hp, TEXT, 11.))
        .child(line(&c.focus, SOFT, 10.))
}

fn order_cell(n: usize, c: &OrderCell) -> Div {
    let fg = if c.holding { INK } else { TEXT };
    v_flex()
        .flex_1()
        .h(px(32.))
        .rounded(px(5.))
        .items_center()
        .justify_center()
        .overflow_hidden()
        .border_1()
        .border_color(if c.next {
            rgb(0xffe7b0).into()
        } else {
            Hsla::from(rgb(0xffffff)).opacity(0.2)
        })
        .when(c.next, |el| el.border_2())
        .bg(if c.holding {
            rgb(GOLD).into()
        } else {
            Hsla::from(rgb(0xffffff)).opacity(0.08)
        })
        .text_color(rgb(fg))
        .child(div().text_size(px(9.)).child(format!("T{}", n + 1)))
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .whitespace_nowrap()
                .child(c.name.clone()),
        )
}

fn act_tab(name: &'static str, sub: &'static str, on: bool) -> Div {
    v_flex()
        .flex_1()
        .h(px(32.))
        .rounded(px(5.))
        .items_center()
        .justify_center()
        .border_1()
        .border_color(if on {
            rgb(0xffe7b0).into()
        } else {
            Hsla::from(rgb(0xffffff)).opacity(0.2)
        })
        .bg(if on {
            rgb(GOLD).into()
        } else {
            Hsla::from(rgb(0xffffff)).opacity(0.08)
        })
        .text_color(rgb(if on { INK } else { TEXT }))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::BOLD)
                .child(name),
        )
        .child(div().text_size(px(10.)).child(sub))
}

fn fact_row(row: &FactRow) -> Div {
    h_flex()
        .justify_between()
        .gap(px(6.))
        .text_size(px(12.))
        .child(outlined(row.name.clone(), SOFT))
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(outlined(row.value.clone(), mood_text(row.mood))),
        )
}
