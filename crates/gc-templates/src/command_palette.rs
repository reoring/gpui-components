//! Command palette: an overlay with a query field above the application's commands, each row with
//! its icon, title and key hint, grouped while the query is empty and fuzzy-ranked as it is typed.
//!
//! The Kit's `Command` element draws the query field, the list and the highlight; this view
//! supplies the rows (the Kit's own filter is off), ranks them with [`rank`] and reports the
//! chosen id. It is its own entity: the owner creates it when the palette opens, renders it above
//! everything else and drops it on its first event.
//!
//! # Use
//!
//! ```ignore
//! // Open (the owner holds `palette: Option<(Entity<CommandPalette>, Subscription)>`):
//! let palette = cx.new(|cx| CommandPalette::new(items, window, cx));
//! let subscription = cx.subscribe_in(&palette, window, |this, _, event, window, cx| {
//!     this.palette = None; // every event closes it
//!     if let CommandPaletteEvent::Chosen(id) = event {
//!         this.run_command(id, window, cx);
//!     }
//!     cx.notify();
//! });
//! palette.update(cx, |palette, cx| palette.focus(window, cx));
//! self.palette = Some((palette, subscription));
//! // In render, the last child of a root that fills the window:
//! root.children(self.palette.as_ref().map(|(palette, _)| deferred(palette.clone()).with_priority(1)))
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons outside the Kit's default set need the application's asset source (or
//! `gpui_kit::assets::AllAssets`).
//!
//! # Adapt
//!
//! - [`PaletteItem`]: one per command the application offers right now; leave out the commands
//!   that do not apply in the current state rather than disabling them.
//! - `PLACEHOLDER`, `EMPTY`: the wording; `WIDTH`, `TOP`, `MAX_HEIGHT`: the geometry.
//! - [`fuzzy_score`]: the weights `SCORE_MATCH`, `BONUS_CONSECUTIVE`, `BONUS_WORD_START`,
//!   `PENALTY_GAP`.
//! - To show the key bound to an action instead of a fixed hint, build the row's `Kbd` with
//!   `Kbd::binding_for_action(action, None, window)` in `row`.
//! - Run the chosen command after the palette is dropped, as above, not from the row: an action
//!   dispatched while the palette is open is handled with the palette focused.
//!
//! # Keys
//!
//! - Typing re-ranks the rows and highlights the first; Up and Down move the highlight; Enter or
//!   a click emits `Chosen` with the highlighted row's id.
//! - Escape emits `Dismissed` at once, even with a query typed (the Kit `Command` alone would
//!   clear the query first); so does a click on the backdrop.
//! - [`CommandPalette::focus`] puts the focus in the query field. Before either event the palette
//!   gives the focus back to whatever had it when the palette was created.

use std::cmp::Reverse;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::Cancel;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{ActiveTheme as _, Icon, IndexPath, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, Keystroke, MouseButton, ParentElement as _, Render, SharedString, Styled as _,
    Window, div, px, relative,
};

const WIDTH: f32 = 560.;
/// Distance of the palette from the top of the window.
const TOP: f32 = 72.;
const MAX_HEIGHT: f32 = 400.;
const PLACEHOLDER: &str = "Type a command…";
const EMPTY: &str = "No matching command";

const SCORE_MATCH: i32 = 16;
const BONUS_CONSECUTIVE: i32 = 24;
const BONUS_WORD_START: i32 = 20;
const PENALTY_GAP: i32 = 2;
const UNMATCHED: i32 = i32::MIN / 2;

/// One command the palette offers.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteItem {
    /// What `CommandPaletteEvent::Chosen` carries.
    pub id: SharedString,
    /// The row's text, and what the query is matched against.
    pub title: SharedString,
    /// The section the row is listed under while the query is empty.
    pub group: Option<SharedString>,
    pub icon: Option<IconName>,
    /// The shortcut shown at the end of the row.
    pub key: Option<Keystroke>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandPaletteEvent {
    /// Enter or a click on a row: the item's id.
    Chosen(SharedString),
    /// Escape or a click outside the palette.
    Dismissed,
}

/// Rows of one section: its heading and indices into the items, in display order.
pub type Section = (Option<SharedString>, Vec<usize>);

pub struct CommandPalette {
    state: Entity<CommandState>,
    items: Vec<PaletteItem>,
    sections: Vec<Section>,
    /// What had the focus when the palette was created.
    restore_focus: Option<FocusHandle>,
}

impl EventEmitter<CommandPaletteEvent> for CommandPalette {}

impl CommandPalette {
    pub fn new(items: Vec<PaletteItem>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            sections: sections("", &items),
            items,
            restore_focus: window.focused(cx),
        }
    }

    /// Focus the query field.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Replace the query, as if it had been typed.
    pub fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = SharedString::from(query.to_owned());
        self.state
            .update(cx, |state, cx| state.set_query(text, window, cx));
        self.rank(query, cx);
    }

    fn rank(&mut self, query: &str, cx: &mut Context<Self>) {
        self.sections = sections(query, &self.items);
        cx.notify();
    }

    fn confirm(&mut self, index: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self
            .sections
            .get(index.section)
            .and_then(|(_, rows)| rows.get(index.row))
            .map(|&ix| self.items[ix].id.clone());
        let event = chosen.map_or(CommandPaletteEvent::Dismissed, CommandPaletteEvent::Chosen);
        self.close(event, window, cx);
    }

    fn close(&mut self, event: CommandPaletteEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = &self.restore_focus {
            window.focus(handle, cx);
        }
        cx.emit(event);
    }
}

/// The palette's sections for `query`. While the query is empty: the items without a group, then
/// one section per group in order of first appearance, each in input order. Otherwise one section
/// of the matching items, best first ([`rank`] over the titles).
pub fn sections(query: &str, items: &[PaletteItem]) -> Vec<Section> {
    if !fold(query).is_empty() {
        let titles = items.iter().enumerate().map(|(ix, item)| (ix, &item.title));
        return vec![(None, rank(query, titles))];
    }
    let mut sections: Vec<Section> = vec![(None, Vec::new())];
    for (ix, item) in items.iter().enumerate() {
        match sections.iter_mut().find(|(group, _)| *group == item.group) {
            Some((_, rows)) => rows.push(ix),
            None => sections.push((item.group.clone(), vec![ix])),
        }
    }
    sections.retain(|(_, rows)| !rows.is_empty());
    sections
}

/// The items whose text matches `query`, best first: an exact match (ignoring case and
/// whitespace), then the texts it begins, then the rest by [`fuzzy_score`]; ties go to the shorter
/// text, then to the input order. An empty query keeps every item in input order.
pub fn rank<T, S: AsRef<str>>(query: &str, items: impl IntoIterator<Item = (T, S)>) -> Vec<T> {
    let query = fold(query);
    if query.is_empty() {
        return items.into_iter().map(|(item, _)| item).collect();
    }
    let mut scored: Vec<_> = items
        .into_iter()
        .enumerate()
        .filter_map(|(index, (item, text))| {
            let text = text.as_ref();
            let score = fuzzy_score(&query, text)?;
            let folded = fold(text);
            let tier = u8::from(folded.starts_with(&query)) + u8::from(folded == query);
            let key = (Reverse(tier), Reverse(score), text.chars().count(), index);
            Some((key, item))
        })
        .collect();
    scored.sort_by_key(|&(key, _)| key);
    scored.into_iter().map(|(_, item)| item).collect()
}

/// Score `query` as a case-insensitive subsequence of `candidate` (whitespace in the query is
/// ignored); `None` when it is not one. Higher is better: consecutive characters and word starts
/// (after a separator or at a camel hump) score more, gaps cost. The best alignment is found by
/// dynamic programming, not greedily.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let query: Vec<char> = fold(query).chars().collect();
    if query.is_empty() {
        return Some(0);
    }
    // (lowercase char, bonus for matching it)
    let mut chars: Vec<(char, i32)> = Vec::with_capacity(candidate.len());
    let mut prev: Option<char> = None;
    for c in candidate.chars() {
        let word_start =
            prev.is_none_or(|p| !p.is_alphanumeric() || (p.is_lowercase() && c.is_uppercase()));
        for (i, lower) in c.to_lowercase().enumerate() {
            let bonus = if i == 0 && word_start {
                BONUS_WORD_START
            } else {
                0
            };
            chars.push((lower, bonus));
        }
        prev = Some(c);
    }
    if query.len() > chars.len() {
        return None;
    }
    // `best[j]`: best score of the query prefix so far with its last character matched at `j`.
    let mut best = vec![UNMATCHED; chars.len()];
    for (i, &q) in query.iter().enumerate() {
        let mut next = vec![UNMATCHED; chars.len()];
        // max over k <= j-2 of best[k] - PENALTY_GAP * (j-1-k): the previous match, with a gap.
        let mut gapped = UNMATCHED;
        for (j, &(c, bonus)) in chars.iter().enumerate() {
            if j >= 2 {
                gapped = (gapped - PENALTY_GAP).max(best[j - 2] - PENALTY_GAP);
            }
            if c != q {
                continue;
            }
            let before = match (i, j) {
                (0, _) => 0,
                (_, 0) => UNMATCHED,
                _ => (best[j - 1] + BONUS_CONSECUTIVE).max(gapped),
            };
            if before > UNMATCHED / 2 {
                next[j] = before + SCORE_MATCH + bonus;
            }
        }
        best = next;
    }
    best.into_iter()
        .max()
        .filter(|&score| score > UNMATCHED / 2)
}

/// `text` as matching compares it: lowercase, without whitespace.
fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The Kit row of `item`: icon, title and key hint (a custom child owns the whole row).
fn row(item: &PaletteItem) -> CommandItem {
    let PaletteItem {
        title, icon, key, ..
    } = item.clone();
    CommandItem::new().label(title.clone()).child(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .flex_1()
            .gap_2()
            .items_center()
            .when_some(icon, |row, icon| {
                row.child(Icon::new(icon).size_4().text_color(muted))
            })
            .child(title.clone())
            .when_some(key.clone(), |row, key| row.child(Kbd::new(key).ml_auto()))
    })
}

impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_query = cx.entity().downgrade();
        let on_confirm = on_query.clone();
        let theme = cx.theme();
        // The frame below paints the rounded popover fill. A borderless `Command` would paint its
        // own square one, and `overflow_hidden` clips to a rectangle, so that fill would show past
        // the frame's corners.
        let mut command = Command::new(&self.state)
            .bordered(false)
            .bg(theme.transparent)
            .filterable(false)
            .placeholder(PLACEHOLDER)
            .max_h(px(MAX_HEIGHT))
            .empty(|_, _, cx| {
                div()
                    .p_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(EMPTY)
            })
            .on_query(move |query, _, cx| {
                on_query.update(cx, |this, cx| this.rank(query, cx)).ok();
            })
            .on_confirm(move |index, window, cx| {
                on_confirm
                    .update(cx, |this, cx| this.confirm(index, window, cx))
                    .ok();
            });
        // Ungrouped rows first: the Kit numbers that section 0, as `sections` does.
        for (group, rows) in &self.sections {
            let items = rows.iter().map(|&ix| row(&self.items[ix]));
            command = match group {
                None => command.items(items),
                Some(label) => command.group(CommandGroup::new().label(label.clone()).items(items)),
            };
        }

        div()
            .id("command-palette-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(TOP))
            .bg(theme.overlay)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close(CommandPaletteEvent::Dismissed, window, cx)
                }),
            )
            .child(
                v_flex()
                    .id("command-palette")
                    .w(px(WIDTH))
                    .max_w(relative(0.9))
                    .overflow_hidden()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .when(theme.shadow, |frame| frame.shadow_lg())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .capture_action(cx.listener(|this, _: &Cancel, window, cx| {
                        cx.stop_propagation();
                        this.close(CommandPaletteEvent::Dismissed, window, cx);
                    }))
                    .child(command),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{PaletteItem, fuzzy_score, rank, sections};

    fn ranked<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> {
        rank(query, texts.iter().map(|text| (*text, *text)))
    }

    #[test]
    fn exact_beats_prefix_beats_subsequence() {
        let texts = ["Share via Email", "Save All", "Save"];
        assert_eq!(
            ranked("save", &texts),
            ["Save", "Save All", "Share via Email"]
        );
        // A word-start subsequence can outscore a prefix; the prefix still comes first.
        assert!(fuzzy_score("ab", "Z aB").unwrap() > fuzzy_score("ab", "Abacus").unwrap());
        assert_eq!(ranked("ab", &["Z aB", "Abacus"]), ["Abacus", "Z aB"]);
        // An exact match comes before a prefix that scores higher.
        assert!(fuzzy_score("ab", "aBc").unwrap() > fuzzy_score("ab", "AB").unwrap());
        assert_eq!(ranked("ab", &["aBc", "AB"]), ["AB", "aBc"]);
    }

    #[test]
    fn matching_ignores_case_and_query_whitespace() {
        assert_eq!(ranked("SAVE ALL", &["Save All", "save as"]), ["Save All"]);
        assert!(fuzzy_score("ÉTÉ", "été").is_some());
    }

    #[test]
    fn non_matches_are_excluded() {
        assert_eq!(ranked("xyz", &["Save", "Open File"]), Vec::<&str>::new());
        assert_eq!(fuzzy_score("evas", "Save"), None);
        assert_eq!(fuzzy_score("toolong", "tool"), None);
    }

    #[test]
    fn best_alignment_and_word_starts_win() {
        let tight = fuzzy_score("tt", "Toggle Terminal").unwrap();
        let scattered = fuzzy_score("tt", "Settings").unwrap();
        assert!(tight > scattered, "{tight} <= {scattered}");
        assert!(fuzzy_score("ws", "WorkSpace").unwrap() > fuzzy_score("ws", "Wisps").unwrap());
    }

    #[test]
    fn ties_keep_shorter_text_then_input_order() {
        let ranked = rank("a", [(0, "ab"), (1, "a"), (2, "ac"), (3, "ad")]);
        assert_eq!(ranked, [1, 0, 2, 3]);
        assert_eq!(rank("", [(0, "b"), (1, "a")]), [0, 1]);
    }

    fn item(title: &str, group: Option<&str>) -> PaletteItem {
        PaletteItem {
            id: title.to_owned().into(),
            title: title.to_owned().into(),
            group: group.map(|group| group.to_owned().into()),
            icon: None,
            key: None,
        }
    }

    #[test]
    fn groups_show_only_while_the_query_is_empty() {
        let items = [
            item("Save", Some("File")),
            item("Zoom In", Some("View")),
            item("Quit", None),
            item("Save All", Some("File")),
        ];
        let headings = |query| {
            sections(query, &items)
                .into_iter()
                .map(|(group, rows)| (group.map(|g| g.to_string()), rows))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            headings(""),
            [
                (None, vec![2]),
                (Some("File".to_owned()), vec![0, 3]),
                (Some("View".to_owned()), vec![1]),
            ]
        );
        assert_eq!(headings("save"), [(None, vec![0, 3])]);
        assert_eq!(headings("  "), headings(""));
    }
}
