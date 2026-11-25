//! Usage example of the `tab-strip` template: an editor's open files above the active file's
//! text. The application owns the tab list: it answers every strip event by changing the list and
//! handing it back with `set_tabs`. More tabs than fit: the strip scrolls and its overflow menu
//! lists them all.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::tab_strip::{TabItem, TabStrip, TabStripEvent};

/// `(folder, file, icon, pinned, modified)` of each open file.
const FILES: [(&str, &str, Option<IconName>, bool, bool); 10] = [
    ("", "README.md", Some(IconName::BookOpen), true, false),
    ("", "Cargo.toml", Some(IconName::Settings), true, false),
    ("src", "main.rs", None, false, false),
    ("src", "app.rs", None, false, true),
    ("src/ui", "mod.rs", None, false, false),
    ("src/core", "mod.rs", None, false, true),
    ("src/ui", "toolbar.rs", None, false, false),
    ("src/core", "storage.rs", None, false, false),
    (
        "docs",
        "architecture.md",
        Some(IconName::FileText),
        false,
        false,
    ),
    (
        "docs",
        "changelog.md",
        Some(IconName::FileText),
        false,
        false,
    ),
];

const ACTIVE: &str = "src/app.rs";

const TEXT: [&str; 3] = [
    "pub struct App {",
    "    workspace: Workspace,",
    "    // Unsaved: the toolbar moves into the workspace view.",
];

struct TabStripDemo {
    tabs: Vec<TabItem>,
    active: Option<SharedString>,
    strip: Entity<TabStrip>,
    _events: Subscription,
}

fn open_files() -> Vec<TabItem> {
    FILES
        .iter()
        .map(|&(folder, file, icon, pinned, modified)| TabItem {
            id: SharedString::from(if folder.is_empty() {
                file.to_owned()
            } else {
                format!("{folder}/{file}")
            }),
            title: file.into(),
            detail: (!folder.is_empty()).then(|| folder.into()),
            icon,
            pinned,
            modified,
        })
        .collect()
}

impl TabStripDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let (tabs, active) = (open_files(), Some(SharedString::from(ACTIVE)));
        let strip = cx.new(|_| TabStrip::new(tabs.clone(), active.clone()));
        let _events = cx.subscribe(&strip, |this, _, event: &TabStripEvent, cx| {
            match event {
                TabStripEvent::Activate(id) => this.active = Some(id.clone()),
                TabStripEvent::Close(id) => this.tabs.retain(|tab| &tab.id != id),
                TabStripEvent::CloseOthers(id) => {
                    this.tabs.retain(|tab| &tab.id == id || tab.pinned);
                    this.active = Some(id.clone());
                }
                TabStripEvent::TogglePin(id) => {
                    for tab in this.tabs.iter_mut().filter(|tab| &tab.id == id) {
                        tab.pinned = !tab.pinned;
                    }
                }
            }
            if !this
                .tabs
                .iter()
                .any(|tab| Some(&tab.id) == this.active.as_ref())
            {
                this.active = this.tabs.last().map(|tab| tab.id.clone());
            }
            let (tabs, active) = (this.tabs.clone(), this.active.clone());
            this.strip
                .update(cx, |strip, cx| strip.set_tabs(tabs, active, cx));
            cx.notify();
        });
        Self {
            tabs,
            active,
            strip,
            _events,
        }
    }
}

impl Render for TabStripDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let content = v_flex()
            .flex_1()
            .min_h_0()
            .p_4()
            .gap_1()
            .font_family(theme.mono_font_family.clone())
            .text_sm()
            .line_height(rems(1.5))
            .children(self.active.clone().map(|active| {
                div()
                    .pb_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(active)
            }))
            .children(TEXT);
        stage(cx).child(
            v_flex()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .child(self.strip.clone())
                .child(content),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(TabStripDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "tab-strip",
        title: "Tab strip",
        subject: Subject::Template("tab-strip"),
        size: (820, 280),
        source: include_str!("tab_strip.rs"),
        build,
    }
}
