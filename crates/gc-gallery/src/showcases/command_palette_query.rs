//! Usage example of the `command-palette` template with a query already typed: the rows are the
//! ranked matches of "save" — the exact title first, then the titles it begins, then a fuzzy
//! match — and the first one is highlighted, ready for Enter.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, Keystroke,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, deferred, div,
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

struct CommandPaletteQueryDemo {
    palette: Option<(Entity<CommandPalette>, Subscription)>,
    /// The last command chosen; a real application runs it.
    ran: Option<SharedString>,
}

impl CommandPaletteQueryDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let palette = cx.new(|cx| {
            let mut palette = CommandPalette::new(items(), window, cx);
            palette.set_query("save", window, cx);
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
        Self {
            palette: Some((palette, subscription)),
            ran: None,
        }
    }
}

impl Render for CommandPaletteQueryDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx)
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
    cx.new(|cx| CommandPaletteQueryDemo::new(window, cx)).into()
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
