//! The Ultras page: a list of bosses beside one boss's card.
//!
//! A card with recorded timings (`data/ultra_timings.yaml`) shows, top to
//! bottom: the header chips, phase tabs, the timeline strip, tips, a tile
//! per mechanic, debuffs and team. Picking a timeline row selects that
//! mechanic: its tile opens and the tips that go with it are highlighted.
//! Every card keeps its guide lines from `data/ultras.yaml`, with status and
//! sources, behind a toggle.

use battlebook_core::timings::{Axis, BossTimings, Mech, MechKind, Role, Seg, TimingPhase};
use battlebook_core::ultras::group_thousands;
use battlebook_core::{TimingBook, Ultra, UltraBook};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{AppTheme, Palette};

/// Which mechanic is selected on the open tab.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    /// The tab's first big hit, or its first mechanic.
    Default,
    Mech(String),
    Nothing,
}

pub struct UltraCards {
    book: UltraBook,
    timings: TimingBook,
    theme: AppTheme,
    boss: usize,
    phase: usize,
    selection: Selection,
    role: Role,
    guide_open: bool,
}

impl UltraCards {
    pub fn new(book: UltraBook, timings: TimingBook, theme: AppTheme) -> Self {
        Self {
            book,
            timings,
            theme,
            boss: 0,
            phase: 0,
            selection: Selection::Default,
            role: Role::All,
            guide_open: false,
        }
    }

    pub fn set_theme(&mut self, theme: AppTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// The open boss's card id.
    pub fn boss_id(&self) -> &str {
        &self.book.ultras[self.boss].id
    }

    /// Opens the card with this id; false if there's none.
    pub fn pick_boss(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.book.ultras.iter().position(|u| u.id == id) else {
            return false;
        };
        self.boss = ix;
        self.phase = 0;
        self.selection = Selection::Default;
        self.guide_open = false;
        cx.notify();
        true
    }

    pub fn pick_phase(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.phase = ix;
        self.selection = Selection::Default;
        cx.notify();
    }

    /// Selects a mechanic, or clears it when it's already selected.
    pub fn pick_mech(&mut self, id: &str, cx: &mut Context<Self>) {
        self.selection = if self.selected().as_deref() == Some(id) {
            Selection::Nothing
        } else {
            Selection::Mech(id.to_string())
        };
        cx.notify();
    }

    pub fn pick_role(&mut self, role: Role, cx: &mut Context<Self>) {
        self.role = role;
        cx.notify();
    }

    fn timings(&self) -> Option<&BossTimings> {
        self.timings.boss(self.boss_id())
    }

    fn phase(&self) -> Option<&TimingPhase> {
        self.timings().and_then(|t| t.phases.get(self.phase))
    }

    /// The selected mechanic's id, after the default is worked out.
    pub fn selected(&self) -> Option<String> {
        match &self.selection {
            Selection::Mech(id) => Some(id.clone()),
            Selection::Nothing => None,
            Selection::Default => {
                let mechs = &self.phase()?.mechs;
                mechs
                    .iter()
                    .find(|m| m.kind == MechKind::Big)
                    .or(mechs.first())
                    .map(|m| m.id.clone())
            }
        }
    }

    /// The tips shown under the role filter, each with whether it goes
    /// with the selected mechanic.
    pub fn shown_tips(&self) -> Vec<(&battlebook_core::timings::Tip, bool)> {
        let selected = self.selected();
        self.timings()
            .map(|t| {
                t.tips
                    .iter()
                    .filter(|tip| tip.role.shows_under(self.role))
                    .map(|tip| {
                        let lit = selected.as_ref().is_some_and(|s| tip.mechs.contains(s));
                        (tip, lit)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// A boss's name in the list: without the "Ultra " prefix.
pub fn list_name(ultra: &Ultra) -> &str {
    ultra
        .short_name
        .strip_prefix("Ultra ")
        .unwrap_or(&ultra.short_name)
}

/// The tag shown when hovering a boss in the list: its rhythm when it has
/// timings, else that it has none yet.
fn list_tag(ultra: &Ultra, timings: Option<&BossTimings>) -> SharedString {
    match timings {
        Some(t) => t.beat.clone().into(),
        None => format!("{}: no timings yet", ultra.name).into(),
    }
}

/// Colours for one kind of mechanic: the bar, text on the bar, and the
/// darker shade for labels and dashed outlines.
#[derive(Debug, Clone, Copy)]
struct KindLook {
    bar: Hsla,
    on_bar: Hsla,
    label: Hsla,
}

fn kind_look(kind: MechKind, p: &Palette, alt: bool) -> KindLook {
    let c = |hex: u32| Hsla::from(rgb(hex));
    // Dark themes use amber, orange or yellow for their accents, so players
    // get rose there to stay apart from big hits and the boss.
    let (gold, gold_light, gold_label) = if p.dark {
        (0xf08a9c, 0xf7b8c4, 0xf08a9c)
    } else {
        (0xc58a1e, 0xe2b65c, 0x7a5210)
    };
    match kind {
        MechKind::Big => KindLook {
            bar: c(p.bar),
            on_bar: c(p.panel),
            label: c(if p.dark { p.bar } else { p.head }),
        },
        MechKind::Boss => KindLook {
            bar: c(p.accent),
            on_bar: c(p.panel),
            label: c(p.accent),
        },
        MechKind::Player => KindLook {
            bar: c(if alt { gold_light } else { gold }),
            on_bar: c(0x2a1806),
            label: c(gold_label),
        },
        MechKind::Beat => KindLook {
            bar: c(p.track).blend(c(p.muted).opacity(0.5)),
            on_bar: c(p.ink),
            label: c(p.muted),
        },
    }
}

/// Where a segment starts on the track and how wide it is, as fractions.
fn seg_span(seg: &Seg, phase: &TimingPhase) -> (f32, f32) {
    match phase.axis {
        Axis::Time => {
            let at = seg.at.unwrap_or(0.0);
            let len = seg.len.min(phase.span - at).max(0.0);
            (at / phase.span, len / phase.span)
        }
        Axis::Hp => {
            let hp = seg.hp.unwrap_or(100.0);
            let len = seg.len.min(hp).max(0.0);
            ((100.0 - hp) / 100.0, len / 100.0)
        }
    }
}

/// How many parts the gridlines split a track into: sixths of the span on
/// a time axis, 10% steps on an HP axis.
fn divisions(phase: &TimingPhase) -> usize {
    match phase.axis {
        Axis::Time => 6,
        Axis::Hp => 10,
    }
}

/// The labels under the track, one per gridline and one at each end.
pub fn axis_labels(phase: &TimingPhase) -> Vec<String> {
    let n = divisions(phase);
    (0..=n)
        .map(|i| match phase.axis {
            Axis::Hp => format!("{}%", 100 - i * 10),
            Axis::Time => {
                let t = phase.span * i as f32 / n as f32;
                let t = if (t - t.round()).abs() < 0.05 {
                    format!("{}", t.round() as i64)
                } else {
                    format!("{t:.1}")
                };
                if i == n { format!("{t} s") } else { t }
            }
        })
        .collect()
}

pub(crate) fn chip(text: impl Into<SharedString>, bg: Hsla, fg: Hsla) -> Div {
    div()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .child(text.into())
}

pub(crate) fn section_label(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(p.muted))
        .child(text.into())
}

impl UltraCards {
    fn list(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("ultra-list")
            .w(px(148.))
            .flex_shrink_0()
            .h_full()
            .overflow_y_scroll()
            .gap_0p5()
            .child(div().px_2().pb_1().child(section_label("Ultras", p)))
            .children(self.book.ultras.iter().enumerate().map(|(ix, u)| {
                let active = ix == self.boss;
                let timed = self.timings.boss(&u.id);
                let tag = list_tag(u, timed);
                let id = u.id.clone();
                div()
                    .id(("ultra", ix))
                    .min_h(px(36.))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .cursor_pointer()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .map(|el| {
                        if active {
                            el.border_color(
                                Hsla::from(rgb(p.head))
                                    .blend(Hsla::from(rgb(p.panel)).opacity(0.5)),
                            )
                            .bg(rgb(p.panel))
                            .text_color(rgb(p.head))
                            .font_weight(FontWeight::SEMIBOLD)
                        } else {
                            el.border_color(transparent_black())
                                .text_color(rgb(if timed.is_some() { p.ink } else { p.muted }))
                                .hover(|s| s.bg(Hsla::from(rgb(p.panel)).opacity(0.6)))
                        }
                    })
                    .tooltip(move |window, cx| Tooltip::new(tag.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick_boss(&id, cx);
                    }))
                    .child(list_name(u).to_string())
            }))
    }

    fn header(&self, ultra: &Ultra, t: Option<&BossTimings>, p: &Palette) -> impl IntoElement {
        let soft = |hex| Hsla::from(rgb(hex));
        let hp = match (t, ultra.hp) {
            (Some(t), _) => format!("HP {}", t.hp),
            (None, Some(hp)) => format!("HP {}", group_thousands(hp)),
            (None, None) => "HP not in our sources".into(),
        };
        h_flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(p.head))
                    .when_some(self.theme.heading_font(), |el, f| el.font_family(f))
                    .child(ultra.name.clone()),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(chip(hp, soft(p.chip), soft(p.chip_fg)))
                    .child(chip(
                        format!("/join {}", ultra.join),
                        soft(p.chip),
                        soft(p.chip_fg),
                    ))
                    .when_some(t, |el, t| {
                        el.child(chip(t.beat.clone(), soft(p.chip), soft(p.chip_fg)))
                            .child(chip(
                                t.from.clone(),
                                soft(p.ok).opacity(0.16),
                                soft(p.ok).blend(soft(p.ink).opacity(0.35)),
                            ))
                    }),
            )
    }

    fn tabs(&self, t: &BossTimings, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .gap_2()
            .children(t.phases.iter().enumerate().map(|(ix, ph)| {
                let active = ix == self.phase;
                h_flex()
                    .id(("phase", ix))
                    .min_h(px(40.))
                    .px_4()
                    .gap_2()
                    .items_center()
                    .rounded_lg()
                    .border_1()
                    .cursor_pointer()
                    .map(|el| {
                        if active {
                            el.bg(rgb(p.head))
                                .border_color(rgb(p.head))
                                .text_color(rgb(p.panel))
                        } else {
                            el.bg(rgb(p.panel))
                                .border_color(rgb(p.border))
                                .text_color(rgb(p.ink))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_phase(ix, cx)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(ph.label.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(if active {
                                Hsla::from(rgb(p.panel)).opacity(0.8)
                            } else {
                                rgb(p.muted).into()
                            })
                            .child(ph.sub.clone()),
                    )
            }))
    }

    fn legend(&self, p: &Palette) -> impl IntoElement {
        let swatch = |kind: MechKind| {
            let k = kind_look(kind, p, false);
            h_flex()
                .gap_1p5()
                .items_center()
                .child(div().size(px(12.)).rounded_sm().bg(k.bar))
                .child(kind.label())
        };
        h_flex()
            .flex_wrap()
            .gap_3()
            .text_xs()
            .text_color(rgb(p.muted))
            .child(swatch(MechKind::Big))
            .child(swatch(MechKind::Boss))
            .child(swatch(MechKind::Player))
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .size(px(12.))
                            .rounded_sm()
                            .border_1()
                            .border_dashed()
                            .border_color(rgb(p.muted)),
                    )
                    .child("Dashed: estimated or not seen"),
            )
    }

    /// One phase's rows and its axis. `name` tells the fight-wide strip's
    /// rows apart from the tab's.
    fn strip(
        &self,
        name: &'static str,
        phase: &TimingPhase,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.selected();
        let label_w = px(210.);
        let head = match phase.axis {
            Axis::Time => format!("{} · pick a row for its tile and tips", phase.from),
            Axis::Hp => "Boss HP, 100% to 0% · pick a row for its tile and tips".to_string(),
        };
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_3()
                    .px_2()
                    .child(
                        div()
                            .w(label_w)
                            .flex_shrink_0()
                            .child(section_label("Mechanic", p)),
                    )
                    .child(section_label(head, p)),
            )
            .children(phase.mechs.iter().enumerate().map(|(ix, m)| {
                let on = selected.as_deref() == Some(m.id.as_str());
                let id = m.id.clone();
                h_flex()
                    .id((name, ix))
                    .gap_3()
                    .items_center()
                    .min_h(px(40.))
                    .px_2()
                    .py_1()
                    .rounded_lg()
                    .border_1()
                    .cursor_pointer()
                    .map(|el| {
                        if on {
                            el.bg(rgb(p.track)).border_color(rgb(p.border))
                        } else {
                            el.border_color(transparent_black())
                                .hover(|s| s.bg(Hsla::from(rgb(p.track)).opacity(0.5)))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_mech(&id, cx)))
                    .child(
                        h_flex()
                            .w(label_w)
                            .flex_shrink_0()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(m.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(rgb(p.muted))
                                    .child(m.every.clone()),
                            ),
                    )
                    .child(self.track(m, phase, p))
            }))
            .child(
                h_flex()
                    .gap_3()
                    .px_2()
                    .child(div().w(label_w).flex_shrink_0())
                    .child(
                        h_flex()
                            .flex_1()
                            .justify_between()
                            .text_xs()
                            .text_color(rgb(p.muted))
                            .children(axis_labels(phase)),
                    ),
            )
    }

    fn track(&self, m: &Mech, phase: &TimingPhase, p: &Palette) -> impl IntoElement {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .rounded_md()
            .bg(Hsla::from(rgb(p.track)).blend(Hsla::from(rgb(p.panel)).opacity(0.4)))
            .overflow_hidden()
            .children((1..divisions(phase)).map(|i| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(i as f32 / divisions(phase) as f32))
                    .w(px(1.))
                    .bg(rgb(p.border))
            }))
            .children(m.segs.iter().map(|seg| {
                let (left, width) = seg_span(seg, phase);
                let k = kind_look(m.kind, p, seg.alt);
                let label = seg.label.clone().filter(|_| width >= 0.1);
                div()
                    .absolute()
                    .top(px(4.))
                    .h(px(20.))
                    .left(relative(left))
                    .map(|el| {
                        if width > 0.0 {
                            el.w(relative(width)).px_1p5().rounded_sm()
                        } else {
                            el.w(px(3.))
                        }
                    })
                    .border_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .map(|el| {
                        if seg.est {
                            el.border_dashed().border_color(k.label).text_color(k.label)
                        } else {
                            el.bg(k.bar).border_color(k.bar).text_color(k.on_bar)
                        }
                    })
                    .when_some(label, |el, l| el.child(l))
            }))
            .when(m.segs.is_empty(), |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .top(px(5.))
                        .text_xs()
                        .text_color(rgb(p.muted))
                        .child("Not seen in this log yet"),
                )
            })
    }

    fn tips(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let tips = self.shown_tips();
        let role_look = |role: Role| -> (Hsla, Hsla) {
            let c = |hex: u32| Hsla::from(rgb(hex));
            match role {
                Role::All => (c(p.head), c(p.panel)),
                Role::Taunt => (c(p.accent), c(p.panel)),
                Role::Damage => (c(p.bar), c(p.panel)),
                Role::Support => (c(p.chip), c(p.chip_fg)),
            }
        };
        v_flex()
            .gap_2()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(p.panel))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.head))
                            .when_some(self.theme.heading_font(), |el, f| el.font_family(f))
                            .child("Tips · what to do"),
                    )
                    .child(h_flex().flex_wrap().gap_1p5().children(Role::ALL.map(|role| {
                        let active = role == self.role;
                        div()
                            .id(role.filter_label())
                            .min_h(px(30.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded_full()
                            .border_1()
                            .text_sm()
                            .cursor_pointer()
                            .map(|el| {
                                if active {
                                    el.bg(rgb(p.head))
                                        .border_color(rgb(p.head))
                                        .text_color(rgb(p.panel))
                                        .font_weight(FontWeight::SEMIBOLD)
                                } else {
                                    el.border_color(rgb(p.border)).text_color(rgb(p.muted))
                                }
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.pick_role(role, cx)))
                            .child(role.filter_label())
                    }))),
            )
            .children(tips.iter().map(|(tip, lit)| {
                let (bg, fg) = role_look(tip.role);
                h_flex()
                    .gap_3()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .map(|el| {
                        if *lit {
                            el.border_color(rgb(p.head)).bg(rgb(p.track))
                        } else {
                            el.border_color(transparent_black())
                                .bg(Hsla::from(rgb(p.track)).opacity(0.5))
                        }
                    })
                    .child(
                        div()
                            .w(px(84.))
                            .flex_shrink_0()
                            .child(chip(tip.role.label(), bg, fg).font_weight(FontWeight::SEMIBOLD)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(tip.action.clone()))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(rgb(p.muted))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(p.head))
                                            .child("Sign:"),
                                    )
                                    .child(tip.sign.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.border))
                            .text_xs()
                            .text_color(rgb(p.muted))
                            .child(tip.when.clone()),
                    )
            }))
            .when(tips.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(p.muted))
                        .child("No tips for this role yet."),
                )
            })
            .child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(p.border))
                    .text_sm()
                    .text_color(rgb(p.muted))
                    .child("Your team's own tips, like taunt order and class tricks, go here from your notes."),
            )
    }

    fn tiles(&self, phase: &TimingPhase, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected();
        let mut mechs: Vec<&Mech> = phase.mechs.iter().collect();
        mechs.sort_by_key(|m| m.kind.rank());
        v_flex()
            .gap_2()
            .child(section_label(format!("Mechanics · {}", phase.label), p))
            .child(
                div()
                    .grid()
                    .grid_cols(3)
                    .gap_3()
                    .children(mechs.into_iter().enumerate().map(|(ix, m)| {
                        let open = selected.as_deref() == Some(m.id.as_str());
                        let k = kind_look(m.kind, p, false);
                        let id = m.id.clone();
                        v_flex()
                            .gap_1p5()
                            .p_3()
                            .rounded_xl()
                            .border_1()
                            .map(|el| {
                                if open {
                                    el.border_color(rgb(p.head)).bg(rgb(p.track))
                                } else {
                                    el.border_color(rgb(p.border)).bg(rgb(p.panel))
                                }
                            })
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(k.label)
                                    .child(div().size(px(10.)).rounded_full().bg(k.bar))
                                    .child(m.kind.label()),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(m.name.clone()),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(k.label)
                                            .when_some(self.theme.heading_font(), |el, f| {
                                                el.font_family(f)
                                            })
                                            .child(m.every.clone()),
                                    )
                                    .when_some(m.lasts.clone(), |el, l| {
                                        el.child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(p.muted))
                                                .child(format!("lasts {l}")),
                                        )
                                    }),
                            )
                            .child(div().text_sm().child(m.act.clone()))
                            .when(m.more.is_some(), |el| {
                                el.child(
                                    div()
                                        .id(("details", ix))
                                        .self_start()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(rgb(p.border))
                                        .text_xs()
                                        .text_color(rgb(p.head))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.pick_mech(&id, cx)
                                        }))
                                        .child(if open { "Hide details" } else { "Details" }),
                                )
                            })
                            .when_some(m.more.clone().filter(|_| open), |el, more| {
                                el.child(div().text_xs().text_color(rgb(p.muted)).child(more))
                            })
                    })),
            )
    }

    fn bottom(&self, t: &BossTimings, p: &Palette) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .items_start()
            .gap_5()
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(260.))
                    .gap_2()
                    .child(section_label("Debuffs you'll see", p))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .children(t.debuffs.iter().map(|d| {
                                h_flex()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(p.chip))
                                    .text_sm()
                                    .text_color(rgb(p.chip_fg))
                                    .child(d.name.clone())
                                    .child(div().text_xs().child(d.dur.clone()))
                            })),
                    )
                    .when(t.debuffs.is_empty(), |el| {
                        el.child(div().text_sm().text_color(rgb(p.muted)).child("None seen."))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(260.))
                    .gap_2()
                    .child(section_label("Team", p))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .children(t.team.iter().map(|slot| {
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .pl_2()
                                    .pr_1()
                                    .py_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(rgb(p.border))
                                    .text_xs()
                                    .text_color(rgb(p.muted))
                                    .child(slot.role.clone())
                                    .child(chip(
                                        slot.class.clone(),
                                        rgb(p.head).into(),
                                        rgb(p.panel).into(),
                                    ))
                            })),
                    )
                    .when(t.team.is_empty(), |el| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(rgb(p.muted))
                                .child("No comp saved for this fight yet."),
                        )
                    }),
            )
    }

    fn guide_lines(&self, ultra: &Ultra, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.guide_open;
        v_flex()
            .gap_2()
            .child(
                div()
                    .id("guide-lines")
                    .self_start()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(p.border))
                    .text_sm()
                    .text_color(rgb(p.head))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.guide_open = !this.guide_open;
                        cx.notify();
                    }))
                    .child(format!(
                        "{} guide lines with sources ({})",
                        if open { "Hide" } else { "Show" },
                        ultra.facts.len()
                    )),
            )
            .when(open, |el| {
                el.children(ultra.facts.iter().map(|f| {
                    h_flex()
                        .gap_3()
                        .items_start()
                        .py_1()
                        .border_b_1()
                        .border_color(rgb(p.track))
                        .child(
                            div()
                                .w(px(64.))
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(rgb(p.muted))
                                .child(f.kind.label()),
                        )
                        .child(div().flex_1().min_w_0().child(f.text.clone()))
                        .child(
                            v_flex()
                                .w(px(150.))
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(rgb(p.muted))
                                .child(f.status.label())
                                .child(if f.sources.is_empty() {
                                    "(ours)".to_string()
                                } else {
                                    f.sources.join(", ")
                                }),
                        )
                }))
            })
    }
}

impl Render for UltraCards {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let ultra = self.book.ultras[self.boss].clone();
        let timings = self.timings().cloned();
        let phase = self.phase().cloned();
        let card = v_flex()
            .gap_5()
            .p_6()
            .rounded_2xl()
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(p.panel))
            .text_color(rgb(p.ink))
            .child(self.header(&ultra, timings.as_ref(), &p))
            .map(|el| match (&timings, &phase) {
                (Some(t), Some(ph)) => el
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(self.tabs(t, &p, cx))
                            .child(self.legend(&p)),
                    )
                    .when_some(t.fight_wide.clone(), |el, whole| {
                        el.child(
                            v_flex()
                                .gap_1()
                                .child(section_label(format!("{} · {}", whole.label, whole.sub), &p))
                                .child(self.strip("whole", &whole, &p, cx)),
                        )
                    })
                    .child(self.strip("lane", ph, &p, cx))
                    .child(self.tips(&p, cx))
                    .child(self.tiles(ph, &p, cx))
                    .child(self.bottom(t, &p)),
                _ => el.child(
                    v_flex()
                        .gap_2()
                        .p_6()
                        .rounded_xl()
                        .bg(rgb(p.track))
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .when_some(self.theme.heading_font(), |el, f| el.font_family(f))
                                .child("No timings recorded yet"),
                        )
                        .child(
                            div()
                                .text_color(rgb(p.muted))
                                .child("Turn on Record session during this fight. BattleBook fills the card from what the server sends."),
                        ),
                ),
            })
            .child(self.guide_lines(&ultra, &p, cx));
        h_flex()
            .size_full()
            .gap_4()
            .items_start()
            .child(self.list(&p, cx))
            .child(
                div()
                    .id("ultra-card")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .child(card),
            )
    }
}
