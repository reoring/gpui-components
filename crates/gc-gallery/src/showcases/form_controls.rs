//! The Kit's boolean controls side by side: `Checkbox`, `Switch` and `Radio`, each on, off,
//! disabled on and disabled off. Each control's label names its state, and a `RadioGroup` shows
//! how radios form one choice. The controls are drawn from fixed values; wire `on_click` to your
//! own state to make them interactive.

use gc_contract::ShowcaseKind;
use gc_showcase::gpui_kit::component::checkbox::Checkbox;
use gc_showcase::gpui_kit::component::radio::{Radio, RadioGroup};
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, stage};

/// The four states every row shows, as (index, label, checked, disabled).
fn states() -> impl Iterator<Item = (usize, &'static str, bool, bool)> {
    [
        ("On", true, false),
        ("Off", false, false),
        ("Disabled on", true, true),
        ("Disabled off", false, true),
    ]
    .into_iter()
    .enumerate()
    .map(|(ix, (label, checked, disabled))| (ix, label, checked, disabled))
}

struct FormControls;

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

/// The four states of one control, in equal-width cells so the states line up across rows.
fn cells(controls: impl IntoIterator<Item = impl IntoElement>) -> Div {
    h_flex().gap_4().children(
        controls
            .into_iter()
            .map(|control| div().w_32().child(control)),
    )
}

impl Render for FormControls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row(
                    "Checkbox",
                    cells(states().map(|(ix, label, checked, disabled)| {
                        Checkbox::new(("checkbox", ix))
                            .label(label)
                            .checked(checked)
                            .disabled(disabled)
                    })),
                    cx,
                ))
                .child(row(
                    "Switch",
                    cells(states().map(|(ix, label, checked, disabled)| {
                        Switch::new(("switch", ix))
                            .label(label)
                            .checked(checked)
                            .disabled(disabled)
                    })),
                    cx,
                ))
                .child(row(
                    "Radio",
                    cells(states().map(|(ix, label, checked, disabled)| {
                        Radio::new(("radio", ix))
                            .label(label)
                            .checked(checked)
                            .disabled(disabled)
                    })),
                    cx,
                ))
                .child(row(
                    "Radio group",
                    RadioGroup::horizontal("plan")
                        .children(["Free", "Pro", "Team"])
                        .selected_index(Some(1)),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| FormControls).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "form-controls",
        title: "Form controls",
        kind: ShowcaseKind::Component,
        component: Some("Checkbox"),
        size: (720, 200),
        source: include_str!("form_controls.rs"),
        build,
    }
}
