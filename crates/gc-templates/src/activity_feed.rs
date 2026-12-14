//! Activity feed: who did what and when, newest first, as one block of a column. Each entry
//! names its actor (a person by their initials, an agent by a bot mark, so the kind never depends
//! on colour), says what happened in the application's words and when, in the application's
//! format. An entry whose subject can be opened is a button; one that cannot says why, or is
//! plain text. Under the entries the feed asks for older ones, shows that they are loading, or
//! says why they did not come and offers to try again.
//!
//! [`ActivityFeed`] is plain data in, events out: the application gives [`ActivityItem`]s (a
//! stable id, an [`Actor`], a summary, a formatted time and its [`Navigation`]) and a [`More`]
//! state, and hears [`ActivityFeedEvent::Open`] with an entry's id and
//! [`ActivityFeedEvent::RequestMore`]. The feed never fetches, never reads a clock and never
//! decides who may open what: an entry is openable only when the application says so.
//!
//! # Use
//!
//! The feed has the height of its content and does not scroll: mount it in a column that does,
//! or give it a few entries in a fixed slot.
//!
//! ```ignore
//! let feed = cx.new(ActivityFeed::new);
//! feed.update(cx, |feed, cx| {
//!     feed.set_heading(Some("Recent activity".into()), cx);
//!     feed.set_items(items, cx); // newest first
//!     feed.set_more(More::Available, cx);
//! });
//! cx.subscribe(&feed, |this, feed, event: &ActivityFeedEvent, cx| match event {
//!     ActivityFeedEvent::Open(id) => this.open_activity(id, cx), // then maybe set_current
//!     // The feed already shows "Loading": answer with set_items, then set_more.
//!     ActivityFeedEvent::RequestMore => this.load_older(feed, cx),
//! })
//! .detach();
//! // In render, inside a column that scrolls:
//! div().id("column").size_full().overflow_y_scroll().child(feed.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are from the Kit's default set.
//!
//! # Adapt
//!
//! - The copy is in constants: `LABEL` (the feed's accessible name without a heading), `EMPTY`,
//!   `MORE`, `LOADING`, `RETRY`, `AGENT` (said after an agent's entry).
//! - A summary is the application's sentence after the actor's name ("edited Project Atlas");
//!   the feed wraps it and never cuts it. Group entries by day in the application, one feed per
//!   group with its heading, if you need groups.
//! - Sizes: `NAME_SIZE`, `SUMMARY_SIZE`, `TIME_SIZE` (in rems); the avatar uses the Kit's small
//!   size.
//! - Accessibility ids are `activity-feed.item.<id>` and `activity-feed.more`; change the prefix
//!   when a window holds two feeds.
//!
//! # Keys
//!
//! An entry that opens is a button: Tab reaches it, Enter or Space opens it. While one has the
//! focus, Up and Down move to the previous and next openable entry, Home and End to the first
//! and last. Up from Show more returns to the last entry. Show more and Retry are Kit buttons.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::component::avatar::Avatar;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, ThemeStyled as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, EventEmitter, FocusHandle, FontFeatures, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, rems,
};

/// The feed's accessible name when it has no heading.
const LABEL: &str = "Activity";
const EMPTY: &str = "No activity yet";
const MORE: &str = "Show more";
const LOADING: &str = "Loading more…";
const RETRY: &str = "Retry";
/// Said after an agent's entry, so the kind is heard as well as seen.
const AGENT: &str = "Agent";
/// The actor's name and the summary, in rems (13 px at a 16 px rem).
const NAME_SIZE: f32 = 0.8125;
const SUMMARY_SIZE: f32 = 0.8125;
/// The time, in rems (12 px at a 16 px rem), drawn with tabular figures.
const TIME_SIZE: f32 = 0.75;
/// The group every entry sets, so its open mark appears while the pointer is over it.
const ROW_GROUP: &str = "activity-feed-row";

/// One thing that happened. `id` is stable: focus, the current entry and element ids are keyed
/// by it.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityItem {
    pub id: SharedString,
    pub actor: Actor,
    /// What happened, said after the actor's name, e.g. "edited Project Atlas".
    pub summary: SharedString,
    /// When, already formatted by the application, e.g. "2 min ago" or "Dec 14".
    pub time: SharedString,
    pub navigation: Navigation,
}

/// Who did it. Only an identified actor has an entry: the feed never makes one up.
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    pub name: SharedString,
    pub kind: ActorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorKind {
    Person,
    Agent,
}

/// Whether the entry's subject can be opened from here.
#[derive(Clone, Debug, PartialEq)]
pub enum Navigation {
    /// The entry is a button that reports [`ActivityFeedEvent::Open`].
    Available,
    /// It cannot be opened, and why ("No access", "Deleted"), said under the summary.
    Unavailable(SharedString),
    /// There is nothing to open: the entry is plain text.
    None,
}

/// Older entries beyond the ones given.
#[derive(Clone, Debug, PartialEq)]
pub enum More {
    /// There are none, or the application does not page.
    None,
    /// There are more: Show more asks for them.
    Available,
    /// They were asked for and have not come yet.
    Loading,
    /// Asking for them failed, and why; Retry asks again.
    Failed(SharedString),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ActivityFeedEvent {
    /// An entry whose navigation is [`Navigation::Available`] was pressed: its id.
    Open(SharedString),
    /// Show more or Retry was pressed. The feed already shows [`More::Loading`]; answer with
    /// [`ActivityFeed::set_items`] and [`ActivityFeed::set_more`].
    RequestMore,
}

pub struct ActivityFeed {
    items: Vec<ActivityItem>,
    heading: Option<SharedString>,
    more: More,
    current: Option<SharedString>,
    /// One per openable entry, kept across `set_items` so the focus survives an update.
    focus: HashMap<SharedString, FocusHandle>,
}

impl EventEmitter<ActivityFeedEvent> for ActivityFeed {}

impl ActivityFeed {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            items: Vec::new(),
            heading: None,
            more: More::None,
            current: None,
            focus: HashMap::new(),
        }
    }

    /// Replace the entries, newest first. An entry that stays keeps its focus.
    pub fn set_items(&mut self, items: Vec<ActivityItem>, cx: &mut Context<Self>) {
        let mut kept = std::mem::take(&mut self.focus);
        self.focus = items
            .iter()
            .filter(|item| item.navigation == Navigation::Available)
            .map(|item| {
                let handle = kept
                    .remove(&item.id)
                    .unwrap_or_else(|| cx.focus_handle().tab_stop(true));
                (item.id.clone(), handle)
            })
            .collect();
        self.items = items;
        cx.notify();
    }

    /// The line above the entries, also the feed's accessible name; `None` draws none.
    pub fn set_heading(&mut self, heading: Option<SharedString>, cx: &mut Context<Self>) {
        self.heading = heading;
        cx.notify();
    }

    pub fn set_more(&mut self, more: More, cx: &mut Context<Self>) {
        self.more = more;
        cx.notify();
    }

    /// The entry whose subject is open now, marked as selected; `None` marks none.
    pub fn set_current(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        self.current = id;
        cx.notify();
    }

    pub fn items(&self) -> &[ActivityItem] {
        &self.items
    }

    fn request_more(&mut self, cx: &mut Context<Self>) {
        if matches!(self.more, More::Available | More::Failed(_)) {
            self.more = More::Loading;
            cx.emit(ActivityFeedEvent::RequestMore);
            cx.notify();
        }
    }

    /// Up, Down, Home and End among the openable entries while one of them, or Show more, has
    /// the focus.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let openable: Vec<&FocusHandle> = self
            .items
            .iter()
            .filter_map(|item| self.focus.get(&item.id))
            .collect();
        let current = openable.iter().position(|focus| focus.is_focused(window));
        if let Some(target) = moved(current, openable.len(), &event.keystroke.key) {
            window.focus(openable[target], cx);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

/// Where Up, Down, Home or End moves among `len` openable entries from the focused one
/// (`None`: the focus is elsewhere in the feed, on Show more). `None` when the key does not
/// move.
fn moved(current: Option<usize>, len: usize, key: &str) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let target = match (key, current) {
        ("down", Some(ix)) => (ix + 1).min(last),
        ("up", Some(ix)) => ix.saturating_sub(1),
        ("up" | "end", None) | ("end", Some(_)) => last,
        ("home", _) => 0,
        _ => return None,
    };
    (current != Some(target)).then_some(target)
}

/// What assistive technology says for an entry: its actor, what happened, and when.
fn entry_label(item: &ActivityItem) -> SharedString {
    format!("{} {}, {}", item.actor.name, item.summary, item.time).into()
}

/// What is said after the label: the actor's kind when it is an agent, and why the entry cannot
/// be opened.
fn entry_description(item: &ActivityItem) -> Option<SharedString> {
    let agent = (item.actor.kind == ActorKind::Agent).then_some(AGENT);
    let reason = match &item.navigation {
        Navigation::Unavailable(reason) => Some(reason.as_ref()),
        _ => None,
    };
    match (agent, reason) {
        (Some(agent), Some(reason)) => Some(format!("{agent}. {reason}").into()),
        (Some(agent), None) => Some(agent.into()),
        (None, Some(reason)) => Some(SharedString::from(reason.to_owned())),
        (None, None) => None,
    }
}

/// Figures of equal width, so times line up down the feed.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

impl ActivityFeed {
    fn avatar(&self, actor: &Actor, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match actor.kind {
            ActorKind::Person => Avatar::new()
                .name(actor.name.clone())
                .small()
                .into_any_element(),
            // No name: the bot mark stays instead of initials, on the primary fill.
            ActorKind::Agent => Avatar::new()
                .small()
                .placeholder(Icon::new(IconName::Bot))
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
                .border_color(theme.primary)
                .into_any_element(),
        }
    }

    /// One entry: avatar, then the actor and the time on one line, the summary wrapped under
    /// them and, when it cannot be opened, why. An openable entry is a button whose open mark
    /// shows on hover and focus in space reserved for it, so nothing moves.
    fn entry(&self, item: &ActivityItem, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let current = self.current.as_ref() == Some(&item.id);
        let focus = self.focus.get(&item.id);
        let focused = focus.is_some_and(|focus| focus.is_focused(window));
        let opens = focus.is_some();
        let (ink, muted) = if current {
            (
                theme.sidebar_accent_foreground,
                theme.sidebar_accent_foreground,
            )
        } else {
            (theme.foreground, theme.muted_foreground)
        };
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(rems(NAME_SIZE))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .child(item.actor.name.clone());
        let time = div()
            .flex_shrink_0()
            .text_size(rems(TIME_SIZE))
            .font_features(tabular_figures())
            .text_color(muted)
            .child(item.time.clone());
        let unavailable = match &item.navigation {
            Navigation::Unavailable(reason) => Some(reason.clone()),
            _ => None,
        };
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(h_flex().w_full().gap_2().child(name).child(time))
            .child(
                div()
                    .w_full()
                    .whitespace_normal()
                    .text_size(rems(SUMMARY_SIZE))
                    .text_color(ink)
                    .child(item.summary.clone()),
            )
            .when_some(unavailable, |text, reason| {
                text.child(
                    h_flex()
                        .gap_1()
                        .text_size(rems(TIME_SIZE))
                        .text_color(muted)
                        .child(Icon::new(IconName::Ban).xsmall())
                        .child(div().min_w_0().whitespace_normal().child(reason)),
                )
            });
        let row = div()
            .id(SharedString::from(format!("activity-feed-{}", item.id)))
            .accessibility_id(SharedString::from(format!(
                "activity-feed.item.{}",
                item.id
            )))
            .role(if opens { Role::Button } else { Role::ListItem })
            .aria_label(entry_label(item))
            .when_some(entry_description(item), |row, description| {
                row.aria_description(description)
            })
            .aria_selected(current)
            .group(ROW_GROUP)
            .w_full()
            .flex()
            .items_start()
            .gap_2p5()
            .px_2()
            .py_1p5()
            .rounded(theme.radius)
            .when(current, |row| row.bg(theme.sidebar_accent))
            .child(self.avatar(&item.actor, cx))
            .child(text);
        if let Some(focus) = focus {
            let id = item.id.clone();
            row.track_focus(focus)
                .cursor_pointer()
                .when(!current, |row| {
                    row.hover(|style| style.bg(theme.list_hover))
                })
                .when(focused, |row| row.focus_ring_style(window, cx))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(ActivityFeedEvent::Open(id.clone()))
                }))
                .child(
                    div()
                        .flex_shrink_0()
                        .self_center()
                        .when(!focused, |mark| mark.opacity(0.))
                        .group_hover(ROW_GROUP, |style| style.opacity(1.))
                        .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted)),
                )
                .into_any_element()
        } else {
            row.into_any_element()
        }
    }

    /// Under the entries: Show more, the loading line, or why older entries did not come with
    /// Retry. Nothing when there are no more.
    fn more(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let request = |label: &'static str| {
            Button::new("activity-feed-more")
                .accessibility_id("activity-feed.more")
                .ghost()
                .xsmall()
                .label(label)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.request_more(cx)))
        };
        let line = h_flex().w_full().gap_2().px_2().pt_1();
        match &self.more {
            More::None => None,
            More::Available => Some(line.child(request(MORE)).into_any_element()),
            More::Loading => Some(
                line.child(
                    h_flex()
                        .id("activity-feed-loading")
                        .role(Role::Status)
                        .aria_label(LOADING)
                        .gap_2()
                        .py_1()
                        .text_size(rems(TIME_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(Spinner::new().xsmall().color(theme.muted_foreground))
                        .child(LOADING),
                )
                .into_any_element(),
            ),
            More::Failed(reason) => Some(
                line.items_start()
                    .child(
                        h_flex()
                            .id("activity-feed-failed")
                            .role(Role::Status)
                            .aria_label(reason.clone())
                            .flex_1()
                            .min_w_0()
                            .items_start()
                            .gap_1p5()
                            .py_1()
                            .text_size(rems(TIME_SIZE))
                            .child(
                                Icon::new(IconName::CircleAlert)
                                    .xsmall()
                                    .text_color(theme.danger),
                            )
                            .child(div().min_w_0().whitespace_normal().child(reason.clone())),
                    )
                    .child(request(RETRY).icon(IconName::RefreshCw))
                    .into_any_element(),
            ),
        }
    }
}

impl Render for ActivityFeed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let label = self
            .heading
            .clone()
            .unwrap_or_else(|| SharedString::from(LABEL));
        let empty = self.items.is_empty() && self.more == More::None;
        let entries = self
            .items
            .iter()
            .map(|item| self.entry(item, window, cx))
            .collect::<Vec<_>>();
        v_flex()
            .id("activity-feed")
            .accessibility_id("activity-feed")
            .role(Role::List)
            .aria_label(label)
            .w_full()
            .gap_0p5()
            .on_key_down(cx.listener(Self::key))
            .when_some(self.heading.clone(), |feed, heading| {
                feed.child(
                    div()
                        .px_2()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(heading),
                )
            })
            .children(entries)
            .when(empty, |feed| {
                feed.child(
                    div()
                        .px_2()
                        .py_1p5()
                        .text_size(rems(SUMMARY_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(EMPTY),
                )
            })
            .children(self.more(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ActivityItem, Actor, ActorKind, Navigation, SharedString, entry_description, entry_label,
        moved,
    };

    fn item(kind: ActorKind, navigation: Navigation) -> ActivityItem {
        ActivityItem {
            id: "a1".into(),
            actor: Actor {
                name: "Mina Kato".into(),
                kind,
            },
            summary: "edited Project Atlas".into(),
            time: "2 min ago".into(),
            navigation,
        }
    }

    #[test]
    fn arrows_move_among_openable_entries_and_stop_at_the_ends() {
        assert_eq!(moved(Some(0), 3, "down"), Some(1));
        assert_eq!(moved(Some(2), 3, "down"), None);
        assert_eq!(moved(Some(1), 3, "up"), Some(0));
        assert_eq!(moved(Some(0), 3, "up"), None);
        assert_eq!(moved(Some(1), 3, "home"), Some(0));
        assert_eq!(moved(Some(0), 3, "end"), Some(2));
        assert_eq!(moved(Some(1), 3, "left"), None);
    }

    #[test]
    fn from_show_more_up_returns_to_the_last_entry() {
        assert_eq!(moved(None, 3, "up"), Some(2));
        assert_eq!(moved(None, 3, "end"), Some(2));
        assert_eq!(moved(None, 3, "home"), Some(0));
        assert_eq!(moved(None, 3, "down"), None);
        assert_eq!(moved(None, 0, "up"), None);
        assert_eq!(moved(Some(0), 0, "down"), None);
    }

    #[test]
    fn an_entry_is_named_by_actor_summary_and_time() {
        assert_eq!(
            entry_label(&item(ActorKind::Person, Navigation::Available)),
            "Mina Kato edited Project Atlas, 2 min ago"
        );
    }

    #[test]
    fn the_description_says_agent_and_why_it_cannot_open() {
        assert_eq!(
            entry_description(&item(ActorKind::Person, Navigation::Available)),
            None
        );
        assert_eq!(
            entry_description(&item(ActorKind::Agent, Navigation::None)),
            Some(SharedString::from("Agent"))
        );
        assert_eq!(
            entry_description(&item(
                ActorKind::Person,
                Navigation::Unavailable("No access".into())
            )),
            Some(SharedString::from("No access"))
        );
        assert_eq!(
            entry_description(&item(
                ActorKind::Agent,
                Navigation::Unavailable("Deleted".into())
            )),
            Some(SharedString::from("Agent. Deleted"))
        );
    }
}
