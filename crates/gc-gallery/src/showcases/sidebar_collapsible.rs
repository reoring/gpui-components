//! The Kit's `Sidebar`: a `SidebarHeader`, `SidebarGroup`s of `SidebarMenu` items (one with an
//! open submenu), and a `SidebarFooter`. The sidebar holds no state: the showcase keeps the active
//! item and whether the sidebar is collapsed to icons. Click an item to make it active, click
//! Projects to open or close its submenu, and click the `SidebarToggleButton` beside the page
//! title to collapse or expand the sidebar.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::avatar::Avatar;
use gc_showcase::gpui_kit::component::sidebar::{
    Sidebar, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuItem,
    SidebarToggleButton,
};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(group, [(item, icon)])`; the "Projects" item carries the submenu below.
const GROUPS: [(&str, &[(&str, IconName)]); 2] = [
    (
        "Platform",
        &[
            ("Dashboard", IconName::LayoutDashboard),
            ("Inbox", IconName::Inbox),
            ("Projects", IconName::Folder),
        ],
    ),
    (
        "Settings",
        &[
            ("Account", IconName::User),
            ("Billing", IconName::CreditCard),
        ],
    ),
];

const PROJECTS: [&str; 2] = ["Website", "Mobile app"];

struct SidebarCollapsible {
    active: &'static str,
    collapsed: bool,
}

impl SidebarCollapsible {
    fn item(&self, label: &'static str, cx: &mut Context<Self>) -> SidebarMenuItem {
        SidebarMenuItem::new(label)
            .active(self.active == label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active = label;
                cx.notify();
            }))
    }
}

impl Render for SidebarCollapsible {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collapsed = self.collapsed;
        let groups: Vec<SidebarGroup<SidebarMenu>> = GROUPS
            .iter()
            .map(|&(group, items)| {
                SidebarGroup::new(group).child(SidebarMenu::new().children(items.iter().map(
                    |&(label, icon)| {
                        if label == "Projects" {
                            // A group of pages, not a page: a click opens or closes the
                            // submenu and leaves the active page where it is.
                            SidebarMenuItem::new(label)
                                .icon(icon)
                                .default_open(true)
                                .click_to_toggle(true)
                                .children(PROJECTS.map(|project| self.item(project, cx)))
                        } else {
                            self.item(label, cx).icon(icon)
                        }
                    },
                )))
            })
            .collect();

        let header = SidebarHeader::new()
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(IconName::Boxes).size_5())
                    .when(!collapsed, |this| {
                        this.child(div().text_sm().font_semibold().child("Acme Inc"))
                    }),
            )
            .when(!collapsed, |this| {
                this.child(Icon::new(IconName::ChevronsUpDown).small())
            });

        let footer = SidebarFooter::new().child(
            h_flex()
                .gap_2()
                .child(Avatar::new().name("Ada Lovelace").small())
                .when(!collapsed, |this| {
                    this.child(div().text_sm().child("Ada Lovelace"))
                }),
        );

        let theme = cx.theme();
        let page = v_flex()
            .flex_1()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        SidebarToggleButton::new()
                            .collapsed(collapsed)
                            .accessibility_label(if collapsed {
                                "Expand sidebar"
                            } else {
                                "Collapse sidebar"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.collapsed = !this.collapsed;
                                cx.notify();
                            })),
                    )
                    .child(div().text_lg().child(self.active)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(if collapsed {
                        "Sidebar collapsed to icons."
                    } else {
                        "Sidebar expanded."
                    }),
            );

        stage(cx).p_0().child(
            h_flex()
                .size_full()
                .items_start()
                .child(
                    Sidebar::new("sidebar")
                        .collapsed(collapsed)
                        .header(header)
                        .footer(footer)
                        .children(groups),
                )
                .child(page),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| SidebarCollapsible {
        active: "Website",
        collapsed: false,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "sidebar-collapsible",
        title: "Sidebar, collapsible",
        subject: Subject::Component("Sidebar"),
        size: (640, 440),
        source: include_str!("sidebar_collapsible.rs"),
        build,
    }
}
