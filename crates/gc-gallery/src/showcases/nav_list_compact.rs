//! The `nav-list` template in its compact form, as a collapsed sidebar's rail shows it: icons only,
//! every section open with a short rule between headed sections, a monogram for an item without
//! an icon, and the title and badge in each item's tooltip.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::nav_list::{NavItem, NavList, NavListEvent, NavOptions, NavSection};

/// The width of the `app-shell` template's rail.
const SIDEBAR_WIDTH: f32 = 48.;

fn item(title: &'static str, icon: Option<IconName>, badge: Option<&'static str>) -> NavItem {
    NavItem {
        id: title.to_lowercase().into(),
        title: title.into(),
        icon,
        badge: badge.map(SharedString::from),
    }
}

fn section(id: &'static str, title: &'static str, items: Vec<NavItem>) -> NavSection {
    NavSection {
        id: id.into(),
        title: title.into(),
        items,
    }
}

fn sections() -> Vec<NavSection> {
    vec![
        section(
            "mailboxes",
            "",
            vec![
                item("Inbox", Some(IconName::Inbox), Some("12")),
                item("Starred", Some(IconName::Star), None),
                item("Sent", Some(IconName::Send), None),
                item("Drafts", Some(IconName::FileText), Some("2")),
            ],
        ),
        section(
            "folders",
            "Folders",
            vec![
                item("Receipts", Some(IconName::Receipt), None),
                item("Travel", Some(IconName::Plane), Some("1")),
                item("Newsletters", Some(IconName::Newspaper), Some("48")),
                item("Archive", Some(IconName::Archive), None),
            ],
        ),
        section(
            "labels",
            "Labels",
            vec![
                item("Work", None, None),
                item("Family", None, None),
                item("Finance", None, Some("3")),
            ],
        ),
    ]
}

struct NavListDemo {
    nav: Entity<NavList>,
    opened: SharedString,
    _events: Subscription,
}

impl Render for NavListDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).flex().gap_6().child(
            div()
                .w(px(SIDEBAR_WIDTH))
                .h_full()
                .flex_shrink_0()
                .bg(theme.sidebar)
                .border_1()
                .border_color(theme.sidebar_border)
                .child(self.nav.clone()),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.opened.clone()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Hover an item for its title and badge; Up, Down and Enter work as in the full list."),
                ),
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
        let _events = cx.subscribe(&nav, |this: &mut NavListDemo, _, event, cx| {
            let NavListEvent::ItemActivated { section, item } = event;
            this.opened = format!("Opened {section} / {item}").into();
            cx.notify();
        });
        NavListDemo {
            nav,
            opened: "Inbox".into(),
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "nav-list-compact",
        title: "Navigation list, compact",
        subject: Subject::Template("nav-list"),
        size: (420, 560),
        source: include_str!("nav_list_compact.rs"),
        build,
    }
}
