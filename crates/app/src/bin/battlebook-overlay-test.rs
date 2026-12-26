//! Overlay test: opens the see-through overlay and its control window.
//!
//! Keeps the console window on Windows so its messages can be read.

use battlebook_app::overlay::{
    ControlView, OverlayView, control_window_options, overlay_window_options,
};
use gpui_kit::*;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let overlay = gpui_kit::open_window(overlay_window_options(cx), cx, |_, cx| {
                cx.new(OverlayView::new)
            });
            cx.spawn(async move |cx| {
                let (overlay_window, overlay) = overlay.await?;
                let control = cx.update(|cx| {
                    gpui_kit::open_window(control_window_options(cx), cx, move |_, cx| {
                        cx.new(|_| ControlView::new(overlay_window, overlay))
                    })
                });
                control.await?;
                Result::<()>::Ok(())
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
