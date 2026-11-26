//! The `app-shell` template with a search trigger: an issue tracker whose title bar carries the
//! product mark, a breadcrumb, the trigger in the middle (placeholder and the `secondary-k` key
//! hint, Cmd-K on macOS and Ctrl-K elsewhere) and a New issue action. Pressing the trigger
//! (pointer, Enter or Space) emits `SearchRequested`; this example says so in the status bar,
//! where an application would open its command palette. Narrow the window: the trigger shrinks
//! before the breadcrumb is cut.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::list::ListItem;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::app_shell::{
    AppShell, AppShellEvent, Crumb, Panel, ProductMark, SearchTrigger, StatusItem, StatusTone,
};

const PROJECTS: [&str; 4] = ["Platform", "Billing", "Mobile app", "Design system"];

const ISSUES: [(&str, &str); 6] = [
    ("PLA-412", "Retry webhooks that time out after a deploy"),
    ("PLA-409", "Show the last sync time in the status bar"),
    ("PLA-407", "Keyboard shortcut to switch projects"),
    ("PLA-401", "Export the issue list as CSV"),
    ("PLA-398", "Archive projects without open issues"),
    ("PLA-390", "Group notifications by project"),
];

/// The left column's body: the projects, compact rows in a padded column.
struct Projects;

impl Render for Projects {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = PROJECTS.iter().enumerate().map(|(ix, name)| {
            ListItem::new(ix).text_sm().selected(ix == 0).child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(IconName::Folder).small().text_color(muted))
                    .child(*name),
            )
        });
        div()
            .id("projects")
            .size_full()
            .px_1()
            .py_1()
            .children(rows)
    }
}

/// The main region: the open project's issues.
struct Issues;

impl Render for Issues {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .children(ISSUES.iter().map(|(key, title)| {
                h_flex()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .w_16()
                            .flex_shrink_0()
                            .text_color(theme.muted_foreground)
                            .font_family(theme.mono_font_family.clone())
                            .child(*key),
                    )
                    .child(div().min_w_0().truncate().child(*title))
            }))
    }
}

/// The title bar's actions.
struct Actions;

impl Render for Actions {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Button::new("new-issue")
            .xsmall()
            .outline()
            .icon(IconName::Plus)
            .label("New issue")
    }
}

struct SearchDemo {
    shell: Entity<AppShell>,
    _events: Subscription,
}

impl Render for SearchDemo {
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

fn crumb(id: &'static str, icon: IconName) -> Crumb {
    Crumb {
        id: id.into(),
        text: id.into(),
        icon: Some(icon),
    }
}

fn status(id: &'static str, text: &'static str, icon: Option<IconName>) -> StatusItem {
    StatusItem {
        id: id.into(),
        text: text.into(),
        icon,
        tone: StatusTone::Normal,
        clickable: false,
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let projects: AnyView = cx.new(|_| Projects).into();
        let issues: AnyView = cx.new(|_| Issues).into();
        let actions: AnyView = cx.new(|_| Actions).into();
        let shell = cx.new(|cx| {
            let panel = Panel {
                id: "projects".into(),
                title: "Projects".into(),
                actions: Vec::new(),
                collapsed: false,
                body: projects,
            };
            let mut shell = AppShell::new(vec![panel], issues, Vec::new(), cx);
            shell.set_product(
                Some(ProductMark {
                    name: "Tracker".into(),
                    icon: IconName::LayoutDashboard,
                }),
                cx,
            );
            shell.set_breadcrumb(
                vec![
                    crumb("Platform", IconName::Folder),
                    crumb("Issues", IconName::Inbox),
                ],
                cx,
            );
            shell.set_search(
                Some(SearchTrigger {
                    placeholder: "Search issues or jump to…".into(),
                    keys: Some("secondary-k".into()),
                }),
                cx,
            );
            shell.set_actions(Some(actions), cx);
            shell.set_status(
                vec![status("synced", "Synced", Some(IconName::CircleCheck))],
                vec![status("count", "6 open issues", None)],
                cx,
            );
            shell
        });
        let _events = cx.subscribe(
            &shell,
            |this: &mut SearchDemo, _, event: &AppShellEvent, cx| {
                if matches!(event, AppShellEvent::SearchRequested) {
                    let message = StatusItem {
                        id: "search".into(),
                        text: "Search requested: the application opens its palette".into(),
                        icon: Some(IconName::Search),
                        tone: StatusTone::Normal,
                        clickable: false,
                    };
                    this.shell
                        .update(cx, |shell, cx| shell.set_message(Some(message), cx));
                }
            },
        );
        SearchDemo { shell, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "app-shell-search",
        title: "Application shell, search",
        subject: Subject::Template("app-shell"),
        size: (1000, 560),
        source: include_str!("app_shell_search.rs"),
        build,
    }
}
