//! Log view: the lines of a log the application owns and replaces as they arrive, drawn only
//! where they are in view, under a slim bar with a title, an optional source select, the line
//! count, the switches Follow and Time, an optional Previous switch, Copy and Find. Lines are one
//! height and never wrap; colour sequences (ANSI SGR) in a line show as theme colours.
//!
//! The view never holds lines. It reads them through a [`LogSource`] the application implements
//! over its own snapshot and hands over again whenever lines arrive ([`LogView::set_source`]),
//! saying how many lines left the front of its buffer since the last source. A frame reads only
//! the lines in view (GPUI's `uniform_list`), so it costs the same at a hundred lines and at a
//! hundred thousand; replacing the source reads none.
//!
//! While following, a new source keeps the view at the end. Scrolling up stops following and
//! shows a `Jump to latest` button over the bottom edge; pressing it, End, or the bar's Follow
//! switch follows again. Not following, a new source keeps the lines in view where they are,
//! even when lines left the front. The selection and the marks keep their lines too.
//!
//! The view does not search. The application matches over its whole buffer (off the UI thread),
//! counting characters in [`strip_escapes`] of each line, and hands the matches over as marks
//! ([`LogView::set_marks`]); [`LogView::reveal`] scrolls to the one its find bar is on.
//!
//! # Use
//!
//! ```ignore
//! let bar = LogBar {
//!     title: "web-7d9c5b logs".into(),
//!     sources: vec!["web".into(), "sidecar".into()],
//!     source: 0,
//!     follow: true,
//!     time: true,
//!     previous: Some(false),
//! };
//! let log = cx.new(|cx| LogView::new(bar, window, cx));
//! cx.subscribe(&log, |this, _, event: &LogViewEvent, cx| match event {
//!     LogViewEvent::FollowChanged(on) => this.follow = *on,
//!     LogViewEvent::TimeChanged(on) => this.time = *on,
//!     LogViewEvent::SourceChanged(ix) => this.open_container(*ix, cx),
//!     LogViewEvent::PreviousChanged(on) => this.reopen(*on, cx),
//!     LogViewEvent::FindRequested => this.open_find(cx),
//!     LogViewEvent::Copied { lines } => this.say(format!("Copied {lines} lines"), cx),
//! })
//! .detach();
//! // Lines arrived (at most once a frame): the new snapshot, and how many lines the buffer
//! // dropped from its front since the last one. O(1) whatever the line count.
//! log.update(cx, |log, cx| log.set_source(Rc::new(snapshot), dropped, cx));
//! // The stream ended or broke; its lines stay.
//! log.update(cx, |log, cx| log.set_notice(Some(LogNotice { tone: Tone::Warning, text }), cx));
//!
//! impl LogSource for Snapshot {
//!     fn len(&self) -> usize { self.lines.len() }
//!     fn line(&self, index: usize) -> LogLine { self.lines[index].clone() }
//! }
//! ```
//!
//! Mount it in a sized region under the Kit's `Root` (`gpui_kit::open_window` sets that up); it
//! fills that region. For another log altogether (another container), pass the old source's
//! length as `dropped`: nothing of it stays. An empty source shows the bar alone: show the
//! application's own state (opening, failed, not allowed) in its place.
//!
//! With `find-bar`: render the bar above the view on [`LogViewEvent::FindRequested`], give it
//! the text to search, turn its matches into [`LogMark`]s for [`LogView::set_marks`], call
//! [`LogView::reveal`] with the current one's line, and [`LogView::focus`] when it closes.
//!
//! # Adapt
//!
//! - [`LogBar`]: which parts of the bar show. The view applies a person's change to its bar at
//!   once and reports it; [`LogView::set_bar`] replaces the bar whole.
//! - [`ansi_palette`]: the theme colour of each of the sixteen ANSI colours. The eight base
//!   colours are the theme's `red`, `green`, … in both modes; bright ones are the `*_light`
//!   tokens in a dark theme and the base tokens in a light one (a light theme's `*_light` is a
//!   pale tint that does not read on its surface). Black, white and bright white are the text
//!   colour, bright black the muted text colour.
//! - [`parse_sgr`]: which escapes count (colour and bold; everything else is dropped);
//!   [`expand_tabs`]: how a tab draws (`TAB_WIDTH`).
//! - `INSET` (the bar's and the lines' horizontal padding), `LINE_HEIGHT`, `BAR_HEIGHT`,
//!   `LIST_END` (the room under the last line, clear of the horizontal scrollbar), the tone
//!   mark, the mark fills, and the wording in the constants; [`lines_caption`], [`find_hint`].
//! - Where things sit: the line count follows the title in tabular figures, so as it grows the
//!   controls on the right do not move. A warning line carries the warning mark; a critical one
//!   the danger mark and a faint danger fill (`CRITICAL_FILL`), so the two differ in more than
//!   hue. Selected lines take the theme's selection fill; focus from the keyboard draws the
//!   theme's ring inside the lines' edges.
//!
//! # Keys
//!
//! Click a line to select it, Shift-click to select up to it. With the lines focused (a click,
//! or Tab): Ctrl-C or Cmd-C copies the selected lines, every line when none is selected, with
//! their times when Time is on; Ctrl-F or Cmd-F asks for the find bar; Escape clears the
//! selection; Up and Down scroll a line, Page Up and Page Down a page, Home goes to the first
//! line, End follows. The bar's switches, select and buttons are Kit controls: Tab reaches
//! them, Space or Enter presses them.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::alert::{Alert, AlertVariant};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, IconName, IndexPath, Sizable as _, Theme, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, ClipboardItem, Context, Div, Entity,
    EventEmitter, FocusHandle, FontFeatures, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, ListHorizontalSizingBehavior,
    MouseButton, MouseDownEvent, OperatingSystem, ParentElement as _, Pixels, Point, Render, Role,
    ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    StyledText, Subscription, UniformListDecoration, UniformListScrollHandle, WeakEntity, Window,
    div, point, px, rems, uniform_list,
};

/// The room between the region's edges and the text of the bar and of the lines, in rems.
pub const INSET: f32 = 0.75;
/// Height of the bar above the lines, in rems (as `code-view`'s).
const BAR_HEIGHT: f32 = 2.25;
/// Height of a line, in rems: the line height of body text.
const LINE_HEIGHT: f32 = 1.5;
/// Size of a line's text, in rems: the body size.
const LINE_TEXT: f32 = 1.;
/// The gap between a line's time and its text, in rems.
const TIME_GAP: f32 = 1.;
/// Width of the mark on a toned line's leading edge, in the inset, in rems.
const TONE_MARK: f32 = 0.1875;
/// Width of the source select, in rems.
const SELECT_WIDTH: f32 = 10.;
/// How far the `Jump to latest` button sits above the bottom edge, in rems.
const JUMP_LIFT: f32 = 0.75;
/// The room under the last line, in rems, so the horizontal scrollbar never covers it.
const LIST_END: f32 = 0.75;
/// A tab advances to the next multiple of this many characters.
const TAB_WIDTH: usize = 4;
/// The fill of a mark and of the current mark: the warning colour at these opacities.
const MARK_FILL: f32 = 0.3;
const CURRENT_FILL: f32 = 0.75;
/// The fill of a critical line, under its mark: the danger colour at this opacity.
const CRITICAL_FILL: f32 = 0.08;
/// A scroll position within this many pixels of the end is at the end.
const END_SLACK: f32 = 0.5;

const FOLLOW: &str = "Follow";
const FOLLOW_TOOLTIP: &str = "Keep the newest line in view";
const TIME: &str = "Time";
const TIME_TOOLTIP: &str = "Show each line's time";
const PREVIOUS: &str = "Previous";
const PREVIOUS_TOOLTIP: &str = "Show the lines of the previous run";
const COPY_SELECTED: &str = "Copy the selected lines";
const COPY_ALL: &str = "Copy every line";
/// The Find button's accessible name; its tooltip adds the key ([`find_hint`]).
const FIND: &str = "Find";
const JUMP: &str = "Jump to latest";
/// The source select's accessible name.
const SOURCE_LABEL: &str = "Source";
/// The noun of [`lines_caption`], for one line and for any other number.
const LINE: &str = "line";
const LINES: &str = "lines";

/// How a line reads: its mark on the leading edge, and the tone of a notice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// No mark; a notice in the info colour.
    #[default]
    Neutral,
    /// The warning colour.
    Warning,
    /// The danger colour.
    Critical,
}

/// One line as the application has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogLine {
    /// The line without its line break; may hold ANSI escape sequences.
    pub text: SharedString,
    /// Already formatted (`12:00:01.204`); empty for none.
    pub time: SharedString,
    pub tone: Tone,
}

/// The lines of one snapshot, read in place. [`LogSource::line`] is called for lines in view
/// only (and on Copy, for the lines copied); [`LogSource::len`] once per source and per frame.
pub trait LogSource {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Line `index`, in `0..len()`, oldest first. Must not scan the lines.
    fn line(&self, index: usize) -> LogLine;
}

/// What the bar shows. The application sets it; the view applies a person's change at once and
/// reports it ([`LogViewEvent`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogBar {
    pub title: SharedString,
    /// The names in the source select (containers), unique; empty: no select.
    pub sources: Vec<SharedString>,
    /// The position in `sources` shown.
    pub source: usize,
    /// Whether the view keeps the newest line in view.
    pub follow: bool,
    /// Whether each line's time shows before its text.
    pub time: bool,
    /// The Previous switch and its state; `None`: no switch.
    pub previous: Option<bool>,
}

/// A line over the lines: the log ended or broke while its lines stay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogNotice {
    pub tone: Tone,
    /// One sentence.
    pub text: SharedString,
}

/// A span the application found: line `line` of the source given when the marks were set,
/// characters `start..end` of [`strip_escapes`] of its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogMark {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogViewEvent {
    /// Following started (Jump to latest, End, the Follow switch) or stopped (scrolling up,
    /// the Follow switch, [`LogView::reveal`]).
    FollowChanged(bool),
    /// The Time switch.
    TimeChanged(bool),
    /// The source select picked this position of [`LogBar::sources`].
    SourceChanged(usize),
    /// The Previous switch.
    PreviousChanged(bool),
    /// The Find button or Ctrl-F / Cmd-F: show the application's find bar.
    FindRequested,
    /// Copy put this many lines on the clipboard.
    Copied { lines: usize },
}

/// One of the sixteen ANSI colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnsiColor {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
}

impl AnsiColor {
    const ALL: [AnsiColor; 16] = [
        AnsiColor::Black,
        AnsiColor::Red,
        AnsiColor::Green,
        AnsiColor::Yellow,
        AnsiColor::Blue,
        AnsiColor::Magenta,
        AnsiColor::Cyan,
        AnsiColor::White,
        AnsiColor::BrightBlack,
        AnsiColor::BrightRed,
        AnsiColor::BrightGreen,
        AnsiColor::BrightYellow,
        AnsiColor::BrightBlue,
        AnsiColor::BrightMagenta,
        AnsiColor::BrightCyan,
        AnsiColor::BrightWhite,
    ];

    /// The colour of index `index` of the 256-colour palette, when it is one of the first
    /// sixteen.
    pub fn from_index(index: u32) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }
}

/// How a stretch of a line is drawn: a foreground colour (`None`: the text colour) and bold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SgrStyle {
    pub color: Option<AnsiColor>,
    pub bold: bool,
}

/// A styled stretch of [`SgrLine::text`], in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SgrRun {
    pub range: Range<usize>,
    pub style: SgrStyle,
}

/// A line without its escapes, and the stretches of it that are not in the default style:
/// sorted, apart, never empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SgrLine {
    pub text: String,
    pub runs: Vec<SgrRun>,
}

/// Turns a line with ANSI escape sequences into its text and colour runs. SGR sequences
/// (`ESC [ … m`) set the foreground (30–37, 90–97, and 38;5;n for n under 16; other 256-colour
/// and true-colour foregrounds draw in the text colour), bold (1, ended by 22) and reset (0,
/// 39 for the colour); every other attribute is ignored. Every other escape sequence (cursor
/// movement, OSC titles and links, character sets) and every other control character but the
/// tab is dropped. A tab stays one character; [`expand_tabs`] widens it when the line is drawn.
pub fn parse_sgr(line: &str) -> SgrLine {
    let mut out = SgrLine::default();
    let mut style = SgrStyle::default();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => csi(&mut chars, &mut style),
                Some(']' | 'P' | 'X' | '^' | '_') => skip_string(&mut chars),
                Some(' '..='/') => skip_intermediates(&mut chars),
                Some(_) | None => {}
            },
            '\u{9b}' => csi(&mut chars, &mut style),
            '\u{90}' | '\u{98}' | '\u{9d}' | '\u{9e}' | '\u{9f}' => skip_string(&mut chars),
            c if c.is_control() && c != '\t' => {}
            c => push_char(&mut out, c, style),
        }
    }
    out
}

/// The text of a line without its escapes, as Copy puts it on the clipboard: [`parse_sgr`]
/// without its runs, tabs kept. Marks count characters of this.
pub fn strip_escapes(line: &str) -> String {
    parse_sgr(line).text
}

/// The text as drawn: each tab becomes spaces up to the next multiple of `TAB_WIDTH`
/// characters, and `spans` (bytes of `text`) move with it; a span over a tab covers its spaces.
pub fn expand_tabs(text: &str, spans: Vec<Span>) -> (String, Vec<Span>) {
    if !text.contains('\t') {
        return (text.to_owned(), spans);
    }
    // Where each byte offset of `text` that starts a character (and its end) lands in the
    // drawn text.
    let mut moved = vec![0; text.len() + 1];
    let mut drawn = String::with_capacity(text.len() + TAB_WIDTH);
    let mut column = 0;
    for (at, c) in text.char_indices() {
        moved[at] = drawn.len();
        if c == '\t' {
            let spaces = TAB_WIDTH - column % TAB_WIDTH;
            drawn.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            drawn.push(c);
            column += 1;
        }
    }
    moved[text.len()] = drawn.len();
    let spans = spans
        .into_iter()
        .map(|span| Span {
            range: moved[span.range.start]..moved[span.range.end],
            ..span
        })
        .collect();
    (drawn, spans)
}

/// Appends `c` in `style` to the line, extending its last run when the style continues.
fn push_char(line: &mut SgrLine, c: char, style: SgrStyle) {
    let start = line.text.len();
    line.text.push(c);
    let end = line.text.len();
    if style == SgrStyle::default() {
        return;
    }
    match line.runs.last_mut() {
        Some(run) if run.style == style && run.range.end == start => run.range.end = end,
        _ => line.runs.push(SgrRun {
            range: start..end,
            style,
        }),
    }
}

/// Reads a control sequence after its introducer and applies it when it is SGR.
fn csi(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, style: &mut SgrStyle) {
    let mut params = String::new();
    let mut intermediates = false;
    for c in chars.by_ref() {
        match c {
            '0'..='?' => params.push(c),
            ' '..='/' => intermediates = true,
            '@'..='~' => {
                let private = params.starts_with(['<', '=', '>', '?']);
                if c == 'm' && !intermediates && !private {
                    apply_sgr(&params, style);
                }
                return;
            }
            // A sequence cut by another control character ends there.
            _ => return,
        }
    }
}

/// Skips a string sequence (OSC, DCS, …) up to its terminator: BEL, ESC `\` or ST.
fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while let Some(c) = chars.next() {
        match c {
            '\u{7}' | '\u{9c}' => return,
            '\u{1b}' => {
                if chars.peek() == Some(&'\\') {
                    chars.next();
                }
                return;
            }
            _ => {}
        }
    }
}

/// Skips the rest of an escape with intermediates (`ESC ( B`): intermediates, then one final.
fn skip_intermediates(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    for c in chars.by_ref() {
        if !matches!(c, ' '..='/') {
            return;
        }
    }
}

/// Applies the parameters of one SGR sequence (`1;31`, `38;5;9`, `38:5:9`) to `style`.
fn apply_sgr(params: &str, style: &mut SgrStyle) {
    let codes: Vec<&str> = params.split(';').collect();
    let mut at = 0;
    while at < codes.len() {
        let code = codes[at];
        at += 1;
        if code.contains(':') {
            let parts: Vec<&str> = code.split(':').collect();
            if parts[0] == "38" {
                style.color = extended_color(&parts[1..]);
            }
            continue;
        }
        match code.parse::<u32>().unwrap_or(0) {
            0 => *style = SgrStyle::default(),
            1 => style.bold = true,
            22 => style.bold = false,
            n @ 30..=37 => style.color = AnsiColor::from_index(n - 30),
            39 => style.color = None,
            n @ 90..=97 => style.color = AnsiColor::from_index(n - 90 + 8),
            n @ (38 | 48) => {
                let rest = &codes[at..];
                let used = match rest.first() {
                    Some(&"5") => 2,
                    Some(&"2") => 4,
                    _ => 0,
                };
                if n == 38 {
                    style.color = extended_color(&rest[..used.min(rest.len())]);
                }
                at += used;
            }
            _ => {}
        }
    }
}

/// The foreground of an extended colour's parameters after `38`: `5, n` for a palette index,
/// `2, …` for true colour. Only the first sixteen palette entries have a colour here.
fn extended_color(parts: &[&str]) -> Option<AnsiColor> {
    match parts {
        ["5", index, ..] => index.parse().ok().and_then(AnsiColor::from_index),
        _ => None,
    }
}

/// The theme colour of each [`AnsiColor`], in its order. See "Adapt".
pub fn ansi_palette(theme: &Theme) -> [Hsla; 16] {
    let bright = |base: Hsla, light: Hsla| if theme.is_dark() { light } else { base };
    [
        theme.foreground,
        theme.red,
        theme.green,
        theme.yellow,
        theme.blue,
        theme.magenta,
        theme.cyan,
        theme.foreground,
        theme.muted_foreground,
        bright(theme.red, theme.red_light),
        bright(theme.green, theme.green_light),
        bright(theme.yellow, theme.yellow_light),
        bright(theme.blue, theme.blue_light),
        bright(theme.magenta, theme.magenta_light),
        bright(theme.cyan, theme.cyan_light),
        theme.foreground,
    ]
}

/// What the bar says of `lines`: `1 line`, `10,000 lines`.
pub fn lines_caption(lines: usize) -> SharedString {
    let digits = lines.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let noun = if lines == 1 { LINE } else { LINES };
    format!("{grouped} {noun}").into()
}

/// The selected lines: from the line clicked first to the line clicked last, either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSelection {
    pub anchor: usize,
    pub head: usize,
}

impl LineSelection {
    pub fn lines(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head) + 1
    }
}

/// The selection after a click on `line`; `extend` (Shift) selects from the first line clicked
/// to it, or only it when nothing was selected.
pub fn click_selection(current: Option<LineSelection>, line: usize, extend: bool) -> LineSelection {
    match current {
        Some(current) if extend => LineSelection {
            anchor: current.anchor,
            head: line,
        },
        _ => LineSelection {
            anchor: line,
            head: line,
        },
    }
}

/// The selection over a source that dropped `dropped` lines from its front and holds `len`:
/// the same lines, less those that left; nothing when they all left.
pub fn selection_after_drop(
    current: Option<LineSelection>,
    dropped: usize,
    len: usize,
) -> Option<LineSelection> {
    let current = current?;
    let last = len.checked_sub(1)?;
    if current.lines().end <= dropped {
        return None;
    }
    let keep = |line: usize| line.saturating_sub(dropped).min(last);
    Some(LineSelection {
        anchor: keep(current.anchor),
        head: keep(current.head),
    })
}

/// Whether the lines are scrolled to their end: `scroll_top` pixels scrolled of `content`
/// pixels of lines in a `viewport` that tall. Lines that fit are at their end.
pub fn at_end(scroll_top: f32, viewport: f32, content: f32) -> bool {
    scroll_top + viewport >= content - END_SLACK
}

/// What a drawn frame asks of the view's following.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowStep {
    /// Nothing changes.
    Stay,
    /// Scroll to the end again: the region or the line height changed under a followed log.
    ToEnd,
    /// The person scrolled away from the end: stop following.
    Stop,
}

/// The follow decision after a frame: `following`, whether the frame showed the end, and
/// whether the region or the line height changed since the frame before.
pub fn follow_step(following: bool, at_end: bool, resized: bool) -> FollowStep {
    match (following, at_end, resized) {
        (false, _, _) | (true, true, false) => FollowStep::Stay,
        (true, _, true) => FollowStep::ToEnd,
        (true, false, false) => FollowStep::Stop,
    }
}

/// The vertical scroll offset (zero or less, GPUI's sign) that keeps the same lines in view
/// after `dropped` lines of `line_height` pixels left the front: as many pixels nearer the
/// start, stopping at the first line.
pub fn offset_after_drop(offset: f32, dropped: usize, line_height: f32) -> f32 {
    (offset + dropped as f32 * line_height).min(0.)
}

/// What a key does to the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    Copy,
    Find,
    ClearSelection,
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    First,
    Latest,
}

/// The command of a key pressed in the lines. Copy and Find take the secondary modifier of
/// `os` (Ctrl, Cmd on macOS) alone; the others take no modifier.
pub fn key_command(keystroke: &Keystroke, os: OperatingSystem) -> Option<KeyCommand> {
    let modifiers = &keystroke.modifiers;
    let held = if os == OperatingSystem::Mac {
        modifiers.platform
    } else {
        modifiers.control
    };
    let secondary = held && modifiers.number_of_modifiers() == 1;
    match keystroke.key.as_str() {
        "c" if secondary => Some(KeyCommand::Copy),
        "f" if secondary => Some(KeyCommand::Find),
        _ if modifiers.modified() => None,
        "escape" => Some(KeyCommand::ClearSelection),
        "up" => Some(KeyCommand::LineUp),
        "down" => Some(KeyCommand::LineDown),
        "pageup" => Some(KeyCommand::PageUp),
        "pagedown" => Some(KeyCommand::PageDown),
        "home" => Some(KeyCommand::First),
        "end" => Some(KeyCommand::Latest),
        _ => None,
    }
}

/// The Find button's tooltip on `os`: its name and the key that does the same.
pub fn find_hint(os: OperatingSystem) -> &'static str {
    if os == OperatingSystem::Mac {
        "Find (⌘F)"
    } else {
        "Find (Ctrl+F)"
    }
}

/// Digits of one width (OpenType `tnum`), so the line count does not jitter as it grows.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// The text Copy puts on the clipboard: lines `lines` of `source` without their escapes, one
/// per line, each after its time and a space when `time` is on and it has one.
pub fn copy_text(source: &dyn LogSource, lines: Range<usize>, time: bool) -> String {
    let mut out = String::new();
    let first = lines.start;
    for index in lines {
        if index > first {
            out.push('\n');
        }
        let line = source.line(index);
        if time && !line.time.is_empty() {
            out.push_str(&line.time);
            out.push(' ');
        }
        out.push_str(&strip_escapes(&line.text));
    }
    out
}

/// How a marked span is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Match,
    /// The one the find bar is on.
    Current,
}

/// A stretch of a drawn line, in bytes of its text: its colour run and its mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: SgrStyle,
    pub mark: Option<MarkKind>,
}

/// Bytes of `text` for its characters `start..end`, cut to the text; `None` when empty.
fn char_range_to_bytes(text: &str, start: usize, end: usize) -> Option<Range<usize>> {
    let byte = |chars: usize| {
        text.char_indices()
            .nth(chars)
            .map_or(text.len(), |(at, _)| at)
    };
    let range = byte(start)..byte(end);
    (range.start < range.end).then_some(range)
}

/// The stretches of `line` that draw other than plain text: its colour runs split where marks
/// (characters of its text) start and end. Sorted, apart; plain stretches are left out.
pub fn styled_spans(line: &SgrLine, marks: &[(Range<usize>, MarkKind)]) -> Vec<Span> {
    let marks: Vec<(Range<usize>, MarkKind)> = marks
        .iter()
        .filter_map(|(chars, kind)| {
            char_range_to_bytes(&line.text, chars.start, chars.end).map(|bytes| (bytes, *kind))
        })
        .collect();
    let mut cuts: Vec<usize> = line
        .runs
        .iter()
        .flat_map(|run| [run.range.start, run.range.end])
        .chain(marks.iter().flat_map(|(range, _)| [range.start, range.end]))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|pair| {
            let range = pair[0]..pair[1];
            let style = line
                .runs
                .iter()
                .find(|run| run.range.contains(&range.start))
                .map_or_else(SgrStyle::default, |run| run.style);
            let mark = marks
                .iter()
                .find(|(marked, _)| marked.contains(&range.start))
                .map(|(_, kind)| *kind);
            (style != SgrStyle::default() || mark.is_some()).then_some(Span { range, style, mark })
        })
        .collect()
}

/// The application's marks, and how many lines left the source's front since they were set.
#[derive(Default)]
struct Marks {
    /// Sorted by line, then start.
    list: Vec<LogMark>,
    current: Option<usize>,
    dropped: usize,
}

impl Marks {
    /// The marks on line `line` of the source shown, as characters, found by binary search.
    fn on_line(&self, line: usize) -> Vec<(Range<usize>, MarkKind)> {
        let line = line + self.dropped;
        let first = self.list.partition_point(|mark| mark.line < line);
        self.list[first..]
            .iter()
            .take_while(|mark| mark.line == line)
            .enumerate()
            .map(|(offset, mark)| {
                let kind = if self.current == Some(first + offset) {
                    MarkKind::Current
                } else {
                    MarkKind::Match
                };
                (mark.start..mark.end, kind)
            })
            .collect()
    }
}

/// A line ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FrameLine {
    index: usize,
    time: SharedString,
    text: SharedString,
    chars: usize,
    tone: Tone,
    spans: Vec<Span>,
}

/// The lines `range` of `source`, read and parsed: the whole of a frame's work on the source.
fn frame_lines(source: &dyn LogSource, range: Range<usize>, marks: &Marks) -> Vec<FrameLine> {
    range
        .map(|index| {
            let line = source.line(index);
            let parsed = parse_sgr(&line.text);
            let spans = styled_spans(&parsed, &marks.on_line(index));
            let (text, spans) = expand_tabs(&parsed.text, spans);
            FrameLine {
                index,
                time: line.time,
                chars: text.chars().count(),
                text: text.into(),
                tone: line.tone,
                spans,
            }
        })
        .collect()
}

/// An empty source, until the application gives one.
struct NoLines;

impl LogSource for NoLines {
    fn len(&self) -> usize {
        0
    }

    fn line(&self, _: usize) -> LogLine {
        LogLine::default()
    }
}

/// The widest line seen in view, whose width the list takes as its own.
#[derive(Clone, Copy)]
struct Widest {
    line: usize,
    chars: usize,
}

/// What the last frame measured.
#[derive(Clone, Copy, Default)]
struct Frame {
    viewport: f32,
    line_height: f32,
}

/// The colours of a frame's lines, read once from the theme.
struct LinePaint {
    muted: Hsla,
    selection: Hsla,
    hover: Hsla,
    warning: Hsla,
    danger: Hsla,
    mark: Hsla,
    current: Hsla,
    critical: Hsla,
    ansi: [Hsla; 16],
}

impl LinePaint {
    fn new(theme: &Theme) -> Self {
        Self {
            muted: theme.muted_foreground,
            selection: theme.selection,
            hover: theme.list_hover,
            warning: theme.warning,
            danger: theme.danger,
            mark: theme.warning.opacity(MARK_FILL),
            current: theme.warning.opacity(CURRENT_FILL),
            critical: theme.danger.opacity(CRITICAL_FILL),
            ansi: ansi_palette(theme),
        }
    }

    fn highlight(&self, span: &Span) -> HighlightStyle {
        HighlightStyle {
            color: span.style.color.map(|color| self.ansi[color as usize]),
            font_weight: span.style.bold.then_some(FontWeight::BOLD),
            background_color: span.mark.map(|kind| match kind {
                MarkKind::Match => self.mark,
                MarkKind::Current => self.current,
            }),
            ..HighlightStyle::default()
        }
    }

    fn tone(&self, tone: Tone) -> Option<Hsla> {
        match tone {
            Tone::Neutral => None,
            Tone::Warning => Some(self.warning),
            Tone::Critical => Some(self.danger),
        }
    }
}

/// Hears each frame of the list: what it shows, where it is scrolled.
struct Viewport(WeakEntity<LogView>);

impl UniformListDecoration for Viewport {
    fn compute(
        &self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        scroll_offset: Point<Pixels>,
        item_height: Pixels,
        item_count: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let frame = Frame {
            viewport: f32::from(bounds.size.height),
            line_height: f32::from(item_height),
        };
        let scroll_top = -f32::from(scroll_offset.y);
        // Fails only once the view is gone, when there is nothing left to follow.
        self.0
            .update(cx, |view, cx| {
                view.on_frame(frame, scroll_top, item_count, window, cx);
            })
            .ok();
        div().into_any_element()
    }
}

type SourceSelect = SelectState<Vec<SharedString>>;

/// The view: the bar, a notice, the lines. See the module documentation.
pub struct LogView {
    source: Rc<dyn LogSource>,
    bar: LogBar,
    notice: Option<LogNotice>,
    /// What the bar says of the source, worked out when it is set.
    caption: SharedString,
    selection: Option<LineSelection>,
    marks: Marks,
    widest: Option<Widest>,
    frame: Frame,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    select: Entity<SourceSelect>,
    _select_events: Subscription,
}

impl EventEmitter<LogViewEvent> for LogView {}

impl LogView {
    /// A view of no lines under `bar`.
    pub fn new(bar: LogBar, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let selected = (!bar.sources.is_empty()).then(|| IndexPath::new(bar.source));
        let items = bar.sources.clone();
        let select = cx.new(|cx| SelectState::new(items, selected, window, cx));
        let _select_events = cx.subscribe(&select, Self::on_select);
        Self {
            source: Rc::new(NoLines),
            bar,
            notice: None,
            caption: lines_caption(0),
            selection: None,
            marks: Marks::default(),
            widest: None,
            frame: Frame::default(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            select,
            _select_events,
        }
    }

    /// Replace the lines with `source`, whose buffer dropped `dropped` lines from its front
    /// since the source before (0 when it only grew; the old length for another log). O(1):
    /// following, the view goes to the end; otherwise the lines in view stay where they are.
    /// The selection and the marks keep their lines.
    pub fn set_source(
        &mut self,
        source: Rc<dyn LogSource>,
        dropped: usize,
        cx: &mut Context<Self>,
    ) {
        let len = source.len();
        self.selection = selection_after_drop(self.selection, dropped, len);
        self.marks.dropped = self.marks.dropped.saturating_add(dropped);
        self.widest = self.widest.and_then(|widest| {
            let line = widest
                .line
                .checked_sub(dropped)
                .filter(|line| *line < len)?;
            Some(Widest { line, ..widest })
        });
        self.caption = lines_caption(len);
        self.source = source;
        if self.bar.follow {
            self.scroll_to_end();
        } else if dropped > 0 {
            self.keep_place(dropped);
        }
        cx.notify();
    }

    /// Replace the bar. Turning Follow on goes to the end; nothing is emitted.
    pub fn set_bar(&mut self, bar: LogBar, window: &mut Window, cx: &mut Context<Self>) {
        if bar.sources != self.bar.sources || bar.source != self.bar.source {
            let items = bar.sources.clone();
            let selected = (!bar.sources.is_empty()).then(|| IndexPath::new(bar.source));
            self.select.update(cx, |select, cx| {
                select.set_items(items, window, cx);
                select.set_selected_index(selected, window, cx);
            });
        }
        let follow = bar.follow && !self.bar.follow;
        self.bar = bar;
        if follow {
            self.scroll_to_end();
        }
        cx.notify();
    }

    /// The bar as it is, with the person's changes.
    pub fn bar(&self) -> &LogBar {
        &self.bar
    }

    /// Show `notice` over the lines, or none.
    pub fn set_notice(&mut self, notice: Option<LogNotice>, cx: &mut Context<Self>) {
        if self.notice != notice {
            self.notice = notice;
            cx.notify();
        }
    }

    /// Highlight `marks` (sorted by line, then start, as the application found them in the
    /// current source), `current` (a position in `marks`) more strongly. An empty list clears
    /// them.
    pub fn set_marks(
        &mut self,
        marks: Vec<LogMark>,
        current: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.marks = Marks {
            list: marks,
            current,
            dropped: 0,
        };
        cx.notify();
    }

    /// Scroll line `line` into view (to the middle when it is out of view) and stop following.
    pub fn reveal(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(last) = self.source.len().checked_sub(1) else {
            return;
        };
        self.scroll
            .scroll_to_item(line.min(last), ScrollStrategy::Center);
        self.set_follow(false, cx);
        cx.notify();
    }

    /// The selected lines, if any.
    pub fn selection(&self) -> Option<Range<usize>> {
        self.selection.map(|selection| selection.lines())
    }

    /// Puts the keyboard in the lines, e.g. when a `find-bar` closes.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    fn set_follow(&mut self, follow: bool, cx: &mut Context<Self>) {
        if follow {
            self.scroll_to_end();
        }
        if self.bar.follow != follow {
            self.bar.follow = follow;
            cx.emit(LogViewEvent::FollowChanged(follow));
        }
        cx.notify();
    }

    fn scroll_to_end(&self) {
        if let Some(last) = self.source.len().checked_sub(1) {
            self.scroll
                .scroll_to_item_strict(last, ScrollStrategy::Bottom);
        }
    }

    /// Moves the scroll position as many lines nearer the start as left the front.
    fn keep_place(&self, dropped: usize) {
        let mut state = self.scroll.0.borrow_mut();
        if let Some(pending) = state.deferred_scroll_to_item.as_mut() {
            pending.item_index = pending.item_index.saturating_sub(dropped);
        }
        let offset = state.base_handle.offset();
        let y = offset_after_drop(f32::from(offset.y), dropped, self.frame.line_height);
        state.base_handle.set_offset(point(offset.x, px(y)));
    }

    fn scroll_by(&mut self, pixels: f32, cx: &mut Context<Self>) {
        let state = self.scroll.0.borrow();
        let offset = state.base_handle.offset();
        let y = (f32::from(offset.y) + pixels).min(0.);
        state.base_handle.set_offset(point(offset.x, px(y)));
        cx.notify();
    }

    /// After each frame: follow the end through a resize, or stop following when the person
    /// scrolled away from it.
    fn on_frame(
        &mut self,
        frame: Frame,
        scroll_top: f32,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let resized = (frame.viewport - self.frame.viewport).abs() > END_SLACK
            || (frame.line_height - self.frame.line_height).abs() > f32::EPSILON;
        self.frame = frame;
        let end = at_end(scroll_top, frame.viewport, frame.line_height * count as f32);
        match follow_step(self.bar.follow, end, resized) {
            FollowStep::Stay => return,
            FollowStep::ToEnd => self.scroll_to_end(),
            FollowStep::Stop => {
                self.bar.follow = false;
                cx.emit(LogViewEvent::FollowChanged(false));
            }
        }
        cx.notify();
        window.request_animation_frame();
    }

    /// The lines Copy takes: the selection, or every line.
    fn copy_range(&self) -> Range<usize> {
        let len = self.source.len();
        self.selection.map_or(0..len, |selection| {
            let lines = selection.lines();
            lines.start.min(len)..lines.end.min(len)
        })
    }

    fn copy_to_clipboard(&self, cx: &mut Context<Self>) {
        let lines = self.copy_range();
        if lines.is_empty() {
            return;
        }
        let text = copy_text(self.source.as_ref(), lines.clone(), self.bar.time);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(LogViewEvent::Copied { lines: lines.len() });
    }

    fn click(&mut self, line: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.selection = Some(click_selection(self.selection, line, extend));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = key_command(&event.keystroke, cx.platform_info().os) else {
            return;
        };
        if command == KeyCommand::ClearSelection && self.selection.is_none() {
            return;
        }
        cx.stop_propagation();
        let page = (self.frame.viewport - self.frame.line_height).max(self.frame.line_height);
        match command {
            KeyCommand::Copy => self.copy_to_clipboard(cx),
            KeyCommand::Find => cx.emit(LogViewEvent::FindRequested),
            KeyCommand::ClearSelection => {
                self.selection = None;
                cx.notify();
            }
            KeyCommand::LineUp => self.scroll_by(self.frame.line_height, cx),
            KeyCommand::LineDown => self.scroll_by(-self.frame.line_height, cx),
            KeyCommand::PageUp => self.scroll_by(page, cx),
            KeyCommand::PageDown => self.scroll_by(-page, cx),
            KeyCommand::First => {
                self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                cx.notify();
            }
            KeyCommand::Latest => self.set_follow(true, cx),
        }
    }

    fn on_select(
        &mut self,
        _: Entity<SourceSelect>,
        event: &SelectEvent<Vec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        let SelectEvent::Confirm(value) = event;
        let position = value
            .as_ref()
            .and_then(|value| self.bar.sources.iter().position(|name| name == value));
        if let Some(position) = position
            && position != self.bar.source
        {
            self.bar.source = position;
            cx.emit(LogViewEvent::SourceChanged(position));
            cx.notify();
        }
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let select = (!self.bar.sources.is_empty()).then(|| {
            div().w(rems(SELECT_WIDTH)).flex_shrink_0().child(
                Select::new(&self.select)
                    .xsmall()
                    .accessibility_label(SOURCE_LABEL),
            )
        });
        let previous = self.bar.previous.map(|on| {
            Switch::new("log-view-previous")
                .xsmall()
                .checked(on)
                .label(PREVIOUS)
                .tooltip(PREVIOUS_TOOLTIP)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    this.bar.previous = Some(*on);
                    cx.emit(LogViewEvent::PreviousChanged(*on));
                    cx.notify();
                }))
        });
        let copy_label = if self.selection.is_some() {
            COPY_SELECTED
        } else {
            COPY_ALL
        };
        let copy = (!self.source.is_empty()).then(|| {
            let source = cx.weak_entity();
            let copied = cx.weak_entity();
            Clipboard::new("log-view-copy")
                .xsmall()
                .tooltip(copy_label)
                .accessibility_label(copy_label)
                .value_fn(move |_, cx| {
                    source
                        .read_with(cx, |view, _| {
                            copy_text(view.source.as_ref(), view.copy_range(), view.bar.time)
                        })
                        .map(SharedString::from)
                        .unwrap_or_default()
                })
                .on_copied(move |_, _, cx| {
                    // Fails only once the view is gone, when nobody is left to tell.
                    copied
                        .update(cx, |view, cx| {
                            let lines = view.copy_range().len();
                            cx.emit(LogViewEvent::Copied { lines });
                        })
                        .ok();
                })
        });
        h_flex()
            .id("log-view-bar")
            .role(Role::Toolbar)
            .aria_label(self.bar.title.clone())
            .h(rems(BAR_HEIGHT))
            .flex_shrink_0()
            .gap_3()
            .px(rems(INSET))
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.bar.title.clone()),
            )
            .children(select)
            // The count sits by the title, before the spacer: as lines arrive and it grows, only
            // the spacer gives way, and the switches and buttons stay under the pointer.
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .font_features(tabular_figures())
                    .child(self.caption.clone()),
            )
            .child(div().flex_1())
            .child(
                Switch::new("log-view-follow")
                    .xsmall()
                    .checked(self.bar.follow)
                    .label(FOLLOW)
                    .tooltip(FOLLOW_TOOLTIP)
                    .on_click(cx.listener(|this, on: &bool, _, cx| this.set_follow(*on, cx))),
            )
            .child(
                Switch::new("log-view-time")
                    .xsmall()
                    .checked(self.bar.time)
                    .label(TIME)
                    .tooltip(TIME_TOOLTIP)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.bar.time = *on;
                        cx.emit(LogViewEvent::TimeChanged(*on));
                        cx.notify();
                    })),
            )
            .children(previous)
            .child(
                h_flex().flex_shrink_0().gap_1().children(copy).child(
                    Button::new("log-view-find")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Search)
                        .accessibility_label(FIND)
                        .tooltip(find_hint(cx.platform_info().os))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                            cx.emit(LogViewEvent::FindRequested);
                        })),
                ),
            )
    }

    fn render_lines(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let lines = frame_lines(self.source.as_ref(), range, &self.marks);
        if let Some(wider) = lines
            .iter()
            .filter(|line| self.widest.is_none_or(|widest| line.chars > widest.chars))
            .max_by_key(|line| line.chars)
        {
            self.widest = Some(Widest {
                line: wider.index,
                chars: wider.chars,
            });
            cx.notify();
            window.request_animation_frame();
        }
        let paint = LinePaint::new(cx.theme());
        lines
            .into_iter()
            .map(|line| self.render_line(line, &paint, cx))
            .collect()
    }

    fn render_line(
        &self,
        line: FrameLine,
        paint: &LinePaint,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let index = line.index;
        let selected = self
            .selection
            .is_some_and(|selection| selection.lines().contains(&index));
        let highlights: Vec<(Range<usize>, HighlightStyle)> = line
            .spans
            .iter()
            .map(|span| (span.range.clone(), paint.highlight(span)))
            .collect();
        let hover = paint.hover;
        // A critical line is tinted as well as marked, so it does not rest on the mark's colour.
        let critical = (line.tone == Tone::Critical).then_some(paint.critical);
        let mark = paint.tone(line.tone).map(|color| {
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(rems(TONE_MARK))
                .bg(color)
        });
        h_flex()
            .id(("log-line", index))
            .relative()
            .w_full()
            .h(rems(LINE_HEIGHT))
            .px(rems(INSET))
            .map(|row| {
                if selected {
                    row.bg(paint.selection)
                } else {
                    row.when_some(critical, |row, fill| row.bg(fill))
                        .hover(move |style| style.bg(hover))
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.click(index, event.modifiers.shift, window, cx);
                }),
            )
            .children(mark)
            .when(self.bar.time, |row| {
                row.child(
                    div()
                        .flex_shrink_0()
                        .mr(rems(TIME_GAP))
                        .text_color(paint.muted)
                        .child(line.time),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(StyledText::new(line.text).with_highlights(highlights)),
            )
    }

    fn render_body(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        // Focus reached from the keyboard draws a ring inside the edges of the lines, over them,
        // distinct from the selection's fill; a click that focuses them draws none.
        let ring = (self.focus.is_focused(window) && window.last_input_was_keyboard()).then(|| {
            div()
                .absolute()
                .inset_0()
                .border_1()
                .border_color(theme.ring)
        });
        let list = uniform_list(
            "log-lines",
            self.source.len(),
            cx.processor(|this, range: Range<usize>, window, cx| {
                this.render_lines(range, window, cx)
            }),
        )
        .size_full()
        .pb(rems(LIST_END))
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(self.widest.map(|widest| widest.line))
        .with_decoration(Viewport(cx.weak_entity()))
        .track_scroll(&self.scroll);
        let jump = (!self.bar.follow).then(|| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(rems(JUMP_LIFT))
                .flex()
                .justify_center()
                .child(
                    // Opaque and raised over the lines, in the interface font, not the lines'.
                    div()
                        .occlude()
                        .rounded(theme.radius)
                        .bg(theme.background)
                        .shadow_md()
                        .font_family(theme.font_family.clone())
                        .child(
                            Button::new("log-view-jump")
                                .small()
                                .outline()
                                .icon(IconName::ArrowDown)
                                .label(JUMP)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_follow(true, cx);
                                })),
                        ),
                )
        });
        div()
            .id("log-view-lines")
            .role(Role::Log)
            .aria_label(self.bar.title.clone())
            .relative()
            .flex_1()
            .min_h_0()
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::key))
            .font_family(theme.mono_font_family.clone())
            .text_size(rems(LINE_TEXT))
            .line_height(rems(LINE_HEIGHT))
            .child(list)
            .scrollbar(&self.scroll, ScrollbarAxis::Both)
            .children(jump)
            .children(ring)
    }
}

/// The notice as a Kit alert across the region.
fn notice_alert(notice: &LogNotice) -> Alert {
    let variant = match notice.tone {
        Tone::Neutral => AlertVariant::Info,
        Tone::Warning => AlertVariant::Warning,
        Tone::Critical => AlertVariant::Error,
    };
    Alert::new("log-view-notice", notice.text.clone())
        .with_variant(variant)
        .banner()
        .small()
}

impl Render for LogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = self.render_bar(cx);
        let notice = self.notice.as_ref().map(notice_alert);
        let body = (!self.source.is_empty()).then(|| self.render_body(window, cx));
        let theme = cx.theme();
        v_flex()
            .id("log-view")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(bar)
            .children(notice)
            .children(body)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use std::cell::Cell;

    use gpui_kit::{Keystroke, OperatingSystem, SharedString};

    use super::{
        AnsiColor, FollowStep, KeyCommand, LineSelection, LogLine, LogMark, LogSource, MarkKind,
        Marks, SgrRun, SgrStyle, Span, Tone, at_end, click_selection, copy_text, expand_tabs,
        find_hint, follow_step, frame_lines, key_command, lines_caption, offset_after_drop,
        parse_sgr, selection_after_drop, strip_escapes, styled_spans,
    };

    fn red() -> SgrStyle {
        SgrStyle {
            color: Some(AnsiColor::Red),
            bold: false,
        }
    }

    #[test]
    fn colour_and_bold_become_runs_of_the_text_without_escapes() {
        let line = parse_sgr("ok \u{1b}[31mfailed\u{1b}[0m and \u{1b}[1;92mfine\u{1b}[22m!");
        assert_eq!(line.text, "ok failed and fine!");
        assert_eq!(
            line.runs,
            [
                SgrRun {
                    range: 3..9,
                    style: red(),
                },
                SgrRun {
                    range: 14..18,
                    style: SgrStyle {
                        color: Some(AnsiColor::BrightGreen),
                        bold: true,
                    },
                },
                SgrRun {
                    range: 18..19,
                    style: SgrStyle {
                        color: Some(AnsiColor::BrightGreen),
                        bold: false,
                    },
                },
            ]
        );
    }

    #[test]
    fn an_empty_sgr_resets_and_39_resets_the_colour_only() {
        let line = parse_sgr("\u{1b}[1;33ma\u{1b}[39mb\u{1b}[mc");
        assert_eq!(line.text, "abc");
        assert_eq!(line.runs[0].style.color, Some(AnsiColor::Yellow));
        assert_eq!(
            line.runs[1],
            SgrRun {
                range: 1..2,
                style: SgrStyle {
                    color: None,
                    bold: true,
                },
            }
        );
        assert_eq!(line.runs.len(), 2);
    }

    #[test]
    fn palette_colours_under_sixteen_count_and_others_draw_plain() {
        assert_eq!(
            parse_sgr("\u{1b}[38;5;9mx").runs[0].style.color,
            Some(AnsiColor::BrightRed)
        );
        assert_eq!(
            parse_sgr("\u{1b}[38:5:4mx").runs[0].style.color,
            Some(AnsiColor::Blue)
        );
        assert!(parse_sgr("\u{1b}[31m\u{1b}[38;5;196mx").runs.is_empty());
        // True colour, then a background with its own parameters: neither is read as a code.
        let line = parse_sgr("\u{1b}[38;2;1;31;4mx\u{1b}[48;5;1;32my");
        assert_eq!(line.text, "xy");
        assert_eq!(
            line.runs,
            [SgrRun {
                range: 1..2,
                style: SgrStyle {
                    color: Some(AnsiColor::Green),
                    bold: false,
                },
            }]
        );
    }

    #[test]
    fn every_other_escape_and_control_character_is_dropped() {
        let raw = "\u{1b}]0;title\u{7}a\u{1b}[2Kb\u{1b}[?25lc\u{1b}(Bd\u{1b}=e\r\u{8}f\
                   \u{1b}]8;;http://x\u{1b}\\g\u{9b}31mh";
        let line = parse_sgr(raw);
        assert_eq!(line.text, "abcdefgh");
        assert_eq!(
            line.runs,
            [SgrRun {
                range: 7..8,
                style: red()
            }]
        );
        // A sequence cut off at the end of the line leaves nothing behind.
        assert_eq!(strip_escapes("done\u{1b}[3"), "done");
        assert_eq!(strip_escapes("done\u{1b}"), "done");
    }

    #[test]
    fn a_tab_stays_one_character_and_multibyte_text_keeps_its_bytes() {
        assert_eq!(strip_escapes("a\t\u{1b}[31mb\u{1b}[0m"), "a\tb");
        let line = parse_sgr("é\u{1b}[31mü\u{1b}[0m");
        assert_eq!(line.text, "éü");
        assert_eq!(line.runs[0].range, 2..4);
    }

    #[test]
    fn a_mark_after_a_tab_draws_on_its_character_and_copy_keeps_the_tab() {
        // `b` is character 2 of `a\tb`; drawn, the tab is three spaces and `b` is byte 4.
        let line = parse_sgr("a\tb");
        let spans = styled_spans(&line, &[(2..3, MarkKind::Current)]);
        let (drawn, spans) = expand_tabs(&line.text, spans);
        assert_eq!(drawn, "a   b");
        assert_eq!(&drawn[spans[0].range.clone()], "b");
        // A span over the tab covers all its spaces; a tab at a stop is a whole stop.
        let (drawn, spans) = expand_tabs(
            "\tx",
            vec![Span {
                range: 0..1,
                style: red(),
                mark: None,
            }],
        );
        assert_eq!(drawn, "    x");
        assert_eq!(spans[0].range, 0..4);
        let source = Tabbed;
        assert_eq!(copy_text(&source, 0..1, false), "a\tb");
    }

    /// One line with a tab.
    struct Tabbed;

    impl LogSource for Tabbed {
        fn len(&self) -> usize {
            1
        }

        fn line(&self, _: usize) -> LogLine {
            LogLine {
                text: "a\t\u{1b}[1mb\u{1b}[0m".into(),
                ..LogLine::default()
            }
        }
    }

    #[test]
    fn marks_split_colour_runs_by_characters() {
        let line = parse_sgr("é \u{1b}[31mred\u{1b}[0m end");
        // "é red end": the mark covers "d e" (characters 4..7).
        let spans = styled_spans(&line, &[(4..7, MarkKind::Current)]);
        assert_eq!(
            spans,
            [
                Span {
                    range: 3..5,
                    style: red(),
                    mark: None,
                },
                Span {
                    range: 5..6,
                    style: red(),
                    mark: Some(MarkKind::Current),
                },
                Span {
                    range: 6..8,
                    style: SgrStyle::default(),
                    mark: Some(MarkKind::Current),
                },
            ]
        );
        // A mark past the text is cut to it; an empty one draws nothing.
        let plain = parse_sgr("abc");
        assert_eq!(
            styled_spans(&plain, &[(2..9, MarkKind::Match)])[0].range,
            2..3
        );
        assert!(styled_spans(&plain, &[(5..9, MarkKind::Match)]).is_empty());
    }

    #[test]
    fn the_caption_groups_thousands_and_says_line_for_one() {
        assert_eq!(lines_caption(0).as_ref(), "0 lines");
        assert_eq!(lines_caption(1).as_ref(), "1 line");
        assert_eq!(lines_caption(50_000).as_ref(), "50,000 lines");
    }

    #[test]
    fn shift_click_extends_from_the_first_line_clicked_either_way() {
        let first = click_selection(None, 7, false);
        assert_eq!(first.lines(), 7..8);
        assert_eq!(click_selection(Some(first), 3, true).lines(), 3..8);
        assert_eq!(click_selection(Some(first), 12, true).lines(), 7..13);
        assert_eq!(click_selection(Some(first), 12, false).lines(), 12..13);
        assert_eq!(click_selection(None, 4, true).lines(), 4..5);
    }

    #[test]
    fn the_selection_keeps_its_lines_when_lines_leave_the_front() {
        let selection = Some(LineSelection { anchor: 5, head: 9 });
        let kept = selection_after_drop(selection, 3, 100).unwrap();
        assert_eq!(kept.lines(), 2..7);
        // Partly gone: what is left of it stays selected.
        assert_eq!(
            selection_after_drop(selection, 7, 100).unwrap().lines(),
            0..3
        );
        // Wholly gone, or no lines: nothing is selected.
        assert_eq!(selection_after_drop(selection, 10, 100), None);
        assert_eq!(selection_after_drop(selection, 0, 0), None);
        assert_eq!(selection_after_drop(None, 0, 10), None);
    }

    #[test]
    fn following_stops_when_scrolled_away_and_holds_through_a_resize() {
        // 100 lines of 20 px in a 400 px region: the end is at 1,600 px scrolled.
        assert!(at_end(1_600., 400., 2_000.));
        assert!(!at_end(1_580., 400., 2_000.));
        assert!(at_end(0., 400., 300.));
        assert_eq!(follow_step(true, true, false), FollowStep::Stay);
        assert_eq!(follow_step(true, false, false), FollowStep::Stop);
        assert_eq!(follow_step(true, false, true), FollowStep::ToEnd);
        assert_eq!(follow_step(true, true, true), FollowStep::ToEnd);
        assert_eq!(follow_step(false, false, false), FollowStep::Stay);
        assert_eq!(follow_step(false, true, true), FollowStep::Stay);
    }

    #[test]
    fn dropped_lines_move_the_offset_so_the_same_lines_stay_in_view() {
        // Line 50 at the top (offset -1,000 at 20 px a line); 30 lines leave: it is line 20.
        assert_eq!(offset_after_drop(-1_000., 30, 20.), -400.);
        // More than were above the view: the first line left is at the top.
        assert_eq!(offset_after_drop(-200., 30, 20.), 0.);
        assert_eq!(offset_after_drop(-200., 0, 20.), -200.);
    }

    #[test]
    fn the_find_tooltip_names_the_key_of_the_platform() {
        assert_eq!(find_hint(OperatingSystem::Mac), "Find (⌘F)");
        assert_eq!(find_hint(OperatingSystem::Linux), "Find (Ctrl+F)");
        assert_eq!(find_hint(OperatingSystem::Windows), "Find (Ctrl+F)");
    }

    #[test]
    fn copy_and_find_take_the_secondary_modifier_alone() {
        for os in [OperatingSystem::Linux, OperatingSystem::Mac] {
            let key = |text: &str| key_command(&Keystroke::parse_with_os(text, os).unwrap(), os);
            assert_eq!(key("secondary-c"), Some(KeyCommand::Copy));
            assert_eq!(key("secondary-f"), Some(KeyCommand::Find));
            assert_eq!(key("secondary-shift-c"), None);
            assert_eq!(key("c"), None);
            assert_eq!(key("end"), Some(KeyCommand::Latest));
            assert_eq!(key("shift-end"), None);
            assert_eq!(key("escape"), Some(KeyCommand::ClearSelection));
            assert_eq!(key("pageup"), Some(KeyCommand::PageUp));
        }
        // The other platform's modifier is not the secondary one.
        let ctrl_c = Keystroke::parse("ctrl-c").unwrap();
        assert_eq!(key_command(&ctrl_c, OperatingSystem::Mac), None);
        let cmd_c = Keystroke::parse("cmd-c").unwrap();
        assert_eq!(key_command(&cmd_c, OperatingSystem::Linux), None);
    }

    /// `len` numbered lines; counts the lines read.
    struct Counted {
        len: usize,
        reads: Cell<usize>,
    }

    impl LogSource for Counted {
        fn len(&self) -> usize {
            self.len
        }

        fn line(&self, index: usize) -> LogLine {
            self.reads.set(self.reads.get() + 1);
            LogLine {
                text: format!("\u{1b}[32mline\u{1b}[0m {index}").into(),
                time: SharedString::from(format!("12:00:{:02}", index % 60)),
                tone: if index.is_multiple_of(10) {
                    Tone::Warning
                } else {
                    Tone::Neutral
                },
            }
        }
    }

    #[test]
    fn a_frame_reads_the_lines_in_view_and_no_others() {
        let source = Counted {
            len: 100_000,
            reads: Cell::new(0),
        };
        let lines = frame_lines(&source, 70_000..70_032, &Marks::default());
        assert_eq!(source.reads.get(), 32);
        assert_eq!(lines.len(), 32);
        assert_eq!(lines[0].text.as_ref(), "line 70000");
        assert_eq!(lines[0].tone, Tone::Warning);
        assert_eq!(lines[1].spans[0].range, 0..4);
    }

    #[test]
    fn marks_follow_their_lines_after_lines_leave_the_front() {
        let source = Counted {
            len: 100,
            reads: Cell::new(0),
        };
        let mut marks = Marks {
            list: vec![
                LogMark {
                    line: 12,
                    start: 0,
                    end: 4,
                },
                LogMark {
                    line: 12,
                    start: 5,
                    end: 7,
                },
                LogMark {
                    line: 40,
                    start: 0,
                    end: 4,
                },
            ],
            current: Some(1),
            dropped: 0,
        };
        assert_eq!(
            marks.on_line(12),
            [(0..4, MarkKind::Match), (5..7, MarkKind::Current)]
        );
        marks.dropped = 10;
        assert!(marks.on_line(12).is_empty());
        let lines = frame_lines(&source, 2..3, &marks);
        assert_eq!(
            lines[0]
                .spans
                .iter()
                .filter(|span| span.mark.is_some())
                .count(),
            2
        );
    }

    #[test]
    fn copy_takes_the_lines_without_escapes_and_their_times_when_shown() {
        let source = Counted {
            len: 5,
            reads: Cell::new(0),
        };
        assert_eq!(copy_text(&source, 1..3, false), "line 1\nline 2");
        assert_eq!(
            copy_text(&source, 3..5, true),
            "12:00:03 line 3\n12:00:04 line 4"
        );
        assert_eq!(source.reads.get(), 4);
    }
}
