//! Kit `Toggle` and `ToggleGroup`: standalone toggles with an icon or a label, a group where any
//! number of toggles can be on (text style), a segmented group used as a single choice (text
//! alignment), an outline group of labels, and a disabled group. The view holds every on/off
//! value and the group callbacks write them back, so each click flips what it should; the line
//! at the bottom reads the current choices.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Toggle, ToggleGroup, ToggleVariants as _};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const STYLES: [(IconName, &str); 3] = [
    (IconName::Bold, "Bold"),
    (IconName::Italic, "Italic"),
    (IconName::Underline, "Underline"),
];
const ALIGNMENTS: [(IconName, &str); 3] = [
    (IconName::TextAlignStart, "Left"),
    (IconName::TextAlignCenter, "Center"),
    (IconName::TextAlignEnd, "Right"),
];
const FILTERS: [&str; 3] = ["Open", "Merged", "Closed"];

struct ToggleGroups {
    pinned: bool,
    wrap: bool,
    styles: Vec<bool>,
    /// Index into [`ALIGNMENTS`]; exactly one alignment is on.
    alignment: usize,
    filters: Vec<bool>,
}

/// The toggle that `next` turned on, other than `current`: what a click on a single-choice group
/// chose. A click on the chosen toggle turns nothing new on and keeps `current`.
fn chosen(next: &[bool], current: usize) -> usize {
    next.iter()
        .enumerate()
        .position(|(ix, &on)| on && ix != current)
        .unwrap_or(current)
}

/// One labelled row: the label in a fixed column, the toggles after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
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
        .child(content)
}

impl Render for ToggleGroups {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let styles: Vec<&str> = STYLES
            .iter()
            .zip(&self.styles)
            .filter_map(|(&(_, name), &on)| on.then_some(name))
            .collect();
        let summary = format!(
            "Style: {} · Align: {}",
            if styles.is_empty() {
                "plain".to_owned()
            } else {
                styles.join(", ")
            },
            ALIGNMENTS[self.alignment].1,
        );

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Toggle",
                    h_flex()
                        .gap_2()
                        .child(
                            Toggle::new("pin")
                                .icon(IconName::Pin)
                                .tooltip("Pin")
                                .checked(self.pinned)
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    this.pinned = *on;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Toggle::new("wrap")
                                .label("Wrap lines")
                                .outline()
                                .checked(self.wrap)
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    this.wrap = *on;
                                    cx.notify();
                                })),
                        ),
                    cx,
                ))
                .child(row(
                    "Multiple",
                    ToggleGroup::new("styles")
                        .children(STYLES.iter().zip(&self.styles).map(|(&(icon, name), &on)| {
                            Toggle::new(name).icon(icon).tooltip(name).checked(on)
                        }))
                        .on_click(cx.listener(|this, next: &Vec<bool>, _, cx| {
                            this.styles = next.clone();
                            cx.notify();
                        })),
                    cx,
                ))
                .child(row(
                    "Single choice",
                    ToggleGroup::new("alignment")
                        .segmented()
                        .outline()
                        .children(ALIGNMENTS.iter().enumerate().map(|(ix, &(icon, name))| {
                            Toggle::new(name)
                                .icon(icon)
                                .tooltip(name)
                                .checked(ix == self.alignment)
                        }))
                        .on_click(cx.listener(|this, next: &Vec<bool>, _, cx| {
                            this.alignment = chosen(next, this.alignment);
                            cx.notify();
                        })),
                    cx,
                ))
                .child(row(
                    "Labels",
                    ToggleGroup::new("filters")
                        .outline()
                        .children(
                            FILTERS
                                .iter()
                                .zip(&self.filters)
                                .map(|(&name, &on)| Toggle::new(name).label(name).checked(on)),
                        )
                        .on_click(cx.listener(|this, next: &Vec<bool>, _, cx| {
                            this.filters = next.clone();
                            cx.notify();
                        })),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    ToggleGroup::new("disabled").disabled(true).children(
                        STYLES.iter().enumerate().map(|(ix, &(icon, name))| {
                            Toggle::new(name).icon(icon).checked(ix == 0)
                        }),
                    ),
                    cx,
                ))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(summary),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ToggleGroups {
        pinned: true,
        wrap: false,
        styles: vec![true, false, true],
        alignment: 0,
        filters: vec![true, true, false],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "toggle-group",
        title: "Toggle group",
        subject: Subject::Component("ToggleGroup"),
        size: (440, 312),
        source: include_str!("toggle_group.rs"),
        build,
    }
}
