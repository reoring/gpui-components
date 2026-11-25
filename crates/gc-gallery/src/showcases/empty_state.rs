//! The Kit `Empty` state with every slot: media (an icon in its frame, or an avatar group), title,
//! description and an action. Create project fills the left list, which then replaces its empty
//! state (newest first, scrolling once it outgrows the panel), and Clear brings the empty state
//! back; the right one is outlined with a visible border.

use gc_showcase::gpui_kit::component::avatar::{Avatar, AvatarGroup};
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::empty::{
    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct EmptyState {
    projects: usize,
    /// Invitations sent from the right panel; the panel stays empty until someone accepts.
    invites: usize,
}

impl EmptyState {
    fn projects_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.projects == 0 {
            return Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(IconName::FolderOpen)),
                        )
                        .title(EmptyTitle::new().child("No projects yet"))
                        .description(
                            EmptyDescription::new()
                                .child("Projects group your documents. Create one to start."),
                        ),
                )
                .content(
                    EmptyContent::new().child(
                        Button::new("create")
                            .primary()
                            .small()
                            .icon(IconName::Plus)
                            .label("Create project")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.projects += 1;
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element();
        }
        // The buttons come first and the list scrolls under them, so they stay in the panel
        // however many projects there are.
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("another")
                            .small()
                            .outline()
                            .label("Add another")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.projects += 1;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("clear")
                            .small()
                            .ghost()
                            .label("Clear")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.projects = 0;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("projects")
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .children((1..=self.projects).rev().map(|n| {
                        h_flex()
                            .gap_2()
                            .text_sm()
                            .child(Icon::new(IconName::Folder).small())
                            .child(format!("Project {n}"))
                    }))
                    .overflow_y_scrollbar(),
            )
            .into_any_element()
    }
}

impl Render for EmptyState {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = |cx: &App| {
            div()
                .flex()
                .h_full()
                .border_1()
                .border_color(cx.theme().border)
                .rounded(cx.theme().radius_lg)
        };
        let projects = self.projects_panel(cx);
        stage(cx).child(
            div()
                .size_full()
                .grid()
                .grid_cols(2)
                .gap_6()
                .child(panel(cx).child(projects))
                .child(
                    Empty::new()
                        .h_full()
                        .border_1()
                        .header(
                            EmptyHeader::new()
                                .media(
                                    EmptyMedia::new().child(
                                        AvatarGroup::new()
                                            .small()
                                            .child(Avatar::new().name("Ada Lovelace"))
                                            .child(Avatar::new().name("Grace Hopper"))
                                            .child(Avatar::new().name("Alan Turing")),
                                    ),
                                )
                                .title(EmptyTitle::new().child("No collaborators"))
                                .description(EmptyDescription::new().child(match self.invites {
                                    0 => "Invite people to edit with you.".into(),
                                    1 => "1 invitation sent.".into(),
                                    n => format!("{n} invitations sent."),
                                })),
                        )
                        .content(
                            EmptyContent::new().child(
                                Button::new("invite")
                                    .outline()
                                    .small()
                                    .icon(IconName::User)
                                    .label("Invite")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.invites += 1;
                                        cx.notify();
                                    })),
                            ),
                        ),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| EmptyState {
        projects: 0,
        invites: 0,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "empty-state",
        title: "Empty state",
        subject: Subject::Component("Empty"),
        size: (760, 320),
        source: include_str!("empty_state.rs"),
        build,
    }
}
