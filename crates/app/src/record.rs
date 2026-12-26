//! The Live Mode panel in the main window (the `live` feature). Start
//! reads your own game traffic and drives the overlay widgets from it; Stop
//! saves a cleaned log and a list of the commands the parser didn't read.
//! Read-only: nothing is sent, changed or blocked.

use crate::live_feed::{LiveSource, ParsedFeed};
use crate::plan::PlanPanel;
use crate::widgets::{self, OverlayController, settings::OverlaySettings};
use battlebook_core::UltraBook;
use battlebook_core::board::FightBoard;
use battlebook_live::capture::Capture;
use battlebook_live::recorder::{self, Recorder, Saved};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often the panel redraws its counts while recording.
const REDRAW_EVERY: Duration = Duration::from_millis(500);

/// Where recordings go: a "recordings" folder beside the program.
fn recordings_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("recordings")
}

pub struct RecordPanel {
    book: UltraBook,
    capture: Result<Capture, String>,
    names: Entity<InputState>,
    recorder: Option<Recorder>,
    source: LiveSource,
    /// Whether the overlay widgets are open (or opening). They stay open
    /// once opened and go blank between recordings.
    overlay: bool,
    controller: Option<Entity<OverlayController>>,
    opacity: Entity<SliderState>,
    /// The overlay's docking, Hide UI and party row switches, as last set.
    docked: bool,
    hide_ui: bool,
    two_lines: bool,
    /// The Ultra Helper's block under the panel.
    plan: Entity<PlanPanel>,
    status: SharedString,
    saved: Option<Saved>,
    _ticker: Task<()>,
    _opacity_changes: Subscription,
}

impl RecordPanel {
    pub fn new(book: UltraBook, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let names = cx.new(|cx| {
            InputState::new(window, cx).placeholder(
                "Names to swap for player1, player2 in the saved log, separated by commas",
            )
        });
        let plan_path = crate::helper_settings::default_path().ok();
        let plan = cx.new(|cx| PlanPanel::new(&book, plan_path, window, cx));
        let capture = Capture::load();
        let status = match &capture {
            Ok(c) => format!("Ready. Capture driver: {}", c.version()),
            Err(e) => e.clone(),
        };
        let start = OverlaySettings::load_default()
            .map(|(s, _)| s)
            .unwrap_or_default();
        let start_opacity = start.opacity;
        let opacity = cx.new(|_| {
            SliderState::new()
                .min(widgets::settings::MIN_OPACITY)
                .max(1.0)
                .step(0.05)
                .default_value(start_opacity)
        });
        let opacity_changes = cx.subscribe(&opacity, |this, _, event: &SliderEvent, cx| {
            let (value, save) = match event {
                SliderEvent::Change(v) => (v.start(), false),
                SliderEvent::Release(v) => (v.start(), true),
            };
            this.set_opacity(value, save, cx);
        });
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REDRAW_EVERY).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Self {
            book,
            capture,
            names,
            recorder: None,
            source: LiveSource::default(),
            overlay: false,
            controller: None,
            opacity,
            docked: start.docked,
            hide_ui: start.aqw_hide_ui,
            two_lines: start.party_two_lines,
            plan,
            status: status.into(),
            saved: None,
            _ticker: ticker,
            _opacity_changes: opacity_changes,
        }
    }

    /// The overlay opacity slider: the open widgets follow it as it moves,
    /// and the settings file gets it when the slider is let go.
    fn set_opacity(&mut self, value: f32, save: bool, cx: &mut Context<Self>) {
        if let Some(controller) = &self.controller {
            controller.update(cx, |c, cx| c.set_opacity(value, save, cx));
        } else if save {
            let saved = OverlaySettings::load_default().and_then(|(mut settings, path)| {
                settings.opacity = value;
                settings.save(&path)
            });
            if let Err(e) = saved {
                self.status = format!("The overlay opacity wasn't saved: {e}").into();
            }
        }
        cx.notify();
    }

    /// Changes an overlay setting: through the open widgets when there are
    /// any, which save it, else straight in the settings file.
    fn change_overlay(
        &mut self,
        what: &str,
        in_file: impl FnOnce(&mut OverlaySettings),
        live: impl FnOnce(&mut OverlayController, &mut Context<OverlayController>),
        cx: &mut Context<Self>,
    ) {
        if let Some(controller) = &self.controller {
            controller.update(cx, live);
        } else {
            let saved = OverlaySettings::load_default().and_then(|(mut settings, path)| {
                in_file(&mut settings);
                settings.save(&path)
            });
            if let Err(e) = saved {
                self.status = format!("The {what} setting wasn't saved: {e}").into();
            }
        }
        cx.notify();
    }

    fn set_docked(&mut self, on: bool, cx: &mut Context<Self>) {
        self.docked = on;
        self.change_overlay("docking", |s| s.docked = on, |c, _| c.set_docked(on), cx);
    }

    fn set_hide_ui(&mut self, on: bool, cx: &mut Context<Self>) {
        self.hide_ui = on;
        self.change_overlay(
            "Hide UI",
            |s| s.aqw_hide_ui = on,
            |c, cx| c.set_hide_ui(on, cx),
            cx,
        );
    }

    fn set_two_lines(&mut self, on: bool, cx: &mut Context<Self>) {
        self.two_lines = on;
        self.change_overlay(
            "party rows",
            |s| s.party_two_lines = on,
            |c, cx| c.set_party_two_lines(on, cx),
            cx,
        );
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let capture = match &self.capture {
            Ok(c) => c,
            Err(e) => {
                self.status = e.clone().into();
                cx.notify();
                return;
            }
        };
        match Recorder::start(capture) {
            Ok(recorder) => {
                self.source.set(Some(recorder.session()));
                self.recorder = Some(recorder);
                self.saved = None;
                self.status = "Recording. Join an Ultra: the overlay picks its card when you enter the room. Press Mark event at moments you want to find later.".into();
                if !self.overlay {
                    self.open_overlay(cx);
                }
            }
            Err(e) => self.status = e.into(),
        }
        cx.notify();
    }

    fn open_overlay(&mut self, cx: &mut Context<Self>) {
        let (settings, path) = match OverlaySettings::load_default() {
            Ok(loaded) => loaded,
            Err(e) => {
                self.status =
                    format!("Recording, but the overlay settings didn't load: {e}").into();
                return;
            }
        };
        let feed = ParsedFeed::live(self.source.clone(), self.book.clone())
            .with_plan(self.plan.read(cx).plan());
        let opening = widgets::open(FightBoard::untitled(""), feed, 1.0, settings, path, cx);
        self.overlay = true;
        cx.spawn(async move |this, cx| {
            let opened = opening.await;
            let _ = this.update(cx, |this, cx| {
                match opened {
                    Ok(controller) => this.controller = Some(controller),
                    Err(e) => {
                        this.overlay = false;
                        this.status = format!("Recording, but the overlay didn't open: {e}").into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mark(&mut self, cx: &mut Context<Self>) {
        if let Some(n) = self.recorder.as_ref().and_then(Recorder::mark) {
            self.status = format!("Marked event {n}.").into();
        }
        cx.notify();
    }

    fn stop_and_save(&mut self, cx: &mut Context<Self>) {
        let Some(running) = self.recorder.take() else {
            return;
        };
        self.source.set(None);
        let session = running.stop();
        let names = recorder::split_names(&self.names.read(cx).value());
        let result = session
            .lock()
            .map_err(|_| "The recording's data was lost.".to_string())
            .and_then(|s| {
                let verdict = s.verdict().describe();
                recorder::save(&s, &names, &recordings_dir()).map(|saved| (verdict, saved))
            });
        match result {
            Ok((verdict, saved)) => {
                self.status = format!("{verdict} Saved the cleaned log.").into();
                self.saved = Some(saved);
            }
            Err(e) => self.status = e.into(),
        }
        cx.notify();
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    border: Hsla,
    hover: Hsla,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(border)
        .when(enabled, |el| el.hover(|s| s.bg(hover)).cursor_pointer())
        .when(!enabled, |el| el.opacity(0.4))
        .child(label)
}

impl Render for RecordPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, hover, muted, danger, accent) = {
            let theme = cx.theme();
            (
                theme.border,
                theme.title_bar,
                theme.muted_foreground,
                theme.danger,
                theme.warning,
            )
        };
        let running = self.recorder.is_some();
        let ready = self.capture.is_ok() && !running;
        let status_color = if self.capture.is_ok() { accent } else { danger };
        let (lines, problems) = match &self.recorder {
            Some(r) => (r.status(), r.problems()),
            None => (Vec::new(), Vec::new()),
        };
        let live = v_flex()
            .gap_1()
            .mx_2()
            .my_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(border)
            .child(
                h_flex()
                    .gap_2()
                    .items_baseline()
                    .child(div().font_weight(FontWeight::BOLD).child("Live Mode"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("Reads your own game traffic for the overlay. It never sends, changes or blocks anything. Using outside tools with AQW is at your own risk."),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.names)))
                    .child(button("record-start", "Start", ready, border, hover).when(ready, |el| {
                        el.on_click(cx.listener(|this, _, _, cx| this.start(cx)))
                    }))
                    .child(button("record-mark", "Mark event", running, border, hover).when(running, |el| {
                        el.on_click(cx.listener(|this, _, _, cx| this.mark(cx)))
                    }))
                    .child(button("record-stop", "Stop and save", running, border, hover).when(running, |el| {
                        el.on_click(cx.listener(|this, _, _, cx| this.stop_and_save(cx)))
                    }))
                    .when_some(self.saved.clone(), |el, saved| {
                        el.child(
                            button("record-show", "Show the log", true, border, hover)
                                .on_click(move |_, _, cx| cx.reveal_path(&saved.log)),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().text_xs().child("Overlay opacity"))
                    .child(
                        div()
                            .w(px(160.))
                            .child(Slider::new(&self.opacity).accessibility_label("Overlay opacity")),
                    )
                    .child(div().text_xs().text_color(muted).child(format!(
                        "{}%",
                        (self.opacity.read(cx).value().start() * 100.0).round() as u32
                    ))),
            )
            .child(
                h_flex()
                    .gap_4()
                    .text_xs()
                    .child(
                        Checkbox::new("overlay-docked")
                            .label("Dock widgets outside the game window")
                            .checked(self.docked)
                            .on_click(cx.listener(|this, on: &bool, _, cx| this.set_docked(*on, cx))),
                    )
                    .child(
                        Checkbox::new("overlay-hide-ui")
                            .label("I play with AQW's Hide UI on")
                            .checked(self.hide_ui)
                            .on_click(cx.listener(|this, on: &bool, _, cx| this.set_hide_ui(*on, cx))),
                    )
                    .child(
                        Checkbox::new("overlay-party-two-lines")
                            .label("Two-line party rows")
                            .checked(self.two_lines)
                            .on_click(cx.listener(|this, on: &bool, _, cx| this.set_two_lines(*on, cx))),
                    ),
            )
            .child(div().text_xs().text_color(status_color).child(self.status.clone()))
            .children(lines.into_iter().map(|l| div().text_xs().child(l)))
            .when_some(self.saved.as_ref(), |el, saved| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format!("{} and {}", saved.log.display(), saved.unread.display())),
                )
            })
            .children(
                problems
                    .into_iter()
                    .map(|p| div().text_xs().text_color(danger).child(p)),
            );
        div()
            .id("live-mode")
            .size_full()
            .overflow_y_scroll()
            .child(live)
            .child(self.plan.clone())
    }
}
