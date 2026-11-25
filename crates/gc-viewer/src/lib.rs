//! The viewer: one window that lists the templates and the component showcases and shows the
//! selected one live, so it can be clicked and typed into.
//!
//! The frame is the project's own `app-shell` template: a left column with a Templates panel and
//! a Components panel, the preview as the main region, and a status bar with the light/dark
//! switch. Selecting an entry builds its first showcase into the window; an entry with several
//! showcases switches between them with the `tab-strip` template. Selecting an entry again builds
//! it afresh, which is how a dismissed overlay is opened again.
//!
//! # Host
//!
//! A host performs the host duties of `gc-showcase` for its one window (init the Kit, select the
//! theme mode, open the window, wrap the root view in the Kit's `Root`) with [`Viewer`] as the
//! view inside `Root`. The viewer then mounts showcases inside itself: it fills the main region
//! with each one instead of opening a window of `Showcase::size`.
//!
//! An overlay showcase keeps its own behaviour: the command palette covers the preview, and a
//! dialog opened through the Kit's `Root` covers the whole window until it is answered. A dialog
//! still open when another showcase is mounted is closed with the showcase that opened it.

mod library;
mod navigation;
mod preview;

use std::rc::Rc;

use gc_showcase::Registry;
use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gc_showcase::gpui_kit::{
    AnyView, AppContext as _, Context, Entity, IntoElement, Render, SharedString, Subscription,
    Window,
};
use gc_templates::app_shell::{AppShell, AppShellEvent, Panel, StatusItem};

use library::Library;
use navigation::{Navigation, NavigationEvent, Row};
use preview::Preview;

/// Status item id of the light/dark switch.
const THEME_ITEM: &str = "theme";

pub struct Viewer {
    library: Rc<Library>,
    shell: Entity<AppShell>,
    lists: Vec<Entity<Navigation>>,
    preview: Entity<Preview>,
    _subscriptions: Vec<Subscription>,
}

impl Viewer {
    /// Lists `registry`'s showcases under the templates of `gc_templates::TEMPLATES` and the
    /// components they show, and mounts the first entry.
    pub fn new(registry: Registry, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = Rc::new(Library::new(registry()));
        let preview = cx.new(|cx| Preview::new(library.clone(), window, cx));

        let (templates, components): (Vec<Row>, Vec<Row>) = library
            .entries
            .iter()
            .enumerate()
            .map(|(entry, item)| Row {
                entry,
                title: item.title().into(),
                detail: item.is_template().then(|| item.kind().into()),
            })
            .partition(|row| library.entries[row.entry].is_template());
        let lists: Vec<(Entity<Navigation>, &'static str, &'static str)> = [
            ("templates", "Templates", templates),
            ("components", "Components", components),
        ]
        .into_iter()
        .filter(|(_, _, rows)| !rows.is_empty())
        .map(|(id, title, rows)| (cx.new(|_| Navigation::new(id, rows)), id, title))
        .collect();

        let panels = lists
            .iter()
            .map(|(list, id, title)| Panel {
                id: (*id).into(),
                title: (*title).into(),
                actions: Vec::new(),
                collapsed: false,
                body: AnyView::from(list.clone()),
            })
            .collect();
        let main = AnyView::from(preview.clone());
        let shell = cx.new(|cx| AppShell::new(panels, main, Vec::new(), cx));

        let mut subscriptions: Vec<Subscription> = lists
            .iter()
            .map(|(list, _, _)| {
                cx.subscribe_in(
                    list,
                    window,
                    |this, _, event: &NavigationEvent, window, cx| match event {
                        NavigationEvent::Select(entry) => this.select(*entry, window, cx),
                    },
                )
            })
            .collect();
        subscriptions.push(cx.subscribe(&shell, |this, _, event: &AppShellEvent, cx| {
            if let AppShellEvent::StatusItemClicked(id) = event
                && id.as_ref() == THEME_ITEM
            {
                this.toggle_theme(cx);
            }
        }));

        let mut viewer = Self {
            library,
            shell,
            lists: lists.into_iter().map(|(list, _, _)| list).collect(),
            preview,
            _subscriptions: subscriptions,
        };
        viewer.update_status(cx);
        if !viewer.library.entries.is_empty() {
            viewer.select(0, window, cx);
        }
        viewer
    }

    fn select(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        for list in &self.lists {
            list.update(cx, |list, cx| list.set_selected(entry, cx));
        }
        self.preview
            .update(cx, |preview, cx| preview.show(entry, window, cx));
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let mode = if cx.theme().is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(mode, None, cx);
        self.update_status(cx);
    }

    fn update_status(&mut self, cx: &mut Context<Self>) {
        let templates = self.library.template_count();
        let counts = format!(
            "{templates} templates · {} components · {} showcases",
            self.library.entries.len() - templates,
            self.library.showcases.len()
        );
        let (label, icon) = if cx.theme().is_dark() {
            ("Light theme", IconName::Sun)
        } else {
            ("Dark theme", IconName::Moon)
        };
        let item = |id: &'static str, text: SharedString, icon, clickable| StatusItem {
            id: id.into(),
            text,
            icon,
            clickable,
        };
        let left = vec![item("counts", counts.into(), None, false)];
        let right = vec![
            item(
                "kit",
                format!("GPUI Kit {}", gc_contract::KIT_VERSION).into(),
                None,
                false,
            ),
            item(THEME_ITEM, label.into(), Some(icon), true),
        ];
        self.shell
            .update(cx, |shell, cx| shell.set_status(left, right, cx));
    }
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.shell.clone()
    }
}

/// The window title hosts give the viewer's window.
pub const TITLE: &str = "GPUI Kit components";
