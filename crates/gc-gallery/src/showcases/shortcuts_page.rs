//! Usage example of the `shortcuts-page` template: an editor's commands in four categories, most
//! with a key binding (one is a two-keystroke sequence), two with none. Bindings use GPUI's
//! `secondary-` modifier, so they read Ctrl here and ⌘ on macOS. The page notes the command a
//! click, or Enter on a focused row, chooses, where a real application would run it.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, Keystroke, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::shortcuts_page::{Shortcut, ShortcutsPage, ShortcutsPageEvent};

/// (category, command, keystrokes separated by spaces; empty for none).
const COMMANDS: [(&str, &str, &str); 13] = [
    ("File", "New file", "secondary-n"),
    ("File", "Save", "secondary-s"),
    ("File", "Save all", "secondary-alt-s"),
    ("File", "Export as PDF", ""),
    ("Edit", "Undo", "secondary-z"),
    ("Edit", "Find in file", "secondary-f"),
    ("View", "Command palette", "secondary-shift-p"),
    ("View", "Toggle sidebar", "secondary-b"),
    ("View", "Toggle full screen", "f11"),
    ("Navigate", "Next tab", "ctrl-tab"),
    ("Navigate", "Close tab", "secondary-w"),
    ("Navigate", "Pin tab", ""),
    ("Navigate", "Go to line", "secondary-k secondary-g"),
];

fn shortcuts(cx: &App) -> Vec<Shortcut> {
    let os = cx.platform_info().os;
    COMMANDS
        .iter()
        .map(|&(group, title, keys)| Shortcut {
            group: group.into(),
            title: title.into(),
            keys: keys
                .split_whitespace()
                .map(|key| Keystroke::parse_with_os(key, os).expect("fixture keystroke"))
                .collect(),
        })
        .collect()
}

struct ShortcutsPageDemo {
    page: Entity<ShortcutsPage>,
    /// The command last chosen; a real application runs it.
    chosen: Option<SharedString>,
    _events: Subscription,
}

impl ShortcutsPageDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let page = cx.new(|cx| ShortcutsPage::new(shortcuts(cx), window, cx));
        let _events = cx.subscribe(&page, |this, _, event: &ShortcutsPageEvent, cx| {
            let ShortcutsPageEvent::Chosen(ix) = event;
            this.chosen = Some(COMMANDS[*ix].1.into());
            cx.notify();
        });
        Self {
            page,
            chosen: None,
            _events,
        }
    }
}

impl Render for ShortcutsPageDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.chosen {
            None => SharedString::from("Click a command, or press Enter on it, to run it."),
            Some(title) => SharedString::from(format!("Ran “{title}”.")),
        };
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(div().flex_1().min_h_0().child(self.page.clone()))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ShortcutsPageDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "shortcuts-page",
        title: "Shortcuts page",
        subject: Subject::Template("shortcuts-page"),
        size: (640, 760),
        source: include_str!("shortcuts_page.rs"),
        build,
    }
}
