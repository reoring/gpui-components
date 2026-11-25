//! Usage example of the `command-palette` template with a query already typed: the rows are the
//! ranked matches of "save" — the exact title first, then the titles it begins, then a fuzzy
//! match — and the first one is highlighted, ready for Enter. Once it is closed, Ctrl+Shift+P
//! opens it again with an empty query.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, Modifiers, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, deferred, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::command_palette::{CommandPalette, CommandPaletteEvent, PaletteItem};

/// (id, title, group, icon, key hint).
const COMMANDS: [(&str, &str, &str, IconName, &str); 7] = [
    (
        "file.open",
        "Open File…",
        "File",
        IconName::FolderOpen,
        "ctrl-o",
    ),
    (
        "file.save-all",
        "Save All",
        "File",
        IconName::SaveAll,
        "ctrl-alt-s",
    ),
    ("file.share", "Share via Email", "File", IconName::Mail, ""),
    (
        "file.save-as",
        "Save As…",
        "File",
        IconName::Save,
        "ctrl-shift-s",
    ),
    ("file.save", "Save", "File", IconName::Save, "ctrl-s"),
    (
        "view.sidebar",
        "Toggle Sidebar",
        "View",
        IconName::PanelLeft,
        "ctrl-b",
    ),
    (
        "help.updates",
        "Check for Updates",
        "Help",
        IconName::RefreshCw,
        "",
    ),
];

fn items() -> Vec<PaletteItem> {
    COMMANDS
        .iter()
        .map(|&(id, title, group, icon, key)| PaletteItem {
            id: id.into(),
            title: title.into(),
            group: Some(group.into()),
            icon: Some(icon),
            key: (!key.is_empty()).then(|| Keystroke::parse(key).expect("fixture keystroke")),
        })
        .collect()
}

/// Whether `event` is the page's palette key, Ctrl+Shift+P.
fn opens_palette(event: &KeyDownEvent) -> bool {
    let modifiers = Modifiers {
        control: true,
        shift: true,
        ..Modifiers::default()
    };
    event.keystroke.key == "p" && event.keystroke.modifiers == modifiers
}

struct CommandPaletteQueryDemo {
    /// The page's focus. The palette gives the focus back to it on closing, so the page hears
    /// Ctrl+Shift+P again.
    focus: FocusHandle,
    palette: Option<(Entity<CommandPalette>, Subscription)>,
    /// The last command chosen; a real application runs it.
    ran: Option<SharedString>,
}

impl CommandPaletteQueryDemo {
    /// Open the palette with `query` typed.
    fn open(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            return;
        }
        window.focus(&self.focus, cx);
        let palette = cx.new(|cx| {
            let mut palette = CommandPalette::new(items(), window, cx);
            palette.set_query(query, window, cx);
            palette
        });
        let subscription = cx.subscribe_in(
            &palette,
            window,
            |this, _, event: &CommandPaletteEvent, _, cx| {
                this.palette = None;
                if let CommandPaletteEvent::Chosen(id) = event {
                    this.ran = Some(id.clone());
                }
                cx.notify();
            },
        );
        palette.update(cx, |palette, cx| palette.focus(window, cx));
        self.palette = Some((palette, subscription));
        cx.notify();
    }
}

impl Render for CommandPaletteQueryDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if opens_palette(event) {
                    cx.stop_propagation();
                    this.open("", window, cx);
                }
            }))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Release notes"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(self.ran.as_ref().map_or_else(
                                || SharedString::from("Ctrl+Shift+P opens the command palette."),
                                |id| SharedString::from(format!("Ran {id}")),
                            )),
                    ),
            )
            .children(
                self.palette
                    .as_ref()
                    .map(|(palette, _)| deferred(palette.clone()).with_priority(1)),
            )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let mut demo = CommandPaletteQueryDemo {
            focus: cx.focus_handle(),
            palette: None,
            ran: None,
        };
        demo.open("save", window, cx);
        demo
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "command-palette-query",
        title: "Command palette, query typed",
        subject: Subject::Template("command-palette"),
        size: (800, 340),
        source: include_str!("command_palette_query.rs"),
        build,
    }
}
