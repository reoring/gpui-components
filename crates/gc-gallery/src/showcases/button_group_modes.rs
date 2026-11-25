//! The Kit's `ButtonGroup`: buttons joined into one control. Single selection (one of three
//! alignments), multiple selection (any of bold, italic, underline), the outline style with text,
//! the vertical layout, and the disabled group. The group reports the indices that are selected
//! after a click; the showcase keeps them and marks the buttons `selected`. Icon-only buttons
//! carry a tooltip, which is also their accessible name.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonGroup};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Axis, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const ALIGN: [(IconName, &str); 3] = [
    (IconName::TextAlignStart, "Align start"),
    (IconName::TextAlignCenter, "Align center"),
    (IconName::TextAlignEnd, "Align end"),
];
const STYLE: [(IconName, &str); 3] = [
    (IconName::Bold, "Bold"),
    (IconName::Italic, "Italic"),
    (IconName::Underline, "Underline"),
];
const VIEWS: [&str; 3] = ["Day", "Week", "Month"];
const PANES: [&str; 3] = ["Top", "Middle", "Bottom"];

struct ButtonGroupModes {
    align: usize,
    style: [bool; 3],
    view: usize,
    pane: usize,
}

/// One labelled row: the label in a fixed column, the content after it.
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

impl Render for ButtonGroupModes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let single = ButtonGroup::new("align")
            .children(ALIGN.iter().enumerate().map(|(ix, &(icon, name))| {
                Button::new(ix)
                    .icon(icon)
                    .tooltip(name)
                    .selected(ix == self.align)
            }))
            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                if let Some(ix) = selected.first() {
                    this.align = *ix;
                    cx.notify();
                }
            }));

        let multiple = ButtonGroup::new("style")
            .multiple(true)
            .children(STYLE.iter().enumerate().map(|(ix, &(icon, name))| {
                Button::new(ix)
                    .icon(icon)
                    .tooltip(name)
                    .selected(self.style[ix])
            }))
            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                this.style = [0, 1, 2].map(|ix| selected.contains(&ix));
                cx.notify();
            }));

        let outline = ButtonGroup::new("view")
            .outline()
            .small()
            .children(
                VIEWS
                    .iter()
                    .enumerate()
                    .map(|(ix, view)| Button::new(ix).label(*view).selected(ix == self.view)),
            )
            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                if let Some(ix) = selected.first() {
                    this.view = *ix;
                    cx.notify();
                }
            }));

        let vertical = ButtonGroup::new("pane")
            .layout(Axis::Vertical)
            .outline()
            .small()
            .children(
                PANES
                    .iter()
                    .enumerate()
                    .map(|(ix, pane)| Button::new(ix).label(*pane).selected(ix == self.pane)),
            )
            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                if let Some(ix) = selected.first() {
                    this.pane = *ix;
                    cx.notify();
                }
            }));

        let disabled = ButtonGroup::new("disabled")
            .disabled(true)
            .child(Button::new(0).label("Copy"))
            .child(Button::new(1).label("Paste"))
            .child(Button::new(2).label("Cut"));

        let on: Vec<&str> = ["bold", "italic", "underline"]
            .into_iter()
            .zip(self.style)
            .filter_map(|(name, on)| on.then_some(name))
            .collect();
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_sm().text_color(muted).child(text);

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Single",
                    h_flex().gap_4().child(single).child(note(format!(
                        "Align {}",
                        ["start", "center", "end"][self.align]
                    ))),
                    cx,
                ))
                .child(row(
                    "Multiple",
                    h_flex()
                        .gap_4()
                        .child(multiple)
                        .child(note(if on.is_empty() {
                            "Plain text".into()
                        } else {
                            on.join(" + ")
                        })),
                    cx,
                ))
                .child(row("Outline", outline, cx))
                .child(row("Vertical", vertical, cx).items_start())
                .child(row("Disabled", disabled, cx)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ButtonGroupModes {
        align: 0,
        style: [true, false, true],
        view: 1,
        pane: 0,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "button-group-modes",
        title: "Button group modes",
        subject: Subject::Component("ButtonGroup"),
        size: (600, 330),
        source: include_str!("button_group_modes.rs"),
        build,
    }
}
