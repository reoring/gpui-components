//! The Kit's `Avatar` drawn from a name: its initials on a colour picked from them, so a person
//! keeps one colour everywhere. The four sizes, the placeholder icon when there is no name, and an
//! `AvatarGroup` that overlaps avatars and folds the rest into an ellipsis past its limit. Click a
//! person to select them; the button grows or shrinks the group's limit.

use gc_showcase::gpui_kit::component::avatar::{Avatar, AvatarGroup};
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const PEOPLE: [&str; 6] = [
    "Ada Lovelace",
    "Grace Hopper",
    "Alan Turing",
    "Katherine Johnson",
    "Linus Torvalds",
    "Margaret Hamilton",
];

struct AvatarInitials {
    selected: usize,
    group_limit: usize,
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
        .child(div().flex_1().child(content))
}

impl Render for AvatarInitials {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let name = PEOPLE[self.selected];

        let sizes = h_flex()
            .gap_4()
            .child(Avatar::new().name(name).xsmall())
            .child(Avatar::new().name(name).small())
            .child(Avatar::new().name(name))
            .child(Avatar::new().name(name).large());

        let people = h_flex()
            .gap_3()
            .children(PEOPLE.iter().enumerate().map(|(ix, person)| {
                let selected = ix == self.selected;
                div()
                    .id(("person", ix))
                    .p_0p5()
                    .rounded(theme.radius_full())
                    .border_2()
                    .border_color(if selected {
                        theme.ring
                    } else {
                        theme.background
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = ix;
                        cx.notify();
                    }))
                    .child(Avatar::new().name(*person))
            }));

        // `AvatarGroup` lays its avatars out right to left and reports no width of its own: give
        // it the row's width and pack it to the start, or it spills left over the label.
        let group_limit = self.group_limit;
        let group = v_flex()
            .gap_3()
            .child(
                AvatarGroup::new()
                    .children(PEOPLE.iter().map(|person| Avatar::new().name(*person)))
                    .limit(group_limit)
                    .ellipsis()
                    .justify_start(),
            )
            .child(
                h_flex().child(
                    Button::new("limit")
                        .small()
                        .label(if group_limit < PEOPLE.len() {
                            "Show all"
                        } else {
                            "Limit to 3"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.group_limit = if this.group_limit < PEOPLE.len() {
                                PEOPLE.len()
                            } else {
                                3
                            };
                            cx.notify();
                        })),
                ),
            );

        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row("Sizes", sizes, cx))
                .child(row(
                    "People",
                    v_flex().gap_2().child(people).child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!("Selected: {name}")),
                    ),
                    cx,
                ))
                .child(row(
                    "No name",
                    h_flex()
                        .gap_4()
                        .child(Avatar::new().small())
                        .child(Avatar::new())
                        .child(Avatar::new().large()),
                    cx,
                ))
                .child(row("Group", group, cx)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| AvatarInitials {
        selected: 0,
        group_limit: 3,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "avatar-initials",
        title: "Avatar initials",
        subject: Subject::Component("Avatar"),
        size: (640, 450),
        source: include_str!("avatar_initials.rs"),
        build,
    }
}
