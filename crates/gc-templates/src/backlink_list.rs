//! Backlink list: the notes that refer to the one being read, one row per source note — its title,
//! where it lives, and up to two lines of its text around the reference with the reference
//! highlighted. Pressing a row asks the application to open the source at the reference.
//!
//! [`BacklinkList`] is plain data in, events out. The owner gives [`Backlink`]s (a stable key per
//! source note, strings, and the excerpt with the byte range of the reference in it) and hears
//! [`BacklinkListEvent::Open`] with the source's key. The list never resolves links, reads notes
//! or decides what a source may show: a source whose excerpt could not be read keeps its row and
//! name with [`Excerpt::Unavailable`], and one whose excerpt is still on its way shows
//! [`Excerpt::Loading`].
//!
//! # Use
//!
//! ```ignore
//! let backlinks = cx.new(|cx| BacklinkList::new(vec![
//!     Backlink {
//!         key: "notes/onboarding-flow".into(),
//!         title: "Onboarding Flow".into(),
//!         path: "Projects".into(),
//!         excerpt: Excerpt::Text {
//!             text: "Three screens, one decision each. Part of Project Atlas.".into(),
//!             highlight: Some(42..55),
//!         },
//!     },
//! ], cx));
//! cx.subscribe(&backlinks, |this, _, event: &BacklinkListEvent, cx| match event {
//!     BacklinkListEvent::Open(key) => this.open_at_reference(key, cx),
//! })
//! .detach();
//! v_flex().size_full().child(graph).child(div().flex_1().min_h_0().child(backlinks.clone()))
//! ```
//!
//! The list fills its region and scrolls its rows under a fixed heading with the count. The owner
//! resolves the reference again when it opens the source, since the text may have changed since
//! the excerpt was taken. [`BacklinkList::set_backlinks`] keeps the keyboard cursor on the same
//! source; [`BacklinkList::set_selected`] marks the source the person came from, e.g. after going
//! back. Sources are one row each: a later entry with a key already listed is left out.
//!
//! # Adapt
//!
//! - The wording: `TITLE`, `EMPTY` and `EMPTY_HINT`.
//! - [`EXCERPT_COLUMNS`]: how much text an excerpt keeps, counted in columns where a wide (CJK)
//!   character takes two; with [`LEAD_COLUMNS`] of it before the reference. Two lines are drawn
//!   at most either way.
//! - The row's icon, `IconName::FileText`.
//!
//! # Keys
//!
//! The list is one tab stop. Up and Down move the cursor, Home and End go to the first and last
//! source, Enter or Space opens the source under the cursor. A press moves the cursor there too.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, StyledText,
    Window, div, relative, rems,
};

const TITLE: &str = "Backlinks";
const EMPTY: &str = "No backlinks";
const EMPTY_HINT: &str = "Notes that link here appear in this list.";
/// What an excerpt's cut ends show.
const ELLIPSIS: char = '…';

/// How much of a source's text an excerpt keeps, in columns (a wide character is two): about two
/// lines of the side column.
pub const EXCERPT_COLUMNS: usize = 72;
/// How much of it may come before the reference, in columns.
pub const LEAD_COLUMNS: usize = 18;
/// Lines of excerpt drawn at most.
const EXCERPT_LINES: usize = 2;

/// Heading and count (11 and 10.5 px), titles (12.5 px), paths (10.5 px), excerpts (12 px).
const HEADING_SIZE: f32 = 0.6875;
const COUNT_SIZE: f32 = 0.65625;
const ROW_TITLE_SIZE: f32 = 0.78125;
const PATH_SIZE: f32 = 0.65625;
const EXCERPT_SIZE: f32 = 0.75;
const EXCERPT_LINE: f32 = 1.45;
/// Excerpts start under the title, past the icon, in rems (20 px).
const EXCERPT_INDENT: f32 = 1.25;
/// Space between a title and its excerpt, in rems (3 px).
const EXCERPT_GAP: f32 = 0.1875;
/// Widest path before it is cut, in rems.
const PATH_WIDTH: f32 = 8.;
/// Height of a count pill and of a loading excerpt's bar, in rems.
const COUNT_HEIGHT: f32 = 1.;
const SKELETON_HEIGHT: f32 = 0.75;
/// Space under the last row, in rems (14 px).
const LIST_BOTTOM: f32 = 0.875;

/// One source note that refers to the note being read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backlink {
    /// Stable and unique per source note, e.g. its path; reported by [`BacklinkListEvent::Open`]
    /// and part of the row's accessibility id.
    pub key: SharedString,
    pub title: SharedString,
    /// Where the source lives, e.g. its folder; empty shows none.
    pub path: SharedString,
    pub excerpt: Excerpt,
}

/// The text of a source around its first reference.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Excerpt {
    /// Being read; drawn as a placeholder bar.
    #[default]
    Loading,
    /// The text around the reference, and the reference's byte range in it. A range out of
    /// bounds or off a character boundary highlights nothing. Line breaks become spaces.
    Text {
        text: SharedString,
        highlight: Option<Range<usize>>,
    },
    /// Could not be read; the reason in a few words, e.g. `Access denied`.
    Unavailable(SharedString),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BacklinkListEvent {
    /// Open the source with this key at its reference to the note being read.
    Open(SharedString),
}

/// Where the keyboard cursor goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Previous,
    Next,
    First,
    Last,
}

/// The cursor after `movement` in a list of `len` rows. No wrap; a missing cursor starts at the
/// first row, or at the last for [`Movement::Previous`].
pub fn step(len: usize, cursor: Option<usize>, movement: Movement) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let cursor = cursor.filter(|&ix| ix <= last);
    Some(match (movement, cursor) {
        (Movement::Previous, Some(ix)) => ix.saturating_sub(1),
        (Movement::Previous, None) | (Movement::Last, _) => last,
        (Movement::Next, Some(ix)) => (ix + 1).min(last),
        (Movement::Next, None) | (Movement::First, _) => 0,
    })
}

/// The backlinks with one row per source: a key seen before is left out.
pub fn unique_sources(backlinks: Vec<Backlink>) -> Vec<Backlink> {
    let mut seen = std::collections::HashSet::new();
    backlinks
        .into_iter()
        .filter(|backlink| seen.insert(backlink.key.clone()))
        .collect()
}

/// Columns a character takes: two for wide (East Asian) characters and emoji, one otherwise.
fn columns(c: char) -> usize {
    match u32::from(c) {
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// The excerpt as drawn: whitespace runs (line breaks too) become one space, and text longer
/// than `budget` columns is cut at character boundaries to a window around the highlight, with
/// at most [`LEAD_COLUMNS`] before it, at a space where one is near, and `…` at each cut end.
/// Returns the text and the highlight's byte range in it. An invalid highlight is dropped; one
/// longer than the window is cut with it.
pub fn excerpt_window(
    text: &str,
    highlight: Option<Range<usize>>,
    budget: usize,
) -> (String, Option<Range<usize>>) {
    let highlight = highlight.filter(|range| {
        range.start < range.end
            && range.end <= text.len()
            && text.is_char_boundary(range.start)
            && text.is_char_boundary(range.end)
    });
    // The text without runs of whitespace, each character marked if it is highlighted.
    let mut flat: Vec<(char, bool)> = Vec::with_capacity(text.len());
    let mut space = false;
    for (ix, c) in text.char_indices() {
        if c.is_whitespace() {
            space = !flat.is_empty();
            continue;
        }
        let inside = highlight.as_ref().is_some_and(|range| range.contains(&ix));
        if std::mem::take(&mut space) {
            let before = flat.last().is_some_and(|&(_, marked)| marked);
            flat.push((' ', before && inside));
        }
        flat.push((c, inside));
    }
    let width = |range: Range<usize>| flat[range].iter().map(|&(c, _)| columns(c)).sum::<usize>();
    let len = flat.len();
    let marked = flat.iter().position(|&(_, marked)| marked).map(|start| {
        let end = flat
            .iter()
            .rposition(|&(_, marked)| marked)
            .map_or(start, |ix| ix + 1);
        start..end
    });
    let (mut start, mut end) = (0, len);
    if width(0..len) > budget {
        match &marked {
            None => {
                end = 0;
                let mut used = 0;
                while end < len && used + columns(flat[end].0) < budget {
                    used += columns(flat[end].0);
                    end += 1;
                }
            }
            Some(mark) => {
                // The reference first (at least its first character), then a little before it,
                // then what follows, then more before it if the text ended.
                let room = budget.saturating_sub(2);
                (start, end) = (mark.start, mark.start + 1);
                let mut used = columns(flat[mark.start].0);
                while end < mark.end && used + columns(flat[end].0) <= room {
                    used += columns(flat[end].0);
                    end += 1;
                }
                let lead = LEAD_COLUMNS.min(room.saturating_sub(used));
                let mut before = 0;
                while start > 0 && before + columns(flat[start - 1].0) <= lead {
                    before += columns(flat[start - 1].0);
                    start -= 1;
                }
                used += before;
                while end < len && used + columns(flat[end].0) <= room {
                    used += columns(flat[end].0);
                    end += 1;
                }
                while start > 0 && used + columns(flat[start - 1].0) <= room {
                    used += columns(flat[start - 1].0);
                    start -= 1;
                }
                // Start and end at a space when one is near, so that no word is cut.
                if start > 0 {
                    start += flat[start..mark.start]
                        .iter()
                        .position(|&(c, _)| c == ' ')
                        .map_or(0, |space| space + 1);
                }
                let tail = mark.end.min(end);
                end = flat[tail..end]
                    .iter()
                    .rposition(|&(c, _)| c == ' ')
                    .filter(|_| end < len)
                    .map_or(end, |space| tail + space);
            }
        }
    }
    let mut out = String::new();
    if start > 0 {
        out.push(ELLIPSIS);
    }
    let mut range: Option<Range<usize>> = None;
    for &(c, inside) in &flat[start..end] {
        let at = out.len();
        out.push(c);
        if inside {
            match &mut range {
                Some(range) => range.end = out.len(),
                None => range = Some(at..out.len()),
            }
        }
    }
    if end < len {
        out.push(ELLIPSIS);
    }
    (out, range)
}

/// A row's excerpt, prepared once when the backlinks are set.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    Loading,
    Text(SharedString, Option<Range<usize>>),
    Unavailable(SharedString),
}

impl Shown {
    fn new(excerpt: &Excerpt) -> Self {
        match excerpt {
            Excerpt::Loading => Self::Loading,
            Excerpt::Text { text, highlight } => {
                let (text, highlight) = excerpt_window(text, highlight.clone(), EXCERPT_COLUMNS);
                Self::Text(text.into(), highlight)
            }
            Excerpt::Unavailable(reason) => Self::Unavailable(reason.clone()),
        }
    }

    /// What a screen reader says after the title.
    fn text(&self) -> Option<&SharedString> {
        match self {
            Self::Loading => None,
            Self::Text(text, _) | Self::Unavailable(text) => Some(text),
        }
    }
}

/// The list. See the module documentation.
pub struct BacklinkList {
    backlinks: Vec<Backlink>,
    shown: Vec<Shown>,
    cursor: Option<usize>,
    selected: Option<SharedString>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<BacklinkListEvent> for BacklinkList {}

impl Focusable for BacklinkList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BacklinkList {
    /// A list of `backlinks`, one row per source.
    pub fn new(backlinks: Vec<Backlink>, cx: &mut Context<Self>) -> Self {
        let backlinks = unique_sources(backlinks);
        Self {
            shown: backlinks.iter().map(|b| Shown::new(&b.excerpt)).collect(),
            backlinks,
            cursor: None,
            selected: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows other backlinks, or the same with new excerpts; equal ones change nothing. The
    /// cursor stays on its source while that source is listed.
    pub fn set_backlinks(&mut self, backlinks: Vec<Backlink>, cx: &mut Context<Self>) {
        let backlinks = unique_sources(backlinks);
        if self.backlinks == backlinks {
            return;
        }
        let key = self
            .cursor
            .and_then(|ix| self.backlinks.get(ix))
            .map(|backlink| backlink.key.clone());
        self.cursor = key.and_then(|key| backlinks.iter().position(|b| b.key == key));
        self.shown = backlinks.iter().map(|b| Shown::new(&b.excerpt)).collect();
        self.backlinks = backlinks;
        cx.notify();
    }

    /// Marks the row of the source with this key, e.g. the one the person came back from.
    pub fn set_selected(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        if self.selected != key {
            self.selected = key;
            cx.notify();
        }
    }

    fn open(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(backlink) = self.backlinks.get(ix) {
            self.cursor = Some(ix);
            cx.emit(BacklinkListEvent::Open(backlink.key.clone()));
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let movement = match event.keystroke.key.as_str() {
            "up" => Movement::Previous,
            "down" => Movement::Next,
            "home" => Movement::First,
            "end" => Movement::Last,
            "enter" | "space" => {
                if let Some(ix) = self.cursor {
                    self.open(ix, cx);
                    cx.stop_propagation();
                }
                return;
            }
            _ => return,
        };
        if let Some(ix) = step(self.backlinks.len(), self.cursor, movement) {
            self.cursor = Some(ix);
            self.scroll.scroll_to_item(ix);
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn render_heading(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .id("backlinks-heading")
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(TITLE)
            .flex_shrink_0()
            .gap_1p5()
            .px_4()
            .pb_1p5()
            .text_size(rems(HEADING_SIZE))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(TITLE)
            .when(!self.backlinks.is_empty(), |heading| {
                heading.child(
                    div()
                        .h(rems(COUNT_HEIGHT))
                        .min_w(rems(COUNT_HEIGHT))
                        .px_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(theme.muted)
                        .text_size(rems(COUNT_SIZE))
                        .text_color(theme.foreground)
                        .child(self.backlinks.len().to_string()),
                )
            })
    }

    fn render_excerpt(shown: &Shown, selected: bool, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let excerpt = div()
            .ml(rems(EXCERPT_INDENT))
            .mt(rems(EXCERPT_GAP))
            .text_size(rems(EXCERPT_SIZE))
            .line_height(relative(EXCERPT_LINE))
            .text_color(theme.muted_foreground);
        match shown {
            Shown::Loading => excerpt
                .child(
                    Skeleton::new()
                        .w_4_5()
                        .h(rems(SKELETON_HEIGHT))
                        .my(rems(EXCERPT_GAP)),
                )
                .into_any_element(),
            Shown::Text(text, highlight) => {
                let mark = HighlightStyle {
                    color: Some(theme.sidebar_accent_foreground),
                    background_color: Some(if selected {
                        theme.background
                    } else {
                        theme.sidebar_accent
                    }),
                    font_weight: Some(FontWeight::MEDIUM),
                    ..HighlightStyle::default()
                };
                excerpt
                    .whitespace_normal()
                    .line_clamp(EXCERPT_LINES)
                    .text_ellipsis()
                    .child(
                        StyledText::new(text.clone())
                            .with_highlights(highlight.clone().map(|range| (range, mark))),
                    )
                    .into_any_element()
            }
            Shown::Unavailable(reason) => excerpt
                .italic()
                .truncate()
                .child(reason.clone())
                .into_any_element(),
        }
    }

    fn render_row(&self, ix: usize, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let backlink = &self.backlinks[ix];
        let shown = &self.shown[ix];
        let selected = self.selected.as_ref() == Some(&backlink.key);
        let cursor = focused && self.cursor == Some(ix);
        let theme = cx.theme();
        let (title_color, icon_color) = if selected {
            (
                theme.sidebar_accent_foreground,
                theme.sidebar_accent_foreground,
            )
        } else {
            (theme.foreground, theme.muted_foreground)
        };
        let (fill, hover, ring, radius) = (
            theme.sidebar_accent,
            theme.background,
            theme.ring,
            theme.radius_lg,
        );
        let description: SharedString = [Some(&backlink.path), shown.text()]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .map(|part| part.to_string())
            .collect::<Vec<String>>()
            .join(" · ")
            .into();
        let excerpt = Self::render_excerpt(shown, selected, cx);
        div()
            .id(("backlink-row", ix))
            .accessibility_id(SharedString::from(format!(
                "backlinks.row.{}",
                backlink.key
            )))
            .role(Role::ListItem)
            .aria_label(backlink.title.clone())
            .aria_description(description)
            .aria_selected(selected)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.backlinks.len())
            .relative()
            .w_full()
            .px_2()
            .pt_1p5()
            .pb_2()
            .rounded(radius)
            .cursor_pointer()
            .map(|row| {
                if selected {
                    row.bg(fill)
                } else {
                    row.hover(move |row| row.bg(hover))
                }
            })
            .child(
                h_flex()
                    .gap_1p5()
                    .min_w_0()
                    .text_size(rems(ROW_TITLE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(title_color)
                    .child(
                        Icon::new(IconName::FileText)
                            .xsmall()
                            .flex_shrink_0()
                            .text_color(icon_color),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(backlink.title.clone()),
                    )
                    .when(!backlink.path.is_empty(), |line| {
                        line.child(
                            div()
                                .flex_shrink_0()
                                .max_w(rems(PATH_WIDTH))
                                .truncate()
                                .text_size(rems(PATH_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child(backlink.path.clone()),
                        )
                    }),
            )
            .child(excerpt)
            .when(cursor, |row| {
                row.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(ring)
                        .rounded(radius),
                )
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.open(ix, cx);
            }))
            .into_any_element()
    }
}

impl Render for BacklinkList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = self.render_heading(cx);
        let focused = self.focus.is_focused(window);
        let rows: Vec<AnyElement> = (0..self.backlinks.len())
            .map(|ix| self.render_row(ix, focused, cx))
            .collect();
        let theme = cx.theme();
        let body = if rows.is_empty() {
            v_flex()
                .px_4()
                .pt_2()
                .gap_1()
                .text_size(rems(EXCERPT_SIZE))
                .text_color(theme.muted_foreground)
                .child(div().font_weight(FontWeight::MEDIUM).child(EMPTY))
                .child(div().child(EMPTY_HINT))
                .into_any_element()
        } else {
            v_flex()
                .id("backlink-rows")
                .size_full()
                .px_2()
                .pb(rems(LIST_BOTTOM))
                .gap_0p5()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .children(rows)
                .into_any_element()
        };
        v_flex()
            .size_full()
            .pt_3()
            .text_color(theme.foreground)
            .child(heading)
            .child(
                div()
                    .id("backlinks")
                    .accessibility_id("backlinks")
                    .role(Role::List)
                    .aria_label(TITLE)
                    .aria_value(SharedString::from(self.backlinks.len().to_string()))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::key))
                    .child(body)
                    .vertical_scrollbar(&self.scroll),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Backlink, Excerpt, LEAD_COLUMNS, Movement, columns, excerpt_window, step, unique_sources,
    };

    fn highlighted(text: &str, needle: &str) -> Option<std::ops::Range<usize>> {
        text.find(needle).map(|start| start..start + needle.len())
    }

    #[test]
    fn a_short_excerpt_is_kept_whole_with_its_highlight() {
        let text = "Three screens, one decision each.\nPart of  Project Atlas.";
        let (out, range) = excerpt_window(text, highlighted(text, "Project Atlas"), 72);
        assert_eq!(
            out,
            "Three screens, one decision each. Part of Project Atlas."
        );
        assert_eq!(&out[range.unwrap()], "Project Atlas");
    }

    #[test]
    fn a_long_excerpt_is_cut_around_the_reference_at_spaces() {
        let text = "Before the meeting we reviewed every open question about the \
                    rollout, and then the team agreed that Project Atlas ships first, \
                    followed by the remaining work on the invite sheet and the reports.";
        let (out, range) = excerpt_window(text, highlighted(text, "Project Atlas"), 72);
        let range = range.unwrap();
        assert_eq!(&out[range.clone()], "Project Atlas");
        assert!(out.starts_with('…') && out.ends_with('…'), "{out}");
        assert!(out.chars().map(columns).sum::<usize>() <= 72, "{out}");
        assert!(
            out[..range.start].chars().count() <= LEAD_COLUMNS + 1,
            "{out}"
        );
        // Cut at spaces: no partial words at either end.
        assert!(
            out.starts_with("…the team") || out.starts_with("…team"),
            "{out}"
        );
        assert!(!out.trim_end_matches('…').ends_with(' '), "{out}");
    }

    #[test]
    fn wide_characters_count_twice_and_cuts_fall_on_character_boundaries() {
        let text = "週次の定例では、オンボーディングの各画面を一つずつ確認し、最後に\
                    プロジェクト・アトラスの公開範囲と招待シートの文言について長く議論した。\
                    次回までに残りの課題を整理する。";
        let (out, range) = excerpt_window(text, highlighted(text, "プロジェクト・アトラス"), 40);
        assert_eq!(&out[range.unwrap()], "プロジェクト・アトラス");
        assert!(out.chars().map(columns).sum::<usize>() <= 40 + 2, "{out}");
        assert!(out.starts_with('…') && out.ends_with('…'), "{out}");
    }

    #[test]
    fn an_invalid_highlight_is_dropped_and_the_start_is_kept() {
        let text = "日本語のテキスト";
        assert_eq!(excerpt_window(text, Some(1..4), 72).1, None);
        assert_eq!(excerpt_window(text, Some(3..99), 72).1, None);
        assert_eq!(excerpt_window(text, Some(3..3), 72).1, None);
        let long = "word ".repeat(40);
        let (out, range) = excerpt_window(&long, None, 20);
        assert_eq!(range, None);
        assert!(out.starts_with("word") && out.ends_with('…'), "{out}");
        assert!(out.chars().count() <= 20, "{out}");
    }

    #[test]
    fn a_highlight_longer_than_the_window_is_cut_with_it() {
        let text = format!("start {} end", "x".repeat(100));
        let (out, range) = excerpt_window(&text, highlighted(&text, &"x".repeat(100)), 30);
        let range = range.unwrap();
        assert!(out[range].chars().all(|c| c == 'x'));
        assert!(out.ends_with('…'), "{out}");
    }

    #[test]
    fn the_cursor_moves_without_wrapping() {
        assert_eq!(step(0, None, Movement::Next), None);
        assert_eq!(step(3, None, Movement::Next), Some(0));
        assert_eq!(step(3, None, Movement::Previous), Some(2));
        assert_eq!(step(3, Some(2), Movement::Next), Some(2));
        assert_eq!(step(3, Some(0), Movement::Previous), Some(0));
        assert_eq!(step(3, Some(1), Movement::Last), Some(2));
        assert_eq!(step(3, Some(9), Movement::Next), Some(0));
    }

    #[test]
    fn a_source_is_one_row_however_often_it_links() {
        let backlink = |key: &str| Backlink {
            key: key.to_owned().into(),
            title: key.to_owned().into(),
            path: "Projects".into(),
            excerpt: Excerpt::Loading,
        };
        let keys: Vec<_> = unique_sources(vec![backlink("a"), backlink("b"), backlink("a")])
            .into_iter()
            .map(|b| b.key.to_string())
            .collect();
        assert_eq!(keys, ["a", "b"]);
    }
}
