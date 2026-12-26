//! The Ultra Helper's block on the Live Mode page: your team's names, who
//! takes each step on a boss, and Dage's Chaos Avenger plan. Nothing here is
//! needed. A step left on Auto goes by what the helper sees in the fight.

use crate::helper_settings::{self, SharedPlan};
use battlebook_core::UltraBook;
use battlebook_core::helper::{DagePlan, HelperBook, HelperBoss, HelperSettings, Slot};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;

/// Dage has no steps to share out, only a plan to pick.
const DAGE: &str = "ultradage";

pub struct PlanPanel {
    /// The bosses with something to set, each with its card's short name.
    bosses: Vec<(HelperBoss, SharedString)>,
    chosen: usize,
    plan: SharedPlan,
    /// Where the plan is saved; `None` keeps it for this run only.
    path: Option<PathBuf>,
    mates: [Entity<InputState>; 3],
    /// Why the plan couldn't be read or saved.
    problem: Option<SharedString>,
    _changes: Vec<Subscription>,
}

impl PlanPanel {
    pub fn new(
        book: &UltraBook,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (plan, path, problem) = match path.as_deref().map(helper_settings::load) {
            Some(Ok(plan)) => (plan, path, None),
            // Not saved over: the file may only have a typo.
            Some(Err(e)) => (HelperSettings::default(), None, Some(e.into())),
            None => (HelperSettings::default(), None, None),
        };
        let orders = HelperBook::bundled().expect("built-in orders load");
        let bosses = orders
            .bosses
            .into_iter()
            .filter(|b| !b.chart.is_empty() || b.id == DAGE)
            .map(|b| {
                let name = book
                    .ultras
                    .iter()
                    .find(|u| u.id == b.id)
                    .map_or(b.id.clone(), |u| u.short_name.clone());
                (b, name.into())
            })
            .collect();
        let mates = [0, 1, 2].map(|i| {
            let name = plan.mates[i].clone();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(format!("P{}'s name", i + 2))
                    .default_value(name)
            })
        });
        let changes = mates
            .iter()
            .enumerate()
            .map(|(i, input)| {
                cx.subscribe(input, move |this, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let name = input.read(cx).value().trim().to_string();
                        this.change(|plan| plan.mates[i] = name, cx);
                    }
                })
            })
            .collect();
        Self {
            bosses,
            chosen: 0,
            plan: SharedPlan::new(plan),
            path,
            mates,
            problem,
            _changes: changes,
        }
    }

    /// The plan, for the overlay's feed.
    pub fn plan(&self) -> SharedPlan {
        self.plan.clone()
    }

    /// The boss whose steps are shown.
    pub fn boss(&self) -> &HelperBoss {
        &self.bosses[self.chosen].0
    }

    /// Shows a boss's steps, by its card's id.
    pub fn show(&mut self, boss: &str, cx: &mut Context<Self>) {
        if let Some(i) = self.bosses.iter().position(|(b, _)| b.id == boss) {
            self.chosen = i;
            cx.notify();
        }
    }

    /// Gives a step of the shown boss to the next player round.
    pub fn next_slot(&mut self, step: &str, cx: &mut Context<Self>) {
        let boss = self.boss().id.clone();
        self.change(
            |plan| {
                let next = plan.slot(&boss, step).next();
                plan.set_slot(&boss, step, next);
            },
            cx,
        );
    }

    pub fn set_dage_plan(&mut self, to: DagePlan, cx: &mut Context<Self>) {
        self.change(|plan| plan.dage_plan = to, cx);
    }

    /// Puts every step of the shown boss back on Auto.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        let boss = self.boss().id.clone();
        self.change(
            |plan| {
                plan.charts.remove(&boss);
            },
            cx,
        );
    }

    fn change(&mut self, change: impl FnOnce(&mut HelperSettings), cx: &mut Context<Self>) {
        let plan = self.plan.change(change);
        if let Some(path) = &self.path {
            self.problem = helper_settings::save(&plan, path)
                .err()
                .map(|e| format!("The plan wasn't saved: {e}").into());
        }
        cx.notify();
    }
}

/// Who has a step, as its button says it.
fn who(plan: &HelperSettings, slot: Slot) -> String {
    match slot {
        Slot::Auto => "Auto".into(),
        Slot::You => "You".into(),
        Slot::P2 => plan.mate_name(0),
        Slot::P3 => plan.mate_name(1),
        Slot::P4 => plan.mate_name(2),
    }
}

impl Render for PlanPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, hover, muted, danger, on_bg, on_fg) = {
            let theme = cx.theme();
            (
                theme.border,
                theme.title_bar,
                theme.muted_foreground,
                theme.danger,
                theme.primary,
                theme.primary_foreground,
            )
        };
        let plan = self.plan.get();
        let pill = |id: ElementId, label: SharedString, on: bool| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(border)
                .cursor_pointer()
                .when(on, |el| el.bg(on_bg).text_color(on_fg))
                .when(!on, |el| el.hover(|s| s.bg(hover)))
                .child(label)
        };
        let note = |text: SharedString| div().text_xs().text_color(muted).child(text);
        let boss = self.boss().clone();
        let steps = if boss.id == DAGE {
            let flux = plan.dage_plan == DagePlan::Flux;
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .text_xs()
                        .child("As Chaos Avenger")
                        .child(
                            pill("dage-standard".into(), "Standard".into(), !flux).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.set_dage_plan(DagePlan::Standard, cx)
                                }),
                            ),
                        )
                        .child(
                            pill("dage-flux".into(), "Flux (advanced)".into(), flux).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.set_dage_plan(DagePlan::Flux, cx)
                                }),
                            ),
                        ),
                )
                .child(note(if flux {
                    "Skill 3 only, on set turns of his order. No scrolls, so slot 6 is free for a potion. A late press leaves a gap in the taunt. A community technique, origin unknown.".into()
                } else {
                    "Skill 3 and a Scroll of Enrage in turns, each as the last Focus ends.".into()
                }))
        } else {
            v_flex()
                .gap_1()
                .child(
                    h_flex().flex_wrap().gap_1().text_xs().children(
                        boss.chart.iter().map(|step| {
                            let slot = plan.slot(&boss.id, &step.id);
                            let id = step.id.clone();
                            pill(
                                ElementId::Name(format!("step-{}-{id}", boss.id).into()),
                                format!("{}: {}", step.hint, who(&plan, slot)).into(),
                                slot != Slot::Auto,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.next_slot(&id, cx)))
                        }),
                    ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(note(match boss.chart_loop.and_then(|l| boss.chart.get(l)) {
                            Some(back) => format!(
                                "Click a step to change who takes it. After the last one the plan goes back to {}.",
                                back.hint
                            )
                            .into(),
                            None => "Click a step to change who takes it.".into(),
                        }))
                        .when(plan.charts.contains_key(&boss.id), |el| {
                            el.child(
                                pill("plan-clear".into(), "All on Auto".into(), false)
                                    .text_xs()
                                    .on_click(cx.listener(|this, _, _, cx| this.clear(cx))),
                            )
                        }),
                )
        };
        v_flex()
            .gap_2()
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
                    .child(div().font_weight(FontWeight::BOLD).child("Ultra Helper"))
                    .child(note("Who takes what, for the turn strip and the boss panels. You can leave it all on Auto: the helper then goes by who has been taunting.".into())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().text_xs().child("Your team"))
                    .children(
                        self.mates
                            .iter()
                            .map(|m| div().w(px(150.)).child(Input::new(m))),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .text_xs()
                    .children(self.bosses.iter().enumerate().map(|(i, (boss, name))| {
                        let id = boss.id.clone();
                        pill(
                            ElementId::Name(format!("plan-{id}").into()),
                            name.clone(),
                            i == self.chosen,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.show(&id, cx)))
                    })),
            )
            .child(steps)
            .when_some(self.problem.clone(), |el, problem| {
                el.child(div().text_xs().text_color(danger).child(problem))
            })
    }
}
