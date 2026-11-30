//! The `app-shell` template with a detail view: a mail client whose left column is one headless
//! panel holding the `nav-list` template, whose right column is one headless panel holding the
//! `detail-panel` template filled from the selected message, and whose status bar carries a
//! transient message after the left items. Selecting a message opens the detail view; closing it
//! (its close button, or Escape) passes the right column an empty list. What the panel reports
//! (Archive, Reply, Forward, the sender's link, Open the message, a copy, a label chip)
//! replaces the status bar's message.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::app_shell::{
    AppShell, AppShellEvent, Crumb, Panel, ProductMark, Side, StatusItem, StatusTone,
};
use gc_templates::detail_panel::{
    Body, Detail, DetailAction, DetailPanel, DetailPanelEvent, Field, Group, Item,
};
use gc_templates::nav_list::{NavItem, NavList, NavListEvent, NavOptions, NavSection};

const MESSAGES: [(&str, &str, &str); 5] = [
    ("Grace Hopper", "Compiler review notes", "09:41"),
    ("Ada Lovelace", "Re: Quarterly planning", "08:15"),
    ("Travel desk", "Your trip to Lisbon", "Yesterday"),
    ("Finance", "March statement", "Mon"),
    ("Alan Turing", "Lunch on Thursday?", "Mon"),
];

fn item(title: &'static str, icon: IconName, badge: Option<&'static str>) -> NavItem {
    NavItem {
        id: title.to_lowercase().into(),
        title: title.into(),
        icon: Some(icon),
        badge: badge.map(SharedString::from),
    }
}

fn sections() -> Vec<NavSection> {
    vec![
        NavSection {
            id: "mailboxes".into(),
            title: "".into(),
            items: vec![
                item("Inbox", IconName::Inbox, Some("12")),
                item("Starred", IconName::Star, None),
                item("Sent", IconName::Send, None),
                item("Drafts", IconName::FileText, Some("2")),
            ],
        },
        NavSection {
            id: "folders".into(),
            title: "Folders".into(),
            items: vec![
                item("Receipts", IconName::Receipt, None),
                item("Travel", IconName::Plane, Some("1")),
                item("Archive", IconName::Archive, None),
            ],
        },
    ]
}

/// The main region: the messages of the open mailbox; a click selects one.
struct Messages {
    selected: Option<usize>,
}

struct MessageSelected(usize);

impl EventEmitter<MessageSelected> for Messages {}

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
                        cx.emit(MessageSelected(ix));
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

/// The detail view: the `detail-panel` template filled from one message.
fn detail(message: usize) -> Detail {
    let (from, subject, when) = MESSAGES[message];
    Detail {
        title: subject.into(),
        subtitle: format!("Message · Inbox · {when}").into(),
        actions: vec![DetailAction {
            id: "archive".into(),
            label: "Archive".into(),
            icon: Some(IconName::Archive),
            disabled: None,
            destructive: false,
        }],
        commands: vec![
            DetailAction {
                id: "reply".into(),
                label: "Reply".into(),
                icon: None,
                disabled: None,
                destructive: false,
            },
            DetailAction {
                id: "forward".into(),
                label: "Forward".into(),
                icon: None,
                disabled: None,
                destructive: false,
            },
        ],
        groups: vec![
            Group {
                body: Body::Fields(vec![
                    Field {
                        label: "From".into(),
                        value: from.into(),
                        link: true,
                        ..Field::default()
                    },
                    Field {
                        label: "To".into(),
                        value: "you".into(),
                        ..Field::default()
                    },
                ]),
                ..Group::default()
            },
            Group {
                title: "Thread".into(),
                count: Some(1),
                body: Body::Items(vec![Item {
                    title: from.into(),
                    note: when.into(),
                    text: "Thanks for the draft. I left comments on the second section; the \
                           numbers in the table still use last quarter's baseline. Can we go \
                           over them before Thursday?"
                        .into(),
                    ..Item::default()
                }]),
                more: Some("Open the message".into()),
            },
            Group {
                title: "Labels".into(),
                count: Some(2),
                body: Body::Chips(vec!["work".into(), "planning".into()]),
                more: None,
            },
        ],
        ..Detail::default()
    }
}

/// What the status bar's message says the detail panel reported.
fn heard(event: &DetailPanelEvent) -> SharedString {
    match event {
        DetailPanelEvent::CloseRequested => "Closed".into(),
        DetailPanelEvent::Action(id) => format!("Action {id}").into(),
        DetailPanelEvent::Copied { label, value } => format!("Copied {label}: {value}").into(),
        DetailPanelEvent::LinkActivated { .. } => "Open the sender".into(),
        DetailPanelEvent::MoreActivated { .. } => "Open the message".into(),
    }
}

struct DetailDemo {
    shell: Entity<AppShell>,
    nav: Entity<NavList>,
    detail: Entity<DetailPanel>,
    _subscriptions: Vec<Subscription>,
}

impl DetailDemo {
    fn open(&mut self, message: usize, cx: &mut Context<Self>) {
        self.detail
            .update(cx, |panel, cx| panel.set_detail(detail(message), cx));
        let body: AnyView = self.detail.clone().into();
        self.shell.update(cx, |shell, cx| {
            shell.set_panels(Side::Right, vec![headless("message", body)], cx)
        });
    }
}

/// A panel without title or actions: its view draws everything.
fn headless(id: &'static str, body: AnyView) -> Panel {
    Panel {
        id: id.into(),
        title: SharedString::default(),
        actions: Vec::new(),
        collapsed: false,
        body,
    }
}

fn status(
    id: &'static str,
    text: &'static str,
    icon: Option<IconName>,
    tone: StatusTone,
) -> StatusItem {
    StatusItem {
        id: id.into(),
        text: text.into(),
        icon,
        tone,
        clickable: false,
    }
}

fn crumbs(mailbox: &SharedString) -> Vec<Crumb> {
    vec![
        Crumb {
            id: "account".into(),
            text: "ada@example.com".into(),
            icon: Some(IconName::CircleUser),
        },
        Crumb {
            id: mailbox.clone(),
            text: mailbox.clone(),
            icon: None,
        },
    ]
}

impl Render for DetailDemo {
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
            hide_filter: true,
            ..NavOptions::default()
        };
        let nav = cx.new(|cx| NavList::new(sections(), options, window, cx));
        let messages = cx.new(|_| Messages { selected: Some(1) });
        let detail = cx.new(|cx| DetailPanel::new(detail(1), cx));
        let shell = cx.new(|cx| {
            let mut shell = AppShell::new(
                vec![headless("mailboxes", nav.clone().into())],
                messages.clone().into(),
                vec![headless("message", detail.clone().into())],
                cx,
            );
            shell.set_product(
                Some(ProductMark {
                    name: "Mail".into(),
                    icon: IconName::Inbox,
                }),
                cx,
            );
            shell.set_breadcrumb(crumbs(&"Inbox".into()), cx);
            shell.set_status(
                vec![status(
                    "online",
                    "Online",
                    Some(IconName::CircleCheck),
                    StatusTone::Success,
                )],
                vec![status("unread", "12 unread", None, StatusTone::Normal)],
                cx,
            );
            shell.set_message(
                Some(status(
                    "sending",
                    "Sending 1 message…",
                    None,
                    StatusTone::Busy,
                )),
                cx,
            );
            shell
        });
        let subscriptions = vec![
            cx.subscribe(
                &messages,
                |this: &mut DetailDemo, _, event: &MessageSelected, cx| this.open(event.0, cx),
            ),
            cx.subscribe(
                &detail,
                |this: &mut DetailDemo, _, event: &DetailPanelEvent, cx| {
                    this.shell.update(cx, |shell, cx| {
                        if matches!(event, DetailPanelEvent::CloseRequested) {
                            shell.set_panels(Side::Right, Vec::new(), cx);
                        }
                        let message = StatusItem {
                            id: "heard".into(),
                            text: heard(event),
                            icon: None,
                            tone: StatusTone::Normal,
                            clickable: false,
                        };
                        shell.set_message(Some(message), cx);
                    });
                },
            ),
            cx.subscribe(
                &nav,
                |this: &mut DetailDemo, _, event: &NavListEvent, cx| {
                    let NavListEvent::ItemActivated { item, .. } = event;
                    let title: SharedString = sections()
                        .into_iter()
                        .flat_map(|section| section.items)
                        .find(|candidate| candidate.id == *item)
                        .map_or_else(|| item.clone(), |found| found.title);
                    this.shell
                        .update(cx, |shell, cx| shell.set_breadcrumb(crumbs(&title), cx));
                },
            ),
            cx.subscribe(
                &shell,
                |this: &mut DetailDemo, _, event: &AppShellEvent, cx| {
                    if let AppShellEvent::ProductClicked | AppShellEvent::CrumbClicked(_) = event {
                        this.nav.update(cx, |nav, cx| {
                            nav.set_active(Some(("mailboxes".into(), "inbox".into())), cx)
                        });
                        this.shell.update(cx, |shell, cx| {
                            shell.set_breadcrumb(crumbs(&"Inbox".into()), cx)
                        });
                    }
                },
            ),
        ];
        DetailDemo {
            shell,
            nav,
            detail,
            _subscriptions: subscriptions,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "app-shell-detail",
        title: "Application shell, detail view",
        subject: Subject::Template("app-shell"),
        size: (1100, 640),
        source: include_str!("app_shell_detail.rs"),
        build,
    }
}
