//! The `app-shell` template on a home screen with an empty left side: nothing to navigate yet,
//! so the shell draws no left column, no divider and no sidebar toggle, and the home view takes
//! the width. Open a project: the application gives the left side its panel, and the column and
//! the toggle appear. Press the product mark to go home again: the left side gets an empty list
//! and goes away.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::list::ListItem;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::app_shell::{
    AppShell, AppShellEvent, Crumb, Panel, ProductMark, SearchTrigger, Side, StatusItem, StatusTone,
};

/// Each project's name and open issues.
const PROJECTS: [(&str, &str); 4] = [
    ("Platform", "12 open issues"),
    ("Billing", "4 open issues"),
    ("Mobile app", "27 open issues"),
    ("Design system", "No open issues"),
];
/// The home list's widest.
const HOME_WIDTH: f32 = 560.;

/// The home screen: the projects, centred at a readable width, each with an Open button.
struct Home;

/// The project at this position was opened.
struct OpenProject(usize);

impl EventEmitter<OpenProject> for Home {}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let rows = PROJECTS.iter().enumerate().map(|(ix, (name, issues))| {
            h_flex()
                .gap_3()
                .px_4()
                .py_3()
                .when(ix > 0, |row| row.border_t_1().border_color(border))
                .child(Icon::new(IconName::Folder).text_color(theme.muted_foreground))
                .child(
                    v_flex().flex_1().min_w_0().child(*name).child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(*issues),
                    ),
                )
                .child(
                    Button::new(("open", ix))
                        .xsmall()
                        .outline()
                        .label("Open")
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenProject(ix)))),
                )
        });
        div()
            .size_full()
            .flex()
            .justify_center()
            .pt_10()
            .bg(theme.background)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(HOME_WIDTH))
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Projects"),
                    )
                    .child(
                        v_flex()
                            .border_1()
                            .border_color(theme.border)
                            .rounded(theme.radius)
                            .children(rows),
                    ),
            )
    }
}

/// The left column's body once a project is open.
struct Navigation;

impl Render for Navigation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = [
            (IconName::Inbox, "Issues"),
            (IconName::LayoutDashboard, "Board"),
            (IconName::Settings, "Settings"),
        ]
        .into_iter()
        .enumerate()
        .map(|(ix, (icon, name))| {
            ListItem::new(ix).text_sm().selected(ix == 0).child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(icon).small().text_color(muted))
                    .child(name),
            )
        });
        div()
            .id("navigation")
            .size_full()
            .px_1()
            .py_1()
            .children(rows)
    }
}

/// The main region once a project is open.
struct Project {
    name: &'static str,
}

impl Render for Project {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .gap_1()
            .p_6()
            .bg(theme.background)
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.name),
            )
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child("Press the product mark to go home."),
            )
    }
}

struct HomeDemo {
    shell: Entity<AppShell>,
    home: AnyView,
    navigation: AnyView,
    _subscriptions: Vec<Subscription>,
}

impl HomeDemo {
    fn open(&mut self, project: usize, cx: &mut Context<Self>) {
        let name = PROJECTS[project].0;
        let main: AnyView = cx.new(|_| Project { name }).into();
        let panel = Panel {
            id: "navigation".into(),
            title: SharedString::default(),
            actions: Vec::new(),
            collapsed: false,
            body: self.navigation.clone(),
        };
        self.shell.update(cx, |shell, cx| {
            shell.set_panels(Side::Left, vec![panel], cx);
            shell.set_column_label(Side::Left, Some(name.into()), cx);
            shell.set_breadcrumb(
                vec![Crumb {
                    id: name.into(),
                    text: name.into(),
                    icon: Some(IconName::Folder),
                }],
                cx,
            );
            shell.set_main(main, cx);
        });
    }

    fn go_home(&mut self, cx: &mut Context<Self>) {
        let home = self.home.clone();
        self.shell.update(cx, |shell, cx| {
            shell.set_panels(Side::Left, Vec::new(), cx);
            shell.set_breadcrumb(Vec::new(), cx);
            shell.set_main(home, cx);
        });
    }
}

impl Render for HomeDemo {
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
        let home_view = cx.new(|_| Home);
        let home: AnyView = home_view.clone().into();
        let navigation: AnyView = cx.new(|_| Navigation).into();
        let shell = cx.new(|cx| {
            // No panels on either side: no column, no divider, no sidebar toggle.
            let mut shell = AppShell::new(Vec::new(), home.clone(), Vec::new(), cx);
            shell.set_product(
                Some(ProductMark {
                    name: "Tracker".into(),
                    icon: IconName::LayoutDashboard,
                }),
                cx,
            );
            shell.set_search(
                Some(SearchTrigger {
                    placeholder: "Search projects…".into(),
                    keys: Some("secondary-k".into()),
                }),
                cx,
            );
            shell.set_status(
                vec![StatusItem {
                    id: "synced".into(),
                    text: "Synced".into(),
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
            cx.subscribe(
                &home_view,
                |this: &mut HomeDemo, _, event: &OpenProject, cx| {
                    this.open(event.0, cx);
                },
            ),
            cx.subscribe(
                &shell,
                |this: &mut HomeDemo, _, event: &AppShellEvent, cx| {
                    if matches!(event, AppShellEvent::ProductClicked) {
                        this.go_home(cx);
                    }
                },
            ),
        ];
        HomeDemo {
            shell,
            home,
            navigation,
            _subscriptions: subscriptions,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "app-shell-home",
        title: "Application shell, empty left side",
        subject: Subject::Template("app-shell"),
        size: (1000, 560),
        source: include_str!("app_shell_home.rs"),
        build,
    }
}
