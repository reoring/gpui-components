//! Detail panel: what a window shows beside a list for the selected object — a header with its
//! name, a subtitle, an optional status line, the object's actions and a row of commands, an
//! optional notice, then groups of labelled fields, two-line items (conditions, events) or
//! copyable chips (labels), scrollable, and a close button.
//!
//! [`DetailPanel`] is plain data in, events out: the application gives a [`Detail`] (strings,
//! [`Tone`]s, [`DetailAction`]s and [`Group`]s; the panel knows nothing of what the object is)
//! and hears [`DetailPanelEvent::CloseRequested`] when the person presses the close button or
//! Escape, [`DetailPanelEvent::Action`] with an action's or a command's id when its button is
//! pressed, [`DetailPanelEvent::Copied`] after a copy button or a chip put a value on the
//! clipboard (to say so, e.g. in a status bar), [`DetailPanelEvent::LinkActivated`] when a
//! field's linked value is pressed and [`DetailPanelEvent::MoreActivated`] when a group's link
//! under its body is. The application hides the panel, or replaces the object with
//! [`DetailPanel::set_detail`] when the selection moves or more of the object has been read.
//!
//! # Use
//!
//! It is a block, not a page: put it beside a `live-table`, or make it the body view of the
//! `master-detail` page, whose detail pane shows whatever view the application supplies.
//!
//! ```ignore
//! let detail = cx.new(|cx| DetailPanel::new(Detail {
//!     title: "invoice-export-7f3k2".into(),
//!     subtitle: "Job · billing · 2d4h".into(),
//!     status: Some(DetailStatus { text: "Running".into(), tone: Tone::Positive }),
//!     actions: vec![DetailAction {
//!         id: "open".into(),
//!         label: "Open".into(),
//!         icon: None,
//!         disabled: None,
//!         destructive: false,
//!     }],
//!     commands: vec![
//!         DetailAction {
//!             id: "logs".into(),
//!             label: "Logs".into(),
//!             icon: None,
//!             disabled: Some("Logs are not served for this job".into()),
//!             destructive: false,
//!         },
//!         DetailAction {
//!             id: "delete".into(),
//!             label: "Delete".into(),
//!             icon: Some(IconName::Delete),
//!             disabled: None,
//!             destructive: true,
//!         },
//!     ],
//!     groups: vec![Group { body: Body::Fields(fields), ..Group::default() }],
//!     pending: true,
//!     ..Detail::default()
//! }, cx));
//! cx.subscribe(&detail, |this, _, event: &DetailPanelEvent, cx| match event {
//!     DetailPanelEvent::CloseRequested => this.clear_selection(cx),
//!     DetailPanelEvent::Action(id) => this.run(id, cx),
//!     DetailPanelEvent::Copied { value, .. } => this.say(format!("Copied {value}"), cx),
//!     DetailPanelEvent::LinkActivated { group, field } => this.follow(*group, *field, cx),
//!     DetailPanelEvent::MoreActivated { group } => this.open_all(*group, cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a side region of the window):
//! div().w(px(380.)).h_full().child(detail.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s from the Kit's default set.
//!
//! # Adapt
//!
//! - The header stays in place; the notice sits under it and the groups scroll under both. The
//!   panel is docked: no frame of its own and no card inside it. Groups are separated by space
//!   and a hairline lighter than the border (`GROUP_LINE`), as the rows of a `live-table` are.
//! - Type: the name is body text in semibold, the subtitle a caption (`text_xs`, muted), group
//!   headings the heading role (`text_sm`, semibold, the text colour) with their count as a muted
//!   caption, labels the Kit's description-list labels (muted), values body text, `mono` values
//!   code (the mono font at the body size), notes, asides and an item's age captions. So a
//!   heading never reads as a label, nor a label as a value.
//! - A group without a title has no heading; give the first group none and it sits directly
//!   under the header. A count shows only beside a heading. [`Group::more`] is a link under the
//!   body (`All 7 events`).
//! - [`Body::Fields`] is a Kit `DescriptionList`: a label in a column `LABEL_WIDTH` rems wide
//!   and its value, which wraps, a long word too. A one-line field is as high as a table row
//!   (`LINE` and `LINE_PAD`: 2 rem). An empty value shows [`EMPTY_VALUE`]. A [`Field::link`]
//!   value is a link drawn here, in the theme's `link` colour and underlined, so that it wraps as
//!   other values do and takes the focus; [`Field::note`] is a muted caption after the value.
//! - [`Tone`] and [`ToneMark`] on a field mean what they mean in a `live-table` column: with
//!   [`ToneMark::Dot`] a dot in the tone's colour before the value, whose text keeps the body
//!   colour except for [`Tone::Critical`] (danger, medium weight) and [`Tone::Muted`] (muted);
//!   with [`ToneMark::Text`] no dot, a warning or critical value is coloured and set in medium
//!   weight, a muted one is muted. When a field of a group has a dot, the others keep the dot's
//!   room, so the values align.
//! - [`Body::Items`] is the one part the panel draws itself: a dot, the title, the aside after
//!   it (muted caption), the note at the far end (muted caption) and the text under it (muted,
//!   wrapping). A text longer than `ITEM_CHARS` characters or `ITEM_LINES` lines is cut after
//!   `ITEM_LINES` lines until its Show more shows it whole ([`item_folds`]); the item's
//!   accessible name holds all of it either way. A neutral item has no dot; when another item of
//!   the group has one, it keeps the dot's room.
//! - [`Body::Chips`] are Kit `Tag`s in the mono font that copy themselves; a chip longer than
//!   `CHIP_CHARS` characters shows its start, and its tooltip the whole text.
//! - The status line has a dot in its tone's colour; its text wraps, the dot on its first line,
//!   and takes the danger colour for [`Tone::Critical`] and the muted colour for [`Tone::Muted`].
//!   [`Detail::notice`] is a Kit `Alert` banner in its tone's variant. [`Detail::pending`] adds
//!   one quiet Kit `Skeleton` line after the last group, while more of the object is being read.
//! - Actions ([`DetailAction`]) are small buttons in the header between the name's copy button
//!   and the close button, in the order given: one with an icon is a ghost icon button with its
//!   label as a tooltip, one without is an outline button with its label. Commands are worded
//!   outline buttons under the status line, an icon before the word when given, wrapping onto
//!   more lines. A disabled one is drawn disabled, emits nothing and shows its reason as a
//!   tooltip, which is also its accessible description. A destructive one
//!   ([`DetailAction::destructive`], e.g. Delete) is the Kit's outline danger button, an action
//!   with an icon too (a ghost button has no danger look): word or icon and frame in the danger
//!   colour on a faint danger tint; disabled, it looks disabled first. It is not moved or set
//!   apart: the order is the application's. The panel never performs one itself.
//! - Copy: the name has a copy button in the header; a field's copy button appears while the
//!   pointer is over its value, and every one shows while the keyboard is on a control of the
//!   panel. It copies the value as given. Either emits [`DetailPanelEvent::Copied`] with what it
//!   copied: the field's label and value, or `COPIED_TITLE` and the name. A chip emits it with
//!   its group's title and its text.
//! - The copy (`CLOSE`, `COPY_NAME`, `COPY`, `PENDING`, `SHOW_MORE`, `SHOW_LESS`) is in
//!   constants.
//!
//! # Keys
//!
//! The close, action, command, copy, more and Show more buttons are Kit buttons, and the chips
//! and linked values take the focus too: Tab moves through them, Enter or Space presses them (a
//! chip copies itself, a link opens). Show more and Show less name the item they open or close
//! and expose whether it is open. A disabled button takes no press. A click in the panel focuses
//! it; Escape, while the panel or one of its controls has focus, asks to close it.

use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::alert::{Alert, AlertVariant};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::description_list::{DescriptionItem, DescriptionList};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    div, relative, rems,
};

/// Width of the label column of the fields, in rems.
const LABEL_WIDTH: f32 = 7.5;
/// The line box of a field's label and value and of an item's title, in rems, and the space
/// above and below a field's: a one-line field is as high as a table row (2 rem).
const LINE: f32 = 1.5;
const LINE_PAD: f32 = 0.25;
/// The line box of an item's text, in rems.
const ITEM_TEXT_LINE: f32 = 1.25;
/// Lines of an item's text shown before its Show more.
const ITEM_LINES: usize = 3;
/// An item's text longer than this many characters folds: about what `ITEM_LINES` lines of a
/// 380 px panel hold.
const ITEM_CHARS: usize = 140;
/// The opacity of a linked value's underline at rest; under the pointer it is the link's colour.
const LINK_LINE: f32 = 0.5;
/// How far a caption after body text sits below the middle of their shared line box, in rems,
/// so that its baseline meets the body text's (as a `live-table` note).
const NOTE_DROP: f32 = 0.09;
/// The same for a heading's count beside its `text_sm` title.
const COUNT_DROP: f32 = 0.05;
/// Diameter of a tone's dot, in rems: the dot of a `live-table` cell.
const DOT: f32 = 0.375;
/// A chip longer than this many characters shows its start: about what a 380 px panel holds on
/// one line in the mono caption.
const CHIP_CHARS: usize = 40;
/// The hairline between groups: the border colour at this opacity, as a `live-table` row line.
const GROUP_LINE: f32 = 0.6;
/// The pending placeholder: its width as a part of the panel's, its height in rems.
const PENDING_WIDTH: f32 = 0.6;
const PENDING_HEIGHT: f32 = 0.625;
/// The group name a field's value shares with its copy button, so the button shows while the
/// value is hovered.
const FIELD_GROUP: &str = "detail-field";
const CLOSE: &str = "Close details";
const COPY_NAME: &str = "Copy the name";
/// The label of a field's copy button and of a chip, before what it copies.
const COPY: &str = "Copy";
/// The accessible name of the pending placeholder.
const PENDING: &str = "Reading more";
const SHOW_MORE: &str = "Show more";
const SHOW_LESS: &str = "Show less";
/// The `label` of [`DetailPanelEvent::Copied`] when the name was copied.
const COPIED_TITLE: &str = "Name";
/// What an empty value shows.
pub const EMPTY_VALUE: &str = "—";

/// The object the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    /// The object's name, the panel's heading.
    pub title: SharedString,
    /// What the object is, where it lives and how old it is, e.g. `Job · billing · 2d4h`.
    pub subtitle: SharedString,
    /// A one-line condition under the subtitle; `None` shows none.
    pub status: Option<DetailStatus>,
    /// One line under the header about the whole object, e.g. that it cannot be read; `None`
    /// shows none.
    pub notice: Option<DetailNotice>,
    /// What the application can do with the object as a whole (open its page), as buttons in
    /// the title row; empty shows none.
    pub actions: Vec<DetailAction>,
    /// What can be started on the object (its logs, a shell), as worded buttons under the
    /// status line; empty shows none.
    pub commands: Vec<DetailAction>,
    pub groups: Vec<Group>,
    /// More of the object is being read: one placeholder line after the last group.
    pub pending: bool,
}

/// The status line of a [`Detail`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailStatus {
    pub text: SharedString,
    pub tone: Tone,
}

/// The notice of a [`Detail`]: its text and the tone that picks the alert's colour and icon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailNotice {
    pub text: SharedString,
    pub tone: Tone,
}

/// An action or a command; pressing it emits [`DetailPanelEvent::Action`] with `id`. The same
/// fields mean the same as in `page-header`'s `HeaderAction`.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailAction {
    /// The application's name for it, e.g. `open`; unique among the actions and commands.
    pub id: SharedString,
    /// What the button does, e.g. `Open`: its accessible name, and its text unless it is an
    /// action with an icon, whose tooltip it is then.
    pub label: SharedString,
    /// An action: draws the button as this icon alone. A command: the icon before its word.
    pub icon: Option<IconName>,
    /// Why it cannot be pressed now, one sentence: drawn disabled, the reason is its tooltip
    /// and accessible description.
    pub disabled: Option<SharedString>,
    /// Drawn as destructive, e.g. Delete; its place among the others stays the application's.
    pub destructive: bool,
}

/// A group of the panel: an optional heading, a body and an optional link under it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// The heading, e.g. `Events`; empty shows no heading.
    pub title: SharedString,
    /// How many there are, beside the heading (which may be more than the body shows).
    pub count: Option<usize>,
    pub body: Body,
    /// A link under the body, e.g. `All 7 events`: emits [`DetailPanelEvent::MoreActivated`].
    pub more: Option<SharedString>,
}

/// What a group holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Labelled values.
    Fields(Vec<Field>),
    /// Two-line entries with a tone: conditions, events.
    Items(Vec<Item>),
    /// Short texts that copy themselves: labels, tags.
    Chips(Vec<SharedString>),
}

impl Default for Body {
    fn default() -> Self {
        Self::Fields(Vec::new())
    }
}

/// One labelled value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub label: SharedString,
    pub value: SharedString,
    /// A muted caption after the value, e.g. `(5m ago)` after a restart count.
    pub note: SharedString,
    pub tone: Tone,
    /// How the tone shows: a dot (a status) or the text's colour (a count).
    pub mark: ToneMark,
    /// Draw the value in the theme's mono font (identifiers, addresses, digests).
    pub mono: bool,
    /// The value opens something: a link button that emits
    /// [`DetailPanelEvent::LinkActivated`]. An empty value is never a link.
    pub link: bool,
}

/// One entry of [`Body::Items`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The colour of its dot; [`Tone::Neutral`] has none.
    pub tone: Tone,
    /// What it is, e.g. a condition's type or an event's reason.
    pub title: SharedString,
    /// Why, after the title, e.g. a condition's reason.
    pub aside: SharedString,
    /// At the far end, e.g. an age.
    pub note: SharedString,
    /// Under the title, e.g. a message.
    pub text: SharedString,
}

/// A value's, an item's or the status line's condition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// The text colour; no dot.
    #[default]
    Neutral,
    Positive,
    Warning,
    Critical,
    /// The muted text colour: finished, not running.
    Muted,
}

/// How a field shows its [`Tone`], as a `live-table` column does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToneMark {
    /// A dot before the value, for a status (`Running`): only a critical or muted value
    /// recolours its text.
    #[default]
    Dot,
    /// No dot, for a count (`12`): a warning or critical value colours its text and sets it in
    /// medium weight, a muted one is muted.
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailPanelEvent {
    /// The close button or Escape was pressed.
    CloseRequested,
    /// The button of the action or command with this id ([`DetailAction::id`]) was pressed.
    Action(SharedString),
    /// A copy button or a chip put `value` on the clipboard: the field labelled `label`, a chip
    /// of the group titled `label`, or the name (`label` is `COPIED_TITLE`).
    Copied {
        label: SharedString,
        value: SharedString,
    },
    /// The linked value of field `field` of group `group` (indexes into [`Detail::groups`] and
    /// its [`Body::Fields`]) was pressed.
    LinkActivated { group: usize, field: usize },
    /// The link under the body of group `group` ([`Group::more`]) was pressed.
    MoreActivated { group: usize },
}

/// The text a value shows: the value, or [`EMPTY_VALUE`] for an empty or blank one.
pub fn display_value(value: &SharedString) -> SharedString {
    if value.trim().is_empty() {
        EMPTY_VALUE.into()
    } else {
        value.clone()
    }
}

/// The tone whose colour the status line's text takes: its own for the critical and the muted
/// tone, the text colour (neutral) for every other.
fn text_tone(tone: Tone) -> Tone {
    match tone {
        Tone::Critical | Tone::Muted => tone,
        Tone::Neutral | Tone::Positive | Tone::Warning => Tone::Neutral,
    }
}

/// How a field's value reads: a dot before it, and its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Marks {
    dot: bool,
    text: TextTone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextTone {
    Normal,
    Muted,
    /// Warning-coloured and medium weight: a count getting high.
    Warn,
    /// Danger-coloured and medium weight: needs a person.
    Alarm,
}

/// How a field reads, as a `live-table` cell of a column with that mark: a status
/// ([`ToneMark::Dot`]) has a dot and recolours only a critical (danger) or muted text, a count
/// ([`ToneMark::Text`]) has no dot and colours a warning or critical text. An empty value is
/// muted and has no dot.
fn field_marks(field: &Field) -> Marks {
    if field.value.trim().is_empty() {
        return Marks {
            dot: false,
            text: TextTone::Muted,
        };
    }
    let text = match (field.tone, field.mark) {
        (Tone::Critical, _) => TextTone::Alarm,
        (Tone::Warning, ToneMark::Text) => TextTone::Warn,
        (Tone::Muted, _) => TextTone::Muted,
        _ => TextTone::Normal,
    };
    let dot = field.mark == ToneMark::Dot && field.tone != Tone::Neutral;
    Marks { dot, text }
}

/// Whether the values of these fields keep a dot's room: when any of them draws a dot.
fn fields_dot_room(fields: &[Field]) -> bool {
    fields.iter().any(|field| field_marks(field).dot)
}

/// Whether these items keep a dot's room: when any of them has a tone.
fn items_dot_room(items: &[Item]) -> bool {
    items.iter().any(|item| item.tone != Tone::Neutral)
}

/// The start of `text` a chip shows, or `None` when it has at most `CHIP_CHARS` characters.
/// Looks at no more than that much of it.
fn chip_preview(text: &str) -> Option<SharedString> {
    let (cut, _) = text.char_indices().nth(CHIP_CHARS)?;
    Some(format!("{}…", &text[..cut]).into())
}

/// Whether an item's text folds behind Show more: it has more than `ITEM_LINES` lines or
/// `ITEM_CHARS` characters. Looks at no more than that much of it.
pub fn item_folds(text: &str) -> bool {
    text.lines().nth(ITEM_LINES).is_some() || text.chars().nth(ITEM_CHARS).is_some()
}

/// The number of chips among `groups`: one focus handle each.
fn chip_count(groups: &[Group]) -> usize {
    groups
        .iter()
        .map(|group| match &group.body {
            Body::Chips(chips) => chips.len(),
            Body::Fields(_) | Body::Items(_) => 0,
        })
        .sum()
}

/// The alert variant of a notice's tone: a neutral notice informs, a muted one is plain.
fn notice_variant(tone: Tone) -> AlertVariant {
    match tone {
        Tone::Neutral => AlertVariant::Info,
        Tone::Positive => AlertVariant::Success,
        Tone::Warning => AlertVariant::Warning,
        Tone::Critical => AlertVariant::Error,
        Tone::Muted => AlertVariant::Default,
    }
}

/// The tooltip of an action's or a command's button (`worded`: its label is drawn): a
/// disabled one says why, with its label when the label is not drawn; an enabled one shows its
/// label when only its icon is drawn, else none.
fn action_tooltip(action: &DetailAction, worded: bool) -> Option<SharedString> {
    match (&action.disabled, worded) {
        (Some(reason), true) => Some(reason.clone()),
        (Some(reason), false) => Some(format!("{}: {reason}", action.label).into()),
        (None, true) => None,
        (None, false) => Some(action.label.clone()),
    }
}

/// An item as one line, for an accessibility client: its parts that are not empty.
fn item_label(item: &Item) -> SharedString {
    [&item.title, &item.aside, &item.note, &item.text]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(SharedString::as_ref)
        .collect::<Vec<&str>>()
        .join(", ")
        .into()
}

/// The colour of a tone: a dot's, and through [`text_tone`] the status line's text.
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
        .size(rems(DOT))
        .flex_shrink_0()
        .rounded_full()
        .bg(tone_color(tone, cx))
}

/// The room of a dot in a line box, holding the dot of `tone` or, for `None`, nothing.
fn dot_slot(tone: Option<Tone>, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .w(rems(DOT))
        .h(rems(LINE))
        .when_some(tone, |slot, tone| slot.child(dot(tone, cx)))
}

/// A caption after body text in the same line box: muted, its baseline on the body text's.
fn caption(text: &SharedString, cx: &App) -> Div {
    div()
        .relative()
        .top(rems(NOTE_DROP))
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.clone())
}

pub struct DetailPanel {
    detail: Detail,
    focus: FocusHandle,
    /// One per chip, in the order of the groups; Tab stops on each.
    chips: Vec<FocusHandle>,
    /// Items whose folded text is shown whole, by group and index; kept while the same object
    /// is shown.
    items_open: HashSet<(usize, usize)>,
}

impl EventEmitter<DetailPanelEvent> for DetailPanel {}

impl DetailPanel {
    pub fn new(detail: Detail, cx: &mut Context<Self>) -> Self {
        let mut panel = Self {
            detail: Detail::default(),
            focus: cx.focus_handle(),
            chips: Vec::new(),
            items_open: HashSet::new(),
        };
        panel.set_detail(detail, cx);
        panel
    }

    /// Shows another object, or the same one with new values. Items shown whole stay so while
    /// the name stays the same.
    pub fn set_detail(&mut self, detail: Detail, cx: &mut Context<Self>) {
        self.chips.resize_with(chip_count(&detail.groups), || {
            cx.focus_handle().tab_stop(true)
        });
        if detail.title != self.detail.title {
            self.items_open.clear();
        }
        self.detail = detail;
        cx.notify();
    }

    fn toggle_item(&mut self, at: (usize, usize), cx: &mut Context<Self>) {
        if !self.items_open.remove(&at) {
            self.items_open.insert(at);
        }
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
        let panel = cx.weak_entity();
        let status = detail.status.as_ref().map(|status| {
            h_flex()
                .items_start()
                .gap_2()
                .pt_1()
                .line_height(rems(LINE))
                .text_color(tone_color(text_tone(status.tone), cx))
                .child(dot_slot(Some(status.tone), cx))
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .child(status.text.clone()),
                )
        });
        let actions: Vec<Button> = detail
            .actions
            .iter()
            .map(|action| action_button(action, &panel))
            .collect();
        let commands = (!detail.commands.is_empty()).then(|| {
            h_flex().flex_wrap().gap_1p5().pt_2().pr_2().children(
                detail
                    .commands
                    .iter()
                    .map(|command| command_button(command, &panel)),
            )
        });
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
                            .on_copied(copied(panel.clone(), COPIED_TITLE.into())),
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
            .children(commands)
    }

    /// The groups and the pending placeholder, in the scrolled part of the panel.
    fn render_groups(&self, scope: &Scope<'_>, window: &Window, cx: &App) -> Vec<AnyElement> {
        let mut chips = self.chips.as_slice();
        let mut parts: Vec<AnyElement> = Vec::with_capacity(self.detail.groups.len() + 1);
        for (g, group) in self.detail.groups.iter().enumerate() {
            let focus = match &group.body {
                Body::Chips(list) => {
                    let (own, rest) = chips.split_at(list.len().min(chips.len()));
                    chips = rest;
                    own
                }
                Body::Fields(_) | Body::Items(_) => &[],
            };
            parts.push(group_view(scope, g, group, focus, window, cx));
        }
        if self.detail.pending {
            parts.push(pending(!self.detail.groups.is_empty(), cx));
        }
        parts
    }
}

/// What the parts of a group share: the panel to tell, whether the keyboard is on a control of
/// the panel (every copy button shows), and the items shown whole.
struct Scope<'a> {
    panel: &'a WeakEntity<DetailPanel>,
    keyboard: bool,
    items_open: &'a HashSet<(usize, usize)>,
}

/// Tells the panel's owner `event`. Fails only once the panel is gone, when nobody is left to
/// tell.
fn emit(panel: &WeakEntity<DetailPanel>, event: DetailPanelEvent, cx: &mut App) {
    panel.update(cx, |_, cx| cx.emit(event)).ok();
}

/// Tells the panel's owner that a copy button put a value on the clipboard.
fn copied(
    panel: WeakEntity<DetailPanel>,
    label: SharedString,
) -> impl Fn(SharedString, &mut Window, &mut App) + 'static {
    move |value, _, cx| {
        let label = label.clone();
        emit(&panel, DetailPanelEvent::Copied { label, value }, cx);
    }
}

/// The button of one action of the title row: an icon alone when it has one, else its label.
fn action_button(action: &DetailAction, panel: &WeakEntity<DetailPanel>) -> Button {
    let button = Button::new(SharedString::from(format!("detail-action-{}", action.id)))
        .xsmall()
        .accessibility_label(action.label.clone());
    let (button, worded) = match action.icon {
        Some(icon) => (button.ghost().icon(Icon::new(icon)), false),
        None => (button.outline().label(action.label.clone()), true),
    };
    pressable(button, action, worded, panel)
}

/// The button of one command: its word, after its icon when it has one.
fn command_button(command: &DetailAction, panel: &WeakEntity<DetailPanel>) -> Button {
    let button = Button::new(SharedString::from(format!("detail-command-{}", command.id)))
        .outline()
        .small()
        .label(command.label.clone())
        .accessibility_label(command.label.clone())
        .when_some(command.icon, |button, icon| button.icon(Icon::new(icon)));
    pressable(button, command, true, panel)
}

/// Gives `button` its destructive look, its tooltip ([`action_tooltip`]) and, unless `action` is
/// disabled, a press that emits [`DetailPanelEvent::Action`].
fn pressable(
    button: Button,
    action: &DetailAction,
    worded: bool,
    panel: &WeakEntity<DetailPanel>,
) -> Button {
    let button = button
        .when(action.destructive, |button| button.outline().danger())
        .when_some(action_tooltip(action, worded), Button::tooltip);
    if action.disabled.is_some() {
        return button.disabled(true);
    }
    let (panel, id) = (panel.clone(), action.id.clone());
    button.on_click(move |_, _, cx| emit(&panel, DetailPanelEvent::Action(id.clone()), cx))
}

/// The notice: a Kit `Alert` banner across the panel, in its tone's variant, with the line
/// under the header above it.
fn notice_view(notice: &DetailNotice) -> Alert {
    let variant = notice_variant(notice.tone);
    let icon = match variant {
        AlertVariant::Success => IconName::CircleCheck,
        AlertVariant::Warning => IconName::TriangleAlert,
        AlertVariant::Error => IconName::CircleX,
        AlertVariant::Default | AlertVariant::Info => IconName::Info,
    };
    Alert::new("detail-notice", notice.text.clone())
        .with_variant(variant)
        .icon(icon)
        .banner()
        .xsmall()
        .flex_shrink_0()
        .border_t_0()
        .border_x_0()
        .px_4()
}

/// One group: its heading, its body and the link under it, after a hairline unless it is the
/// first.
fn group_view(
    scope: &Scope<'_>,
    g: usize,
    group: &Group,
    focus: &[FocusHandle],
    window: &Window,
    cx: &App,
) -> AnyElement {
    let line = cx.theme().border.opacity(GROUP_LINE);
    let heading = group_heading(g, group, cx);
    let headed = heading.is_some();
    let body = match &group.body {
        Body::Fields(fields) => fields_list(scope, g, fields, cx),
        Body::Items(items) => items_list(scope, g, items, cx),
        Body::Chips(chips) => {
            let group_chips = GroupChips {
                panel: scope.panel,
                group: g,
                title: &group.title,
                focus,
            };
            chip_list(&group_chips, chips, window, cx)
        }
    };
    v_flex()
        .id(SharedString::from(format!("detail-group-{g}")))
        .role(Role::Group)
        .when(headed, |el| el.aria_label(group.title.clone()))
        .pl_4()
        .pr_2()
        .map(|el| if headed { el.pt_3() } else { el.pt_2() })
        .pb_2()
        .when(g > 0, |el| el.border_t_1().border_color(line))
        .children(heading)
        .child(body)
        .when_some(group.more.as_ref(), |el, more| {
            el.child(more_link(scope, g, more))
        })
        .into_any_element()
}

/// A group's heading and its count, or `None` for a group without a title.
fn group_heading(g: usize, group: &Group, cx: &App) -> Option<Stateful<Div>> {
    if group.title.is_empty() {
        return None;
    }
    let theme = cx.theme();
    let label = match group.count {
        Some(count) => SharedString::from(format!("{}, {count}", group.title)),
        None => group.title.clone(),
    };
    let heading = h_flex()
        .id(SharedString::from(format!("detail-heading-{g}")))
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(label)
        .gap_1p5()
        .pb_1()
        .text_sm()
        .line_height(rems(LINE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        .child(group.title.clone())
        .when_some(group.count, |heading, count| {
            heading.child(
                div()
                    .relative()
                    .top(rems(COUNT_DROP))
                    .text_xs()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(theme.muted_foreground)
                    .child(count.to_string()),
            )
        });
    Some(heading)
}

/// The link under a group's body.
fn more_link(scope: &Scope<'_>, g: usize, more: &SharedString) -> Div {
    let panel = scope.panel.clone();
    h_flex().pt_1().child(
        Button::new(SharedString::from(format!("detail-more-{g}")))
            .link()
            .small()
            .label(more.clone())
            .on_click(move |_, _, cx| {
                emit(&panel, DetailPanelEvent::MoreActivated { group: g }, cx);
            }),
    )
}

/// The fields of a group: a Kit `DescriptionList` of one column without borders.
fn fields_list(scope: &Scope<'_>, g: usize, fields: &[Field], cx: &App) -> AnyElement {
    let room = fields_dot_room(fields);
    DescriptionList::horizontal()
        .bordered(false)
        .columns(1)
        .small()
        .label_width(rems(LABEL_WIDTH))
        .children(fields.iter().enumerate().map(|(f, field)| {
            DescriptionItem::new(label_cell(&field.label)).value(field_value(
                scope,
                (g, f),
                field,
                room,
                cx,
            ))
        }))
        .into_any_element()
}

/// A label of the label column, in the line box of its value; it keeps a gap to the value.
fn label_cell(label: &SharedString) -> AnyElement {
    div()
        .pr_3()
        .py(rems(LINE_PAD))
        .line_height(rems(LINE))
        .whitespace_normal()
        .child(label.clone())
        .into_any_element()
}

/// A field's value: its tone's dot (or the dot's room when `room`), the value, its note, and
/// its copy button.
fn field_value(
    scope: &Scope<'_>,
    at: (usize, usize),
    field: &Field,
    room: bool,
    cx: &App,
) -> AnyElement {
    let marks = field_marks(field);
    let id = SharedString::from(format!("detail-field-{}-{}", at.0, at.1));
    let mut label = format!("{}: {}", field.label, display_value(&field.value));
    if !field.note.is_empty() {
        label = format!("{label} {}", field.note);
    }
    h_flex()
        .id(id.clone())
        .group(FIELD_GROUP)
        .role(Role::Group)
        .aria_label(SharedString::from(label))
        .items_start()
        .gap_2()
        .py(rems(LINE_PAD))
        .line_height(rems(LINE))
        .when(room, |row| {
            row.child(dot_slot(marks.dot.then_some(field.tone), cx))
        })
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .flex_wrap()
                .items_start()
                .gap_x_1p5()
                .child(value_view(scope, at, field, marks, cx))
                .when(!field.note.is_empty(), |value| {
                    value.child(caption(&field.note, cx))
                }),
        )
        .child(field_copy(scope, &id, field))
        .into_any_element()
}

/// The value itself: a link for a linked value, else its text as `marks` say.
fn value_view(
    scope: &Scope<'_>,
    (group, field_ix): (usize, usize),
    field: &Field,
    marks: Marks,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let empty = field.value.trim().is_empty();
    let mono = (field.mono && !empty).then(|| theme.mono_font_family.clone());
    if field.link && !empty {
        let event = DetailPanelEvent::LinkActivated {
            group,
            field: field_ix,
        };
        let id = SharedString::from(format!("detail-link-{group}-{field_ix}"));
        return link_value(id, &field.value, mono, scope.panel, event, cx);
    }
    div()
        .min_w_0()
        .whitespace_normal()
        .map(|text| match marks.text {
            TextTone::Normal => text,
            TextTone::Muted => text.text_color(theme.muted_foreground),
            TextTone::Warn => text
                .text_color(theme.warning)
                .font_weight(FontWeight::MEDIUM),
            TextTone::Alarm => text
                .text_color(theme.danger)
                .font_weight(FontWeight::MEDIUM),
        })
        .when_some(mono, |text, font| text.font_family(font))
        .child(display_value(&field.value))
        .into_any_element()
}

/// A field's copy button, shown while its value is hovered or while the keyboard is on a
/// control of the panel; an empty value has none.
fn field_copy(scope: &Scope<'_>, id: &SharedString, field: &Field) -> Div {
    h_flex()
        .flex_none()
        .h(rems(LINE))
        .when(!scope.keyboard, |copy| {
            copy.opacity(0.)
                .group_hover(FIELD_GROUP, |copy| copy.opacity(1.))
        })
        .when(!field.value.trim().is_empty(), |copy| {
            let label = SharedString::from(format!("{COPY} {}", field.label));
            copy.child(
                Clipboard::new(SharedString::from(format!("{id}-copy")))
                    .xsmall()
                    .tooltip(label.clone())
                    .accessibility_label(label)
                    .value(field.value.clone())
                    .on_copied(copied(scope.panel.clone(), field.label.clone())),
            )
        })
}

/// A linked value: in the link colour, underlined, wrapping as a value does. It takes the
/// focus; Enter or Space opens it as a click does, emitting `event`.
fn link_value(
    id: SharedString,
    value: &SharedString,
    mono: Option<SharedString>,
    panel: &WeakEntity<DetailPanel>,
    event: DetailPanelEvent,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (color, ring) = (theme.link, theme.ring);
    let (click_panel, key_panel) = (panel.clone(), panel.clone());
    let key_event = event.clone();
    div()
        .id(id)
        .role(Role::Link)
        .aria_label(value.clone())
        .tab_index(0)
        .min_w_0()
        .whitespace_normal()
        .rounded(theme.radius)
        .border_1()
        .border_color(ring.opacity(0.))
        .cursor_pointer()
        .text_color(color)
        .text_decoration_1()
        .text_decoration_color(color.opacity(LINK_LINE))
        .when_some(mono, |link, font| link.font_family(font))
        .hover(move |link| link.text_decoration_color(color))
        .focus_visible(move |link| link.border_color(ring))
        .on_click(move |_, _, cx| emit(&click_panel, event.clone(), cx))
        .on_key_down(move |key: &KeyDownEvent, _, cx| {
            if matches!(key.keystroke.key.as_str(), "enter" | "space") {
                emit(&key_panel, key_event.clone(), cx);
                cx.stop_propagation();
            }
        })
        .child(value.clone())
        .into_any_element()
}

/// The items of a group, one under another.
fn items_list(scope: &Scope<'_>, g: usize, items: &[Item], cx: &App) -> AnyElement {
    let room = items_dot_room(items);
    v_flex()
        .id(SharedString::from(format!("detail-items-{g}")))
        .role(Role::List)
        .gap_2()
        .py(rems(LINE_PAD))
        .children(
            items
                .iter()
                .enumerate()
                .map(|(n, item)| item_row(scope, (g, n), item, room, cx)),
        )
        .into_any_element()
}

/// One item: its dot (or the dot's room when `room`), the title with its aside and its note at
/// the far end, and its text under them, folded behind Show more when it is long.
fn item_row(
    scope: &Scope<'_>,
    at: (usize, usize),
    item: &Item,
    room: bool,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let toned = item.tone != Tone::Neutral;
    let folds = item_folds(&item.text);
    let open = folds && scope.items_open.contains(&at);
    let id = format!("detail-item-{}-{}", at.0, at.1);
    h_flex()
        .id(SharedString::from(id.clone()))
        .role(Role::ListItem)
        .aria_label(item_label(item))
        .items_start()
        .gap_2()
        .line_height(rems(LINE))
        .when(room, |row| {
            row.child(dot_slot(toned.then_some(item.tone), cx))
        })
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    // Title and aside give way in proportion to their length; the note stays
                    // whole at the far end.
                    h_flex()
                        .items_start()
                        .gap_2()
                        .child(div().min_w_0().truncate().child(item.title.clone()))
                        .when(!item.aside.is_empty(), |line| {
                            line.child(caption(&item.aside, cx).min_w_0().truncate())
                        })
                        .child(div().flex_1())
                        .when(!item.note.is_empty(), |line| {
                            line.child(caption(&item.note, cx).flex_none())
                        }),
                )
                .when(!item.text.is_empty(), |item_box| {
                    item_box.child(
                        div()
                            .text_sm()
                            .line_height(rems(ITEM_TEXT_LINE))
                            .text_color(muted)
                            .whitespace_normal()
                            .when(folds && !open, |text| {
                                text.line_clamp(ITEM_LINES).text_ellipsis()
                            })
                            .child(item.text.clone()),
                    )
                })
                .when(folds, |item_box| {
                    let word = if open { SHOW_LESS } else { SHOW_MORE };
                    let panel = scope.panel.clone();
                    item_box.child(
                        h_flex().child(
                            Button::new(SharedString::from(format!("{id}-more")))
                                .ghost()
                                .xsmall()
                                .label(word)
                                .accessibility_label(SharedString::from(format!(
                                    "{word}: {}",
                                    item.title
                                )))
                                .aria_expanded(open)
                                .on_click(move |_, _, cx| {
                                    panel.update(cx, |this, cx| this.toggle_item(at, cx)).ok();
                                }),
                        ),
                    )
                }),
        )
        .into_any_element()
}

/// What the chips of one group share: the panel to tell, the group's index and title (the label
/// a chip reports with its text), and one focus handle per chip.
struct GroupChips<'a> {
    panel: &'a WeakEntity<DetailPanel>,
    group: usize,
    title: &'a SharedString,
    focus: &'a [FocusHandle],
}

/// The chips of a group, wrapping.
fn chip_list(
    group: &GroupChips<'_>,
    chips: &[SharedString],
    window: &Window,
    cx: &App,
) -> AnyElement {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap_1p5()
        .py(rems(LINE_PAD))
        .children(
            chips
                .iter()
                .enumerate()
                .map(|(c, text)| chip(group, c, text, window, cx)),
        )
        .into_any_element()
}

/// Copies a chip's text and tells the owner, with the chip's group's title as the label.
fn copy_chip(
    panel: &WeakEntity<DetailPanel>,
    label: &SharedString,
    value: &SharedString,
    cx: &mut App,
) {
    cx.write_to_clipboard(ClipboardItem::new_string(value.to_string()));
    let (label, value) = (label.clone(), value.clone());
    emit(panel, DetailPanelEvent::Copied { label, value }, cx);
}

/// Chip `c` of `group`, which copies `text` when pressed: a Kit `Tag` in the mono font, showing
/// its start ([`chip_preview`]) when it is long; the tooltip names all of it.
fn chip(
    group: &GroupChips<'_>,
    c: usize,
    text: &SharedString,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let id = SharedString::from(format!("detail-chip-{}-{c}", group.group));
    let focus = group.focus.get(c);
    let action = SharedString::from(format!("{COPY} {text}"));
    let tooltip = action.clone();
    let focused = focus.is_some_and(|focus| focus.is_focused(window));
    let preview = chip_preview(text);
    let cut = preview.is_some();
    let (click_panel, key_panel) = (group.panel.clone(), group.panel.clone());
    let (click_label, key_label) = (group.title.clone(), group.title.clone());
    let (click_value, key_value) = (text.clone(), text.clone());
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(action)
        .when_some(focus, |chip, focus| chip.track_focus(focus))
        .max_w_full()
        .cursor_pointer()
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .on_click(move |_, _, cx| copy_chip(&click_panel, &click_label, &click_value, cx))
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                copy_chip(&key_panel, &key_label, &key_value, cx);
                cx.stop_propagation();
            }
        })
        .child(
            Tag::secondary()
                .max_w_full()
                .font_family(theme.mono_font_family.clone())
                .when(focused, |tag| tag.border_color(theme.ring))
                .child(
                    div()
                        .min_w_0()
                        .map(|chip| {
                            if cut {
                                chip.truncate()
                            } else {
                                chip.whitespace_normal()
                            }
                        })
                        .child(preview.unwrap_or_else(|| text.clone())),
                ),
        )
        .into_any_element()
}

/// The placeholder while more is being read: one quiet Kit `Skeleton` line, as high as a
/// field, after a hairline when groups come before it.
fn pending(after_groups: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .id("detail-pending")
        .role(Role::Status)
        .aria_label(PENDING)
        .pl_4()
        .pr_2()
        .pt_2()
        .pb_2()
        .when(after_groups, |el| {
            el.border_t_1()
                .border_color(theme.border.opacity(GROUP_LINE))
        })
        .child(
            h_flex().h(rems(LINE + 2. * LINE_PAD)).child(
                Skeleton::new()
                    .secondary()
                    .w(relative(PENDING_WIDTH))
                    .h(rems(PENDING_HEIGHT))
                    .rounded(theme.radius),
            ),
        )
        .into_any_element()
}

impl Render for DetailPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A control of the panel holds the focus: the keyboard moves through the copy buttons,
        // so they show without a pointer.
        let keyboard = self.focus.contains_focused(window, cx) && !self.focus.is_focused(window);
        let header = self.render_header(cx);
        let notice = self.detail.notice.as_ref().map(notice_view);
        let panel = cx.weak_entity();
        let scope = Scope {
            panel: &panel,
            keyboard,
            items_open: &self.items_open,
        };
        let groups = self.render_groups(&scope, window, cx);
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
            .children(notice)
            .child(
                v_flex()
                    .id("detail-groups")
                    .role(Role::Group)
                    .accessibility_id("detail.sections")
                    .aria_label("Detail sections")
                    .flex_1()
                    .min_h_0()
                    .child(v_flex().pb_4().children(groups).overflow_y_scrollbar()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Body, CHIP_CHARS, DetailAction, EMPTY_VALUE, Field, Group, ITEM_CHARS, ITEM_LINES, Item,
        Marks, TextTone, Tone, ToneMark, action_tooltip, chip_count, chip_preview, display_value,
        field_marks, fields_dot_room, item_folds, item_label, items_dot_room, notice_variant,
        text_tone,
    };
    use gpui_kit::SharedString;
    use gpui_kit::component::alert::AlertVariant;

    fn field(value: &str, tone: Tone, mark: ToneMark) -> Field {
        Field {
            label: "Restarts".into(),
            value: value.to_owned().into(),
            tone,
            mark,
            ..Field::default()
        }
    }

    fn marks(dot: bool, text: TextTone) -> Marks {
        Marks { dot, text }
    }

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
    fn a_field_without_a_tone_is_a_neutral_status() {
        assert_eq!(Field::default().tone, Tone::Neutral);
        assert_eq!(Field::default().mark, ToneMark::Dot);
        assert_eq!(Group::default().body, Body::Fields(Vec::new()));
    }

    #[test]
    fn only_critical_and_muted_status_lines_recolour_their_text() {
        assert_eq!(text_tone(Tone::Neutral), Tone::Neutral);
        assert_eq!(text_tone(Tone::Positive), Tone::Neutral);
        assert_eq!(text_tone(Tone::Warning), Tone::Neutral);
        assert_eq!(text_tone(Tone::Critical), Tone::Critical);
        assert_eq!(text_tone(Tone::Muted), Tone::Muted);
    }

    #[test]
    fn a_status_field_has_a_dot_and_recolours_only_a_failing_or_finished_text() {
        let status = |tone| field_marks(&field("Running", tone, ToneMark::Dot));
        assert_eq!(status(Tone::Neutral), marks(false, TextTone::Normal));
        assert_eq!(status(Tone::Positive), marks(true, TextTone::Normal));
        assert_eq!(status(Tone::Warning), marks(true, TextTone::Normal));
        assert_eq!(status(Tone::Critical), marks(true, TextTone::Alarm));
        assert_eq!(status(Tone::Muted), marks(true, TextTone::Muted));
    }

    #[test]
    fn a_count_field_has_no_dot_and_colours_a_high_or_failing_count() {
        let count = |tone| field_marks(&field("12", tone, ToneMark::Text));
        assert_eq!(count(Tone::Neutral), marks(false, TextTone::Normal));
        assert_eq!(count(Tone::Positive), marks(false, TextTone::Normal));
        assert_eq!(count(Tone::Warning), marks(false, TextTone::Warn));
        assert_eq!(count(Tone::Critical), marks(false, TextTone::Alarm));
        assert_eq!(count(Tone::Muted), marks(false, TextTone::Muted));
    }

    #[test]
    fn an_empty_field_is_muted_and_has_no_dot_whatever_its_tone() {
        let empty = field(" ", Tone::Critical, ToneMark::Dot);
        assert_eq!(field_marks(&empty), marks(false, TextTone::Muted));
    }

    #[test]
    fn values_keep_a_dots_room_only_when_a_field_of_their_group_draws_a_dot() {
        let plain = field("0/1", Tone::Neutral, ToneMark::Dot);
        let count = field("12", Tone::Critical, ToneMark::Text);
        let status = field("Running", Tone::Positive, ToneMark::Dot);
        let empty_status = field("", Tone::Positive, ToneMark::Dot);
        assert!(!fields_dot_room(&[
            plain.clone(),
            count.clone(),
            empty_status
        ]));
        assert!(fields_dot_room(&[plain, count, status]));
    }

    #[test]
    fn items_keep_a_dots_room_when_one_of_them_has_a_tone() {
        let neutral = Item {
            title: "Pulled".into(),
            ..Item::default()
        };
        let warning = Item {
            tone: Tone::Warning,
            ..neutral.clone()
        };
        assert!(!items_dot_room(std::slice::from_ref(&neutral)));
        assert!(items_dot_room(&[neutral, warning]));
    }

    #[test]
    fn a_long_chip_shows_its_start_and_a_short_one_all_of_it() {
        assert_eq!(chip_preview(&"x".repeat(CHIP_CHARS)), None);
        let cut = chip_preview(&"é".repeat(CHIP_CHARS + 1)).unwrap();
        assert_eq!(cut.chars().count(), CHIP_CHARS + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn every_chip_of_every_group_takes_a_focus_stop() {
        let chips = |n: usize| Group {
            body: Body::Chips(vec!["app=web".into(); n]),
            ..Group::default()
        };
        let fields = Group {
            body: Body::Fields(vec![Field::default()]),
            ..Group::default()
        };
        assert_eq!(chip_count(&[chips(2), fields, chips(3)]), 5);
    }

    #[test]
    fn a_notice_takes_the_alert_of_its_tone() {
        assert_eq!(notice_variant(Tone::Critical), AlertVariant::Error);
        assert_eq!(notice_variant(Tone::Warning), AlertVariant::Warning);
        assert_eq!(notice_variant(Tone::Positive), AlertVariant::Success);
        assert_eq!(notice_variant(Tone::Neutral), AlertVariant::Info);
        assert_eq!(notice_variant(Tone::Muted), AlertVariant::Default);
    }

    #[test]
    fn a_disabled_button_says_why_and_names_itself_when_its_word_is_not_drawn() {
        let mut logs = DetailAction {
            id: "logs".into(),
            label: "Logs".into(),
            icon: None,
            disabled: None,
            destructive: false,
        };
        assert_eq!(action_tooltip(&logs, true), None);
        assert_eq!(action_tooltip(&logs, false).as_deref(), Some("Logs"));
        logs.disabled = Some("Not served".into());
        assert_eq!(action_tooltip(&logs, true).as_deref(), Some("Not served"));
        assert_eq!(
            action_tooltip(&logs, false).as_deref(),
            Some("Logs: Not served")
        );
    }

    #[test]
    fn an_item_reads_as_one_line_of_its_parts_that_are_not_empty() {
        let item = Item {
            tone: Tone::Warning,
            title: "Ready".into(),
            aside: "ContainersNotReady".into(),
            note: "2d".into(),
            text: SharedString::default(),
        };
        assert_eq!(item_label(&item).as_ref(), "Ready, ContainersNotReady, 2d");
    }

    #[test]
    fn only_a_text_longer_than_its_lines_or_characters_folds() {
        assert!(!item_folds(""));
        assert!(!item_folds("Back-off restarting failed container"));
        assert!(!item_folds(&["line"; ITEM_LINES].join("\n")));
        assert!(item_folds(&["line"; ITEM_LINES + 1].join("\n")));
        assert!(!item_folds(&"é".repeat(ITEM_CHARS)));
        assert!(item_folds(&"é".repeat(ITEM_CHARS + 1)));
    }
}
