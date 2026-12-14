//! Shortcuts page: every command of the application with its key binding drawn as Kit `Kbd`s,
//! grouped by category, searchable by command, category or key, and narrowed to the commands that
//! have a shortcut or to those that have none.
//!
//! The page owns the query and the coverage filter; the rows are plain data the application builds
//! from its keymap. Filtering is the free function [`filter_shortcuts`], usable without the page.
//! A click on a row reports the row; what that does (run the command, record a new binding) stays
//! with the application.
//!
//! # Use
//!
//! ```ignore
//! // `secondary-` is Cmd on macOS and Ctrl elsewhere; it needs the host to resolve.
//! let os = cx.platform_info().os;
//! let rows = vec![Shortcut {
//!     group: "File".into(),
//!     title: "Save".into(),
//!     keys: vec![Keystroke::parse_with_os("secondary-s", os).unwrap()],
//! }];
//! let page = cx.new(|cx| ShortcutsPage::new(rows, window, cx));
//! cx.subscribe(&page, |this, _, event: &ShortcutsPageEvent, cx| match event {
//!     ShortcutsPageEvent::Chosen(ix) => this.run_command(*ix, cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a dialog body, a column):
//! div().size_full().child(page.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - [`Shortcut::keys`] is one binding: the keystrokes pressed in order. A command bound to
//!   several chords shows the one the application prefers (GPUI's menus show the binding added
//!   last). With a keymap, build the rows from `KeyBinding::keystrokes` of each action.
//! - Rows appear in the order given, and groups in the order of their first row.
//! - `TITLE`, `PLACEHOLDER`, `NO_SHORTCUT`, `NO_MATCH*`, `SHOW_ALL`, [`Coverage::label`]: the
//!   wording. `ROW_HEIGHT`, in rems, so rows follow the theme's type size.
//! - [`filter_shortcuts`]: replace to rank instead of filter (see the command palette template).
//!
//! # Keys
//!
//! Typing in the search field filters as you type; its clear button empties it. Tab moves on to
//! the coverage buttons and then through the rows, each drawn with the focus ring when it has
//! the focus; Enter or Space chooses the focused row, as a click does. Each row is a button
//! named after its command, described by its keys. When nothing matches, Show all commands clears
//! the search and the coverage.

use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::empty::{
    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, ParentElement as _, Render,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div, rems,
};

const TITLE: &str = "Keyboard shortcuts";
const PLACEHOLDER: &str = "Search commands or keys";
const NO_SHORTCUT: &str = "No shortcut";
const NO_MATCH: &str = "No commands match";
const NO_MATCH_HINT: &str = "Try other words, or show every command.";
const SHOW_ALL: &str = "Show all commands";
/// The least height of a row, in rems: a key cap fits without the row growing.
const ROW_HEIGHT: f32 = 2.;

/// One command of the application.
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    /// The category the command is listed under, e.g. "File".
    pub group: SharedString,
    pub title: SharedString,
    /// The keystrokes of its binding, pressed in order (`ctrl-k ctrl-s` is two); empty when the
    /// command has no shortcut.
    pub keys: Vec<Keystroke>,
}

/// Which commands the page lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    All,
    /// Only the commands with a shortcut.
    Bound,
    /// Only the commands without one.
    Unbound,
}

impl Coverage {
    const ALL: [Coverage; 3] = [Coverage::All, Coverage::Bound, Coverage::Unbound];

    pub fn label(self) -> &'static str {
        match self {
            Coverage::All => "All",
            Coverage::Bound => "With shortcut",
            Coverage::Unbound => NO_SHORTCUT,
        }
    }

    fn admits(self, shortcut: &Shortcut) -> bool {
        match self {
            Coverage::All => true,
            Coverage::Bound => !shortcut.keys.is_empty(),
            Coverage::Unbound => shortcut.keys.is_empty(),
        }
    }
}

/// One category of a filtered list: its name and the indices of its rows in the input, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutGroup {
    pub name: SharedString,
    pub rows: Vec<usize>,
}

pub enum ShortcutsPageEvent {
    /// A row was clicked, or Enter or Space pressed on it: its index in the rows given to
    /// [`ShortcutsPage::new`].
    Chosen(usize),
}

pub struct ShortcutsPage {
    shortcuts: Vec<Shortcut>,
    query: Entity<InputState>,
    coverage: Coverage,
    /// [`filter_shortcuts`] of the current query and coverage.
    groups: Vec<ShortcutGroup>,
    /// One per row of `shortcuts`, so Tab reaches the rows shown.
    focus: Vec<FocusHandle>,
    _query_events: Subscription,
}

impl EventEmitter<ShortcutsPageEvent> for ShortcutsPage {}

impl ShortcutsPage {
    pub fn new(shortcuts: Vec<Shortcut>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(PLACEHOLDER));
        let _query_events = cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.refilter(cx);
            }
        });
        let groups = filter_shortcuts(&shortcuts, "", Coverage::All);
        let focus = (shortcuts.iter())
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            shortcuts,
            query,
            coverage: Coverage::All,
            groups,
            focus,
            _query_events,
        }
    }

    /// Put `query` in the search field (a search started elsewhere) and filter by it.
    pub fn set_query(
        &mut self,
        query: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = query.into();
        self.query
            .update(cx, |input, cx| input.set_value(query, window, cx));
        self.refilter(cx);
    }

    /// Focus the search field.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.focus(window, cx));
    }

    fn set_coverage(&mut self, coverage: Coverage, cx: &mut Context<Self>) {
        self.coverage = coverage;
        self.refilter(cx);
    }

    /// Clear the search and the coverage: every command again.
    fn show_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.coverage = Coverage::All;
        self.set_query("", window, cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value();
        self.groups = filter_shortcuts(&self.shortcuts, &query, self.coverage);
        cx.notify();
    }
}

/// The rows of `shortcuts` that `coverage` admits and that contain every word of `query`, by
/// category. A word matches, ignoring case, part of the title, the category or the keys as the
/// platform writes them (`Kbd::format`: "Ctrl+S" or "⌘S"). Categories keep the order of their
/// first row in `shortcuts` and leave out those with no row left.
pub fn filter_shortcuts(
    shortcuts: &[Shortcut],
    query: &str,
    coverage: Coverage,
) -> Vec<ShortcutGroup> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut groups: Vec<ShortcutGroup> = Vec::new();
    for (ix, shortcut) in shortcuts.iter().enumerate() {
        if !coverage.admits(shortcut) {
            continue;
        }
        let keys: Vec<String> = shortcut.keys.iter().map(Kbd::format).collect();
        let haystack =
            format!("{} {} {}", shortcut.title, shortcut.group, keys.join(" ")).to_lowercase();
        if !words.iter().all(|word| haystack.contains(word.as_str())) {
            continue;
        }
        match groups.iter_mut().find(|group| group.name == shortcut.group) {
            Some(group) => group.rows.push(ix),
            None => groups.push(ShortcutGroup {
                name: shortcut.group.clone(),
                rows: vec![ix],
            }),
        }
    }
    groups
}

/// How the keys of `shortcut` are read out: the keystrokes as the platform writes them, or that
/// there is no shortcut.
fn keys_description(shortcut: &Shortcut) -> SharedString {
    if shortcut.keys.is_empty() {
        return NO_SHORTCUT.into();
    }
    let keys: Vec<String> = shortcut.keys.iter().map(Kbd::format).collect();
    keys.join(" ").into()
}

impl ShortcutsPage {
    fn render_row(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, hover, radius) = (theme.muted_foreground, theme.list_hover, theme.radius);
        let focus = &self.focus[ix];
        // The ring is a border that is always there, so the focus does not move the text.
        let ring = if focus.is_focused(window) {
            theme.ring
        } else {
            theme.transparent
        };
        let shortcut = &self.shortcuts[ix];
        let keys = if shortcut.keys.is_empty() {
            div().text_xs().text_color(muted).child(NO_SHORTCUT)
        } else {
            h_flex()
                .gap_1()
                .children(shortcut.keys.iter().cloned().map(Kbd::new))
        };
        h_flex()
            .id(("shortcut", ix))
            .role(Role::Button)
            .aria_label(shortcut.title.clone())
            .aria_description(keys_description(shortcut))
            .track_focus(focus)
            .justify_between()
            .gap_4()
            .min_h(rems(ROW_HEIGHT))
            .px_3()
            .py_1()
            .border_1()
            .border_color(ring)
            .rounded(radius)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(shortcut.title.clone()),
            )
            .child(keys.flex_none())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ShortcutsPageEvent::Chosen(ix))))
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.emit(ShortcutsPageEvent::Chosen(ix));
                    cx.stop_propagation();
                }
            }))
    }

    fn render_list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.groups.is_empty() {
            // Narrowed by the search or the coverage: the way back is a button, not only advice.
            let narrowed =
                self.coverage != Coverage::All || !self.query.read(cx).value().trim().is_empty();
            let show_all = narrowed.then(|| {
                EmptyContent::new().child(
                    Button::new("shortcut-show-all")
                        .outline()
                        .small()
                        .label(SHOW_ALL)
                        .on_click(cx.listener(|this, _, window, cx| this.show_all(window, cx))),
                )
            });
            let empty = Empty::new().header(
                EmptyHeader::new()
                    .media(EmptyMedia::new().child(Icon::new(IconName::Search).large()))
                    .title(EmptyTitle::new().child(NO_MATCH))
                    .description(EmptyDescription::new().child(NO_MATCH_HINT)),
            );
            return match show_all {
                Some(content) => empty.content(content),
                None => empty,
            }
            .into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let mut list = v_flex();
        for group in &self.groups {
            list = list
                .child(
                    div()
                        .id(SharedString::from(format!("shortcut-group-{}", group.name)))
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(group.name.clone())
                        .px_3()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child(group.name.clone()),
                )
                .children((group.rows.iter()).map(|&ix| self.render_row(ix, window, cx)));
        }
        list.into_any_element()
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let shown: usize = self.groups.iter().map(|group| group.rows.len()).sum();
        let count = SharedString::from(format!("{shown} of {} commands", self.shortcuts.len()));
        // Neutral segments: the chosen one is filled and announced as pressed, so the accent
        // stays for the focus ring.
        let coverage = ButtonGroup::new("shortcut-coverage")
            .outline()
            .small()
            .children(Coverage::ALL.into_iter().map(|coverage| {
                Button::new(("shortcut-coverage", coverage as usize))
                    .label(coverage.label())
                    .selected(coverage == self.coverage)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_coverage(coverage, cx)))
            }));
        v_flex()
            .size_full()
            .child(
                v_flex()
                    .flex_shrink_0()
                    .gap_3()
                    .pb_3()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_baseline()
                            .gap_4()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(TITLE),
                            )
                            .child(
                                div()
                                    .id("shortcut-count")
                                    .role(Role::Status)
                                    .aria_label(count.clone())
                                    .flex_none()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(count),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.query)
                                        .small()
                                        .cleanable(true)
                                        .aria_label(PLACEHOLDER)
                                        .prefix(
                                            Icon::new(IconName::Search).small().text_color(muted),
                                        ),
                                ),
                            )
                            .child(coverage),
                    ),
            )
            .child(
                div()
                    .id("shortcut-list")
                    .flex_1()
                    .min_h_0()
                    .pt_1()
                    .child(self.render_list(window, cx))
                    .overflow_y_scrollbar(),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{Coverage, Shortcut, ShortcutGroup, filter_shortcuts};
    use gpui_kit::{Keystroke, OperatingSystem};

    fn row(group: &str, title: &str, keys: &str) -> Shortcut {
        // Resolve secondary- on the same platform as the displayed and spoken Kbd label.
        let os = if cfg!(target_os = "macos") {
            OperatingSystem::Mac
        } else {
            OperatingSystem::Linux
        };
        Shortcut {
            group: group.to_owned().into(),
            title: title.to_owned().into(),
            keys: keys
                .split_whitespace()
                .map(|key| Keystroke::parse_with_os(key, os).unwrap())
                .collect(),
        }
    }

    fn rows() -> Vec<Shortcut> {
        vec![
            row("File", "Save", "secondary-s"),
            row("View", "Toggle full screen", "f11"),
            row("File", "Save all", ""),
            row("View", "Zoom in", "secondary-="),
            row("Navigate", "Go to line", "secondary-k secondary-g"),
        ]
    }

    fn group(name: &str, rows: &[usize]) -> ShortcutGroup {
        ShortcutGroup {
            name: name.to_owned().into(),
            rows: rows.to_vec(),
        }
    }

    #[test]
    fn no_query_lists_every_row_grouped_in_first_appearance_order() {
        assert_eq!(
            filter_shortcuts(&rows(), "  ", Coverage::All),
            [
                group("File", &[0, 2]),
                group("View", &[1, 3]),
                group("Navigate", &[4])
            ]
        );
    }

    #[test]
    fn every_word_must_match_the_title_the_group_or_the_keys_ignoring_case() {
        assert_eq!(
            filter_shortcuts(&rows(), "SAVE", Coverage::All),
            [group("File", &[0, 2])]
        );
        assert_eq!(
            filter_shortcuts(&rows(), "view zoom", Coverage::All),
            [group("View", &[3])]
        );
        // Keys match as the platform writes them; F11 reads the same everywhere.
        assert_eq!(
            filter_shortcuts(&rows(), "f11", Coverage::All),
            [group("View", &[1])]
        );
        assert!(filter_shortcuts(&rows(), "save zoom", Coverage::All).is_empty());
    }

    #[test]
    fn a_multi_keystroke_binding_matches_any_of_its_keystrokes() {
        let shortcuts = rows();
        let spoken = super::keys_description(&shortcuts[4]);
        assert_eq!(
            filter_shortcuts(&shortcuts, &spoken, Coverage::All),
            [group("Navigate", &[4])]
        );
        let modifier = if cfg!(target_os = "macos") {
            "⌘g"
        } else {
            "ctrl+g"
        };
        assert_eq!(
            filter_shortcuts(&rows(), modifier, Coverage::All),
            [group("Navigate", &[4])]
        );
    }

    #[test]
    fn coverage_keeps_the_rows_with_or_without_a_shortcut() {
        assert_eq!(
            filter_shortcuts(&rows(), "", Coverage::Unbound),
            [group("File", &[2])]
        );
        assert_eq!(
            filter_shortcuts(&rows(), "save", Coverage::Bound),
            [group("File", &[0])]
        );
    }
}
