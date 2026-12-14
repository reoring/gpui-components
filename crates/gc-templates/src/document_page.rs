//! Document page: one document laid out for reading — its title, a byline of who changed it and
//! when, an optional notice, a strip of properties (a status, people, dates, task progress) and,
//! under them, the body, which is a view the application supplies.
//!
//! [`DocumentPage`] is plain data in, events out. The owner gives a [`Document`] (strings, tones,
//! people and action descriptions) and the body as an [`AnyView`]; the page never reads, edits or
//! saves the document. It reports [`DocumentPageEvent::PersonSelected`] with a person's key when
//! an avatar or a person in the properties is pressed, [`DocumentPageEvent::Action`] with an
//! action's id, and [`DocumentPageEvent::PropertiesToggled`] when the folded properties are shown
//! or hidden again.
//!
//! # Use
//!
//! ```ignore
//! let body = cx.new(|_| NoteBody::new(markdown)); // the application's view of the text
//! let mina = Person::new("mina", "Mina Kato");
//! let page = cx.new(|_| DocumentPage::new(
//!     Document {
//!         title: "Project Atlas".into(),
//!         byline: Some(Byline {
//!             people: vec![mina.clone(), Person::agent("agent", "Research Agent")],
//!             lead: "Edited by".into(),
//!             when: "2 min ago".into(),
//!         }),
//!         properties: vec![
//!             Property::new("status", "Status", PropertyValue::Status {
//!                 text: "In progress".into(),
//!                 tone: Tone::Accent,
//!             }),
//!             Property::new("owner", "Owner", PropertyValue::People(vec![mina.clone()])),
//!             Property::new("due", "Due", PropertyValue::Text("Feb 3, 2027".into())),
//!         ],
//!         progress: Some(TaskProgress { label: "Tasks".into(), done: 2, total: 4 }),
//!         ..Document::default()
//!     },
//!     body.into(),
//! ));
//! cx.subscribe(&page, |this, _, event: &DocumentPageEvent, cx| match event {
//!     DocumentPageEvent::PersonSelected(key) => this.show_person(key, cx),
//!     DocumentPageEvent::Action(id) => this.run(id, cx),
//!     DocumentPageEvent::PropertiesToggled(_) => {}
//! })
//! .detach();
//! ```
//!
//! The page fills its region and scrolls as a whole, so the body view is laid out at its natural
//! height and must not scroll itself (a Kit `TextView` without `scrollable`). The body inherits
//! the page's reading type: 14 px with a 1.66 line height in the foreground colour. A checked
//! task or any other change is the owner's: it updates the body and calls
//! [`DocumentPage::set_progress`] (or [`DocumentPage::set_document`]) with the new numbers.
//! [`DocumentPage::scroll_handle`] lets the owner keep or restore the reading position.
//!
//! Kit buttons need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that
//! up. Icons are `gpui_kit::assets::IconName`s; an agent's avatar uses `IconName::Sparkles`,
//! which is outside the Kit's default set: `gpui_kit::assets::AllAssets` has it.
//!
//! # Adapt
//!
//! - The wording: [`toggle_labels`] for the property toggle, and [`SEPARATOR`] in the byline.
//! - [`PROPERTY_FOLD`]: how many properties show before the rest fold behind a toggle.
//! - The measures (`PAGE_WIDTH`, the paddings and type sizes) follow a 16 px rem; the paddings
//!   step down when the page is narrower than [`NARROW_BELOW`] and [`COMPACT_BELOW`].
//! - [`Tone`]: the status pill's fill and ink. Positive and Warning keep the text colour on a
//!   tinted fill, so the word stays readable in every theme; the dot carries the tone.
//!
//! # Look
//!
//! A centred column at most 680 px wide, 30 px from the top. The title is large and bold and
//! wraps; actions sit at its right. Under it the byline: overlapping avatars, then
//! `Edited by Mina Kato · 2 min ago` with the name emphasised. The properties are one strip
//! between two hairlines, each a small label over its value, separated by a vertical rule; they
//! wrap as units when the column is narrow. Task progress is a short bar and `2/4`. Information
//! that is missing (a property without a value, no byline, no progress) takes no space.
//!
//! # Keys
//!
//! Avatars, people, the property toggle and the actions are Kit buttons: Tab moves through them
//! in reading order, Enter or Space presses them. A disabled action takes no press; its reason is
//! its tooltip and accessible description. The body handles its own keys.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, ElementExt as _, Icon, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyView, App, Context, Div, EventEmitter, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, Window, div, px,
    relative, rems,
};

const SHOW_FEWER: &str = "Fewer";
const SHOW_FEWER_LABEL: &str = "Show fewer properties";
/// What stands between the byline's parts.
pub const SEPARATOR: &str = "·";
/// Properties shown before the rest fold behind a toggle.
pub const PROPERTY_FOLD: usize = 4;
/// Avatars shown in the byline; the rest are counted.
const BYLINE_AVATARS: usize = 3;

/// Below this page width, in pixels, the column's side padding steps down.
pub const NARROW_BELOW: f32 = 480.;
/// Below this page width, in pixels, it steps down again.
pub const COMPACT_BELOW: f32 = 400.;

/// The column's widest outer width, padding included, in rems (680 px).
const PAGE_WIDTH: f32 = 42.5;
/// Side padding of the column at full, narrow and compact widths, in rems (48, 28, 20 px).
const PAD_WIDE: f32 = 3.;
const PAD_NARROW: f32 = 1.75;
const PAD_COMPACT: f32 = 1.25;
/// Padding above and below the column's content, in rems (30 and 64 px).
const PAD_TOP: f32 = 1.875;
const PAD_BOTTOM: f32 = 4.;
/// Title size (28 px) and line height.
const TITLE_SIZE: f32 = 1.75;
const TITLE_LINE: f32 = 1.15;
/// Byline and property values (12.5 px); property labels (11 px).
const META_SIZE: f32 = 0.78125;
const LABEL_SIZE: f32 = 0.6875;
/// Minimum height of a property's value line, in rems (20 px).
const VALUE_HEIGHT: f32 = 1.25;
/// Side padding of a property unit, in rems (18 px).
const UNIT_PAD: f32 = 1.125;
/// Space above the byline, the properties and the body, in rems (10, 16, 22 px).
const BYLINE_GAP: f32 = 0.625;
const PROPERTIES_GAP: f32 = 1.;
const BODY_GAP: f32 = 1.375;
/// Vertical padding of the property strip, in rems (11 px).
const PROPERTIES_PAD: f32 = 0.6875;
/// Body type size (14 px) and line height.
const BODY_SIZE: f32 = 0.875;
const BODY_LINE: f32 = 1.66;
/// Width of the task bar, in rems (56 px).
const PROGRESS_WIDTH: f32 = 3.5;
/// Avatar diameter and the ring that separates overlapping avatars, in pixels.
const AVATAR: f32 = 18.;
const AVATAR_RING: f32 = 2.;
/// Initials' size, and the agent mark's, as shares of the avatar's diameter.
const INITIALS_SCALE: f32 = 0.42;
const AGENT_MARK_SCALE: f32 = 0.58;
/// How far the notice's dot sits below the top of its line, in rems (5 px).
const NOTICE_DOT_TOP: f32 = 0.3125;
/// How far each byline avatar overlaps the previous one, in pixels.
const AVATAR_OVERLAP: f32 = 5.;
/// Diameter of a tone's dot, in rems (6 px).
const DOT: f32 = 0.375;
/// Opacity of a tone's colour as the fill of a status pill.
const PILL_TINT: f32 = 0.14;

/// What the page shows above the body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// The document's name, the page's only level-1 heading. It wraps; it is never cut.
    pub title: SharedString,
    /// Who changed it and when; `None` shows no byline.
    pub byline: Option<Byline>,
    /// A line about the whole document, e.g. that it is shown offline or read only.
    pub notice: Option<Notice>,
    /// In order. A property without a value is left out.
    pub properties: Vec<Property>,
    /// Task progress, drawn as the last property; `None` or a total of 0 shows none.
    pub progress: Option<TaskProgress>,
    /// The owner's actions, in order, at the right of the title.
    pub actions: Vec<PageAction>,
}

/// The byline: avatars of `people`, then `lead`, the first person's name and `when`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Byline {
    /// The people and agents who changed the document, the one named first.
    pub people: Vec<Person>,
    /// What they did, before the name, e.g. `Edited by`.
    pub lead: SharedString,
    /// When, already formatted by the owner, e.g. `2 min ago`.
    pub when: SharedString,
}

/// Someone shown with an avatar: a person or an agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    /// Unique among the people of the page; reported by [`DocumentPageEvent::PersonSelected`].
    pub key: SharedString,
    pub name: SharedString,
    /// An agent, drawn with an agent's mark instead of initials.
    pub agent: bool,
}

impl Person {
    pub fn new(key: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            agent: false,
        }
    }

    pub fn agent(key: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            agent: true,
            ..Self::new(key, name)
        }
    }
}

/// One property: a label over its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    /// Unique among the page's properties; part of its accessibility id.
    pub key: SharedString,
    pub label: SharedString,
    pub value: PropertyValue,
}

impl Property {
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        value: PropertyValue,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value,
        }
    }
}

/// What a property holds.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    /// Plain text, already formatted, e.g. a date.
    Text(SharedString),
    /// A state as a pill with a dot of the tone's colour.
    Status { text: SharedString, tone: Tone },
    /// People, each pressable.
    People(Vec<Person>),
}

/// Done and total tasks, under a label such as `Tasks`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskProgress {
    pub label: SharedString,
    pub done: usize,
    pub total: usize,
}

/// One action button. Pressing it emits [`DocumentPageEvent::Action`] with `id`.
#[derive(Clone, Debug, PartialEq)]
pub struct PageAction {
    /// Unique among the page's actions.
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<IconName>,
    /// Why it cannot be pressed now, e.g. that the document is read only: drawn disabled, the
    /// reason is its tooltip and accessible description.
    pub disabled: Option<SharedString>,
}

impl PageAction {
    /// An enabled action without an icon.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Disabled, saying why.
    pub fn disabled(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = Some(reason.into());
        self
    }
}

/// The notice line of a [`Document`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub text: SharedString,
    pub tone: Tone,
}

/// How a status pill or the notice reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    /// The theme's selection colours: something in progress or chosen.
    Accent,
    Positive,
    Warning,
    Critical,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentPageEvent {
    /// The folded properties were shown (`true`) or folded again (`false`).
    PropertiesToggled(bool),
    /// The avatar or name of the person with this key was pressed.
    PersonSelected(SharedString),
    /// The action with this id was pressed.
    Action(SharedString),
}

/// A property's value as one text: its accessible value, and what decides whether it is shown.
pub fn value_text(value: &PropertyValue) -> SharedString {
    match value {
        PropertyValue::Text(text) | PropertyValue::Status { text, .. } => text.trim().into(),
        PropertyValue::People(people) => people
            .iter()
            .map(|person| person.name.trim())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
            .into(),
    }
}

/// The properties that are drawn: those with a value.
pub fn shown_properties(properties: &[Property]) -> impl Iterator<Item = &Property> {
    properties
        .iter()
        .filter(|property| !value_text(&property.value).is_empty())
}

/// How many of `present` properties are drawn, and how many are folded away.
pub fn folded(present: usize, expanded: bool) -> (usize, usize) {
    if expanded || present <= PROPERTY_FOLD {
        (present, 0)
    } else {
        (PROPERTY_FOLD, present - PROPERTY_FOLD)
    }
}

/// The property toggle's label and accessible name: `2 more` / `Show 2 more properties` while
/// `hidden` properties are folded, `Fewer` / `Show fewer properties` once they are shown.
pub fn toggle_labels(hidden: usize, expanded: bool) -> (SharedString, SharedString) {
    if expanded {
        (SHOW_FEWER.into(), SHOW_FEWER_LABEL.into())
    } else {
        (
            format!("{hidden} more").into(),
            format!("Show {hidden} more properties").into(),
        )
    }
}

/// `done/total`, with `done` capped at `total`.
pub fn progress_text(progress: &TaskProgress) -> SharedString {
    format!("{}/{}", progress.done.min(progress.total), progress.total).into()
}

/// The share done, 0 to 100, as the Kit's progress bar takes it.
fn progress_percent(progress: &TaskProgress) -> f32 {
    if progress.total == 0 {
        return 0.;
    }
    progress.done.min(progress.total) as f32 * 100. / progress.total as f32
}

/// The byline as one text, and where the first person's name is in it:
/// `Edited by Mina Kato · 2 min ago`. Empty parts are left out.
pub fn byline_text(byline: &Byline) -> (String, Option<Range<usize>>) {
    let mut text = String::from(byline.lead.trim());
    let mut name = None;
    if let Some(person) = byline
        .people
        .first()
        .filter(|person| !person.name.trim().is_empty())
    {
        if !text.is_empty() {
            text.push(' ');
        }
        let start = text.len();
        text.push_str(person.name.trim());
        name = Some(start..text.len());
    }
    let when = byline.when.trim();
    if !when.is_empty() {
        if !text.is_empty() {
            text.push_str(&format!(" {SEPARATOR} "));
        }
        text.push_str(when);
    }
    (text, name)
}

/// The column's side padding for a page this wide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    #[default]
    Wide,
    Narrow,
    Compact,
}

impl Spacing {
    /// The spacing for a page `width` pixels wide.
    pub fn for_width(width: f32) -> Self {
        if width < COMPACT_BELOW {
            Self::Compact
        } else if width < NARROW_BELOW {
            Self::Narrow
        } else {
            Self::Wide
        }
    }

    fn padding(self) -> f32 {
        match self {
            Self::Wide => PAD_WIDE,
            Self::Narrow => PAD_NARROW,
            Self::Compact => PAD_COMPACT,
        }
    }
}

/// The fill and ink of a tone's pill, and the colour of its dot.
fn tone_colors(tone: Tone, cx: &App) -> (Hsla, Hsla, Hsla) {
    let theme = cx.theme();
    match tone {
        Tone::Neutral => (
            theme.secondary,
            theme.secondary_foreground,
            theme.muted_foreground,
        ),
        Tone::Accent => (
            theme.sidebar_accent,
            theme.sidebar_accent_foreground,
            theme.link,
        ),
        Tone::Positive => (
            theme.success.opacity(PILL_TINT),
            theme.foreground,
            theme.success,
        ),
        Tone::Warning => (
            theme.warning.opacity(PILL_TINT),
            theme.foreground,
            theme.warning,
        ),
        Tone::Critical => (theme.danger.opacity(PILL_TINT), theme.danger, theme.danger),
    }
}

fn dot(color: Hsla) -> Div {
    div()
        .size(rems(DOT))
        .flex_shrink_0()
        .rounded_full()
        .bg(color)
}

/// Initials of a name: the first letters of its first and last words, upper-cased (`MK` for
/// `Mina Kato`), or the first character of a single word (`研` for `研究エージェント`).
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = |word: &str| -> String {
        word.chars()
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect()
    };
    let Some(head) = words.next() else {
        return String::new();
    };
    let mut out = first(head);
    if let Some(last) = words.last() {
        out.push_str(&first(last));
    }
    out
}

/// Which of `count` avatar fills a person's key picks: the same key always picks the same one.
pub fn avatar_fill(key: &str, count: usize) -> usize {
    // FNV-1a: stable across runs and platforms, unlike the standard library's hasher.
    let hash = key.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    hash as usize % count.max(1)
}

/// The fill and ink of a person's avatar: a theme fill with its own foreground, so the initials
/// read in every theme. An agent takes the primary colours.
fn avatar_colors(person: &Person, cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    if person.agent {
        return (theme.primary, theme.primary_foreground);
    }
    let fills = [
        (theme.primary, theme.primary_foreground),
        (theme.info, theme.info_foreground),
        (theme.success, theme.success_foreground),
        (theme.warning, theme.warning_foreground),
        (theme.danger, theme.danger_foreground),
    ];
    fills[avatar_fill(&person.key, fills.len())]
}

/// A person's avatar, `size` pixels across: a filled circle with the name's initials, or an
/// agent's mark. It is drawn inside a button that carries the name.
fn avatar(person: &Person, size: f32, cx: &App) -> Div {
    let (fill, ink) = avatar_colors(person, cx);
    let face = div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .overflow_hidden()
        .bg(fill)
        .text_color(ink);
    if person.agent {
        face.child(
            Icon::new(IconName::Sparkles)
                .with_size(px(size * AGENT_MARK_SCALE))
                .text_color(ink),
        )
    } else {
        face.text_size(px(size * INITIALS_SCALE))
            .line_height(relative(1.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(initials(&person.name))
    }
}

/// The page. See the module documentation.
pub struct DocumentPage {
    document: Document,
    body: AnyView,
    expanded: bool,
    spacing: Spacing,
    scroll: ScrollHandle,
}

impl EventEmitter<DocumentPageEvent> for DocumentPage {}

impl DocumentPage {
    /// A page showing `document` above `body`.
    pub fn new(document: Document, body: AnyView) -> Self {
        Self {
            document,
            body,
            expanded: false,
            spacing: Spacing::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows another document, or the same with new values; an equal one changes nothing. The
    /// scroll position and the folded state stay.
    pub fn set_document(&mut self, document: Document, cx: &mut Context<Self>) {
        if self.document != document {
            self.document = document;
            cx.notify();
        }
    }

    /// Replaces the body view.
    pub fn set_body(&mut self, body: AnyView, cx: &mut Context<Self>) {
        self.body = body;
        cx.notify();
    }

    /// Updates the task progress alone, e.g. after a task was checked.
    pub fn set_progress(&mut self, progress: Option<TaskProgress>, cx: &mut Context<Self>) {
        if self.document.progress != progress {
            self.document.progress = progress;
            cx.notify();
        }
    }

    /// Whether the properties past [`PROPERTY_FOLD`] are shown.
    pub fn properties_expanded(&self) -> bool {
        self.expanded
    }

    /// Shows or folds the properties past [`PROPERTY_FOLD`]; emits nothing.
    pub fn set_properties_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        if self.expanded != expanded {
            self.expanded = expanded;
            cx.notify();
        }
    }

    /// The page's scroll position, for the owner to keep or restore.
    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    fn render_title(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = self.document.title.clone();
        let actions = self.document.actions.iter().map(|action| {
            let id = action.id.clone();
            Button::new(SharedString::from(format!("document-action-{}", action.id)))
                .outline()
                .small()
                .accessibility_id(SharedString::from(format!("document.action.{}", action.id)))
                .label(action.label.clone())
                .when_some(action.icon, |button, icon| button.icon(icon))
                .when_some(action.disabled.clone(), Button::tooltip)
                .disabled(action.disabled.is_some())
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(DocumentPageEvent::Action(id.clone()));
                }))
        });
        h_flex()
            .w_full()
            .items_start()
            .gap_3()
            .child(
                div()
                    .id("document-title")
                    .accessibility_id("document.title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
                    .flex_1()
                    .min_w_0()
                    .text_size(rems(TITLE_SIZE))
                    .line_height(relative(TITLE_LINE))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .when(!self.document.actions.is_empty(), |row| {
                row.child(h_flex().flex_shrink_0().gap_1().pt_1().children(actions))
            })
    }

    fn render_byline(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let byline = self.document.byline.as_ref()?;
        let (text, name) = byline_text(byline);
        if text.is_empty() && byline.people.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (muted, foreground, ring) =
            (theme.muted_foreground, theme.foreground, theme.background);
        let extra = byline.people.len().saturating_sub(BYLINE_AVATARS);
        let avatars = byline
            .people
            .iter()
            .take(BYLINE_AVATARS)
            .enumerate()
            .map(|(ix, person)| {
                let key = person.key.clone();
                Button::new(SharedString::from(format!(
                    "document-byline-{}",
                    person.key
                )))
                .ghost()
                .xsmall()
                .accessibility_id(SharedString::from(format!(
                    "document.byline.{}",
                    person.key
                )))
                .accessibility_label(person.name.clone())
                .tooltip(person.name.clone())
                .p_0()
                .size(px(AVATAR + 2. * AVATAR_RING))
                .rounded(ButtonRounded::Size(px(AVATAR)))
                .when(ix > 0, |button| button.ml(px(-AVATAR_OVERLAP)))
                .child(
                    // The ring, `AVATAR_RING` wide in the page's colour, parts overlapping faces.
                    div()
                        .p(px(AVATAR_RING))
                        .rounded_full()
                        .bg(ring)
                        .child(avatar(person, AVATAR, cx)),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(DocumentPageEvent::PersonSelected(key.clone()));
                }))
            })
            .collect::<Vec<_>>();
        let highlights = name
            .map(|range| {
                (
                    range,
                    HighlightStyle {
                        color: Some(foreground),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..HighlightStyle::default()
                    },
                )
            })
            .into_iter();
        Some(
            h_flex()
                .id("document-byline")
                .accessibility_id("document.byline")
                .role(Role::Group)
                .aria_label(SharedString::from(text.clone()))
                .mt(rems(BYLINE_GAP))
                .gap_2()
                .min_w_0()
                .text_size(rems(META_SIZE))
                .text_color(muted)
                .when(!avatars.is_empty(), |line| {
                    line.child(
                        h_flex()
                            .flex_shrink_0()
                            .children(avatars)
                            .when(extra > 0, |stack| {
                                stack.child(div().pl_1().child(format!("+{extra}")))
                            }),
                    )
                })
                .when(!text.is_empty(), |line| {
                    line.child(
                        div()
                            .min_w_0()
                            .child(StyledText::new(text).with_highlights(highlights)),
                    )
                }),
        )
    }

    fn render_notice(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let notice = self.document.notice.as_ref()?;
        let text = notice.text.trim();
        if text.is_empty() {
            return None;
        }
        let (_, ink, mark) = tone_colors(notice.tone, cx);
        let color = match notice.tone {
            Tone::Critical | Tone::Accent => ink,
            Tone::Neutral | Tone::Positive | Tone::Warning => cx.theme().foreground,
        };
        Some(
            h_flex()
                .id("document-notice")
                .accessibility_id("document.notice")
                .role(Role::Status)
                .aria_label(SharedString::from(text.to_owned()))
                .mt_2()
                .items_start()
                .gap_2()
                .min_w_0()
                .text_size(rems(META_SIZE))
                .text_color(color)
                .child(div().mt(rems(NOTICE_DOT_TOP)).child(dot(mark)))
                .child(div().min_w_0().child(SharedString::from(text.to_owned()))),
        )
    }

    /// A label over a value, with a rule before it unless it opens the strip.
    fn unit(first: bool, label: &SharedString, value: AnyElement, cx: &App) -> Div {
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .min_w_0()
            .max_w_full()
            .map(|unit| {
                if first {
                    unit.pr(rems(UNIT_PAD))
                } else {
                    unit.px(rems(UNIT_PAD))
                        .border_l_1()
                        .border_color(theme.border)
                }
            })
            .child(
                div()
                    .text_size(rems(LABEL_SIZE))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(label.clone()),
            )
            .child(
                h_flex()
                    .min_h(rems(VALUE_HEIGHT))
                    .gap_1p5()
                    .flex_wrap()
                    .text_size(rems(META_SIZE))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(value),
            )
    }

    fn render_value(&self, property: &Property, cx: &mut Context<Self>) -> AnyElement {
        match &property.value {
            PropertyValue::Text(text) => div()
                .min_w_0()
                .child(SharedString::from(text.trim().to_owned()))
                .into_any_element(),
            PropertyValue::Status { text, tone } => {
                let (fill, ink, mark) = tone_colors(*tone, cx);
                Tag::custom(fill, ink, fill)
                    .rounded_full()
                    .gap_1p5()
                    .py_0()
                    .h(rems(VALUE_HEIGHT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(dot(mark))
                    .child(text.trim().to_owned())
                    .into_any_element()
            }
            PropertyValue::People(people) => h_flex()
                .flex_wrap()
                .gap_1()
                .children(
                    people
                        .iter()
                        .filter(|person| !person.name.trim().is_empty())
                        .map(|person| {
                            let key = person.key.clone();
                            Button::new(SharedString::from(format!(
                                "document-person-{}-{}",
                                property.key, person.key
                            )))
                            .ghost()
                            .xsmall()
                            .accessibility_id(SharedString::from(format!(
                                "document.property.{}.{}",
                                property.key, person.key
                            )))
                            .accessibility_label(person.name.clone())
                            .pl_0p5()
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(avatar(person, AVATAR, cx))
                                    .child(person.name.clone()),
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    cx.emit(DocumentPageEvent::PersonSelected(key.clone()));
                                },
                            ))
                        }),
                )
                .into_any_element(),
        }
    }

    fn render_properties(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let present: Vec<&Property> = shown_properties(&self.document.properties).collect();
        let progress = self
            .document
            .progress
            .as_ref()
            .filter(|progress| progress.total > 0);
        if present.is_empty() && progress.is_none() {
            return None;
        }
        let (shown, hidden) = folded(present.len(), self.expanded);
        let foldable = present.len() > PROPERTY_FOLD;
        let mut units: Vec<AnyElement> = Vec::new();
        for property in present.iter().take(shown) {
            let value = self.render_value(property, cx);
            units.push(
                Self::unit(units.is_empty(), &property.label, value, cx)
                    .id(SharedString::from(format!(
                        "document-property-{}",
                        property.key
                    )))
                    .accessibility_id(SharedString::from(format!(
                        "document.property.{}",
                        property.key
                    )))
                    .role(Role::Group)
                    .aria_label(property.label.clone())
                    .aria_value(value_text(&property.value))
                    .into_any_element(),
            );
        }
        if let Some(progress) = progress {
            let text = progress_text(progress);
            let value = h_flex()
                .gap_2()
                .child(
                    Progress::new("document-progress-bar")
                        .xsmall()
                        .w(rems(PROGRESS_WIDTH))
                        .value(progress_percent(progress))
                        .accessibility_label(SharedString::from(format!(
                            "{} {} of {}",
                            progress.label,
                            progress.done.min(progress.total),
                            progress.total
                        ))),
                )
                .child(div().text_color(cx.theme().foreground).child(text.clone()))
                .into_any_element();
            units.push(
                Self::unit(units.is_empty(), &progress.label, value, cx)
                    .id("document-progress")
                    .accessibility_id("document.progress")
                    .role(Role::Group)
                    .aria_label(progress.label.clone())
                    .aria_value(text)
                    .into_any_element(),
            );
        }
        if foldable {
            let expanded = self.expanded;
            let (label, accessible) = toggle_labels(hidden, expanded);
            units.push(
                div()
                    .pl(rems(UNIT_PAD))
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .flex()
                    .items_center()
                    .self_stretch()
                    .child(
                        Button::new("document-properties-toggle")
                            .ghost()
                            .xsmall()
                            .accessibility_id("document.properties.toggle")
                            .accessibility_label(accessible)
                            .aria_expanded(expanded)
                            .label(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.expanded = !expanded;
                                cx.emit(DocumentPageEvent::PropertiesToggled(this.expanded));
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        let theme = cx.theme();
        Some(
            h_flex()
                .id("document-properties")
                .role(Role::Group)
                .w_full()
                .flex_wrap()
                .items_start()
                .gap_y_2()
                .mt(rems(PROPERTIES_GAP))
                .py(rems(PROPERTIES_PAD))
                .border_t_1()
                .border_b_1()
                .border_color(theme.border)
                .children(units),
        )
    }
}

impl Render for DocumentPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.render_title(cx);
        let byline = self.render_byline(cx);
        let notice = self.render_notice(cx);
        let properties = self.render_properties(cx);
        let page = cx.weak_entity();
        let theme = cx.theme();
        let column = v_flex()
            .w_full()
            .max_w(rems(PAGE_WIDTH))
            .pt(rems(PAD_TOP))
            .pb(rems(PAD_BOTTOM))
            .px(rems(self.spacing.padding()))
            .child(title)
            .children(byline)
            .children(notice)
            .children(properties)
            .child(
                div()
                    .id("document-body")
                    .accessibility_id("document.body")
                    .role(Role::Document)
                    .aria_label(self.document.title.clone())
                    .w_full()
                    .mt(rems(BODY_GAP))
                    .text_size(rems(BODY_SIZE))
                    .line_height(relative(BODY_LINE))
                    .text_color(theme.foreground)
                    .child(self.body.clone()),
            );
        div()
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .id("document-scroll")
                    .size_full()
                    .items_center()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(column),
            )
            .vertical_scrollbar(&self.scroll)
            .on_prepaint(move |bounds, _, cx| {
                let spacing = Spacing::for_width(f32::from(bounds.size.width));
                // Fails only once the page is gone, when there is nothing left to lay out.
                page.update(cx, |this, cx| {
                    if this.spacing != spacing {
                        this.spacing = spacing;
                        cx.notify();
                    }
                })
                .ok();
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Byline, COMPACT_BELOW, NARROW_BELOW, PROPERTY_FOLD, Person, Property, PropertyValue,
        Spacing, TaskProgress, Tone, avatar_fill, byline_text, folded, initials, progress_percent,
        progress_text, shown_properties, toggle_labels, value_text,
    };

    #[test]
    fn the_byline_names_the_first_person_and_leaves_out_empty_parts() {
        let byline = Byline {
            people: vec![
                Person::new("mina", "Mina Kato"),
                Person::new("jun", "Jun Ito"),
            ],
            lead: "Edited by".into(),
            when: "2 min ago".into(),
        };
        let (text, name) = byline_text(&byline);
        assert_eq!(text, "Edited by Mina Kato · 2 min ago");
        assert_eq!(&text[name.unwrap()], "Mina Kato");

        let (text, name) = byline_text(&Byline {
            people: Vec::new(),
            lead: " Imported ".into(),
            when: "Dec 3".into(),
        });
        assert_eq!((text.as_str(), name), ("Imported · Dec 3", None));

        let (text, name) = byline_text(&Byline {
            people: vec![Person::agent("agent", "研究エージェント")],
            lead: "".into(),
            when: "".into(),
        });
        assert_eq!(&text[name.unwrap()], "研究エージェント");
    }

    #[test]
    fn a_property_without_a_value_takes_no_space() {
        let properties = [
            Property::new("due", "Due", PropertyValue::Text("  ".into())),
            Property::new("owner", "Owner", PropertyValue::People(Vec::new())),
            Property::new(
                "status",
                "Status",
                PropertyValue::Status {
                    text: "In progress".into(),
                    tone: Tone::Accent,
                },
            ),
            Property::new(
                "editors",
                "Editors",
                PropertyValue::People(vec![Person::new("a", "Ann"), Person::new("b", "")]),
            ),
        ];
        let shown: Vec<_> = shown_properties(&properties)
            .map(|property| property.key.to_string())
            .collect();
        assert_eq!(shown, ["status", "editors"]);
        assert_eq!(value_text(&properties[3].value).as_ref(), "Ann");
    }

    #[test]
    fn properties_past_the_fold_hide_until_expanded() {
        assert_eq!(folded(PROPERTY_FOLD, false), (PROPERTY_FOLD, 0));
        assert_eq!(folded(PROPERTY_FOLD + 2, false), (PROPERTY_FOLD, 2));
        assert_eq!(folded(PROPERTY_FOLD + 2, true), (PROPERTY_FOLD + 2, 0));
        assert_eq!(folded(0, false), (0, 0));
        assert_eq!(toggle_labels(2, false).0.as_ref(), "2 more");
        assert_eq!(toggle_labels(2, true).1.as_ref(), "Show fewer properties");
    }

    #[test]
    fn progress_reads_done_of_total_and_caps_done() {
        let progress = |done, total| TaskProgress {
            label: "Tasks".into(),
            done,
            total,
        };
        assert_eq!(progress_text(&progress(2, 4)).as_ref(), "2/4");
        assert_eq!(progress_text(&progress(5, 4)).as_ref(), "4/4");
        assert_eq!(progress_percent(&progress(3, 4)), 75.);
        assert_eq!(progress_percent(&progress(0, 0)), 0.);
    }

    #[test]
    fn the_padding_steps_down_with_the_width() {
        assert_eq!(Spacing::for_width(520.), Spacing::Wide);
        assert_eq!(Spacing::for_width(NARROW_BELOW), Spacing::Wide);
        assert_eq!(Spacing::for_width(NARROW_BELOW - 1.), Spacing::Narrow);
        assert_eq!(Spacing::for_width(COMPACT_BELOW - 1.), Spacing::Compact);
    }

    #[test]
    fn initials_take_the_first_and_last_words() {
        assert_eq!(initials("Mina Kato"), "MK");
        assert_eq!(initials("  jun  ito  lee "), "JL");
        assert_eq!(initials("Mina"), "M");
        assert_eq!(initials("研究エージェント"), "研");
        assert_eq!(initials("   "), "");
    }

    #[test]
    fn a_key_always_picks_the_same_fill() {
        assert_eq!(avatar_fill("mina", 5), avatar_fill("mina", 5));
        assert!(avatar_fill("mina", 5) < 5);
        assert_eq!(avatar_fill("anyone", 0), 0);
        let picks: std::collections::BTreeSet<_> = ["mina", "jun", "sara", "kai", "ren", "aki"]
            .into_iter()
            .map(|key| avatar_fill(key, 5))
            .collect();
        assert!(picks.len() > 1, "every key picked {picks:?}");
    }
}
