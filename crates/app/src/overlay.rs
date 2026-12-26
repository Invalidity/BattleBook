//! Overlay test: a see-through, always-on-top window that can let clicks
//! pass through to whatever is underneath, plus a small control window that
//! turns click-through on and off.
//!
//! The callouts are test data on a fixed loop. Nothing here reads the game.
//! See docs/wiki/Overlay-plan.md for what this test is meant to answer.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};

/// How often the test loop calls a taunt.
pub const TAUNT_EVERY: Duration = Duration::from_secs(8);
/// How often the test loop switches phase.
pub const PHASE_EVERY: Duration = Duration::from_secs(30);

const PHASE_1: &str = "Phase 1: push him to 70% within 72 seconds";
const PHASE_2: &str = "Phase 2: his crits heal him if one player taunts twice";

/// What the overlay shows at a moment in the test loop.
#[derive(Debug, Clone, PartialEq)]
pub struct Callouts {
    pub phase: &'static str,
    pub taunt: String,
    pub taunt_now: bool,
}

/// Works out the test callouts for a time since the overlay opened.
pub fn callouts(elapsed: Duration) -> Callouts {
    let phase = if (elapsed.as_secs() / PHASE_EVERY.as_secs()).is_multiple_of(2) {
        PHASE_1
    } else {
        PHASE_2
    };
    let every = TAUNT_EVERY.as_secs_f32();
    let turn = (elapsed.as_secs_f32() / every) as u64;
    let left = every - elapsed.as_secs_f32() % every;
    let who = if turn.is_multiple_of(2) {
        "player1"
    } else {
        "player2"
    };
    let taunt_now = left <= 1.0;
    let taunt = if taunt_now {
        format!("Taunt now: {who}")
    } else {
        format!("Taunt in {}s: {who}", left.ceil() as u32)
    };
    Callouts {
        phase,
        taunt,
        taunt_now,
    }
}

/// How the overlay handles mouse clicks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickThrough {
    /// Clicks land on the overlay, and it can be dragged.
    Off,
    /// `WS_EX_LAYERED` and `WS_EX_TRANSPARENT`: the usual Windows way.
    Layered,
    /// `WS_EX_TRANSPARENT` alone: a second try in case layered hides the
    /// overlay's drawing.
    TransparentOnly,
}

// Extended window style bits, as in the Windows SDK.
const WS_EX_TOPMOST: isize = 0x8;
const WS_EX_TRANSPARENT: isize = 0x20;
const WS_EX_TOOLWINDOW: isize = 0x80;
const WS_EX_LAYERED: isize = 0x8_0000;
const WS_EX_NOREDIRECTIONBITMAP: isize = 0x20_0000;

/// Names the extended style bits this test cares about.
pub fn describe_styles(styles: isize) -> String {
    let names: Vec<&str> = [
        (WS_EX_TOPMOST, "on top"),
        (WS_EX_TOOLWINDOW, "tool window"),
        (WS_EX_LAYERED, "layered"),
        (WS_EX_TRANSPARENT, "click-through"),
        (WS_EX_NOREDIRECTIONBITMAP, "composition"),
    ]
    .into_iter()
    .filter(|(bit, _)| styles & bit != 0)
    .map(|(_, name)| name)
    .collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    }
}

/// Reads the overlay's extended window styles.
#[cfg(windows)]
pub fn read_styles(window: &Window) -> Result<isize, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW};
    let hwnd = hwnd(window)?;
    Ok(unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) })
}

/// Turns click-through on or off and says which styles the window has after.
#[cfg(windows)]
pub fn set_click_through(window: &Window, mode: ClickThrough) -> Result<String, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW,
    };
    let hwnd = hwnd(window)?;
    let before = read_styles(window)?;
    let after = match mode {
        ClickThrough::Off => before & !(WS_EX_LAYERED | WS_EX_TRANSPARENT),
        ClickThrough::Layered => before | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        ClickThrough::TransparentOnly => (before & !WS_EX_LAYERED) | WS_EX_TRANSPARENT,
    };
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, after);
        // A layered window stays invisible until it is given an opacity.
        if mode == ClickThrough::Layered && SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0
        {
            return Err("Windows refused to set the layered window's opacity.".into());
        }
    }
    let now = read_styles(window)?;
    Ok(format!("{mode:?}. Styles now: {}", describe_styles(now)))
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Result<windows_sys::Win32::Foundation::HWND, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| format!("No native window handle: {e}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Ok(h.hwnd.get() as windows_sys::Win32::Foundation::HWND),
        _ => Err("The overlay isn't a Win32 window.".into()),
    }
}

#[cfg(not(windows))]
pub fn read_styles(_: &Window) -> Result<isize, String> {
    Err(NOT_WINDOWS.into())
}

#[cfg(not(windows))]
pub fn set_click_through(_: &Window, _: ClickThrough) -> Result<String, String> {
    Err(NOT_WINDOWS.into())
}

#[cfg(not(windows))]
const NOT_WINDOWS: &str = "Click-through is only in the Windows build of this test.";

/// The overlay: test callouts on a dark panel, everything else see-through.
pub struct OverlayView {
    started: Instant,
    click_through: bool,
    _ticker: Task<()>,
}

impl OverlayView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Self {
            started: Instant::now(),
            click_through: false,
            _ticker: ticker,
        }
    }

    pub fn click_through(&self) -> bool {
        self.click_through
    }
}

impl Render for OverlayView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = callouts(self.started.elapsed());
        let movable = !self.click_through;
        div().size_full().p_2().child(
            v_flex()
                .id("overlay-panel")
                .gap_1()
                .px_4()
                .py_3()
                .rounded_lg()
                .bg(rgba(0x0b0d12cc))
                .text_color(rgb(0xf4ecd8))
                .border_2()
                .border_color(if movable {
                    rgba(0xe3b45aff)
                } else {
                    rgba(0x00000000)
                })
                .when(movable, |el| {
                    el.cursor_move()
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xb9ae98))
                        .child("Overlay test: Ultra Darkon, not a real fight"),
                )
                .child(div().text_base().child(c.phase))
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(if c.taunt_now {
                            rgb(0xff6b5a)
                        } else {
                            rgb(0xe3b45a)
                        })
                        .child(c.taunt),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xd8ceb8))
                        .child("Nobody taunts twice in a row."),
                ),
        )
    }
}

/// The small window that turns click-through on and off.
pub struct ControlView {
    overlay_window: AnyWindowHandle,
    overlay: Entity<OverlayView>,
    status: SharedString,
}

impl ControlView {
    pub fn new(overlay_window: AnyWindowHandle, overlay: Entity<OverlayView>) -> Self {
        Self {
            overlay_window,
            overlay,
            status: "Click-through is off. Drag the overlay by its panel.".into(),
        }
    }

    pub fn status(&self) -> &SharedString {
        &self.status
    }

    pub fn apply(&mut self, mode: ClickThrough, cx: &mut Context<Self>) {
        let result = self
            .overlay_window
            .update(cx, |_, window, _| set_click_through(window, mode));
        let (ok, message) = match result {
            Ok(Ok(message)) => (true, message),
            Ok(Err(message)) => (false, message),
            Err(e) => (false, format!("The overlay window is gone: {e}")),
        };
        if ok {
            self.overlay.update(cx, |overlay, cx| {
                overlay.click_through = mode != ClickThrough::Off;
                cx.notify();
            });
        }
        self.status = message.into();
        cx.notify();
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        let result = self
            .overlay_window
            .update(cx, |_, window, _| read_styles(window));
        self.status = match result {
            Ok(Ok(styles)) => format!("Styles now: {}", describe_styles(styles)),
            Ok(Err(message)) => message,
            Err(e) => format!("The overlay window is gone: {e}"),
        }
        .into();
        cx.notify();
    }
}

fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(0x6b5a3a))
        .bg(rgb(0x2a2118))
        .hover(|s| s.bg(rgb(0x3a2d20)))
        .cursor_pointer()
        .child(label)
}

impl Render for ControlView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .gap_3()
            .p_4()
            .bg(rgb(0x16120e))
            .text_color(rgb(0xf4ecd8))
            .text_sm()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .child("BattleBook overlay test"),
            )
            .child(
                v_flex()
                    .gap_1()
                    .text_color(rgb(0xd8ceb8))
                    .child("1. Is the overlay see-through around its panel?")
                    .child("2. After Lock, do clicks on the overlay reach the window underneath?")
                    .child("3. After Lock, is the overlay still visible and still counting down?")
                    .child("If Lock hides the overlay, Unlock, then try Lock (second way)."),
            )
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(button("lock", "Lock").on_click(
                        cx.listener(|this, _, _, cx| this.apply(ClickThrough::Layered, cx)),
                    ))
                    .child(button("lock-2", "Lock (second way)").on_click(
                        cx.listener(|this, _, _, cx| this.apply(ClickThrough::TransparentOnly, cx)),
                    ))
                    .child(
                        button("unlock", "Unlock").on_click(
                            cx.listener(|this, _, _, cx| this.apply(ClickThrough::Off, cx)),
                        ),
                    )
                    .child(
                        button("check", "Check styles")
                            .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                    )
                    .child(button("quit", "Close test").on_click(|_, _, cx| cx.quit())),
            )
            .child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(0x0b0d12))
                    .text_color(rgb(0xe3b45a))
                    .child(self.status.clone()),
            )
    }
}

/// Window options for the overlay: see-through, on top, no title bar.
pub fn overlay_window_options(cx: &App) -> WindowOptions {
    let size = size(px(460.), px(170.));
    let origin = cx
        .primary_display()
        .map(|d| {
            let b = d.bounds();
            point(
                b.origin.x + (b.size.width - size.width) / 2.,
                b.origin.y + px(80.),
            )
        })
        .unwrap_or_else(|| point(px(200.), px(80.)));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin, size })),
        titlebar: None,
        focus: false,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("battlebook-overlay-test".into()),
        ..Default::default()
    }
}

/// Window options for the control window: an ordinary window.
pub fn control_window_options(cx: &App) -> WindowOptions {
    let size = size(px(560.), px(300.));
    // Below the overlay, so the two don't overlap.
    let origin = cx
        .primary_display()
        .map(|d| {
            let b = d.bounds();
            point(
                b.origin.x + (b.size.width - size.width) / 2.,
                b.origin.y + px(300.),
            )
        })
        .unwrap_or_else(|| point(px(200.), px(300.)));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin, size })),
        titlebar: Some(TitlebarOptions {
            title: Some("BattleBook overlay test".into()),
            ..Default::default()
        }),
        app_id: Some("battlebook-overlay-test".into()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    // Named imports: a glob of `super` would bring in GPUI's own `test` macro.
    use super::{
        PHASE_1, PHASE_2, WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TRANSPARENT, callouts,
        describe_styles,
    };
    use std::time::Duration;

    #[test]
    fn taunts_alternate_and_count_down() {
        let start = callouts(Duration::ZERO);
        assert_eq!(start.taunt, "Taunt in 8s: player1");
        assert!(!start.taunt_now);
        let due = callouts(Duration::from_millis(7_500));
        assert_eq!(due.taunt, "Taunt now: player1");
        assert!(due.taunt_now);
        assert_eq!(
            callouts(Duration::from_secs(9)).taunt,
            "Taunt in 7s: player2"
        );
    }

    #[test]
    fn phases_switch_every_thirty_seconds() {
        assert_eq!(callouts(Duration::from_secs(29)).phase, PHASE_1);
        assert_eq!(callouts(Duration::from_secs(30)).phase, PHASE_2);
        assert_eq!(callouts(Duration::from_secs(60)).phase, PHASE_1);
    }

    #[test]
    fn styles_read_as_names() {
        assert_eq!(describe_styles(0), "none");
        assert_eq!(
            describe_styles(WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT),
            "on top, layered, click-through"
        );
    }
}
