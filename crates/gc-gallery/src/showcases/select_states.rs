//! A Kit `Select` in its common states: a flat list with a value, a searchable list of named
//! groups, an empty select with a placeholder and a clear button, and a disabled select. Each
//! select owns a `SelectState` entity holding its items and selection; the column on the right
//! reads the chosen value back, so picking an item updates it.

use gc_showcase::gpui_kit::component::select::{
    SearchableVec, Select, SelectEvent, SelectGroup, SelectState,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IndexPath, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const LANGUAGES: [&str; 5] = ["Rust", "Go", "TypeScript", "Python", "Zig"];

type Grouped = SearchableVec<SelectGroup<&'static str>>;

struct SelectStates {
    basic: Entity<SelectState<Vec<&'static str>>>,
    grouped: Entity<SelectState<Grouped>>,
    empty: Entity<SelectState<Vec<&'static str>>>,
    disabled: Entity<SelectState<Vec<&'static str>>>,
}

impl SelectStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut list = |selected: Option<usize>| {
            let state = cx.new(|cx| {
                SelectState::new(LANGUAGES.to_vec(), selected.map(IndexPath::new), window, cx)
            });
            cx.subscribe(&state, |_, _, _: &SelectEvent<_>, cx| cx.notify())
                .detach();
            state
        };
        let (basic, empty, disabled) = (list(Some(0)), list(None), list(Some(2)));

        let zones: Grouped = SearchableVec::new(vec![
            SelectGroup::new("Europe").items(["Lisbon", "Berlin", "Helsinki"]),
            SelectGroup::new("Americas").items(["New York", "Denver", "São Paulo"]),
            SelectGroup::new("Asia").items(["Tokyo", "Singapore"]),
        ]);
        let grouped = cx.new(|cx| {
            SelectState::new(zones, Some(IndexPath::new(1).section(1)), window, cx).searchable(true)
        });
        cx.subscribe(&grouped, |_, _, _: &SelectEvent<_>, cx| cx.notify())
            .detach();

        Self {
            basic,
            grouped,
            empty,
            disabled,
        }
    }
}

/// One labelled row: the label in a fixed column, the select, then the value it holds.
fn row(label: &'static str, select: impl IntoElement, value: Option<&str>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    let value: SharedString = value.map_or("No value".into(), |v| format!("= {v}").into());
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
        .child(div().w_56().flex_none().child(select))
        .child(div().text_sm().text_color(muted).child(value))
}

impl Render for SelectStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let basic = self.basic.read(cx).selected_value().copied();
        let grouped = self.grouped.read(cx).selected_value().copied();
        let empty = self.empty.read(cx).selected_value().copied();
        let disabled = self.disabled.read(cx).selected_value().copied();
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row("Basic", Select::new(&self.basic), basic, cx))
                .child(row(
                    "Grouped",
                    Select::new(&self.grouped)
                        .title_prefix("Zone: ")
                        .search_placeholder("Search cities"),
                    grouped,
                    cx,
                ))
                .child(row(
                    "Placeholder",
                    Select::new(&self.empty)
                        .placeholder("Pick a language")
                        .cleanable(true),
                    empty,
                    cx,
                ))
                .child(row(
                    "Disabled",
                    Select::new(&self.disabled).disabled(true),
                    disabled,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SelectStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "select-states",
        title: "Select",
        subject: Subject::Component("Select"),
        size: (560, 232),
        source: include_str!("select_states.rs"),
        build,
    }
}
