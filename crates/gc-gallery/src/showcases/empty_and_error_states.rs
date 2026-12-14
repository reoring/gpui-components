//! Usage example of the `empty-and-error-states` template: the three states side by side, each
//! a `StateRegion` filling a bordered panel the way it replaces a list — a project list before
//! the first project, a search that matched nothing, and a load that failed. The line under the
//! panels names the last button pressed; an application creates, clears or reloads instead.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::empty_and_error_states::{
    RegionAction, RegionState, StateRegion, StateRegionEvent,
};

struct StatesDemo {
    regions: Vec<(&'static str, Entity<StateRegion>)>,
    last: SharedString,
    _events: Vec<Subscription>,
}

impl StatesDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let states = [
            (
                "Empty",
                RegionState::Empty {
                    icon: IconName::FolderPlus,
                    title: "No projects yet".into(),
                    description: "Projects group your files and the people who work on them."
                        .into(),
                    action: Some(RegionAction {
                        label: "New project".into(),
                        icon: IconName::Plus,
                    }),
                },
            ),
            (
                "No results",
                RegionState::NoResults {
                    query: "quarterly report".into(),
                },
            ),
            (
                "Error",
                RegionState::Error {
                    title: "Couldn't load projects".into(),
                    message: "The server didn't answer. Check your connection and try again."
                        .into(),
                    detail: Some("GET /api/projects: 503 Service Unavailable".into()),
                },
            ),
        ];
        let regions: Vec<_> = states
            .into_iter()
            .map(|(label, state)| (label, cx.new(|_| StateRegion::new(state))))
            .collect();
        let _events = regions
            .iter()
            .map(|(_, region)| {
                cx.subscribe(region, |this, _, event: &StateRegionEvent, cx| {
                    this.last = match event {
                        StateRegionEvent::ActionPressed => "Last pressed: New project",
                        StateRegionEvent::ClearFilter => "Last pressed: Clear filter",
                        StateRegionEvent::Retry => "Last pressed: Retry",
                    }
                    .into();
                    cx.notify();
                })
            })
            .collect();
        Self {
            regions,
            last: "Press a button in a panel".into(),
            _events,
        }
    }
}

impl Render for StatesDemo {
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
            v_flex()
                .size_full()
                .gap_3()
                .child(h_flex().flex_1().items_stretch().gap_4().children(panels))
                .child(
                    div()
                        .id("last-pressed")
                        .role(Role::Status)
                        .aria_label(self.last.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(self.last.clone()),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(StatesDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "empty-and-error-states",
        title: "Empty and error states",
        subject: Subject::Template("empty-and-error-states"),
        size: (1040, 440),
        source: include_str!("empty_and_error_states.rs"),
        build,
    }
}
