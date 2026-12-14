//! List toolbar: the bar above a list. It names the list, counts its rows, says whether the
//! list is being kept current (live, connecting, retrying, failed with Retry), and holds the
//! filter text and an optional scope select.
//!
//! The bar performs nothing. Typing in the filter emits [`ListToolbarEvent::FilterChanged`],
//! picking a scope emits [`ListToolbarEvent::ScopeChanged`], and the Retry button of a failed
//! watch emits [`ListToolbarEvent::RetryRequested`]; the owner filters, re-lists and re-watches,
//! then reports back with [`ListToolbar::set_counts`] and [`ListToolbar::set_watch`].
//!
//! # Use
//!
//! ```ignore
//! let scope = Scope {
//!     label: "Region".into(),
//!     all: "All regions".into(),
//!     icon: IconName::Globe,
//!     values: vec!["eu-west".into(), "us-east".into()],
//! };
//! // `None` in place of `Some(scope)`: no scope select.
//! let bar = cx.new(|cx| ListToolbar::new("Jobs", Some(scope), window, cx));
//! cx.subscribe(&bar, |this, _, event: &ListToolbarEvent, cx| match event {
//!     ListToolbarEvent::FilterChanged(text) => this.filter(text.clone(), cx),
//!     ListToolbarEvent::ScopeChanged(value) => this.scope(value.clone(), cx),
//!     ListToolbarEvent::RetryRequested => this.rewatch(cx),
//! })
//! .detach();
//! bar.update(cx, |bar, cx| {
//!     bar.set_counts(ListCounts { shown: 1_204, total: 100_000, complete: true }, cx);
//!     bar.set_watch(WatchCondition::Live, cx);
//! });
//! v_flex().size_full().child(bar.clone()).child(table)
//! ```
//!
//! Kit inputs and selects need the window's root to be the Kit's `Root`; `gpui_kit::open_window`
//! sets that up. The scope's icon is a `gpui_kit::assets::IconName`; one outside the Kit's
//! default set needs `gpui_kit::assets::AllAssets` or an `AssetSource` that adds it.
//!
//! # Adapt
//!
//! - The wording: `FILTER_PLACEHOLDER`, `FILTER_LABEL`, `LOADING`, `RETRY`, [`counts_label`]
//!   and [`watch_label`]. What the scope is called comes from the [`Scope`].
//! - [`format_count`]: how a count reads (`100,000`).
//! - [`watch_tone`]: the [`Tone`] of each watch condition.
//! - [`control_widths`] and [`summary_width`]: how the filter and the scope select give way in
//!   a narrow region, and the widths (in rems) they start from and stop at.
//!
//! # Look
//!
//! The title, the counts and the watch read as one line on the left: `Jobs  1,204 of 100,000
//! | ● Live`. The title is a section heading (the body size, semibold); the counts are a caption
//! in tabular figures, so they do not jitter as they change; the watch is a dot and a word, not
//! a badge, quiet while all is well: a failure turns its word the danger colour with Retry
//! beside it. A filter that hides every row reads `None of 100,000`, in words, not as a colour.
//! The filter and the scope select sit on the right, the filter with the muted search icon every
//! search field has; the filter's × clears it. Every size is in rems or a Kit size helper, so
//! the bar follows the theme's text size.
//!
//! In a narrow region (a detail panel open beside the list) the left line is never cut: the
//! filter and the scope select shrink first, down to their minimums; then the select keeps only
//! its icon (its menu stays full width); only then does the filter shrink further. Nothing
//! overlaps: what still does not fit is cut at the bar's right edge. The left line's width is
//! worked out from the average advance of the font in use, measured once and again only when
//! the theme's font or the window's text size changes.
//!
//! # Keys
//!
//! The filter filters as you type; while an input method composes, the filter waits for the
//! composition to be committed. Escape in a filled filter clears it; in an empty one it is left
//! to the host (a panel or a dialog that closes on Escape still does). The scope select opens
//! with Enter or Space and is searchable. The Retry button takes Enter and Space when focused.
//! The counts are a status: a screen reader hears them change.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, IndexPath, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, EventEmitter, Focusable as _, FontFeatures,
    FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TextRun,
    Window, container_query, div, font, px, rems,
};

const FILTER_PLACEHOLDER: &str = "Filter";
const LOADING: &str = "Loading…";
const RETRY: &str = "Retry";
/// The accessible name of the filter, which shows no label of its own.
const FILTER_LABEL: &str = "Filter rows";
/// Height of the bar in rems (its small controls' and its title's line). It changes only with
/// the window's text size: an owner may draw the bar as a cached view of this height across its
/// region, so that a frame which redraws only the list below reuses the bar.
pub const TOOLBAR_HEIGHT: f32 = 1.75;
/// The widths, in rems, the filter and the scope select start from, and the narrowest they
/// shrink to before the select drops its label.
const FILTER_WIDTH: f32 = 17.5;
const SCOPE_WIDTH: f32 = 12.5;
const FILTER_MIN: f32 = 10.;
const SCOPE_MIN: f32 = 8.75;
/// The select as its icon only, and the narrowest the filter ever becomes, in rems.
const SCOPE_ICON_WIDTH: f32 = 2.125;
const FILTER_FLOOR: f32 = 7.;
/// The gap between the bar's parts, in rems.
const CONTROL_GAP: f32 = 0.5;
/// The left line's gaps, in rems: between the title, the counts, the rule and the watch;
/// between the watch's dot and its word; before Retry.
const SUMMARY_GAP: f32 = 0.75;
const WATCH_GAP: f32 = 0.375;
const RETRY_GAP: f32 = 0.5;
/// What the Retry button adds to its label, in rems: its icon, padding, gap and border, with
/// some to spare.
const RETRY_CHROME: f32 = 2.;
/// The longest watch condition shown whole, in rems; a longer failure reason is cut, and shown
/// whole in the tooltip.
const WATCH_MAX_WIDTH: f32 = 20.;
/// Diameter of the watch's dot, in rems.
const WATCH_DOT: f32 = 0.375;
/// The rule between the counts and the watch: a hairline, this many rems high.
const RULE_WIDTH: f32 = 1.;
const RULE_HEIGHT: f32 = 0.875;
/// The text sizes, in rems, of the Kit helpers the bar draws its text with: the title
/// (`text_base`, a section heading) and the counts and the watch (`text_xs`).
const TITLE_SIZE: f32 = 1.;
const CAPTION_SIZE: f32 = 0.75;
/// The text whose average advance sizes the left line: mixed case and digits, on average wider
/// than the words and counts the bar shows, so the estimate has room to spare.
const ADVANCE_SAMPLE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// How many rows the list shows and has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListCounts {
    /// Rows that pass the filter.
    pub shown: usize,
    /// Rows of the list.
    pub total: usize,
    /// `false` while the list is still arriving.
    pub complete: bool,
}

/// The state of the watch that keeps the list current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchCondition {
    Connecting,
    Live,
    Retrying { attempt: u32, reason: SharedString },
    Failed { reason: SharedString },
}

/// The scope select: one value narrows the list, or none does.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    /// What the scope is, e.g. `Region`: the select's accessible name and search placeholder,
    /// and its tooltip while it shows only its icon.
    pub label: SharedString,
    /// The first entry, which sets no scope, e.g. `All regions`.
    pub all: SharedString,
    /// What the select keeps when the bar is too narrow for its label.
    pub icon: IconName,
    /// The values the scope can take, in menu order.
    pub values: Vec<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListToolbarEvent {
    /// The filter text, after every edit.
    FilterChanged(SharedString),
    /// The scope value picked; `None` is no scope.
    ScopeChanged(Option<SharedString>),
    /// Retry was pressed on a failed watch.
    RetryRequested,
}

/// `100000` → `100,000`.
pub fn format_count(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `Loading…` while the list arrives, `1,204 of 100,000` when the filter hides rows,
/// `None of 100,000` when it hides them all, `100,000` otherwise.
pub fn counts_label(counts: ListCounts) -> SharedString {
    if !counts.complete {
        LOADING.into()
    } else if counts.shown == counts.total {
        format_count(counts.total).into()
    } else if counts.shown == 0 {
        format!("None of {}", format_count(counts.total)).into()
    } else {
        format!(
            "{} of {}",
            format_count(counts.shown),
            format_count(counts.total)
        )
        .into()
    }
}

/// What the watch condition reads: `Live`, `Connecting`, `Reconnecting (attempt 2)`,
/// `Failed: <reason>`.
pub fn watch_label(watch: &WatchCondition) -> SharedString {
    match watch {
        WatchCondition::Connecting => "Connecting".into(),
        WatchCondition::Live => "Live".into(),
        WatchCondition::Retrying { attempt, .. } => {
            format!("Reconnecting (attempt {attempt})").into()
        }
        WatchCondition::Failed { reason } => format!("Failed: {reason}").into(),
    }
}

/// How a condition reads: a dot of its colour and the word. The word keeps the text colour,
/// except `Critical` (the danger colour) and `Muted` (the muted text colour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Positive,
    Warning,
    Critical,
    Muted,
}

/// The tone of each watch condition: not watching yet is muted, live is positive, reconnecting
/// is a warning (the list shown may be behind), and a failure is critical (the list shown is
/// stale until Retry).
pub fn watch_tone(watch: &WatchCondition) -> Tone {
    match watch {
        WatchCondition::Connecting => Tone::Muted,
        WatchCondition::Live => Tone::Positive,
        WatchCondition::Retrying { .. } => Tone::Warning,
        WatchCondition::Failed { .. } => Tone::Critical,
    }
}

/// The colour of a tone's dot.
fn dot_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Neutral => theme.foreground,
        Tone::Positive => theme.success,
        Tone::Warning => theme.warning,
        Tone::Critical => theme.danger,
        Tone::Muted => theme.muted_foreground,
    }
}

/// The colour of a tone's word.
fn text_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Critical => theme.danger,
        Tone::Muted => theme.muted_foreground,
        Tone::Neutral | Tone::Positive | Tone::Warning => theme.foreground,
    }
}

/// The room text takes in the font in use, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    /// The average advance of a character of the title (`text_base`, semibold).
    pub title: f32,
    /// The average advance of a character of the counts and the watch (`text_xs`).
    pub caption: f32,
    /// The window's rem size: what the bar's sizes in rems are multiplied by.
    pub rem: f32,
}

/// How the scope select is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScopeWidth {
    /// No scope select.
    None,
    /// The select with its label, this many logical pixels wide.
    Label(f32),
    /// The select as its icon only; its menu keeps its full width.
    Icon,
}

/// The widths of the controls on the right of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlWidths {
    /// Logical pixels.
    pub filter: f32,
    pub scope: ScopeWidth,
}

/// A generous estimate of the left line in logical pixels: the title, the counts and the watch
/// (with Retry when it failed), as drawn, gaps included. A failure's reason counts up to
/// `WATCH_MAX_WIDTH`.
pub fn summary_width(
    title: &str,
    counts: &str,
    watch: &str,
    failed: bool,
    metrics: TextMetrics,
) -> f32 {
    let chars = |text: &str| text.chars().count() as f32;
    let rem = metrics.rem;
    let watch = (chars(watch) * metrics.caption).min(WATCH_MAX_WIDTH * rem);
    let retry = if failed {
        (RETRY_GAP + RETRY_CHROME) * rem + chars(RETRY) * metrics.caption
    } else {
        0.
    };
    chars(title) * metrics.title
        + chars(counts) * metrics.caption
        + RULE_WIDTH
        + (3. * SUMMARY_GAP + WATCH_DOT + WATCH_GAP) * rem
        + watch
        + retry
}

/// How the filter and the scope select (`scoped`) share a bar `width` wide whose left line takes
/// `summary` (logical pixels; `rem` per rem): both at their full widths when they fit; else both
/// shrink, in proportion to what they can give, down to their minimums; else the select keeps
/// only its icon and the filter takes the rest, never narrower than its floor. The left line
/// never gives way.
pub fn control_widths(width: f32, summary: f32, scoped: bool, rem: f32) -> ControlWidths {
    let (filter_width, scope_width) = (FILTER_WIDTH * rem, SCOPE_WIDTH * rem);
    let (filter_min, scope_min) = (FILTER_MIN * rem, SCOPE_MIN * rem);
    let (floor, gap) = (FILTER_FLOOR * rem, CONTROL_GAP * rem);
    // Gaps: the summary, a spacer, the filter (and the select).
    let room = (width - summary - 2. * gap).floor();
    if !scoped {
        return ControlWidths {
            filter: room.clamp(floor, filter_width),
            scope: ScopeWidth::None,
        };
    }
    let room = room - gap;
    if room >= filter_width + scope_width {
        return ControlWidths {
            filter: filter_width,
            scope: ScopeWidth::Label(scope_width),
        };
    }
    if room >= filter_min + scope_min {
        let (filter_slack, scope_slack) = (filter_width - filter_min, scope_width - scope_min);
        let extra = room - filter_min - scope_min;
        let filter = filter_min + (extra * filter_slack / (filter_slack + scope_slack)).floor();
        return ControlWidths {
            filter,
            scope: ScopeWidth::Label(room - filter),
        };
    }
    ControlWidths {
        filter: (room - SCOPE_ICON_WIDTH * rem).clamp(floor, filter_min),
        scope: ScopeWidth::Icon,
    }
}

/// One entry of the scope select: a value, or none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeItem {
    title: SharedString,
    value: Option<SharedString>,
}

impl SelectItem for ScopeItem {
    type Value = Option<SharedString>;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

/// `all`, then the values in the given order. The current value stays listed when it is no
/// longer among them, so the select still names what the list shows.
pub fn scope_items(
    all: &SharedString,
    values: &[SharedString],
    current: Option<&SharedString>,
) -> Vec<ScopeItem> {
    let all = ScopeItem {
        title: all.clone(),
        value: None,
    };
    let missing = current.filter(|current| !values.contains(current));
    std::iter::once(all)
        .chain(values.iter().chain(missing).map(|value| ScopeItem {
            title: value.clone(),
            value: Some(value.clone()),
        }))
        .collect()
}

/// The position of `value` among `items`.
fn scope_position(items: &[ScopeItem], value: Option<&SharedString>) -> Option<IndexPath> {
    items
        .iter()
        .position(|item| item.value.as_ref() == value)
        .map(IndexPath::new)
}

/// The average advance of `ADVANCE_SAMPLE` in the theme's font at `size` rems and `weight`.
fn advance(window: &Window, cx: &App, weight: FontWeight, size: f32) -> f32 {
    let mut sample = font(cx.theme().font_family.clone());
    sample.weight = weight;
    let run = TextRun {
        len: ADVANCE_SAMPLE.len(),
        font: sample,
        color: cx.theme().foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = rems(size).to_pixels(window.rem_size());
    let line = window
        .text_system()
        .layout_line(ADVANCE_SAMPLE, size, &[run], None);
    f32::from(line.width) / ADVANCE_SAMPLE.chars().count() as f32
}

/// The bar's [`TextMetrics`] and the font and rem size they were measured for: two lines of
/// sample text laid out when the theme's font or the window's text size changes, read in O(1)
/// on every other frame.
#[derive(Default)]
struct Advances {
    measured: Option<(SharedString, Pixels, TextMetrics)>,
}

impl Advances {
    fn metrics(&mut self, window: &Window, cx: &App) -> TextMetrics {
        let family = &cx.theme().font_family;
        let rem = window.rem_size();
        let held = self
            .measured
            .as_ref()
            .filter(|(measured, size, _)| measured == family && *size == rem)
            .map(|(_, _, metrics)| *metrics);
        if let Some(metrics) = held {
            return metrics;
        }
        let metrics = TextMetrics {
            title: advance(window, cx, FontWeight::SEMIBOLD, TITLE_SIZE),
            caption: advance(window, cx, FontWeight::NORMAL, CAPTION_SIZE),
            rem: f32::from(rem),
        };
        self.measured = Some((family.clone(), rem, metrics));
        metrics
    }
}

type ScopeSelect = SelectState<SearchableVec<ScopeItem>>;

pub struct ListToolbar {
    title: SharedString,
    filter: Entity<InputState>,
    filter_text: SharedString,
    /// `None` without a scope select.
    scope_select: Option<Entity<ScopeSelect>>,
    scope: Option<Scope>,
    /// The scope value picked; `None` is no scope.
    current: Option<SharedString>,
    counts: ListCounts,
    watch: WatchCondition,
    advances: Advances,
    /// Tabular figures for the counts.
    tabular: FontFeatures,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ListToolbarEvent> for ListToolbar {}

impl ListToolbar {
    /// `scope`: the scope select, or `None` for none. The bar starts with no scope, an empty
    /// filter, the list arriving and the watch connecting.
    pub fn new(
        title: impl Into<SharedString>,
        scope: Option<Scope>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Not the Kit's `clean_on_escape`: it keeps Escape even in an empty filter, where the
        // host should have it.
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(FILTER_PLACEHOLDER));
        let mut subscriptions = vec![cx.subscribe(&filter, Self::on_filter_event)];
        let scope_select = scope.as_ref().map(|scope| {
            let items = scope_items(&scope.all, &scope.values, None);
            let select = cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(items),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
                .searchable(true)
            });
            subscriptions.push(cx.subscribe(&select, Self::on_scope_event));
            select
        });
        Self {
            title: title.into(),
            filter,
            filter_text: SharedString::default(),
            scope_select,
            scope,
            current: None,
            counts: ListCounts {
                shown: 0,
                total: 0,
                complete: false,
            },
            watch: WatchCondition::Connecting,
            advances: Advances::default(),
            tabular: FontFeatures(Arc::new(vec![("tnum".into(), 1)])),
            _subscriptions: subscriptions,
        }
    }

    /// The row counts; redraws the bar only when they changed (every snapshot reports them).
    pub fn set_counts(&mut self, counts: ListCounts, cx: &mut Context<Self>) {
        if self.counts != counts {
            self.counts = counts;
            cx.notify();
        }
    }

    /// The watch's condition; redraws the bar only when it changed.
    pub fn set_watch(&mut self, watch: WatchCondition, cx: &mut Context<Self>) {
        if self.watch != watch {
            self.watch = watch;
            cx.notify();
        }
    }

    /// Put text in the filter (a restored view) without an event.
    pub fn set_filter(
        &mut self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.filter_text = text.into();
        let text = self.filter_text.clone();
        self.filter
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    /// Show this scope value (a restored view) without an event; `None` is no scope. Does
    /// nothing without a scope select.
    pub fn set_scope(
        &mut self,
        value: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.current = value;
        self.sync_scope_select(window, cx);
        cx.notify();
    }

    /// The values the scope can take, e.g. after one was added. Does nothing without a scope
    /// select.
    pub fn set_scope_values(
        &mut self,
        values: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(scope) = &mut self.scope {
            scope.values = values;
        }
        self.sync_scope_select(window, cx);
        cx.notify();
    }

    fn sync_scope_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(select), Some(scope)) = (&self.scope_select, &self.scope) else {
            return;
        };
        let items = scope_items(&scope.all, &scope.values, self.current.as_ref());
        let position = scope_position(&items, self.current.as_ref());
        select.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(items), window, cx);
            select.set_selected_index(position, window, cx);
        });
    }

    fn on_filter_event(
        &mut self,
        input: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let text = input.read(cx).value();
        if text != self.filter_text {
            self.filter_text = text.clone();
            cx.emit(ListToolbarEvent::FilterChanged(text));
        }
    }

    /// Escape in a filled filter clears it and reports the empty filter. Anywhere else (an
    /// empty filter, the scope select's search) it goes on to the host.
    fn on_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_text.is_empty() || !self.filter.focus_handle(cx).is_focused(window) {
            cx.propagate();
            return;
        }
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.filter_text = SharedString::default();
        cx.emit(ListToolbarEvent::FilterChanged(SharedString::default()));
        cx.notify();
    }

    fn on_scope_event(
        &mut self,
        _: Entity<ScopeSelect>,
        event: &SelectEvent<SearchableVec<ScopeItem>>,
        cx: &mut Context<Self>,
    ) {
        let SelectEvent::Confirm(value) = event;
        let value = value.clone().flatten();
        if value != self.current {
            self.current = value.clone();
            cx.emit(ListToolbarEvent::ScopeChanged(value));
            cx.notify();
        }
    }

    /// The watch as a quiet line: a dot of its tone and the condition (in the danger colour when
    /// the watch failed, with Retry next to it). The reason of a retry or a failure is in the
    /// tooltip; only a failure's reason longer than `WATCH_MAX_WIDTH` is ever cut.
    fn render_watch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let label = watch_label(&self.watch);
        let tone = watch_tone(&self.watch);
        let detail = match &self.watch {
            WatchCondition::Connecting | WatchCondition::Live => None,
            WatchCondition::Retrying { reason, .. } => Some(reason.clone()),
            WatchCondition::Failed { .. } => Some(label.clone()),
        };
        let failed = matches!(self.watch, WatchCondition::Failed { .. });
        h_flex()
            .flex_none()
            .gap(rems(RETRY_GAP))
            .child(
                h_flex()
                    .id("list-toolbar-watch")
                    .role(Role::Status)
                    .aria_label(label.clone())
                    .flex_none()
                    .gap(rems(WATCH_GAP))
                    .text_xs()
                    .text_color(text_color(tone, cx))
                    .when_some(detail, |watch, detail| {
                        watch.tooltip(move |window, cx| {
                            Tooltip::new(detail.clone()).build(window, cx)
                        })
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(rems(WATCH_DOT))
                            .rounded_full()
                            .bg(dot_color(tone, cx)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(rems(WATCH_MAX_WIDTH))
                            .truncate()
                            .child(label),
                    ),
            )
            .when(failed, |bar| {
                bar.child(
                    Button::new("list-toolbar-retry")
                        .xsmall()
                        .outline()
                        .icon(IconName::RefreshCw)
                        .label(RETRY)
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(ListToolbarEvent::RetryRequested);
                        })),
                )
            })
    }

    /// What the list is, how many rows and whether it is live: never cut, never shrunk.
    fn render_summary(&self, cx: &mut Context<Self>) -> Div {
        let counts = counts_label(self.counts);
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        h_flex()
            .flex_none()
            .gap(rems(SUMMARY_GAP))
            .child(
                div()
                    .id("list-toolbar-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(self.title.clone())
                    .flex_none()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .id("list-toolbar-counts")
                    .role(Role::Status)
                    .aria_label(counts.clone())
                    .flex_none()
                    .text_xs()
                    .font_features(self.tabular.clone())
                    .text_color(muted)
                    .child(counts),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(RULE_WIDTH))
                    .h(rems(RULE_HEIGHT))
                    .bg(border),
            )
            .child(self.render_watch(cx))
    }

    /// The scope select, `width` wide or as its icon only.
    fn render_scope(
        select: &Entity<ScopeSelect>,
        scope: &Scope,
        value: SharedString,
        width: ScopeWidth,
        rem: f32,
    ) -> impl IntoElement {
        let icon = width == ScopeWidth::Icon;
        let width = match width {
            ScopeWidth::Label(width) => width,
            ScopeWidth::Icon | ScopeWidth::None => SCOPE_ICON_WIDTH * rem,
        };
        // The icon-only select names what it shows in its tooltip.
        let tooltip: SharedString = format!("{}: {value}", scope.label).into();
        div()
            .id("list-toolbar-scope")
            .w(px(width))
            .flex_none()
            .when(icon, |slot| {
                slot.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
            .child(
                Select::new(select)
                    .small()
                    .menu_width(px(SCOPE_WIDTH * rem))
                    .accessibility_label(scope.label.clone())
                    .search_placeholder(scope.label.clone())
                    .when(icon, |select| select.icon(scope.icon)),
            )
    }
}

impl Render for ListToolbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let metrics = self.advances.metrics(window, cx);
        let summary = self.render_summary(cx);
        let needed = summary_width(
            &self.title,
            &counts_label(self.counts),
            &watch_label(&self.watch),
            matches!(self.watch, WatchCondition::Failed { .. }),
            metrics,
        );
        let filter = self.filter.clone();
        let scope = self.scope_select.clone().zip(self.scope.clone());
        let value = self
            .current
            .clone()
            .or_else(|| self.scope.as_ref().map(|scope| scope.all.clone()))
            .unwrap_or_default();
        let rem = metrics.rem;
        let muted = cx.theme().muted_foreground;
        // The summary on the left; what narrows the list on the right, sized to what is left.
        div()
            .id("list-toolbar")
            .role(Role::Toolbar)
            .aria_label(self.title.clone())
            // The filter lets an Escape it does not use bubble up to here.
            .on_action(cx.listener(Self::on_escape))
            .w_full()
            .h(rems(TOOLBAR_HEIGHT))
            .child(container_query(move |size, _, _| {
                let widths = control_widths(f32::from(size.width), needed, scope.is_some(), rem);
                h_flex()
                    .size_full()
                    .overflow_hidden()
                    .gap(rems(CONTROL_GAP))
                    .child(summary)
                    .child(div().flex_1())
                    .child(
                        div().w(px(widths.filter)).min_w(rems(FILTER_FLOOR)).child(
                            Input::new(&filter)
                                .small()
                                .cleanable(true)
                                .aria_label(FILTER_LABEL)
                                .accessibility_id("list-toolbar.filter")
                                .prefix(Icon::new(IconName::Search).small().text_color(muted)),
                        ),
                    )
                    .when_some(scope, |bar, (select, scope)| {
                        bar.child(Self::render_scope(
                            &select,
                            &scope,
                            value,
                            widths.scope,
                            rem,
                        ))
                    })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ControlWidths, ListCounts, ScopeWidth, TextMetrics, Tone, WatchCondition, control_widths,
        counts_label, format_count, scope_items, scope_position, summary_width, watch_label,
        watch_tone,
    };
    use gpui_kit::SharedString;
    use gpui_kit::component::IndexPath;

    /// A 16 px rem, a semibold title character of 11.5 px and a caption character of 8.5 px.
    const METRICS: TextMetrics = TextMetrics {
        title: 11.5,
        caption: 8.5,
        rem: 16.,
    };

    fn names(items: &[super::ScopeItem]) -> Vec<&str> {
        items.iter().map(|item| item.title.as_ref()).collect()
    }

    #[test]
    fn counts_group_thousands() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1,000");
        assert_eq!(format_count(1_204), "1,204");
        assert_eq!(format_count(100_000), "100,000");
        assert_eq!(format_count(12_345_678), "12,345,678");
    }

    #[test]
    fn counts_read_loading_filtered_or_whole() {
        let counts = |shown, total, complete| ListCounts {
            shown,
            total,
            complete,
        };
        assert_eq!(counts_label(counts(0, 0, false)), "Loading…");
        assert_eq!(counts_label(counts(30, 30, false)), "Loading…");
        assert_eq!(
            counts_label(counts(1_204, 100_000, true)),
            "1,204 of 100,000"
        );
        assert_eq!(counts_label(counts(100_000, 100_000, true)), "100,000");
        assert_eq!(counts_label(counts(0, 0, true)), "0");
        // A filter that hides every row says so in words.
        assert_eq!(counts_label(counts(0, 1_204, true)), "None of 1,204");
        assert_eq!(counts_label(counts(0, 1_204, false)), "Loading…");
    }

    #[test]
    fn the_left_line_is_estimated_whole_and_a_long_failure_counts_up_to_its_cap() {
        // 4 title characters, 2 + 4 caption ones, the rule, three gaps, the dot and its gap.
        assert_eq!(summary_width("Jobs", "32", "Live", false, METRICS), 146.);
        let long = "Failed: ".to_owned() + &"x".repeat(200);
        // The watch at its 20 rem cap, then Retry: its gap, its chrome and five characters.
        assert_eq!(
            summary_width("Jobs", "32", &long, true, METRICS),
            146. - 34. + 320. + 8. + 32. + 42.5
        );
    }

    #[test]
    fn the_left_line_follows_the_font_and_the_text_size() {
        let wide = TextMetrics {
            title: 13.,
            caption: 9.5,
            ..METRICS
        };
        // Wider characters: 4 × 1.5 more for the title, 6 × 1 more for the captions.
        assert_eq!(summary_width("Jobs", "32", "Live", false, wide), 158.);
        // A 14 px rem with its smaller advances: the gaps and the dot shrink with it.
        let dense = TextMetrics {
            title: 10.,
            caption: 7.,
            rem: 14.,
        };
        assert_eq!(
            summary_width("Jobs", "32", "Live", false, dense),
            40. + 42. + 1. + 3. * 14.
        );
    }

    #[test]
    fn the_controls_shrink_to_their_minimums_then_the_select_keeps_its_icon() {
        let widths = |filter, scope| ControlWidths { filter, scope };
        // Room enough (a 660 px region beside a detail panel): both whole.
        assert_eq!(
            control_widths(660., 150., true, 16.),
            widths(280., ScopeWidth::Label(200.))
        );
        // 426 px of room: 126 above the minimums, shared 120:60.
        assert_eq!(
            control_widths(600., 150., true, 16.),
            widths(244., ScopeWidth::Label(182.))
        );
        // Less than the minimums: the select keeps its icon, the filter its minimum.
        assert_eq!(
            control_widths(450., 150., true, 16.),
            widths(160., ScopeWidth::Icon)
        );
        assert_eq!(
            control_widths(350., 150., true, 16.),
            widths(142., ScopeWidth::Icon)
        );
        // The filter never goes below its floor; the bar cuts what is left at its edge.
        assert_eq!(
            control_widths(300., 150., true, 16.),
            widths(112., ScopeWidth::Icon)
        );
    }

    #[test]
    fn the_controls_scale_with_the_text_size() {
        // A 14 px rem: every width is seven eighths of its 16 px value.
        assert_eq!(
            control_widths(577.5, 131.25, true, 14.),
            ControlWidths {
                filter: 245.,
                scope: ScopeWidth::Label(175.)
            }
        );
        assert_eq!(control_widths(300., 200., false, 14.).filter, 98.);
    }

    #[test]
    fn a_bar_without_a_scope_gives_the_filter_what_is_left() {
        let filter = |width| control_widths(width, 200., false, 16.);
        assert_eq!(filter(1000.).filter, 280.);
        assert_eq!(filter(400.).filter, 184.);
        assert_eq!(filter(300.).filter, 112.);
        assert_eq!(filter(300.).scope, ScopeWidth::None);
    }

    #[test]
    fn labelled_controls_always_fit_beside_the_left_line() {
        for rem in [14., 16.] {
            for width in (300..1400).step_by(7) {
                let width = width as f32;
                let ControlWidths { filter, scope } = control_widths(width, 180., true, rem);
                if let ScopeWidth::Label(scope) = scope {
                    let gaps = 3. * super::CONTROL_GAP * rem;
                    assert!(180. + filter + scope + gaps <= width, "{width} at {rem}");
                }
            }
        }
    }

    #[test]
    fn only_a_failed_watch_is_critical() {
        let reason = SharedString::from("connection reset");
        let retrying = WatchCondition::Retrying {
            attempt: 1,
            reason: reason.clone(),
        };
        assert_eq!(watch_tone(&WatchCondition::Connecting), Tone::Muted);
        assert_eq!(watch_tone(&WatchCondition::Live), Tone::Positive);
        assert_eq!(watch_tone(&retrying), Tone::Warning);
        let failed = WatchCondition::Failed { reason };
        assert_eq!(watch_tone(&failed), Tone::Critical);
    }

    #[test]
    fn watch_conditions_read_as_written() {
        assert_eq!(watch_label(&WatchCondition::Live), "Live");
        assert_eq!(watch_label(&WatchCondition::Connecting), "Connecting");
        let retrying = WatchCondition::Retrying {
            attempt: 2,
            reason: "connection reset".into(),
        };
        assert_eq!(watch_label(&retrying), "Reconnecting (attempt 2)");
        let failed = WatchCondition::Failed {
            reason: "403 Forbidden".into(),
        };
        assert_eq!(watch_label(&failed), "Failed: 403 Forbidden");
    }

    #[test]
    fn the_scope_lists_no_scope_first_and_keeps_a_vanished_current_value() {
        let all = SharedString::from("All regions");
        let values: Vec<SharedString> = vec!["eu-west".into(), "us-east".into()];
        let items = scope_items(&all, &values, None);
        assert_eq!(names(&items), ["All regions", "eu-west", "us-east"]);
        assert_eq!(scope_position(&items, None), Some(IndexPath::new(0)));
        let current = SharedString::from("us-east");
        assert_eq!(
            scope_position(&items, Some(&current)),
            Some(IndexPath::new(2))
        );

        let gone = SharedString::from("ap-south");
        let items = scope_items(&all, &values, Some(&gone));
        assert_eq!(
            names(&items),
            ["All regions", "eu-west", "us-east", "ap-south"]
        );
        assert_eq!(scope_position(&items, Some(&gone)), Some(IndexPath::new(3)));
        assert_eq!(scope_items(&all, &[], None).len(), 1);
    }
}
