//! The `app-shell` template with its left column collapsed to a rail, in a window whose title bar
//! leaves room for the traffic lights macOS draws over it (`set_traffic_light_inset(true)`; the
//! application decides, here as a macOS build would). The left column is one headless panel
//! holding the `nav-list` template; the same entity is the rail, switched to its compact form
//! while the column is collapsed. The sidebar toggle brings the full list back.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::app_shell::{
    AppShell, AppShellEvent, Crumb, Panel, ProductMark, StatusItem, StatusTone,
};
use gc_templates::nav_list::{NavItem, NavList, NavListEvent, NavOptions, NavSection};

const MESSAGES: [(&str, &str, &str); 5] = [
    ("Grace Hopper", "Compiler review notes", "09:41"),
    ("Ada Lovelace", "Re: Quarterly planning", "08:15"),
    ("Travel desk", "Your trip to Lisbon", "Yesterday"),
    ("Finance", "March statement", "Mon"),
    ("Alan Turing", "Lunch on Thursday?", "Mon"),
];

fn item(title: &'static str, icon: Option<IconName>, badge: Option<&'static str>) -> NavItem {
    NavItem {
        id: title.to_lowercase().into(),
        title: title.into(),
        icon,
        badge: badge.map(SharedString::from),
    }
}

fn sections() -> Vec<NavSection> {
    vec![
        NavSection {
            id: "mailboxes".into(),
            title: "".into(),
            items: vec![
                item("Inbox", Some(IconName::Inbox), Some("12")),
                item("Starred", Some(IconName::Star), None),
                item("Sent", Some(IconName::Send), None),
                item("Drafts", Some(IconName::FileText), Some("2")),
            ],
        },
        NavSection {
            id: "labels".into(),
            title: "Labels".into(),
            items: vec![
                item("Work", None, None),
                item("Family", None, None),
                item("Finance", None, Some("3")),
            ],
        },
    ]
}

/// The main region: the messages of the open mailbox; a click selects one.
struct Messages {
    selected: Option<usize>,
}

impl Render for Messages {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border, hover, selected_bg) = (
            theme.muted_foreground,
            theme.border,
            theme.list_hover,
            theme.list_active,
        );
        let rows = MESSAGES
            .iter()
            .enumerate()
            .map(|(ix, (from, subject, when))| {
                let selected = self.selected == Some(ix);
                v_flex()
                    .id(("message", ix))
                    .gap_0p5()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(border)
                    .cursor_pointer()
                    .map(|row| {
                        if selected {
                            row.bg(selected_bg)
                        } else {
                            row.hover(move |row| row.bg(hover))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = Some(ix);
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .text_sm()
                            .child(div().font_weight(FontWeight::MEDIUM).child(*from))
                            .child(div().text_xs().text_color(muted).child(*when)),
                    )
                    .child(div().text_sm().text_color(muted).child(*subject))
            });
        v_flex()
            .id("messages")
            .size_full()
            .bg(theme.background)
            .children(rows)
    }
}

fn crumbs(mailbox: SharedString) -> Vec<Crumb> {
    vec![
        Crumb {
            id: "account".into(),
            text: "ada@example.com".into(),
            icon: Some(IconName::CircleUser),
        },
        Crumb {
            id: mailbox.clone(),
            text: mailbox,
            icon: None,
        },
    ]
}

struct RailDemo {
    shell: Entity<AppShell>,
    _subscriptions: Vec<Subscription>,
}

impl Render for RailDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .overflow_hidden()
                .child(self.shell.clone()),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let options = NavOptions {
            active: Some(("mailboxes".into(), "inbox".into())),
            compact: true,
            ..NavOptions::default()
        };
        let nav = cx.new(|cx| NavList::new(sections(), options, window, cx));
        let messages: AnyView = cx.new(|_| Messages { selected: None }).into();
        let shell = cx.new(|cx| {
            let mailboxes = Panel {
                id: "mailboxes".into(),
                title: SharedString::default(),
                actions: Vec::new(),
                collapsed: false,
                body: nav.clone().into(),
            };
            let mut shell = AppShell::new(vec![mailboxes], messages, Vec::new(), cx);
            shell.set_rail(Some(nav.clone().into()), cx);
            shell.set_left_collapsed(true, cx);
            shell.set_traffic_light_inset(true, cx);
            shell.set_product(
                Some(ProductMark {
                    name: "Mail".into(),
                    icon: IconName::Inbox,
                }),
                cx,
            );
            shell.set_breadcrumb(crumbs("Inbox".into()), cx);
            shell.set_status(
                vec![StatusItem {
                    id: "online".into(),
                    text: "Online".into(),
                    icon: Some(IconName::CircleCheck),
                    tone: StatusTone::Success,
                    clickable: false,
                }],
                Vec::new(),
                cx,
            );
            shell
        });
        let subscriptions = vec![
            // The rail shows the list's compact form; the full column shows the full one.
            cx.subscribe(&shell, {
                let nav = nav.clone();
                move |_: &mut RailDemo, _, event: &AppShellEvent, cx| {
                    if let AppShellEvent::LeftColumnToggled { collapsed } = event {
                        nav.update(cx, |nav, cx| nav.set_compact(*collapsed, cx));
                    }
                }
            }),
            cx.subscribe(&nav, |this: &mut RailDemo, _, event: &NavListEvent, cx| {
                let NavListEvent::ItemActivated { item, .. } = event;
                let title = sections()
                    .into_iter()
                    .flat_map(|section| section.items)
                    .find(|candidate| candidate.id == *item)
                    .map_or_else(|| item.clone(), |found| found.title);
                this.shell
                    .update(cx, |shell, cx| shell.set_breadcrumb(crumbs(title), cx));
            }),
        ];
        RailDemo {
            shell,
            _subscriptions: subscriptions,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "app-shell-rail",
        title: "Application shell, rail",
        subject: Subject::Template("app-shell"),
        size: (900, 560),
        source: include_str!("app_shell_rail.rs"),
        build,
    }
}
