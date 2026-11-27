//! The `app-shell` template with a bottom region: a deploy console whose left column lists what
//! it manages, whose main region lists the services, whose right column shows the selected
//! service, and whose bottom region docks the logs of that service under the list, between the
//! two columns. The logs are one headless panel the application draws: a tab row over lines of
//! monospaced text. The button above the list empties the bottom side and fills it again: an
//! empty side has no region and no divider, and comes back at the height it had. The status bar
//! says which happened.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::list::ListItem;
use gc_showcase::gpui_kit::component::tab::{Tab, TabBar};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, EventEmitter, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::app_shell::{AppShell, Crumb, Panel, ProductMark, Side, StatusItem, StatusTone};

const SECTIONS: [(&str, IconName); 4] = [
    ("Services", IconName::Boxes),
    ("Jobs", IconName::Rocket),
    ("Databases", IconName::Database),
    ("Domains", IconName::Globe),
];

/// Name, state, replicas, image.
const SERVICES: [(&str, Health, &str, &str); 5] = [
    (
        "api",
        Health::Degraded,
        "2/3",
        "registry.example.com/api:4.12.0",
    ),
    (
        "worker",
        Health::Running,
        "4/4",
        "registry.example.com/worker:4.12.0",
    ),
    (
        "web",
        Health::Running,
        "3/3",
        "registry.example.com/web:2.8.1",
    ),
    (
        "scheduler",
        Health::Running,
        "1/1",
        "registry.example.com/scheduler:1.4.0",
    ),
    (
        "mailer",
        Health::Stopped,
        "0/1",
        "registry.example.com/mailer:0.9.3",
    ),
];

/// Time, line, whether it is a warning.
const LOG_LINES: [(&str, &str, bool); 11] = [
    (
        "12:00:01.204",
        "starting api 4.12.0 (commit 8f3c2a1)",
        false,
    ),
    (
        "12:00:01.391",
        "config: loaded 14 keys from /etc/api/config.toml",
        false,
    ),
    (
        "12:00:01.522",
        "db: connected to postgres://db-primary:5432/api",
        false,
    ),
    (
        "12:00:01.610",
        "cache: connected to redis://cache:6379 (pool 16)",
        false,
    ),
    ("12:00:02.007", "http: listening on 0.0.0.0:8080", false),
    ("12:00:04.118", "GET /healthz 200 0.4ms", false),
    ("12:00:09.876", "GET /v1/projects?page=2 200 12.8ms", false),
    (
        "12:00:12.330",
        "upstream billing slow: 1,842ms for POST /v1/invoices",
        true,
    ),
    ("12:00:14.002", "GET /healthz 200 0.3ms", false),
    ("12:00:18.451", "POST /v1/projects 201 31.2ms", false),
    (
        "12:00:21.093",
        "retrying billing request (attempt 2 of 3)",
        true,
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Health {
    Running,
    Degraded,
    Stopped,
}

impl Health {
    fn label(self) -> &'static str {
        match self {
            Health::Running => "Running",
            Health::Degraded => "Degraded",
            Health::Stopped => "Stopped",
        }
    }

    fn color(self, cx: &App) -> Hsla {
        let theme = cx.theme();
        match self {
            Health::Running => theme.success,
            Health::Degraded => theme.warning,
            Health::Stopped => theme.muted_foreground,
        }
    }
}

/// The left column's body: what the console manages.
struct Sections;

impl Render for Sections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = SECTIONS.iter().enumerate().map(|(ix, (name, icon))| {
            ListItem::new(ix).text_sm().selected(ix == 0).child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(*icon).small().text_color(muted))
                    .child(*name),
            )
        });
        div()
            .id("sections")
            .size_full()
            .px_1()
            .py_1()
            .children(rows)
    }
}

/// The main region: the services, and the button that docks or closes the logs.
struct Services {
    logs_shown: bool,
}

struct ToggleLogs;

impl EventEmitter<ToggleLogs> for Services {}

impl Render for Services {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border, selected_bg) =
            (theme.muted_foreground, theme.border, theme.list_active);
        let (label, icon) = if self.logs_shown {
            ("Close logs", IconName::Close)
        } else {
            ("Show logs", IconName::ScrollText)
        };
        let toolbar = h_flex()
            .justify_between()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Services"),
            )
            .child(
                Button::new("toggle-logs")
                    .outline()
                    .small()
                    .icon(icon)
                    .label(label)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ToggleLogs))),
            );
        let rows = SERVICES
            .iter()
            .enumerate()
            .map(|(ix, (name, health, replicas, _))| {
                h_flex()
                    .id(("service", ix))
                    .gap_3()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(border)
                    .text_sm()
                    .when(ix == 0, |row| row.bg(selected_bg))
                    .child(
                        div()
                            .size_2()
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(health.color(cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child(*name),
                    )
                    .child(div().w_20().text_color(muted).child(health.label()))
                    .child(div().w_10().text_color(muted).child(*replicas))
            });
        v_flex()
            .id("services")
            .size_full()
            .bg(theme.background)
            .child(toolbar)
            .children(rows)
    }
}

/// The right column's body: the selected service, drawn with its own header.
struct ServiceDetail;

impl Render for ServiceDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (name, health, replicas, image) = SERVICES[0];
        let fact = |label: &'static str, value: SharedString| {
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(div().text_sm().child(value))
        };
        v_flex()
            .size_full()
            .bg(theme.background)
            .child(
                h_flex()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .size_2()
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(health.color(cx)),
                    )
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name)),
            )
            .child(
                v_flex()
                    .gap_3()
                    .p_4()
                    .child(fact("State", health.label().into()))
                    .child(fact("Replicas", replicas.into()))
                    .child(fact("Image", image.into()))
                    .child(fact("Port", "8080/TCP".into())),
            )
    }
}

/// The bottom region's body: a tab per stream over the lines of the active one. Fixture
/// content: the application's log and terminal parts take this place.
struct Logs;

impl Render for Logs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let close = |id: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(IconName::Close)
                .tooltip("Close tab")
                .accessibility_label("Close tab")
        };
        let tabs = TabBar::new("log-tabs")
            .small()
            .selected_index(0)
            .child(
                Tab::new()
                    .label("api logs")
                    .prefix(div().pl_2().child(Icon::new(IconName::ScrollText).xsmall()))
                    .suffix(div().pr_1().child(close("close-api"))),
            )
            .child(
                Tab::new()
                    .label("worker logs")
                    .prefix(div().pl_2().child(Icon::new(IconName::ScrollText).xsmall()))
                    .suffix(div().pr_1().child(close("close-worker"))),
            );
        let lines = LOG_LINES.iter().map(|(time, text, warning)| {
            h_flex()
                .gap_3()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .child(*time),
                )
                .child(
                    div()
                        .text_color(if *warning {
                            theme.warning
                        } else {
                            theme.foreground
                        })
                        .child(*text),
                )
        });
        v_flex().size_full().bg(theme.background).child(tabs).child(
            v_flex()
                .id("log-lines")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_3()
                .py_1p5()
                .gap_0p5()
                .font_family(theme.mono_font_family.clone())
                .text_xs()
                .children(lines),
        )
    }
}

struct DockDemo {
    shell: Entity<AppShell>,
    services: Entity<Services>,
    logs: Entity<Logs>,
    _subscriptions: Vec<Subscription>,
}

impl DockDemo {
    /// Empties the bottom side, or fills it again with the logs panel.
    fn toggle_logs(&mut self, cx: &mut Context<Self>) {
        let shown = !self.services.read(cx).logs_shown;
        self.services.update(cx, |services, cx| {
            services.logs_shown = shown;
            cx.notify();
        });
        let (panels, message) = if shown {
            (
                vec![headless("logs", self.logs.clone().into())],
                "Logs docked: the bottom region is back at the height it had",
            )
        } else {
            (
                Vec::new(),
                "Logs closed: the bottom side is empty, so it has no region and no divider",
            )
        };
        self.shell.update(cx, |shell, cx| {
            shell.set_panels(Side::Bottom, panels, cx);
            shell.set_message(Some(status("dock", message, None, StatusTone::Normal)), cx);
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

impl Render for DockDemo {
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

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let services = cx.new(|_| Services { logs_shown: true });
        let logs = cx.new(|_| Logs);
        let shell = cx.new(|cx| {
            let mut shell = AppShell::new(
                vec![headless("sections", cx.new(|_| Sections).into())],
                services.clone().into(),
                vec![headless("service", cx.new(|_| ServiceDetail).into())],
                cx,
            );
            shell.set_panels(
                Side::Bottom,
                vec![headless("logs", logs.clone().into())],
                cx,
            );
            shell.set_column_label(Side::Bottom, Some("Logs".into()), cx);
            shell.set_product(
                Some(ProductMark {
                    name: "Deploy".into(),
                    icon: IconName::Cloud,
                }),
                cx,
            );
            shell.set_breadcrumb(
                vec![
                    Crumb {
                        id: "production".into(),
                        text: "production".into(),
                        icon: Some(IconName::Globe),
                    },
                    Crumb {
                        id: "services".into(),
                        text: "Services".into(),
                        icon: None,
                    },
                ],
                cx,
            );
            shell.set_status(
                vec![status(
                    "connected",
                    "Connected",
                    Some(IconName::CircleCheck),
                    StatusTone::Success,
                )],
                vec![status("streams", "2 streams", None, StatusTone::Normal)],
                cx,
            );
            shell.set_message(
                Some(status(
                    "dock",
                    "Logs of api docked under the list",
                    None,
                    StatusTone::Normal,
                )),
                cx,
            );
            shell
        });
        let subscriptions = vec![
            cx.subscribe(&services, |this: &mut DockDemo, _, _: &ToggleLogs, cx| {
                this.toggle_logs(cx)
            }),
        ];
        DockDemo {
            shell,
            services,
            logs,
            _subscriptions: subscriptions,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "app-shell-dock",
        title: "Application shell, bottom region",
        subject: Subject::Template("app-shell"),
        size: (1100, 640),
        source: include_str!("app_shell_dock.rs"),
        build,
    }
}
