// No console window on Windows, test builds included: load errors show in
// the app window (LoadErrorView). Started from a terminal, it writes there.
#![cfg_attr(windows, windows_subsystem = "windows")]

use battlebook_app::theme::AppSettings;
use battlebook_app::{BattleBookView, LoadErrorView, window_options};
use battlebook_core::{TimingBook, UltraBook};
use gpui_kit::*;

fn main() {
    // A windows-subsystem program has no console of its own; borrow the
    // terminal's when there is one. Double-clicked, there's none and this
    // does nothing.
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(
            windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
        );
    }
    let path = std::env::args().nth(1);
    let loaded = match &path {
        Some(path) => UltraBook::from_path(path),
        None => UltraBook::bundled(),
    }
    .map_err(|e| {
        let from = path.as_deref().unwrap_or("the built-in data");
        format!("Couldn't load {from}.\n{e}")
    })
    .and_then(|book| {
        TimingBook::bundled()
            .map(|timings| (book, timings))
            .map_err(|e| format!("Couldn't load the built-in timings.\n{e}"))
    });
    if let Err(message) = &loaded {
        eprintln!("battlebook: {message}");
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(e) = battlebook_app::theme::load_fonts(cx) {
                eprintln!("battlebook: {e}");
            }
            let options = window_options(cx);
            match loaded {
                Ok((book, timings)) => gpui_kit::open_window(options, cx, move |window, cx| {
                    let settings = AppSettings::default_path().ok();
                    cx.new(|cx| BattleBookView::new(&book, &timings, settings, window, cx))
                })
                .detach_and_log_err(cx),
                Err(message) => gpui_kit::open_window(options, cx, move |_, cx| {
                    cx.new(|_| LoadErrorView::new(message))
                })
                .detach_and_log_err(cx),
            }
            cx.activate(true);
        });
}
