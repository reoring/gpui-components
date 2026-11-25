//! The Kit's `Toolbar` with labelled `ToolbarGroup`s: history, text format toggles and insert
//! commands, split by separators, a flexible spacer, and a trailing primary action added with
//! `content` so it keeps its own style. Controls added with `child` take the toolbar's quiet
//! style and size, shown at medium and small; the last bar is disabled. The toolbar draws no
//! surface: the owner does. Every live button changes the document line below the bars.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::separator::Separator;
use gc_showcase::gpui_kit::component::toolbar::{Toolbar, ToolbarGroup};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, Size, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const FORMATS: [(&str, IconName); 3] = [
    ("Bold", IconName::Bold),
    ("Italic", IconName::Italic),
    ("Underline", IconName::Underline),
];

const INSERTS: [(&str, IconName); 3] = [
    ("Link", IconName::Link),
    ("Image", IconName::Image),
    ("Table", IconName::Table),
];

struct ToolbarGroups {
    /// Inserted items, newest last; undo moves them to `redo`.
    inserted: Vec<SharedString>,
    redo: Vec<SharedString>,
    format: [bool; FORMATS.len()],
    /// How many times Share ran.
    shared: usize,
}

/// An icon-only command: icon-only buttons carry a tooltip, which is also their accessible name.
/// A disabled toolbar only stops its arrow keys; its owner disables the controls.
fn command(id: &'static str, label: &'static str, icon: IconName, disabled: bool) -> Button {
    Button::new(id).icon(icon).tooltip(label).disabled(disabled)
}

impl ToolbarGroups {
    fn toolbar(&self, id: &'static str, size: Size, off: bool, cx: &mut Context<Self>) -> Toolbar {
        let history = ToolbarGroup::new("history")
            .label("History")
            .child(
                command(
                    "undo",
                    "Undo",
                    IconName::Undo2,
                    off || self.inserted.is_empty(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(item) = this.inserted.pop() {
                        this.redo.push(item);
                        cx.notify();
                    }
                })),
            )
            .child(
                command("redo", "Redo", IconName::Redo2, off || self.redo.is_empty()).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(item) = this.redo.pop() {
                            this.inserted.push(item);
                            cx.notify();
                        }
                    }),
                ),
            );

        let format =
            ToolbarGroup::new("format")
                .label("Format")
                .children(FORMATS.iter().enumerate().map(|(ix, &(label, icon))| {
                    command(label, label, icon, off)
                        .selected(self.format[ix])
                        .toggled(self.format[ix])
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.format[ix] = !this.format[ix];
                            cx.notify();
                        }))
                }));

        let insert = ToolbarGroup::new("insert")
            .label("Insert")
            .children(INSERTS.iter().map(|&(label, icon)| {
                command(label, label, icon, off).on_click(cx.listener(move |this, _, _, cx| {
                    this.inserted.push(label.into());
                    this.redo.clear();
                    cx.notify();
                }))
            }));

        Toolbar::new(id)
            .with_size(size)
            .disabled(off)
            .child(history)
            .content(Separator::vertical().h_5())
            .child(format)
            .content(Separator::vertical().h_5())
            .child(insert)
            .content(div().flex_1())
            .content(
                Button::new("share")
                    .primary()
                    .small()
                    .label("Share")
                    .disabled(off)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shared += 1;
                        cx.notify();
                    })),
            )
    }
}

/// One labelled row: the label in a fixed column, the toolbar on its surface after it.
fn row(label: &'static str, toolbar: Toolbar, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .gap_4()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(toolbar),
        )
}

impl Render for ToolbarGroups {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let medium = self.toolbar("medium", Size::Medium, false, cx);
        let small = self.toolbar("small", Size::Small, false, cx);
        let disabled = self.toolbar("disabled", Size::Small, true, cx);

        let format: Vec<&str> = FORMATS
            .iter()
            .zip(self.format)
            .filter_map(|(&(label, _), on)| on.then_some(label))
            .collect();
        let inserted = self
            .inserted
            .iter()
            .map(|item| item.as_ref())
            .collect::<Vec<_>>()
            .join(", ");
        let mut document = format!(
            "Format: {} · Inserted: {}",
            if format.is_empty() {
                "plain".into()
            } else {
                format.join(", ")
            },
            if inserted.is_empty() {
                "nothing"
            } else {
                &inserted
            },
        );
        match self.shared {
            0 => {}
            1 => document.push_str(" · Shared once"),
            n => document.push_str(&format!(" · Shared {n} times")),
        }

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row("Medium", medium, cx))
                .child(row("Small", small, cx))
                .child(row("Disabled", disabled, cx))
                .child(
                    div()
                        .pl_24()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(document),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ToolbarGroups {
        inserted: vec!["Link".into()],
        redo: Vec::new(),
        format: [true, false, false],
        shared: 0,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "toolbar-groups",
        title: "Toolbar groups",
        subject: Subject::Component("Toolbar"),
        size: (720, 260),
        source: include_str!("toolbar_groups.rs"),
        build,
    }
}
