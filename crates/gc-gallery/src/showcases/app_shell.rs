//! Usage example of the `app-shell` template, framed like a window region: a document
//! application's frame with the product mark, a breadcrumb and a Share action in the title bar, a
//! navigation list, a collapsed outline, the open document, a details column and a status bar.
//! Every region is a small view of this file; the application answers the shell's events.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::list::ListItem;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::app_shell::{
    AppShell, AppShellEvent, Crumb, Panel, PanelAction, ProductMark, StatusItem, StatusTone,
};

const FOLDERS: [(IconName, &str); 6] = [
    (IconName::Inbox, "Inbox"),
    (IconName::FileText, "Drafts"),
    (IconName::Star, "Starred"),
    (IconName::FolderOpen, "Projects"),
    (IconName::Globe, "Shared with me"),
    (IconName::Delete, "Trash"),
];

const DETAILS: [(&str, &str); 5] = [
    ("Owner", "Ada Lovelace"),
    ("Created", "12 March"),
    ("Modified", "Today, 09:41"),
    ("Words", "1,284"),
    ("Status", "In review"),
];

struct Navigation {
    selected: usize,
}

/// A panel body at the shell's density: compact rows in a padded column.
impl Render for Navigation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = FOLDERS.iter().enumerate().map(|(ix, (icon, name))| {
            ListItem::new(ix)
                .text_sm()
                .selected(ix == self.selected)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = ix;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .child(Icon::new(*icon).small().text_color(muted))
                        .child(*name),
                )
        });
        div().id("folders").size_full().px_1().py_1().children(rows)
    }
}

/// The collapsed panel's body, an empty panel's hint; not rendered while the panel is collapsed.
struct Outline;

impl Render for Outline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_3()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            // A box that may shrink, so the hint wraps in a narrow column instead of overflowing.
            .child(
                div()
                    .min_w_0()
                    .text_center()
                    .child("No headings in this document"),
            )
    }
}

struct Document;

impl Render for Document {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .gap_3()
            .px_10()
            .py_8()
            .bg(theme.background)
            .child(div().text_2xl().font_semibold().child("Quarterly planning"))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Edited today by Ada Lovelace and Grace Hopper"),
            )
            .child(div().line_height(rems(1.6)).child(
                "This quarter we finish the migration to the new storage engine, ship offline \
                 editing to every customer, and halve the time a new teammate needs before their \
                 first change lands. Each goal below names its owner, the measure we will report \
                 every two weeks, and what we will stop doing to make room for it.",
            ))
    }
}

struct Details;

impl Render for Details {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            .p_3()
            .text_sm()
            .children(DETAILS.iter().map(|(label, value)| {
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(div().text_color(muted).child(*label))
                    .child(*value)
            }))
    }
}

/// The title bar's actions: the application's own controls.
struct Actions {
    shared: bool,
}

impl Render for Actions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (label, icon) = if self.shared {
            ("Shared", IconName::Check)
        } else {
            ("Share", IconName::Globe)
        };
        h_flex().gap_1().child(
            Button::new("share")
                .xsmall()
                .outline()
                .icon(icon)
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.shared = !this.shared;
                    cx.notify();
                })),
        )
    }
}

struct AppShellDemo {
    shell: Entity<AppShell>,
    /// The last thing the shell reported; a real application saves its layout or runs the action.
    last_event: Option<SharedString>,
    _events: Subscription,
}

fn panel(id: &'static str, title: &'static str, body: AnyView) -> Panel {
    Panel {
        id: id.into(),
        title: title.into(),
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
    clickable: bool,
) -> StatusItem {
    StatusItem {
        id: id.into(),
        text: text.into(),
        icon,
        tone,
        clickable,
    }
}

fn crumb(id: &'static str, icon: IconName) -> Crumb {
    Crumb {
        id: id.into(),
        text: id.into(),
        icon: Some(icon),
    }
}

impl AppShellDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let navigation: AnyView = cx.new(|_| Navigation { selected: 3 }).into();
        let outline: AnyView = cx.new(|_| Outline).into();
        let document: AnyView = cx.new(|_| Document).into();
        let details: AnyView = cx.new(|_| Details).into();
        let actions: AnyView = cx.new(|_| Actions { shared: false }).into();
        let shell = cx.new(|cx| {
            let mut files = panel("files", "Files", navigation);
            files.actions.push(PanelAction {
                id: "new".into(),
                icon: IconName::Plus,
                tooltip: "New document".into(),
            });
            let mut outline = panel("outline", "Outline", outline);
            outline.collapsed = true;
            let mut shell = AppShell::new(
                vec![files, outline],
                document,
                vec![panel("details", "Details", details)],
                cx,
            );
            shell.set_product(
                Some(ProductMark {
                    name: "Notes".into(),
                    icon: IconName::BookOpen,
                }),
                cx,
            );
            shell.set_breadcrumb(
                vec![
                    crumb("Projects", IconName::FolderOpen),
                    crumb("Quarterly planning", IconName::FileText),
                ],
                cx,
            );
            shell.set_actions(Some(actions), cx);
            shell.set_status(
                vec![
                    status(
                        "sync",
                        "Synced",
                        Some(IconName::CircleCheck),
                        StatusTone::Success,
                        false,
                    ),
                    status("words", "1,284 words", None, StatusTone::Normal, false),
                ],
                vec![
                    status("cursor", "Ln 12, Col 4", None, StatusTone::Normal, false),
                    status("encoding", "UTF-8", None, StatusTone::Normal, false),
                    status(
                        "notifications",
                        "",
                        Some(IconName::Bell),
                        StatusTone::Normal,
                        true,
                    ),
                ],
                cx,
            );
            shell
        });
        let _events = cx.subscribe(&shell, |this, _, event: &AppShellEvent, cx| {
            this.last_event = Some(match event {
                AppShellEvent::PanelAction { action, .. } => format!("Action {action}").into(),
                AppShellEvent::StatusItemClicked(id) => format!("Clicked {id}").into(),
                AppShellEvent::PanelToggled { panel, .. } => format!("Toggled {panel}").into(),
                AppShellEvent::LeftColumnToggled { collapsed: true } => "Sidebar hidden".into(),
                AppShellEvent::LeftColumnToggled { collapsed: false } => "Sidebar shown".into(),
                AppShellEvent::ProductClicked => "Go home".into(),
                AppShellEvent::CrumbClicked(id) => format!("Go to {id}").into(),
                AppShellEvent::SearchRequested => "Search".into(),
            });
            cx.notify();
        });
        Self {
            shell,
            last_event: None,
            _events,
        }
    }
}

impl Render for AppShellDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx)
            .child(
                div()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(self.shell.clone()),
            )
            .children(self.last_event.clone().map(|event| {
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(event)
            }))
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(AppShellDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "app-shell",
        title: "Application shell",
        subject: Subject::Template("app-shell"),
        size: (1100, 700),
        source: include_str!("app_shell.rs"),
        build,
    }
}
