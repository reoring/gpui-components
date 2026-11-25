//! A Kit `Combobox`: a searchable single choice, a multiple choice that keeps the dropdown open
//! while items are toggled, an empty combobox with a placeholder and a clear button, and a
//! disabled one. Each combobox owns a `ComboboxState`; the column on the right reads the
//! selection back, so toggling an item updates it. The items are a `SearchableVec`, which
//! filters as you type in the search field; a plain `Vec` would show the field but never filter.

use gc_showcase::gpui_kit::component::combobox::{Combobox, ComboboxEvent, ComboboxState};
use gc_showcase::gpui_kit::component::select::SearchableVec;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IndexPath, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const FRAMEWORKS: [&str; 6] = ["GPUI", "Iced", "Slint", "egui", "Dioxus", "Tauri"];

type Items = SearchableVec<&'static str>;
type State = Entity<ComboboxState<Items>>;

struct ComboboxStates {
    single: State,
    multiple: State,
    empty: State,
    disabled: State,
}

impl ComboboxStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut combobox = |selected: &[usize], multiple: bool| {
            let selected = selected.iter().copied().map(IndexPath::new).collect();
            let state = cx.new(|cx| {
                ComboboxState::new(
                    SearchableVec::new(FRAMEWORKS.to_vec()),
                    selected,
                    window,
                    cx,
                )
                .searchable(true)
                .multiple(multiple)
            });
            cx.subscribe(&state, |_, _, _: &ComboboxEvent<_>, cx| cx.notify())
                .detach();
            state
        };
        Self {
            single: combobox(&[0], false),
            multiple: combobox(&[0, 2], true),
            empty: combobox(&[], true),
            disabled: combobox(&[1], false),
        }
    }
}

/// The selected values of `state`, comma separated, or "No value".
fn selection(state: &State, cx: &App) -> SharedString {
    let values = state.read(cx).selected_values();
    if values.is_empty() {
        "No value".into()
    } else {
        format!("= {}", values.join(", ")).into()
    }
}

/// One labelled row: the label in a fixed column, the combobox, then what it holds.
fn row(label: &'static str, combobox: Combobox<Items>, state: &State, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(div().w_56().flex_none().child(combobox))
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child(selection(state, cx)),
        )
}

impl Render for ComboboxStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Single",
                    Combobox::new(&self.single).search_placeholder("Search frameworks"),
                    &self.single,
                    cx,
                ))
                .child(row(
                    "Multiple",
                    Combobox::new(&self.multiple).search_placeholder("Search frameworks"),
                    &self.multiple,
                    cx,
                ))
                .child(row(
                    "Placeholder",
                    Combobox::new(&self.empty)
                        .placeholder("Choose frameworks")
                        .cleanable(true),
                    &self.empty,
                    cx,
                ))
                .child(row(
                    "Disabled",
                    Combobox::new(&self.disabled).disabled(true),
                    &self.disabled,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ComboboxStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "combobox-states",
        title: "Combobox",
        subject: Subject::Component("Combobox"),
        size: (580, 232),
        source: include_str!("combobox_states.rs"),
        build,
    }
}
