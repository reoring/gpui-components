//! Notification center: caller-grouped updates, unread filtering and local read/dismiss actions.
//!
//! # Use
//! Mount `cx.new(|_| NotificationCenter::new(notifications))` under the Kit `Root`, in a sized
//! region. Subscribe to `NotificationEvent` to persist changes; the view applies them locally
//! first. Notification ids are unique. Group labels and wording come from the caller: no clock
//! or implicit Today/Earlier calculation. `notifications()` exposes the current snapshot.
//!
//! # Adapt
//! Change row content, icons or the two empty-state messages. Groups follow first appearance in
//! the supplied list, even if a group occurs noncontiguously; rows retain their order within it.
//! Mark all read includes hidden notifications; dismiss removes exactly one id.
//!
//! # Keys
//! Kit tabs and buttons are keyboard-focusable. Enter/Space activates the focused action.

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: u64,
    pub title: SharedString,
    pub detail: SharedString,
    pub group: SharedString,
    pub unread: bool,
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

pub struct NotificationCenter {
    items: Vec<Notification>,
    filter: Filter,
}
impl EventEmitter<NotificationEvent> for NotificationCenter {}
impl NotificationCenter {
    pub fn new(items: Vec<Notification>) -> Self {
        Self {
            items,
            filter: Filter::All,
        }
    }
    pub fn notifications(&self) -> &[Notification] {
        &self.items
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
    fn row(&self, item: &Notification, cx: &Context<Self>) -> impl IntoElement {
        let id = item.id;
        let muted = cx.theme().muted_foreground;
        h_flex()
            .flex_shrink_0()
            .items_start()
            .gap_4()
            .py_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Icon::new(IconName::Bell)
                    .small()
                    .text_color(if item.unread {
                        cx.theme().foreground
                    } else {
                        muted
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if item.unread {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(item.title.clone()),
                    )
                    .child(div().text_sm().text_color(muted).child(item.detail.clone())),
            )
            .when(item.unread, |row| {
                row.child(Tag::secondary().xsmall().child("Unread"))
            })
            .child(
                Button::new(("read-notification", id))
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
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .gap_5()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Notifications"),
                            )
                            .child(div().text_sm().text_color(muted).child(format!(
                                "{} unread · {} total",
                                unread,
                                self.items.len()
                            ))),
                    )
                    .child(
                        Button::new("read-all")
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
                    .id("notification-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_5()
                    .children(groups.iter().map(|group| {
                        v_flex()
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
    use super::{Filter, Notification, dismiss, filtered, groups, mark_read, unread_count};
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
}
