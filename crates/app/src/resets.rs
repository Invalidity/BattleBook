//! The Resets page: countdowns to AQW's weekly and daily resets, and a
//! checklist of the Ultras done since. A tick clears itself when that
//! Ultra's reset passes.
//!
//! The ticks are kept in `resets.json` beside the app's settings
//! (`%APPDATA%\BattleBook\resets.json`). BattleBook doesn't read the
//! game's quests, so the player ticks an Ultra themselves.

use std::path::{Path, PathBuf};
use std::time::Duration;

use battlebook_core::resets::{ResetError, countdown, local_time};
use battlebook_core::{Checklist, ResetBook, ResetKind, Ultra, UltraBook};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::theme::{AppTheme, Palette};
use crate::ultra_cards::list_name;

/// How often the countdowns redraw.
const REDRAW_EVERY: Duration = Duration::from_secs(1);

/// The panels' widths side by side. The daily panel takes the rest of the
/// row, and drops under the weekly one when less than its minimum is left.
const WEEKLY_WIDTH: Pixels = px(300.);
const DAILY_MIN_WIDTH: Pixels = px(330.);

/// The narrowest a boss's row gets before its list drops to one column. It
/// fits the longest names, such as "Warlord Icewing".
const ROW_MIN_WIDTH: Pixels = px(135.);

pub struct ResetsPage {
    ultras: Vec<Ultra>,
    /// The reset rules, or why they couldn't be loaded.
    rules: Result<ResetBook, SharedString>,
    checklist: Checklist,
    /// Where the ticks are saved; `None` keeps them for this run only.
    path: Option<PathBuf>,
    /// Why the ticks couldn't be read or saved.
    problem: Option<SharedString>,
    /// The player's own time zone, or `None` when the system doesn't say.
    zone: Option<TimeZone>,
    theme: AppTheme,
    sources_open: bool,
    _ticker: Task<()>,
}

impl ResetsPage {
    /// The page, with its ticks read from `path`.
    pub fn new(
        book: &UltraBook,
        rules: Result<ResetBook, ResetError>,
        path: Option<PathBuf>,
        theme: AppTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let (checklist, path, problem) = match path {
            None => (Checklist::default(), None, None),
            Some(path) => match load(&path) {
                Ok(list) => (list, Some(path), None),
                // Leave a file that can't be read as it is: saving over it
                // would lose what it holds.
                Err(e) => (
                    Checklist::default(),
                    None,
                    Some(format!("{e}. New ticks last until you close BattleBook.").into()),
                ),
            },
        };
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REDRAW_EVERY).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Self {
            ultras: book.ultras.clone(),
            rules: rules.map_err(|e| e.to_string().into()),
            checklist,
            path,
            problem,
            zone: TimeZone::try_system().ok().filter(|z| !z.is_unknown()),
            theme,
            sources_open: false,
            _ticker: ticker,
        }
    }

    pub fn set_theme(&mut self, theme: AppTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Why the ticks couldn't be read or saved, if they couldn't.
    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    /// Whether the Ultra with this card id is ticked at `now`.
    pub fn is_done(&self, id: &str, now: Timestamp) -> bool {
        let (Ok(rules), Some(ultra)) = (&self.rules, self.ultras.iter().find(|u| u.id == id))
        else {
            return false;
        };
        self.checklist.is_done(rules, id, ultra.reset, now)
    }

    /// Ticks or unticks an Ultra and saves the list.
    pub fn set_done(&mut self, id: &str, done: bool, now: Timestamp, cx: &mut Context<Self>) {
        self.checklist.set(id, done, now);
        if let Some(path) = &self.path {
            self.problem = save(&self.checklist, path)
                .err()
                .map(|e| format!("The tick wasn't saved: {e}").into());
        }
        cx.notify();
    }

    /// One reset's panel: its countdown and its Ultras.
    fn panel(
        &self,
        rules: &ResetBook,
        kind: ResetKind,
        now: Timestamp,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let next = rules.next(kind, now);
        let ultras: Vec<&Ultra> = self.ultras.iter().filter(|u| u.reset == kind).collect();
        let done = |u: &Ultra| self.checklist.is_done(rules, &u.id, kind, now);
        let count = ultras.iter().filter(|u| done(u)).count();
        let share = count as f32 / ultras.len().max(1) as f32;
        v_flex()
            .p_5()
            .gap_3()
            .rounded_xl()
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(p.panel))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .items_baseline()
                    .gap_x_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.head))
                            .when_some(self.theme.heading_font(), |el, f| el.font_family(f))
                            .child(format!("{} Ultras", kind.label())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(p.muted))
                            .child(format!("{count} of {} done", ultras.len())),
                    ),
            )
            .child(
                v_flex()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(countdown(now.duration_until(next))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(p.muted))
                            .child(match &self.zone {
                                Some(zone) => {
                                    format!("Resets {}, your time", local_time(next, zone))
                                }
                                None => "until the reset".to_string(),
                            }),
                    ),
            )
            .child(
                div()
                    .h(px(6.))
                    .w_full()
                    .rounded_full()
                    .bg(rgb(p.track))
                    .child(
                        div()
                            .h_full()
                            .w(relative(share))
                            .rounded_full()
                            .bg(rgb(p.ok)),
                    ),
            )
            .child(
                // Two columns where they fit, else one.
                h_flex()
                    .flex_wrap()
                    .gap_x_4()
                    .children(ultras.iter().map(|u| {
                        let on = done(u);
                        let id = u.id.clone();
                        let join: SharedString = format!("/join {}", u.join).into();
                        div()
                            .id(SharedString::from(format!("reset-row-{}", u.id)))
                            .debug_selector(|| format!("reset-row-{}", u.id))
                            .min_h(px(34.))
                            .flex()
                            .items_center()
                            .flex_basis(relative(0.4))
                            .flex_grow_1()
                            .min_w(ROW_MIN_WIDTH)
                            .overflow_hidden()
                            .when(on, |el| el.opacity(0.6))
                            .tooltip(move |window, cx| Tooltip::new(join.clone()).build(window, cx))
                            .child(
                                Checkbox::new(SharedString::from(format!("reset-{}", u.id)))
                                    .label(list_name(u).to_string())
                                    .checked(on)
                                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                        this.set_done(&id, *on, Timestamp::now(), cx);
                                    })),
                            )
                    })),
            )
    }

    /// Where the reset times come from, behind a toggle.
    fn sources(&self, rules: &ResetBook, p: &Palette, cx: &mut Context<Self>) -> Div {
        let open = self.sources_open;
        let title = |id: &String| {
            let source = rules.sources.iter().find(|s| s.id == *id);
            source.map_or_else(|| id.clone(), |s| s.title.clone())
        };
        v_flex()
            .gap_2()
            .text_xs()
            .text_color(rgb(p.muted))
            .child(
                div()
                    .id("reset-sources")
                    .self_start()
                    .cursor_pointer()
                    .underline()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sources_open = !this.sources_open;
                        cx.notify();
                    }))
                    .child(if open {
                        "Hide where these times come from"
                    } else {
                        "Where these times come from"
                    }),
            )
            .when(open, |el| {
                el.children(rules.facts.iter().map(|f| {
                    let from: Vec<String> = f.sources.iter().map(title).collect();
                    v_flex()
                        .py_1()
                        .border_t_1()
                        .border_color(rgb(p.track))
                        .child(div().text_color(rgb(p.ink)).child(format!(
                            "{} ({})",
                            f.text,
                            f.status.label()
                        )))
                        .children(f.note.clone())
                        .child(from.join(" · "))
                }))
            })
    }
}

impl Render for ResetsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let danger = cx.theme().danger;
        let now = Timestamp::now();
        let rules = self.rules.clone();
        v_flex()
            .id("resets")
            .size_full()
            .overflow_y_scroll()
            .gap_4()
            .text_color(rgb(p.ink))
            .when_some(self.problem.clone(), |el, problem| {
                el.child(div().text_color(danger).child(problem))
            })
            .map(|el| match &rules {
                Err(problem) => el.child(div().text_color(danger).child(problem.clone())),
                Ok(rules) => el
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .flex_wrap()
                            .items_start()
                            .gap_4()
                            // Side by side, the daily panel takes nearly all
                            // the spare width. On its own row, each fills it.
                            .child(
                                self.panel(rules, ResetKind::Weekly, now, &p, cx)
                                    .debug_selector(|| "resets-weekly".into())
                                    .flex_basis(WEEKLY_WIDTH)
                                    .min_w_0()
                                    .flex_grow(1.),
                            )
                            .child(
                                self.panel(rules, ResetKind::Daily, now, &p, cx)
                                    .debug_selector(|| "resets-daily".into())
                                    .flex_basis(DAILY_MIN_WIDTH)
                                    .min_w_0()
                                    .flex_grow(1000.),
                            ),
                    )
                    .child(div().text_xs().text_color(rgb(p.muted)).child(
                        "Tick an Ultra once you've turned in its quest. BattleBook can't see your quests, and keeps your ticks on this PC. They clear at the reset.",
                    ))
                    .child(self.sources(rules, &p, cx)),
            })
    }
}

/// Reads the ticks, or gives an empty list when there's no file.
fn load(path: &Path) -> Result<Checklist, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Checklist::from_json(&text)
            .map_err(|e| format!("{} doesn't parse: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Checklist::default()),
        Err(e) => Err(format!("Can't read {}: {e}", path.display())),
    }
}

fn save(list: &Checklist, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, list.to_json() + "\n")
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}
