//! Detail panel: what a window shows beside a list for the selected object — a header with its
//! name, a subtitle, an optional status line and the object's actions, then labelled fields in
//! groups, scrollable, each value copyable, and a close button.
//!
//! [`DetailPanel`] is plain data in, events out: the application gives a [`Detail`] (strings,
//! [`Tone`]s and [`DetailAction`]s; the panel knows nothing of what the object is) and hears
//! [`DetailPanelEvent::CloseRequested`] when the person presses the close button or Escape,
//! [`DetailPanelEvent::Action`] with an action's id when its button is pressed, and
//! [`DetailPanelEvent::Copied`] after a copy button put a value on the clipboard (to say so,
//! e.g. in a status bar). The application hides the panel, or replaces the object with
//! [`DetailPanel::set_detail`] when the selection moves.
//!
//! # Use
//!
//! It is a block, not a page: put it beside a `live-table`, or make it the body view of the
//! `master-detail` page, whose detail pane shows whatever view the application supplies.
//!
//! ```ignore
//! let detail = cx.new(|cx| DetailPanel::new(Detail {
//!     title: "invoice-export-7f3k2".into(),
//!     subtitle: "Job · billing".into(),
//!     status: Some(DetailStatus { text: "Running".into(), tone: Tone::Positive }),
//!     actions: vec![DetailAction {
//!         id: "open".into(),
//!         label: "Open".into(),
//!         icon: Some(IconName::ExternalLink),
//!     }],
//!     groups: vec![FieldGroup { title: "Overview".into(), fields }],
//! }, cx));
//! cx.subscribe(&detail, |this, _, event: &DetailPanelEvent, cx| match event {
//!     DetailPanelEvent::CloseRequested => this.clear_selection(cx),
//!     DetailPanelEvent::Action(id) => this.run(id, cx),
//!     DetailPanelEvent::Copied { value, .. } => this.say(format!("Copied {value}"), cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a side region of the window):
//! div().w(px(420.)).h_full().child(detail.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s from the Kit's default set.
//!
//! # Adapt
//!
//! - The header stays in place; the groups scroll under it. A field is a label in a column
//!   `LABEL_WIDTH` wide and its value, which wraps; `mono` values use the theme's mono font.
//!   An empty value shows [`EMPTY_VALUE`].
//! - Type: the name is body text in semibold, the subtitle a caption (`text_xs`, muted), group
//!   titles headings (`text_sm`, medium, muted), labels and values body text, `mono` values
//!   code (the mono font at the body size). The panel is docked: no frame of its own.
//! - [`Tone`] on a value or the status line: a dot in the theme's success, warning or danger
//!   colour, or the muted text colour, before the text, which keeps the text colour except for
//!   [`Tone::Critical`] (danger) and [`Tone::Muted`] (muted). A neutral value has no dot; the
//!   status line always has one.
//! - Actions ([`DetailAction`]): small buttons in the header between the name's copy button and
//!   the close button, in the order given. An action with an icon is a ghost icon button, one
//!   without is an outline button with its label; either shows the label as a tooltip and
//!   reports [`DetailPanelEvent::Action`] with its id. The panel never performs one itself.
//! - Copy: the name has a copy button in the header; a field's copy button appears while the
//!   pointer is over its row, and every one shows while the keyboard is on a button of the panel.
//!   It copies the value as given. Either emits [`DetailPanelEvent::Copied`] with what it copied:
//!   the field's label and value, or `COPIED_TITLE` and the name.
//! - The copy (`CLOSE`, `COPY_NAME`, `COPY_FIELD`) is in constants.
//!
//! # Keys
//!
//! The close, action and copy buttons are Kit buttons: Tab moves through them, Enter or Space
//! presses them. A click in the panel focuses it; Escape, while the panel or one of its buttons
//! has focus, asks to close it.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};

const LABEL_WIDTH: f32 = 132.;
const DOT: f32 = 8.;
/// The group name the field rows share, so a row's copy button shows while it is hovered.
const FIELD_GROUP: &str = "detail-field";
const CLOSE: &str = "Close details";
const COPY_NAME: &str = "Copy the name";
/// The copy button's label of a field, before the field's label.
const COPY_FIELD: &str = "Copy";
/// The `label` of [`DetailPanelEvent::Copied`] when the name was copied.
const COPIED_TITLE: &str = "Name";
/// What an empty value shows.
pub const EMPTY_VALUE: &str = "—";

/// The object the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    /// The object's name, the panel's heading.
    pub title: SharedString,
    /// What the object is and where it lives, e.g. `Job · billing`.
    pub subtitle: SharedString,
    /// A one-line condition under the subtitle; `None` shows none.
    pub status: Option<DetailStatus>,
    /// What the application can do with the object (open it, restart it), as buttons in the
    /// header; empty shows none.
    pub actions: Vec<DetailAction>,
    pub groups: Vec<FieldGroup>,
}

/// The status line of a [`Detail`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailStatus {
    pub text: SharedString,
    pub tone: Tone,
}

/// A button in the header; pressing it emits [`DetailPanelEvent::Action`] with `id`.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailAction {
    /// The application's name for the action, e.g. `open`; unique among the actions.
    pub id: SharedString,
    /// What the button does, e.g. `Open`: its tooltip and accessible name, and its text when it
    /// has no icon.
    pub label: SharedString,
    /// Draws the button as an icon alone.
    pub icon: Option<IconName>,
}

/// A titled group of fields, e.g. Overview, Tags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldGroup {
    pub title: SharedString,
    pub fields: Vec<Field>,
}

/// One labelled value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub label: SharedString,
    pub value: SharedString,
    pub tone: Tone,
    /// Draw the value in the theme's mono font (identifiers, addresses, digests).
    pub mono: bool,
}

/// A value's or the status line's condition: the colour of its dot, and of its text for
/// [`Tone::Critical`] and [`Tone::Muted`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// The text colour; a value shows no dot.
    #[default]
    Neutral,
    Positive,
    Warning,
    Critical,
    /// The muted text colour.
    Muted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailPanelEvent {
    /// The close button or Escape was pressed.
    CloseRequested,
    /// The button of the action with this id ([`DetailAction::id`]) was pressed.
    Action(SharedString),
    /// A copy button put `value` on the clipboard: the field labelled `label`, or the name
    /// (`label` is `COPIED_TITLE`).
    Copied {
        label: SharedString,
        value: SharedString,
    },
}

/// The text a value shows: the value, or [`EMPTY_VALUE`] for an empty or blank one.
pub fn display_value(value: &SharedString) -> SharedString {
    if value.trim().is_empty() {
        EMPTY_VALUE.into()
    } else {
        value.clone()
    }
}

/// The tone whose colour the text of a toned value takes: its own for the critical and the
/// muted tone, the text colour (neutral) for every other.
fn text_tone(tone: Tone) -> Tone {
    match tone {
        Tone::Critical | Tone::Muted => tone,
        Tone::Neutral | Tone::Positive | Tone::Warning => Tone::Neutral,
    }
}

/// The colour of a tone: a dot's, and through [`text_tone`] a text's.
fn tone_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Neutral => theme.foreground,
        Tone::Positive => theme.success,
        Tone::Warning => theme.warning,
        Tone::Critical => theme.danger,
        Tone::Muted => theme.muted_foreground,
    }
}

/// A tone's dot.
fn dot(tone: Tone, cx: &App) -> Div {
    div()
        .size(px(DOT))
        .flex_shrink_0()
        .rounded_full()
        .bg(tone_color(tone, cx))
}

pub struct DetailPanel {
    detail: Detail,
    focus: FocusHandle,
}

impl EventEmitter<DetailPanelEvent> for DetailPanel {}

impl DetailPanel {
    pub fn new(detail: Detail, cx: &mut Context<Self>) -> Self {
        Self {
            detail,
            focus: cx.focus_handle(),
        }
    }

    /// Shows another object, or the same one with new values.
    pub fn set_detail(&mut self, detail: Detail, cx: &mut Context<Self>) {
        self.detail = detail;
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.emit(DetailPanelEvent::CloseRequested);
            cx.stop_propagation();
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let detail = &self.detail;
        let status = detail.status.as_ref().map(|status| {
            h_flex()
                .gap_2()
                .pt_1()
                .text_color(tone_color(text_tone(status.tone), cx))
                .child(dot(status.tone, cx))
                .child(div().min_w_0().truncate().child(status.text.clone()))
        });
        let actions: Vec<Button> = detail
            .actions
            .iter()
            .map(|action| action_button(action, cx))
            .collect();
        let theme = cx.theme();
        v_flex()
            .flex_shrink_0()
            .gap_0p5()
            .pl_4()
            .pr_2()
            .pt_3()
            .pb_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .items_start()
                    .gap_1()
                    .child(
                        div()
                            .id("detail-title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(detail.title.clone())
                            .flex_1()
                            .min_w_0()
                            .pt_0p5()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .whitespace_normal()
                            .child(detail.title.clone()),
                    )
                    .child(
                        Clipboard::new("detail-copy-title")
                            .xsmall()
                            .tooltip(COPY_NAME)
                            .accessibility_label(COPY_NAME)
                            .value(detail.title.clone())
                            .on_copied(copied(cx.weak_entity(), COPIED_TITLE.into())),
                    )
                    .children(actions)
                    .child(
                        Button::new("detail-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::Close))
                            .tooltip(CLOSE)
                            .accessibility_label(CLOSE)
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(DetailPanelEvent::CloseRequested);
                            })),
                    ),
            )
            .when(!detail.subtitle.is_empty(), |header| {
                header.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(detail.subtitle.clone()),
                )
            })
            .children(status)
    }

    fn render_group(
        &self,
        g: usize,
        group: &FieldGroup,
        keyboard: bool,
        panel: &WeakEntity<Self>,
        cx: &App,
    ) -> Div {
        let theme = cx.theme();
        v_flex()
            .gap_0p5()
            .pt_3()
            .pb_2()
            .when(g > 0, |el| el.border_t_1().border_color(theme.border))
            .when(!group.title.is_empty(), |el| {
                el.child(
                    div()
                        .px_4()
                        .pb_1()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(group.title.clone()),
                )
            })
            .children(
                group
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(f, field)| field_row((g, f), field, keyboard, panel, cx)),
            )
    }
}

/// Tells the panel's owner that a copy button put a value on the clipboard.
fn copied(
    panel: WeakEntity<DetailPanel>,
    label: SharedString,
) -> impl Fn(SharedString, &mut Window, &mut App) + 'static {
    move |value, _, cx| {
        let label = label.clone();
        // Fails only once the panel is gone, when nobody is left to tell.
        panel
            .update(cx, |_, cx| {
                cx.emit(DetailPanelEvent::Copied { label, value });
            })
            .ok();
    }
}

/// The button of one action: an icon alone when it has one, else its label, both with the
/// label as a tooltip; a press emits [`DetailPanelEvent::Action`].
fn action_button(action: &DetailAction, cx: &Context<DetailPanel>) -> Button {
    let id = action.id.clone();
    let button = Button::new(SharedString::from(format!("detail-action-{}", action.id)))
        .xsmall()
        .tooltip(action.label.clone())
        .accessibility_label(action.label.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(DetailPanelEvent::Action(id.clone()));
        }));
    match action.icon {
        Some(icon) => button.ghost().icon(Icon::new(icon)),
        None => button.outline().label(action.label.clone()),
    }
}

/// One field: the label, the value (wrapping, after its tone's dot), and the value's copy
/// button, shown while the row is hovered or while the keyboard is on a button of the panel
/// (`keyboard`).
fn field_row(
    id: (usize, usize),
    field: &Field,
    keyboard: bool,
    panel: &WeakEntity<DetailPanel>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let empty = field.value.trim().is_empty();
    let toned = !empty && field.tone != Tone::Neutral;
    let color = if empty {
        theme.muted_foreground
    } else {
        tone_color(text_tone(field.tone), cx)
    };
    let row_id = SharedString::from(format!("detail-field-{}-{}", id.0, id.1));
    h_flex()
        .id(row_id.clone())
        .group(FIELD_GROUP)
        .role(Role::Group)
        .aria_label(SharedString::from(format!(
            "{}: {}",
            field.label,
            display_value(&field.value)
        )))
        .items_start()
        .gap_3()
        .pl_4()
        .pr_2()
        .py_1()
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_shrink_0()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(field.label.clone()),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .when(toned, |value| value.child(dot(field.tone, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(color)
                        .whitespace_normal()
                        .when(field.mono && !empty, |value| {
                            value.font_family(theme.mono_font_family.clone())
                        })
                        .child(display_value(&field.value)),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .when(!keyboard, |copy| {
                    copy.opacity(0.)
                        .group_hover(FIELD_GROUP, |copy| copy.opacity(1.))
                })
                .when(!empty, |copy| {
                    let label = SharedString::from(format!("{COPY_FIELD} {}", field.label));
                    copy.child(
                        Clipboard::new(SharedString::from(format!("{row_id}-copy")))
                            .xsmall()
                            .tooltip(label.clone())
                            .accessibility_label(label)
                            .value(field.value.clone())
                            .on_copied(copied(panel.clone(), field.label.clone())),
                    )
                }),
        )
        .into_any_element()
}

impl Render for DetailPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A button of the panel holds the focus: the keyboard moves through the copy buttons,
        // so they show without a pointer.
        let keyboard = self.focus.contains_focused(window, cx) && !self.focus.is_focused(window);
        let header = self.render_header(cx);
        let panel = cx.weak_entity();
        let groups: Vec<Div> = self
            .detail
            .groups
            .iter()
            .enumerate()
            .map(|(g, group)| self.render_group(g, group, keyboard, &panel, cx))
            .collect();
        let theme = cx.theme();
        v_flex()
            .id("detail-panel")
            .role(Role::Group)
            .aria_label(self.detail.title.clone())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(header)
            .child(
                v_flex()
                    .id("detail-fields")
                    .flex_1()
                    .min_h_0()
                    .pb_4()
                    .children(groups)
                    .overflow_y_scrollbar(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{EMPTY_VALUE, Tone, display_value, text_tone};
    use gpui_kit::SharedString;

    #[test]
    fn an_empty_or_blank_value_shows_the_dash() {
        assert_eq!(
            display_value(&SharedString::default()).as_ref(),
            EMPTY_VALUE
        );
        assert_eq!(display_value(&"  ".into()).as_ref(), EMPTY_VALUE);
        assert_eq!(display_value(&"10.0.0.7".into()).as_ref(), "10.0.0.7");
    }

    #[test]
    fn a_field_without_a_tone_is_neutral() {
        assert_eq!(Tone::default(), Tone::Neutral);
    }

    #[test]
    fn only_critical_and_muted_values_recolour_their_text() {
        assert_eq!(text_tone(Tone::Neutral), Tone::Neutral);
        assert_eq!(text_tone(Tone::Positive), Tone::Neutral);
        assert_eq!(text_tone(Tone::Warning), Tone::Neutral);
        assert_eq!(text_tone(Tone::Critical), Tone::Critical);
        assert_eq!(text_tone(Tone::Muted), Tone::Muted);
    }
}
