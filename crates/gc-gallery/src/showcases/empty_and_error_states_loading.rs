//! The `empty-and-error-states` template's quiet states, side by side, each a `StateRegion`
//! filling a bordered panel: the first page of a list still loading (the spinner, no action),
//! and a master-detail page before anything is picked (an empty state without an action: the
//! person picks in the list beside it).

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::empty_and_error_states::{RegionState, StateRegion};

struct QuietStates {
    regions: Vec<(&'static str, Entity<StateRegion>)>,
}

impl QuietStates {
    fn new(cx: &mut Context<Self>) -> Self {
        let states = [
            (
                "Loading",
                RegionState::Loading {
                    title: "Loading projects".into(),
                    description: "Asking the server for your projects.".into(),
                },
            ),
            (
                "Nothing picked",
                RegionState::Empty {
                    icon: IconName::Inbox,
                    title: "No project open".into(),
                    description: "Pick a project in the list to see its files.".into(),
                    action: None,
                },
            ),
        ];
        let regions = states
            .into_iter()
            .map(|(label, state)| (label, cx.new(|_| StateRegion::new(state))))
            .collect();
        Self { regions }
    }
}

impl Render for QuietStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let panels = self.regions.iter().map(|(label, region)| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(*label),
                )
                .child(
                    div()
                        .flex_1()
                        .border_1()
                        .border_color(theme.border)
                        .rounded(theme.radius_lg)
                        .child(region.clone()),
                )
        });
        stage(cx).child(
            h_flex()
                .size_full()
                .items_stretch()
                .gap_4()
                .children(panels),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(QuietStates::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "empty-and-error-states-loading",
        title: "Empty and error states: loading and nothing picked",
        subject: Subject::Template("empty-and-error-states"),
        size: (720, 360),
        source: include_str!("empty_and_error_states_loading.rs"),
        build,
    }
}
