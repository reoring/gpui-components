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
//! - `TITLE`, `PLACEHOLDER`, `NO_SHORTCUT`, [`Coverage::label`]: the wording.
//! - [`filter_shortcuts`]: replace to rank instead of filter (see the command palette template).
//!
//! # Keys
//!
//! Typing in the search field filters as you type; its clear button empties it. The coverage
//! buttons and the rows take clicks.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Div, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, Keystroke, ParentElement as _, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};

const TITLE: &str = "Keyboard shortcuts";
const PLACEHOLDER: &str = "Search commands or keys";
const NO_SHORTCUT: &str = "No shortcut";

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
    /// A row was clicked: its index in the rows given to [`ShortcutsPage::new`].
    Chosen(usize),
}

pub struct ShortcutsPage {
    shortcuts: Vec<Shortcut>,
    query: Entity<InputState>,
    coverage: Coverage,
    /// [`filter_shortcuts`] of the current query and coverage.
    groups: Vec<ShortcutGroup>,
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
        Self {
            shortcuts,
            query,
            coverage: Coverage::All,
            groups,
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

impl ShortcutsPage {
    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let shortcut = &self.shortcuts[ix];
        let keys = if shortcut.keys.is_empty() {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(NO_SHORTCUT)
        } else {
            h_flex()
                .gap_1()
                .children(shortcut.keys.iter().cloned().map(Kbd::new))
        };
        h_flex()
            .id(("shortcut", ix))
            .justify_between()
            .gap_4()
            .px_3()
            .py_1p5()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .child(div().text_sm().child(shortcut.title.clone()))
            .child(keys)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ShortcutsPageEvent::Chosen(ix))))
    }

    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.groups.is_empty() {
            return Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(EmptyMedia::new().child(Icon::new(IconName::Search).large()))
                        .title(EmptyTitle::new().child("No commands match"))
                        .description(
                            EmptyDescription::new().child("Try other words, or show all commands."),
                        ),
                )
                .into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let mut list = v_flex();
        for group in &self.groups {
            list = list
                .child(
                    div()
                        .px_3()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child(group.name.clone()),
                )
                .children(group.rows.iter().map(|&ix| self.render_row(ix, cx)));
        }
        list.into_any_element()
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let shown: usize = self.groups.iter().map(|group| group.rows.len()).sum();
        let count = format!("{shown} of {} commands", self.shortcuts.len());
        let coverage =
            ButtonGroup::new("shortcut-coverage")
                .small()
                .children(Coverage::ALL.into_iter().map(|coverage| {
                    let on = coverage == self.coverage;
                    Button::new(("shortcut-coverage", coverage as usize))
                        .label(coverage.label())
                        .map(|button| {
                            if on {
                                button.primary()
                            } else {
                                button.outline()
                            }
                        })
                        .selected(on)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.set_coverage(coverage, cx)),
                        )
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
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(TITLE),
                            )
                            .child(div().text_sm().text_color(muted).child(count)),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.query).small().cleanable(true).prefix(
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
                    .child(self.render_list(cx))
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
        Shortcut {
            group: group.to_owned().into(),
            title: title.to_owned().into(),
            keys: keys
                .split_whitespace()
                .map(|key| Keystroke::parse_with_os(key, OperatingSystem::Linux).unwrap())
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
