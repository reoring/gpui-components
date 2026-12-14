//! Notification center: caller-grouped updates, unread filtering and local read/dismiss actions.
//! Each update says what it is about, who or what sent it and when, in the caller's words, and
//! whether it reports a success, a warning or a failure by icon and word as well as colour. An
//! update the application can act on (retry an export, open a review) carries that one action.
//!
//! # Use
//! Mount `cx.new(|_| NotificationCenter::new(notifications))` under the Kit `Root`, in a sized
//! region. Subscribe to `NotificationEvent` to persist changes; the view applies them locally
//! first. Notification ids are unique. Group labels, senders, times and wording come from the
//! caller: no clock or implicit Today/Earlier calculation. `notifications()` exposes the current
//! snapshot and `set_notifications()` replaces it. `NotificationEvent::Action` asks the
//! application to perform a notification's action; the view only marks the notification read.
//!
//! # Adapt
//! Change row content, icons, `KIND_*` words or the two empty-state messages. Groups follow first
//! appearance in the supplied list, even if a group occurs noncontiguously; rows retain their
//! order within it. Mark all read includes hidden notifications; dismiss removes exactly one id.
//! All and Unread each keep their own scroll position. Accessibility ids start with
//! `notifications.`.
//!
//! # Keys
//! Kit tabs and buttons are keyboard-focusable. Enter/Space activates the focused action.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, EventEmitter, FontFeatures, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollHandle, SharedString, Styled as _, Window, div, rems,
};

const TITLE: &str = "Notifications";
/// The word said, and shown beside the sender, for an update that is not plain information.
const KIND_SUCCESS: &str = "Done";
const KIND_WARNING: &str = "Needs attention";
const KIND_FAILURE: &str = "Failed";
/// Said before an unread notification's details.
const UNREAD: &str = "Unread";
/// Side of a row's kind mark, in rems (32 px at a 16 px rem).
const MARK: f32 = 2.0;
/// Side of the unread dot, in rems (8 px at a 16 px rem).
const DOT: f32 = 0.5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    pub id: u64,
    pub title: SharedString,
    pub detail: SharedString,
    pub group: SharedString,
    pub unread: bool,
    /// Who or what sent it, e.g. "Grace Hopper" or "Export service"; `None` draws none.
    pub from: Option<SharedString>,
    /// When, already formatted by the caller, e.g. "9:41" or "Yesterday"; `None` draws none.
    pub time: Option<SharedString>,
    pub kind: NotificationKind,
    /// The label of the one action the application offers, e.g. "Retry export"; pressing it
    /// emits [`NotificationEvent::Action`].
    pub action: Option<SharedString>,
}

/// What a notification reports, drawn by icon and word as well as colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotificationKind {
    #[default]
    Info,
    Success,
    Warning,
    Failure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Unread,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationEvent {
    Read(u64),
    AllRead(Vec<u64>),
    Dismissed(u64),
    FilterChanged(Filter),
    /// The notification's action was pressed; it was marked read first (with `Read`) if unread.
    Action(u64),
}
pub struct Group<'a> {
    pub label: &'a SharedString,
    pub items: Vec<&'a Notification>,
}

pub fn unread_count(items: &[Notification]) -> usize {
    items.iter().filter(|item| item.unread).count()
}
pub fn filtered(items: &[Notification], filter: Filter) -> impl Iterator<Item = &Notification> {
    items
        .iter()
        .filter(move |item| filter == Filter::All || item.unread)
}
/// Group only the filtered rows, retaining first group appearance and order within each group.
pub fn groups(items: &[Notification], filter: Filter) -> Vec<Group<'_>> {
    let mut positions = HashMap::new();
    let mut groups: Vec<Group<'_>> = Vec::new();
    for item in filtered(items, filter) {
        let ix = *positions.entry(item.group.as_ref()).or_insert_with(|| {
            groups.push(Group {
                label: &item.group,
                items: Vec::new(),
            });
            groups.len() - 1
        });
        groups[ix].items.push(item);
    }
    groups
}
/// True only for an unread id which actually changed.
pub fn mark_read(items: &mut [Notification], id: u64) -> bool {
    let Some(item) = items.iter_mut().find(|item| item.id == id && item.unread) else {
        return false;
    };
    item.unread = false;
    true
}
pub fn dismiss(items: &mut Vec<Notification>, id: u64) -> bool {
    let Some(ix) = items.iter().position(|item| item.id == id) else {
        return false;
    };
    items.remove(ix);
    true
}

/// The word for a kind other than plain information.
fn kind_word(kind: NotificationKind) -> Option<&'static str> {
    match kind {
        NotificationKind::Info => None,
        NotificationKind::Success => Some(KIND_SUCCESS),
        NotificationKind::Warning => Some(KIND_WARNING),
        NotificationKind::Failure => Some(KIND_FAILURE),
    }
}

/// What assistive technology says after a row's title: unread, its kind, sender, time and
/// detail, in that order, leaving out what is missing.
fn row_description(item: &Notification) -> SharedString {
    let parts = [
        item.unread.then_some(UNREAD),
        kind_word(item.kind),
        item.from.as_deref(),
        item.time.as_deref(),
        Some(item.detail.as_ref()).filter(|detail| !detail.is_empty()),
    ];
    parts
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
        .into()
}

/// Figures of equal width, so times line up down the list.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

pub struct NotificationCenter {
    items: Vec<Notification>,
    filter: Filter,
    /// Where each filter's list is scrolled to, indexed by `filter as usize`; switching back
    /// returns to the same place.
    scroll: [ScrollHandle; 2],
}
impl EventEmitter<NotificationEvent> for NotificationCenter {}
impl NotificationCenter {
    pub fn new(items: Vec<Notification>) -> Self {
        Self {
            items,
            filter: Filter::All,
            scroll: [ScrollHandle::new(), ScrollHandle::new()],
        }
    }
    pub fn notifications(&self) -> &[Notification] {
        &self.items
    }
    /// Replace the notifications, e.g. after an action changed one. The filter and each
    /// filter's scroll position stay.
    pub fn set_notifications(&mut self, items: Vec<Notification>, cx: &mut Context<Self>) {
        self.items = items;
        cx.notify();
    }
    fn read_all(&mut self, cx: &mut Context<Self>) {
        let mut ids = Vec::new();
        for item in &mut self.items {
            if item.unread {
                item.unread = false;
                ids.push(item.id);
            }
        }
        if !ids.is_empty() {
            cx.emit(NotificationEvent::AllRead(ids));
            cx.notify();
        }
    }
    fn act(&mut self, id: u64, cx: &mut Context<Self>) {
        if mark_read(&mut self.items, id) {
            cx.emit(NotificationEvent::Read(id));
        }
        cx.emit(NotificationEvent::Action(id));
        cx.notify();
    }
    /// The kind's icon and its colour: a bell for information, then check, triangle and cross.
    fn kind_mark(&self, item: &Notification, cx: &Context<Self>) -> (IconName, Hsla) {
        let theme = cx.theme();
        match item.kind {
            NotificationKind::Info if item.unread => (IconName::Bell, theme.foreground),
            NotificationKind::Info => (IconName::Bell, theme.muted_foreground),
            NotificationKind::Success => (IconName::CircleCheck, theme.success),
            NotificationKind::Warning => (IconName::TriangleAlert, theme.warning),
            NotificationKind::Failure => (IconName::CircleX, theme.danger),
        }
    }
    /// One notification: its kind's mark, then the title with the time apart from it, the
    /// sender and the kind's word, the detail wrapped, and its action. Read and dismiss sit at
    /// the trailing edge and keep their place whether or not the row is unread.
    fn row(&self, item: &Notification, cx: &Context<Self>) -> impl IntoElement {
        let id = item.id;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (icon, tone) = self.kind_mark(item, cx);
        let kind = kind_word(item.kind);
        let has_byline = kind.is_some() || item.from.is_some();
        h_flex()
            .id(("notification", id))
            .accessibility_id(SharedString::from(format!("notifications.item.{id}")))
            .role(Role::ListItem)
            .aria_label(item.title.clone())
            .aria_description(row_description(item))
            .flex_shrink_0()
            .items_start()
            .gap_3()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_shrink_0()
                    .size(rems(MARK))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius_full())
                    .bg(theme.muted)
                    .child(Icon::new(icon).small().text_color(tone)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap_2()
                            .when(item.unread, |line| {
                                line.child(
                                    div()
                                        .flex_shrink_0()
                                        .mt(rems(0.375))
                                        .size(rems(DOT))
                                        .rounded(theme.radius_full())
                                        .bg(theme.primary),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_sm()
                                    .font_weight(if item.unread {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(item.title.clone()),
                            )
                            .when_some(item.time.clone(), |line, time| {
                                line.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_features(tabular_figures())
                                        .text_color(muted)
                                        .child(time),
                                )
                            }),
                    )
                    .when(has_byline, |body| {
                        body.child(
                            h_flex()
                                .gap_1p5()
                                .text_xs()
                                .text_color(muted)
                                .when_some(kind, |line, word| {
                                    line.child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(tone)
                                            .child(word),
                                    )
                                })
                                .when(kind.is_some() && item.from.is_some(), |line| {
                                    line.child("·")
                                })
                                .when_some(item.from.clone(), |line, from| {
                                    line.child(div().min_w_0().truncate().child(from))
                                }),
                        )
                    })
                    .when(!item.detail.is_empty(), |body| {
                        body.child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(item.detail.clone()),
                        )
                    })
                    .when_some(item.action.clone(), |body, action| {
                        body.child(
                            div().pt_1().child(
                                Button::new(("notification-action", id))
                                    .accessibility_id(SharedString::from(format!(
                                        "notifications.action.{id}"
                                    )))
                                    .small()
                                    .when(item.kind == NotificationKind::Failure, |button| {
                                        button.primary()
                                    })
                                    .label(action)
                                    .on_click(cx.listener(move |this, _, _, cx| this.act(id, cx))),
                            ),
                        )
                    }),
            )
            .child(
                Button::new(("read-notification", id))
                    .accessibility_id(SharedString::from(format!("notifications.read.{id}")))
                    .accessibility_label(SharedString::from(format!(
                        "Mark “{}” as read",
                        item.title
                    )))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Check)
                    .tooltip(if item.unread {
                        "Mark as read"
                    } else {
                        "Already read"
                    })
                    .disabled(!item.unread)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if mark_read(&mut this.items, id) {
                            cx.emit(NotificationEvent::Read(id));
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new(("dismiss-notification", id))
                    .accessibility_id(SharedString::from(format!("notifications.dismiss.{id}")))
                    .accessibility_label(SharedString::from(format!("Dismiss “{}”", item.title)))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Dismiss notification")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if dismiss(&mut this.items, id) {
                            cx.emit(NotificationEvent::Dismissed(id));
                            cx.notify();
                        }
                    })),
            )
    }
}
impl Render for NotificationCenter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let unread = unread_count(&self.items);
        let groups = groups(&self.items, self.filter);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let list_id = match self.filter {
            Filter::All => "notification-list-all",
            Filter::Unread => "notification-list-unread",
        };
        v_flex()
            .size_full()
            .gap_5()
            .child(
                h_flex()
                    .justify_between()
                    .gap_4()
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .id("notifications-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label(TITLE)
                                    .text_2xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(TITLE),
                            )
                            .child(
                                div()
                                    .id("notifications-summary")
                                    .role(Role::Status)
                                    .aria_label(format!(
                                        "{} unread, {} total",
                                        unread,
                                        self.items.len()
                                    ))
                                    .text_sm()
                                    .font_features(tabular_figures())
                                    .text_color(muted)
                                    .child(format!(
                                        "{} unread · {} total",
                                        unread,
                                        self.items.len()
                                    )),
                            ),
                    )
                    .child(
                        Button::new("read-all")
                            .accessibility_id("notifications.read-all")
                            .small()
                            .icon(IconName::Check)
                            .label("Mark all read")
                            .disabled(unread == 0)
                            .on_click(cx.listener(|this, _, _, cx| this.read_all(cx))),
                    ),
            )
            .child(
                TabBar::new("notification-filter")
                    .underline()
                    .selected_index(usize::from(self.filter == Filter::Unread))
                    .child(Tab::new().label("All"))
                    .child(Tab::new().label(format!("Unread ({unread})")))
                    .on_click(cx.listener(|this, ix, _, cx| {
                        this.filter = if *ix == 0 {
                            Filter::All
                        } else {
                            Filter::Unread
                        };
                        cx.emit(NotificationEvent::FilterChanged(this.filter));
                        cx.notify();
                    })),
            )
            .child(if groups.is_empty() {
                Empty::new()
                    .header(
                        EmptyHeader::new()
                            .media(EmptyMedia::new().child(Icon::new(IconName::Check).large()))
                            .title(EmptyTitle::new().child(if self.items.is_empty() {
                                "You're all caught up"
                            } else {
                                "No unread notifications"
                            }))
                            .description(EmptyDescription::new().child(if self.items.is_empty() {
                                "New updates will appear here."
                            } else {
                                "Switch to All to revisit your updates."
                            })),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .id(list_id)
                    .role(Role::List)
                    .aria_label(TITLE)
                    .track_scroll(&self.scroll[self.filter as usize])
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_5()
                    .children(groups.iter().map(|group| {
                        v_flex()
                            .id(SharedString::from(format!(
                                "notification-group-{}",
                                group.label
                            )))
                            .role(Role::Group)
                            .aria_label(group.label.clone())
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child(group.label.clone()),
                            )
                            .children(group.items.iter().map(|item| self.row(item, cx)))
                    }))
                    .into_any_element()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Filter, Notification, NotificationKind, dismiss, filtered, groups, mark_read,
        row_description, unread_count,
    };
    fn items() -> Vec<Notification> {
        [
            (1, "Today", true),
            (2, "Earlier", false),
            (3, "Today", false),
            (4, "Earlier", true),
        ]
        .into_iter()
        .map(|(id, group, unread)| Notification {
            id,
            title: "Title".into(),
            detail: "Detail".into(),
            group: group.into(),
            unread,
            ..Notification::default()
        })
        .collect()
    }
    #[test]
    fn groups_preserve_first_appearance_and_row_order() {
        let items = items();
        let grouped = groups(&items, Filter::All);
        assert_eq!(
            grouped.iter().map(|g| g.label.as_ref()).collect::<Vec<_>>(),
            ["Today", "Earlier"]
        );
        assert_eq!(
            grouped[0].items.iter().map(|n| n.id).collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(
            grouped[1].items.iter().map(|n| n.id).collect::<Vec<_>>(),
            [2, 4]
        );
    }
    #[test]
    fn counts_filters_and_empty_groups() {
        let items = items();
        assert_eq!(unread_count(&items), 2);
        assert_eq!(
            filtered(&items, Filter::Unread)
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            [1, 4]
        );
        assert_eq!(filtered(&items, Filter::All).count(), 4);
        assert!(groups(&[], Filter::All).is_empty());
        assert_eq!(unread_count(&[]), 0);
        assert!(groups(&items[1..3], Filter::Unread).is_empty());
    }
    #[test]
    fn read_and_dismiss_change_only_the_named_item_and_are_idempotent() {
        let mut items = items();
        assert!(mark_read(&mut items, 1));
        assert!(!mark_read(&mut items, 1));
        assert!(!mark_read(&mut items, 99));
        assert_eq!(unread_count(&items), 1);
        assert!(dismiss(&mut items, 4));
        assert!(!dismiss(&mut items, 4));
        assert_eq!(unread_count(&items), 0);
        assert_eq!(items.iter().map(|n| n.id).collect::<Vec<_>>(), [1, 2, 3]);
    }
    #[test]
    fn the_description_says_state_kind_sender_time_and_detail_leaving_out_what_is_missing() {
        let mut item = items().remove(0);
        assert_eq!(row_description(&item), "Unread, Detail");
        item.unread = false;
        item.kind = NotificationKind::Failure;
        item.from = Some("Export service".into());
        item.time = Some("9:41".into());
        assert_eq!(
            row_description(&item),
            "Failed, Export service, 9:41, Detail"
        );
        item.detail = "".into();
        item.kind = NotificationKind::Info;
        assert_eq!(row_description(&item), "Export service, 9:41");
    }
}
