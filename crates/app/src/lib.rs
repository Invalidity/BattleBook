//! BattleBook's GPUI app.
//!
//! The main window has a sidebar with its sections: the Ultra cards, built
//! from the timings in `data/ultra_timings.yaml` with the guide lines from
//! `data/ultras.yaml` behind a toggle; the Resets page, with countdowns to
//! the weekly and daily resets and a checklist of the Ultras; the Ledger,
//! with item goals and what each one needs;
//! with the `live` feature (off by default), the Live Mode panel,
//! which reads your own game traffic and drives the overlay widgets; and
//! Settings, where the window's theme is picked (Tome by default).

pub mod fight_overlay;
pub mod helper_settings;
pub mod icons;
pub mod ledger;
#[cfg(feature = "live")]
pub mod live_feed;
pub mod overlay;
pub mod plan;
#[cfg(feature = "live")]
pub mod record;
pub mod resets;
pub mod theme;
pub mod ultra_cards;
pub mod widgets;

use battlebook_core::{ResetBook, TimingBook, UltraBook};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ledger::LedgerView;
use resets::ResetsPage;
use std::path::PathBuf;
use std::sync::Arc;
use theme::{AppSettings, AppTheme};
use ultra_cards::UltraCards;

/// The main window's sections, in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Ultras,
    Resets,
    Ledger,
    #[cfg(feature = "live")]
    Record,
    Settings,
}

impl Section {
    pub const ALL: &[Self] = &[
        Self::Ultras,
        Self::Resets,
        Self::Ledger,
        #[cfg(feature = "live")]
        Self::Record,
        Self::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Ultras => "Ultras",
            Self::Resets => "Resets",
            Self::Ledger => "Ledger",
            #[cfg(feature = "live")]
            Self::Record => "Live Mode",
            Self::Settings => "Settings",
        }
    }
}

/// The main window's content.
pub struct BattleBookView {
    cards: Entity<UltraCards>,
    resets: Entity<ResetsPage>,
    ledger: Entity<LedgerView>,
    credits: SharedString,
    /// Whether the full credit line is shown under the cards.
    credits_open: bool,
    section: Section,
    settings: AppSettings,
    /// Where the settings are saved; `None` keeps them for this run only.
    settings_path: Option<PathBuf>,
    /// Why the settings couldn't be read or saved, shown in Settings.
    settings_problem: Option<SharedString>,
    #[cfg(feature = "live")]
    record: Entity<record::RecordPanel>,
}

impl BattleBookView {
    /// The window, with its settings read from `settings_path` and their
    /// theme applied.
    pub fn new(
        book: &UltraBook,
        timings: &TimingBook,
        settings_path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (settings, settings_problem) = match settings_path.as_deref().map(AppSettings::load) {
            Some(Err(e)) => (AppSettings::default(), Some(e.into())),
            Some(Ok(s)) => (s, None),
            None => (AppSettings::default(), None),
        };
        settings.theme.apply(cx);
        let theme = settings.theme;
        // The ticks sit beside the settings, in a file of their own.
        let ticks_path = settings_path
            .as_deref()
            .map(|path| path.with_file_name("resets.json"));
        let ledger = cx.new(|cx| LedgerView::new(settings_path.as_deref(), theme, window, cx));
        Self {
            cards: cx.new(|_| UltraCards::new(book.clone(), timings.clone(), theme)),
            resets: cx.new(|cx| ResetsPage::new(book, ResetBook::bundled(), ticks_path, theme, cx)),
            ledger,
            credits: credits_line(book),
            credits_open: false,
            section: Section::Ultras,
            settings,
            settings_path,
            settings_problem,
            #[cfg(feature = "live")]
            record: cx.new(|cx| record::RecordPanel::new(book.clone(), window, cx)),
        }
    }

    pub fn cards(&self) -> &Entity<UltraCards> {
        &self.cards
    }

    pub fn resets(&self) -> &Entity<ResetsPage> {
        &self.resets
    }

    pub fn ledger(&self) -> &Entity<LedgerView> {
        &self.ledger
    }

    pub fn section(&self) -> Section {
        self.section
    }

    pub fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        cx.notify();
    }

    pub fn theme(&self) -> AppTheme {
        self.settings.theme
    }

    /// Switches the theme, applies it to the whole app and saves it.
    pub fn set_theme(&mut self, theme: AppTheme, cx: &mut Context<Self>) {
        self.settings.theme = theme;
        theme.apply(cx);
        self.cards
            .update(cx, |cards, cx| cards.set_theme(theme, cx));
        self.resets
            .update(cx, |resets, cx| resets.set_theme(theme, cx));
        self.ledger
            .update(cx, |ledger, cx| ledger.set_theme(theme, cx));
        self.settings_problem = self
            .settings_path
            .as_deref()
            .and_then(|path| self.settings.save(path).err())
            .map(|e| format!("The theme wasn't saved: {e}").into());
        cx.notify();
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.theme.palette();
        v_flex()
            .w(px(200.))
            .flex_shrink_0()
            .h_full()
            .p_3()
            .gap_4()
            .bg(rgb(p.side))
            .text_color(rgb(p.side_fg))
            .child(
                h_flex()
                    .px_2()
                    .gap_3()
                    .items_center()
                    .child(img(logo(p.side_fg)).size(px(36.)).flex_shrink_0())
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when_some(self.settings.theme.heading_font(), |el, f| {
                                        el.font_family(f)
                                    })
                                    .child("BattleBook"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(p.side_muted))
                                    .child("Ultras and item goals"),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .children(Section::ALL.iter().map(|&section| {
                        let active = section == self.section;
                        div()
                            .id(section.name())
                            .min_h(px(40.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .when(active, |el| {
                                el.bg(rgb(p.nav_bg))
                                    .text_color(rgb(p.nav_fg))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |el| {
                                el.hover(|s| s.bg(Hsla::from(rgb(p.nav_bg)).opacity(0.2)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.show(section, cx)))
                            .child(section.name())
                    })),
            )
            .child(div().flex_1())
            .child(
                div()
                    .px_2()
                    .text_xs()
                    .text_color(rgb(p.side_muted))
                    .child("Unofficial AQW companion · by Invalidity"),
            )
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.theme.palette();
        let card = |theme: AppTheme| {
            let t = theme.palette();
            let active = theme == self.settings.theme;
            let bar =
                |w: f32, color: u32| div().h(px(6.)).w(relative(w)).rounded_sm().bg(rgb(color));
            v_flex()
                .id(theme.name())
                .rounded_lg()
                .overflow_hidden()
                .border_2()
                .border_color(rgb(if active { p.bar } else { p.border }))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.set_theme(theme, cx)))
                .child(
                    h_flex()
                        .h(px(56.))
                        .bg(rgb(t.bg))
                        .child(
                            div()
                                .w(relative(0.34))
                                .h_full()
                                .bg(rgb(t.side))
                                .text_color(rgb(t.side_fg))
                                .text_xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .when_some(theme.heading_font(), |el, f| el.font_family(f))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child("Aa"),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .p_2()
                                .gap_1()
                                .justify_center()
                                .child(bar(0.8, t.bar))
                                .child(bar(0.55, t.accent))
                                .child(bar(0.35, t.nav_bg)),
                        ),
                )
                .child(
                    v_flex()
                        .px_3()
                        .py_2()
                        .gap_0p5()
                        .bg(rgb(t.panel))
                        .border_t_1()
                        .border_color(rgb(t.border))
                        .child(
                            h_flex()
                                .justify_between()
                                .gap_1()
                                .text_color(rgb(t.ink))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(theme.name())
                                .when(active, |el| {
                                    el.child(
                                        div()
                                            .px_1p5()
                                            .rounded_full()
                                            .text_xs()
                                            .bg(rgb(t.nav_bg))
                                            .text_color(rgb(t.nav_fg))
                                            .child("In use"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(theme.blurb()),
                        ),
                )
        };
        v_flex()
            .p_5()
            .gap_4()
            .rounded_xl()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.border))
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(p.head))
                    .when_some(self.settings.theme.heading_font(), |el, f| el.font_family(f))
                    .child("Settings"),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Theme"))
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child("Tome is the default. A theme changes the colours and heading font everywhere in this window."),
                    ),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(4)
                    .gap_3()
                    .children(AppTheme::ALL.map(card)),
            )
            .when_some(self.settings_problem.clone(), |el, problem| {
                el.child(div().text_color(cx.theme().danger).child(problem))
            })
    }
}

/// The one-colour book-and-sword mark, in the sidebar's text colour: the
/// sword and spine are cut out and the back pages are at half opacity.
pub fn logo(color: u32) -> Arc<Image> {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" fill="#{color:06x}"><path fill-rule="evenodd" d="M106 40H370A34 34 0 0 1 404 74V418A34 34 0 0 1 370 452H106A34 34 0 0 1 72 418V74A34 34 0 0 1 106 40ZM144 40V452H152V40ZM276 88L300 128V300H326L340 314L326 328H290V384H262V328H226L212 314L226 300H252V128ZM276 390A18 18 0 1 0 276 426A18 18 0 1 0 276 390Z"/><rect x="412" y="60" width="28" height="412" rx="14" opacity="0.5"/><rect x="118" y="458" width="322" height="14" rx="7" opacity="0.5"/></svg>"##
    );
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}

/// The credit line under the cards.
pub fn credits_line(book: &UltraBook) -> SharedString {
    let mut authors: Vec<&str> = Vec::new();
    let mut video_makers: Vec<&str> = Vec::new();
    for s in &book.sources {
        if let Some(a) = s.author.as_deref()
            && !authors.contains(&a)
        {
            authors.push(a);
        }
        for v in &s.video_credits {
            if !video_makers.contains(&v.as_str()) {
                video_makers.push(v);
            }
        }
    }
    let mut line = format!("Sources: {}", authors.join(", "));
    if !video_makers.is_empty() {
        line.push_str(&format!(". Guide videos by {}", video_makers.join(", ")));
    }
    line.push_str(&format!(
        " (data license {}). Unofficial fan tool, not affiliated with Artix Entertainment.",
        book.license
    ));
    line.into()
}

/// The app's own title bar: a drag strip with the name, a subtitle and Close.
/// The window has no system title bar (see [`window_options`]).
fn title_bar(subtitle: SharedString, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .id("title-bar")
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
        .justify_between()
        .items_center()
        .px_3()
        .py_1()
        .bg(theme.title_bar)
        .border_b_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .gap_2()
                .items_baseline()
                .child(div().font_weight(FontWeight::BOLD).child("BattleBook"))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .id("close")
                .px_2()
                .cursor_pointer()
                .text_color(theme.muted_foreground)
                .hover(|s| s.text_color(theme.danger))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.quit())
                .child("Close"),
        )
}

/// What the window shows when the Ultra data can't be loaded. A release build
/// on Windows has no console, so the error has to be on screen.
pub struct LoadErrorView {
    message: SharedString,
}

impl LoadErrorView {
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &SharedString {
        &self.message
    }
}

impl Render for LoadErrorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_sm()
            .child(title_bar("Couldn't load the Ultra data".into(), cx))
            .child(
                div()
                    .p_3()
                    .text_color(theme.danger)
                    .child(self.message.clone()),
            )
    }
}

impl Render for BattleBookView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (fg, muted, bg) = (theme.foreground, theme.muted_foreground, theme.background);
        let page: AnyElement = match self.section {
            Section::Ultras => v_flex()
                .size_full()
                .gap_2()
                .child(div().flex_1().min_h_0().child(self.cards.clone()))
                .child(
                    h_flex()
                        .gap_2()
                        .text_xs()
                        .text_color(muted)
                        .child("Unofficial fan tool, not affiliated with Artix Entertainment.")
                        .child(
                            div()
                                .id("credits")
                                .cursor_pointer()
                                .underline()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.credits_open = !this.credits_open;
                                    cx.notify();
                                }))
                                .child(if self.credits_open {
                                    "Hide credits"
                                } else {
                                    "Sources and credits"
                                }),
                        ),
                )
                .when(self.credits_open, |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(self.credits.clone()),
                    )
                })
                .into_any_element(),
            Section::Resets => self.resets.clone().into_any_element(),
            Section::Ledger => self.ledger.clone().into_any_element(),
            #[cfg(feature = "live")]
            Section::Record => self.record.clone().into_any_element(),
            Section::Settings => self.settings_page(cx).into_any_element(),
        };
        v_flex()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .text_sm()
            .child(title_bar(self.section.name().into(), cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(div().flex_1().min_w_0().h_full().p_4().child(page)),
            )
    }
}

/// Window settings: an ordinary window, not on top of other windows (the
/// overlay widgets are what sits over the game). It hides the system title
/// bar, so the app draws its own drag strip and Close button.
pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1180.), px(680.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("BattleBook".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        kind: WindowKind::Normal,
        is_movable: true,
        app_id: Some("battlebook".into()),
        ..Default::default()
    }
}
