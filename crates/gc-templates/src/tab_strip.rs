//! Tab strip: the open documents of an editor as the Kit's tab bar, pinned tabs first and without
//! a close button, a modified marker, a close button on the active tab (and on any tab under the
//! pointer), a right-click menu to pin, close or close the others, and an overflow menu listing
//! every tab when they do not fit.
//!
//! The strip shows what it was last given and changes nothing itself: a click, a close or a menu
//! choice is an event, and the application answers with [`TabStrip::set_tabs`]. Tabs whose titles
//! collide show their `detail` (a folder, a host) after the title.
//!
//! # Use
//!
//! ```ignore
//! let strip = cx.new(|_| TabStrip::new(tabs, Some(active_id)));
//! cx.subscribe(&strip, |this, _, event: &TabStripEvent, cx| match event {
//!     TabStripEvent::Activate(id) => this.activate(id, cx),
//!     TabStripEvent::Close(id) => this.close(id, cx),
//!     TabStripEvent::CloseOthers(id) => this.close_all_but(id, cx), // pinned tabs usually stay
//!     TabStripEvent::TogglePin(id) => this.toggle_pin(id, cx),
//! })
//! .detach();
//! // After any change: strip.update(cx, |strip, cx| strip.set_tabs(tabs, active, cx));
//! // In render, above the content:
//! v_flex().size_full().child(strip.clone()).child(div().flex_1().min_h_0().child(content))
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Tab icons and the pin icons are `gpui_kit::assets::IconName`s; `Pin` and `PinOff` are
//! outside the Kit's default icon set, so register `gpui_kit::assets::AllAssets` or an
//! `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - [`TabItem`]: add what a tab shows (a read-only lock, a colour) next to `pinned` and
//!   `modified`, and draw it in `prefix`.
//! - `tab_menu`: the right-click menu's items, each emitting one [`TabStripEvent`].
//! - `TAB_MAX_WIDTH`: where long titles start to truncate.
//!
//! # Keys
//!
//! A middle click closes an unpinned tab. Keyboard tab switching is the application's keymap:
//! bind its actions to [`TabStrip::set_tabs`] with the next active id.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Context, EventEmitter, InteractiveElement as _, IntoElement, MouseButton,
    MouseUpEvent, ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, WeakEntity,
    Window, div, px,
};

/// Longest title a tab shows before truncating; the overflow menu shows it whole.
const TAB_MAX_WIDTH: f32 = 240.;

/// One tab. `id` is the application's key for the document and must be unique in the strip.
#[derive(Clone, PartialEq)]
pub struct TabItem {
    pub id: SharedString,
    pub title: SharedString,
    /// Where the document lives, shown muted after the title only when another tab has the same
    /// title.
    pub detail: Option<SharedString>,
    pub icon: Option<IconName>,
    /// Pinned tabs form the leading group and have no close button.
    pub pinned: bool,
    /// Unsaved changes: a dot before the title.
    pub modified: bool,
}

pub enum TabStripEvent {
    /// The tab was clicked, or chosen in the overflow menu.
    Activate(SharedString),
    /// Close button, middle click or the menu's Close (never sent for a pinned tab).
    Close(SharedString),
    /// The menu's Close others, on this tab.
    CloseOthers(SharedString),
    /// The menu's Pin tab / Unpin tab.
    TogglePin(SharedString),
}

pub struct TabStrip {
    tabs: Vec<TabItem>,
    active: Option<SharedString>,
    scroll: ScrollHandle,
}

impl EventEmitter<TabStripEvent> for TabStrip {}

impl TabStrip {
    pub fn new(tabs: Vec<TabItem>, active: Option<SharedString>) -> Self {
        Self {
            tabs,
            active,
            scroll: ScrollHandle::new(),
        }
    }

    /// Replace the tabs and the active one; a newly active tab is scrolled into view.
    pub fn set_tabs(
        &mut self,
        tabs: Vec<TabItem>,
        active: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let moved = active != self.active;
        self.tabs = tabs;
        self.active = active;
        if moved && let Some(position) = self.active_position() {
            self.scroll.scroll_to_item(position);
        }
        cx.notify();
    }

    /// Where the active tab is drawn, in [`display_order`].
    fn active_position(&self) -> Option<usize> {
        let active = self.active.as_ref()?;
        display_order(&self.tabs)
            .into_iter()
            .position(|ix| &self.tabs[ix].id == active)
    }

    /// Pin marker, the tab's icon and the modified dot, before the title.
    fn prefix(item: &TabItem, cx: &App) -> Option<impl IntoElement + use<>> {
        if !item.pinned && item.icon.is_none() && !item.modified {
            return None;
        }
        let theme = cx.theme();
        Some(
            h_flex()
                .gap_1()
                .pl_2()
                .text_color(theme.muted_foreground)
                .when(item.pinned, |el| {
                    el.child(Icon::new(IconName::Pin).xsmall())
                })
                .when_some(item.icon, |el, icon| el.child(Icon::new(icon).xsmall()))
                .when(item.modified, |el| {
                    el.child(div().size_1p5().rounded_full().bg(theme.warning))
                }),
        )
    }
}

/// The order tabs are drawn in: pinned tabs first, each group in the order given.
fn display_order(tabs: &[TabItem]) -> Vec<usize> {
    let (pinned, unpinned): (Vec<usize>, Vec<usize>) =
        (0..tabs.len()).partition(|&ix| tabs[ix].pinned);
    pinned.into_iter().chain(unpinned).collect()
}

/// Per tab: whether it shows its detail, because another tab has the same title.
fn shows_detail(tabs: &[TabItem]) -> Vec<bool> {
    tabs.iter()
        .enumerate()
        .map(|(ix, tab)| {
            tab.detail.is_some()
                && tabs
                    .iter()
                    .enumerate()
                    .any(|(other, o)| other != ix && o.title == tab.title)
        })
        .collect()
}

/// The right-click menu of the tab `id`.
fn tab_menu(
    menu: PopupMenu,
    strip: &WeakEntity<TabStrip>,
    id: &SharedString,
    pinned: bool,
) -> PopupMenu {
    let emit = |event: fn(SharedString) -> TabStripEvent| {
        let (strip, id) = (strip.clone(), id.clone());
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            strip.update(cx, |_, cx| cx.emit(event(id.clone()))).ok();
        }
    };
    let pin = if pinned {
        PopupMenuItem::new("Unpin tab").icon(IconName::PinOff)
    } else {
        PopupMenuItem::new("Pin tab").icon(IconName::Pin)
    };
    menu.item(pin.on_click(emit(TabStripEvent::TogglePin)))
        .separator()
        .item(
            PopupMenuItem::new("Close")
                .icon(IconName::Close)
                .disabled(pinned)
                .on_click(emit(TabStripEvent::Close)),
        )
        .item(PopupMenuItem::new("Close others").on_click(emit(TabStripEvent::CloseOthers)))
}

impl Render for TabStrip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let strip = cx.entity().downgrade();
        let details = shows_detail(&self.tabs);
        let order = display_order(&self.tabs);
        let selected = self.active_position();
        let muted = cx.theme().muted_foreground;

        let tabs: Vec<Tab> = order
            .into_iter()
            .enumerate()
            .map(|(position, ix)| {
                let item = &self.tabs[ix];
                let active = selected == Some(position);
                let group = SharedString::from(format!("tab-strip-{position}"));
                let (id, pinned) = (item.id.clone(), item.pinned);
                let (activate, close, middle) = (id.clone(), id.clone(), id.clone());
                let menu_strip = strip.clone();
                Tab::new()
                    .label(item.title.clone())
                    .group(group.clone())
                    .when_some(Self::prefix(item, cx), |tab, prefix| tab.prefix(prefix))
                    .when_some(
                        item.detail.clone().filter(|_| details[ix]),
                        |tab, detail| {
                            tab.child(div().flex_shrink_0().ml_1().text_color(muted).child(detail))
                        },
                    )
                    // Over the title: right-clicking it opens the tab's menu. The bar takes only
                    // `Tab`s, so the menu lives on a child that covers the title.
                    .child(
                        div()
                            .id(("tab-menu", position))
                            .absolute()
                            .inset_0()
                            .context_menu(move |menu, _, _| {
                                tab_menu(menu, &menu_strip, &id, pinned)
                            }),
                    )
                    .when(!pinned, |tab| {
                        tab.suffix(
                            div()
                                .pr_1()
                                .when(!active, |el| {
                                    el.invisible().group_hover(group, |style| style.visible())
                                })
                                .child(
                                    Button::new(("close-tab", position))
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Close)
                                        .tooltip("Close tab")
                                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                            // The tab underneath would activate otherwise.
                                            cx.stop_propagation();
                                            cx.emit(TabStripEvent::Close(close.clone()));
                                        })),
                                ),
                        )
                    })
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(TabStripEvent::Activate(activate.clone()))
                    }))
                    .when(!pinned, |tab| {
                        tab.on_mouse_up(
                            MouseButton::Middle,
                            cx.listener(move |_, _: &MouseUpEvent, _, cx| {
                                cx.emit(TabStripEvent::Close(middle.clone()))
                            }),
                        )
                    })
            })
            .collect();

        TabBar::new("tab-strip")
            .small()
            .menu(true)
            .max_width(px(TAB_MAX_WIDTH))
            .track_scroll(&self.scroll)
            .when_some(selected, |bar, ix| bar.selected_index(ix))
            .children(tabs)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{TabItem, display_order, shows_detail};

    fn tab(title: &'static str, detail: Option<&'static str>, pinned: bool) -> TabItem {
        TabItem {
            id: format!("{}/{title}", detail.unwrap_or_default()).into(),
            title: title.into(),
            detail: detail.map(Into::into),
            icon: None,
            pinned,
            modified: false,
        }
    }

    #[test]
    fn pinned_tabs_lead_and_each_group_keeps_its_order() {
        let tabs = [
            tab("a", None, false),
            tab("b", None, true),
            tab("c", None, false),
            tab("d", None, true),
        ];
        assert_eq!(display_order(&tabs), [1, 3, 0, 2]);
    }

    #[test]
    fn only_colliding_titles_show_their_detail() {
        let tabs = [
            tab("mod.rs", Some("ui"), false),
            tab("mod.rs", Some("core"), false),
            tab("main.rs", Some("src"), false),
            tab("mod.rs", None, false),
        ];
        assert_eq!(shows_detail(&tabs), [true, true, false, false]);
    }
}
