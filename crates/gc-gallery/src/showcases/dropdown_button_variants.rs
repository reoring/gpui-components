//! A Kit `DropdownButton`: a split button whose left half runs an action and whose right half
//! opens a menu. The primary row is the common "merge" pattern: the menu chooses the strategy,
//! the left half runs it. Below it the outline and ghost styles, a small size and a disabled
//! split. The line at the bottom names the last action, so every click shows its effect.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _, DropdownButton};
use gc_showcase::gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const STRATEGIES: [&str; 3] = ["Merge", "Squash and merge", "Rebase and merge"];

struct DropdownButtons {
    /// Index into [`STRATEGIES`] the primary button runs.
    strategy: usize,
    last_action: SharedString,
}

impl DropdownButtons {
    fn record(&mut self, action: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.last_action = action.into();
        cx.notify();
    }
}

/// A menu of plain actions; choosing one records it on `view`.
fn action_menu(
    view: Entity<DropdownButtons>,
    actions: &'static [&'static str],
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, _| {
        actions.iter().fold(menu, |menu, &action| {
            let view = view.clone();
            menu.item(
                PopupMenuItem::new(action)
                    .on_click(move |_, _, cx| view.update(cx, |this, cx| this.record(action, cx))),
            )
        })
    }
}

/// One labelled row: the label in a fixed column, the split button after it.
fn row(label: &'static str, button: DropdownButton, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(button)
}

impl Render for DropdownButtons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let strategy = self.strategy;
        let strategies = {
            let view = view.clone();
            move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
                STRATEGIES
                    .iter()
                    .enumerate()
                    .fold(menu, |menu, (ix, &label)| {
                        let view = view.clone();
                        menu.item(PopupMenuItem::new(label).checked(ix == strategy).on_click(
                            move |_, _, cx| {
                                view.update(cx, |this, cx| {
                                    this.strategy = ix;
                                    cx.notify();
                                })
                            },
                        ))
                    })
            }
        };

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Primary",
                    DropdownButton::new("merge")
                        .primary()
                        .button(
                            Button::new("merge-run")
                                .label(STRATEGIES[strategy])
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.record(STRATEGIES[strategy], cx)
                                })),
                        )
                        .dropdown_menu(strategies),
                    cx,
                ))
                .child(row(
                    "Outline",
                    DropdownButton::new("save")
                        .outline()
                        .button(
                            Button::new("save-run")
                                .label("Save")
                                .on_click(cx.listener(|this, _, _, cx| this.record("Save", cx))),
                        )
                        .dropdown_menu(action_menu(view.clone(), &["Save as…", "Save all"])),
                    cx,
                ))
                .child(row(
                    "Ghost small",
                    DropdownButton::new("share")
                        .ghost()
                        .small()
                        .button(
                            Button::new("share-run")
                                .label("Share")
                                .on_click(cx.listener(|this, _, _, cx| this.record("Share", cx))),
                        )
                        .dropdown_menu(action_menu(view.clone(), &["Copy link", "Email…"])),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    DropdownButton::new("deploy")
                        .button(Button::new("deploy-run").label("Deploy"))
                        .dropdown_menu(action_menu(view, &["Deploy to staging"]))
                        .disabled(true),
                    cx,
                ))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Last action: {}", self.last_action)),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| DropdownButtons {
        strategy: 1,
        last_action: "none".into(),
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "dropdown-button-variants",
        title: "Dropdown button",
        subject: Subject::Component("DropdownButton"),
        size: (420, 248),
        source: include_str!("dropdown_button_variants.rs"),
        build,
    }
}
