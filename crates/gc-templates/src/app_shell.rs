//! Application shell: the frame of a desktop application — a resizable left column of panels with
//! collapsible headers, a main region, an optional resizable right column and a status bar with
//! left and right items.
//!
//! The shell lays out views the application owns; it draws none of their content. Each panel is a
//! [`Panel`] descriptor carrying its body as an `AnyView`, the main region is an `AnyView`, and
//! the status bar shows [`StatusItem`]s. Columns are the Kit's resizable panels: drag a divider to
//! resize a column or the panels stacked in it. A panel header's title collapses the panel to its
//! header. A side column is shown while it has panels: to hide one (a Toggle Sidebar command),
//! pass it an empty list with [`AppShell::set_panels`]; it comes back at the width it had.
//! A panel body fills the panel below its header and paints over the column's sidebar fill only
//! where it wants to.
//!
//! # Use
//!
//! ```ignore
//! let files = Panel {
//!     id: "files".into(),
//!     title: "Files".into(),
//!     actions: vec![PanelAction { id: "new".into(), icon: IconName::Plus, tooltip: "New file".into() }],
//!     collapsed: false,
//!     body: cx.new(|cx| FileTree::new(cx)).into(), // any view
//! };
//! let shell = cx.new(|cx| AppShell::new(vec![files], editor.into(), Vec::new(), cx));
//! shell.update(cx, |shell, cx| shell.set_status(left_items, right_items, cx));
//! cx.subscribe(&shell, |this, _, event: &AppShellEvent, cx| match event {
//!     AppShellEvent::PanelAction { panel, action } => this.run(panel, action, cx),
//!     AppShellEvent::StatusItemClicked(id) => this.status_clicked(id, cx),
//!     AppShellEvent::PanelToggled { panel, collapsed } => this.save_layout(panel, *collapsed),
//! })
//! .detach();
//! // The shell is the window's root view, or fills a parent with a definite size.
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; those outside the Kit's default set need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - Panel bodies and the main region: the application's views. Bodies read best at the
//!   shell's density: Kit `ListItem::new(id).text_sm()` rows in a `px_1().py_1()` column, and
//!   centred `text_sm` muted text when there is nothing to list. To show or hide an optional
//!   panel (a View menu), pass the new list to [`AppShell::set_panels`].
//! - `LEFT_WIDTH`, `RIGHT_WIDTH`, `MIN_*`: the starting widths and the limits of a drag. The
//!   shell keeps widths for as long as it lives; to restore them across runs, store the sizes
//!   `on_resize` reads and start from them.
//! - The window's title bar and menu bar stay outside the shell: put the Kit's `TitleBar` or
//!   `AppMenuBar` above it when the application draws its own.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{
    ActiveTheme as _, Icon, ResizablePanel, ResizableState, Sizable as _, h_flex, h_resizable,
    resizable_panel, v_flex, v_resizable,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyView, AppContext as _, ClickEvent, Context, Div, ElementId, Entity,
    EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

const LEFT_WIDTH: f32 = 240.;
const RIGHT_WIDTH: f32 = 260.;
const MIN_COLUMN_WIDTH: f32 = 160.;
const MIN_MAIN_WIDTH: f32 = 320.;
const HEADER_HEIGHT: f32 = 30.;
/// A collapsed panel: its header and the panel's bottom border.
const COLLAPSED_HEIGHT: f32 = HEADER_HEIGHT + 1.;
const MIN_PANEL_HEIGHT: f32 = 80.;

/// One panel of a side column. `id` must be unique in the shell.
pub struct Panel {
    pub id: SharedString,
    pub title: SharedString,
    /// Buttons at the right end of the header.
    pub actions: Vec<PanelAction>,
    /// Only the header shows; the body is not rendered.
    pub collapsed: bool,
    pub body: AnyView,
}

/// An icon button in a panel header; a click emits [`AppShellEvent::PanelAction`].
#[derive(Clone)]
pub struct PanelAction {
    pub id: SharedString,
    pub icon: IconName,
    pub tooltip: SharedString,
}

/// One status bar item. A clickable item is a button and emits
/// [`AppShellEvent::StatusItemClicked`]; an empty `text` with an icon is an icon button.
#[derive(Clone)]
pub struct StatusItem {
    pub id: SharedString,
    pub text: SharedString,
    pub icon: Option<IconName>,
    pub clickable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

pub enum AppShellEvent {
    /// A header title was clicked; the panel now shows only its header, or its body again.
    PanelToggled {
        panel: SharedString,
        collapsed: bool,
    },
    /// A header button.
    PanelAction {
        panel: SharedString,
        action: SharedString,
    },
    StatusItemClicked(SharedString),
}

struct Column {
    panels: Vec<Panel>,
    width: Pixels,
    /// The Kit state of the column's panel stack, and which panels were collapsed when it was
    /// made: another pattern needs a fresh state, the members differ.
    stack: Entity<ResizableState>,
    stack_for: Vec<bool>,
}

pub struct AppShell {
    left: Column,
    right: Column,
    main: AnyView,
    status: (Vec<StatusItem>, Vec<StatusItem>),
    /// The Kit state of the columns; rebuilt when a side column appears or goes.
    columns: Entity<ResizableState>,
}

impl EventEmitter<AppShellEvent> for AppShell {}

impl AppShell {
    /// An empty `left` or `right` leaves that column out.
    pub fn new(left: Vec<Panel>, main: AnyView, right: Vec<Panel>, cx: &mut Context<Self>) -> Self {
        let mut column = |panels, width| Column {
            panels,
            width: px(width),
            stack: cx.new(|_| ResizableState::default()),
            stack_for: Vec::new(),
        };
        Self {
            left: column(left, LEFT_WIDTH),
            right: column(right, RIGHT_WIDTH),
            main,
            status: (Vec::new(), Vec::new()),
            columns: cx.new(|_| ResizableState::default()),
        }
    }

    pub fn set_panels(&mut self, side: Side, panels: Vec<Panel>, cx: &mut Context<Self>) {
        let column = self.column_mut(side);
        let appears = column.panels.is_empty() != panels.is_empty();
        column.panels = panels;
        if appears {
            self.columns = cx.new(|_| ResizableState::default());
        }
        cx.notify();
    }

    pub fn set_status(
        &mut self,
        left: Vec<StatusItem>,
        right: Vec<StatusItem>,
        cx: &mut Context<Self>,
    ) {
        self.status = (left, right);
        cx.notify();
    }

    fn column(&self, side: Side) -> &Column {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    fn column_mut(&mut self, side: Side) -> &mut Column {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    fn toggle_panel(&mut self, side: Side, ix: usize, cx: &mut Context<Self>) {
        let panel = &mut self.column_mut(side).panels[ix];
        panel.collapsed = !panel.collapsed;
        let (panel, collapsed) = (panel.id.clone(), panel.collapsed);
        cx.emit(AppShellEvent::PanelToggled { panel, collapsed });
        cx.notify();
    }

    /// Keep the widths a divider drag settled on, so a hidden column comes back at them.
    fn remember_widths(&mut self, sizes: &[Pixels]) {
        if !self.left.panels.is_empty() {
            self.left.width = sizes.first().copied().unwrap_or(self.left.width);
        }
        if !self.right.panels.is_empty() {
            self.right.width = sizes.last().copied().unwrap_or(self.right.width);
        }
    }

    fn render_panel(&self, side: Side, ix: usize, cx: &mut Context<Self>) -> Div {
        let panel = &self.column(side).panels[ix];
        let theme = cx.theme();
        let chevron = if panel.collapsed {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        };
        let actions = panel.actions.iter().map(|action| {
            let (panel, id) = (panel.id.clone(), action.id.clone());
            Button::new(SharedString::from(format!("{panel}-{id}")))
                .ghost()
                .xsmall()
                .icon(action.icon)
                .tooltip(action.tooltip.clone())
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(AppShellEvent::PanelAction {
                        panel: panel.clone(),
                        action: id.clone(),
                    })
                }))
        });
        let header = h_flex()
            .h(px(HEADER_HEIGHT))
            .flex_shrink_0()
            .gap_1()
            .pl_2()
            .pr_1()
            .bg(theme.tab_bar)
            .when(!panel.collapsed, |el| el.border_b_1())
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(
                h_flex()
                    .id(SharedString::from(format!("panel-title-{}", panel.id)))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_1()
                    .cursor_pointer()
                    .child(Icon::new(chevron).xsmall())
                    .child(div().min_w_0().truncate().child(panel.title.clone()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.toggle_panel(side, ix, cx)
                    })),
            )
            .children(actions);
        // The status bar draws the line under a column's last panel.
        let last = ix + 1 == self.column(side).panels.len();
        let element = v_flex()
            .when(!last, |el| el.border_b_1())
            .border_color(theme.border)
            .child(header);
        if panel.collapsed {
            element.flex_none()
        } else {
            element
                .flex_1()
                .min_h_0()
                .child(div().flex_1().min_h_0().child(panel.body.clone()))
        }
    }

    /// A side column: its panels, with a Kit divider between expanded ones.
    fn render_column(&mut self, side: Side, cx: &mut Context<Self>) -> AnyElement {
        let collapsed: Vec<bool> = self
            .column(side)
            .panels
            .iter()
            .map(|p| p.collapsed)
            .collect();
        if self.column(side).stack_for != collapsed {
            let column = self.column_mut(side);
            column.stack = cx.new(|_| ResizableState::default());
            column.stack_for = collapsed.clone();
        }
        let groups = stack_members(&collapsed);
        let body = if groups.len() < 2 {
            let panels: Vec<Div> = (0..collapsed.len())
                .map(|ix| self.render_panel(side, ix, cx))
                .collect();
            v_flex().size_full().children(panels).into_any_element()
        } else {
            let members: Vec<ResizablePanel> = groups
                .into_iter()
                .map(|member| {
                    let headers = (member.len() - 1) as f32 * COLLAPSED_HEIGHT;
                    let panels: Vec<Div> =
                        member.map(|ix| self.render_panel(side, ix, cx)).collect();
                    resizable_panel()
                        .flex_col()
                        .size_range(px(MIN_PANEL_HEIGHT + headers)..Pixels::MAX)
                        .children(panels)
                })
                .collect();
            v_resizable(SharedString::from(format!("panel-stack-{side:?}")))
                .with_state(&self.column(side).stack)
                .children(members)
                .into_any_element()
        };
        div()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(body)
            .into_any_element()
    }

    fn side_column(&mut self, side: Side, cx: &mut Context<Self>) -> ResizablePanel {
        resizable_panel()
            .size(self.column(side).width)
            .size_range(px(MIN_COLUMN_WIDTH)..Pixels::MAX)
            .fixed()
            .child(self.render_column(side, cx))
    }

    fn status_item(&self, item: &StatusItem, cx: &mut Context<Self>) -> AnyElement {
        if item.clickable {
            let id = item.id.clone();
            Button::new(ElementId::from(item.id.clone()))
                .ghost()
                .xsmall()
                .when(!item.text.is_empty(), |button| {
                    button.label(item.text.clone())
                })
                .when_some(item.icon, |button, icon| button.icon(icon))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(AppShellEvent::StatusItemClicked(id.clone()))
                }))
                .into_any_element()
        } else {
            h_flex()
                .gap_1()
                .when_some(item.icon, |el, icon| el.child(Icon::new(icon).xsmall()))
                .child(item.text.clone())
                .into_any_element()
        }
    }
}

/// The Kit resizable members of a panel stack, as ranges of panel indices: one per expanded panel,
/// spanning it and the collapsed panels after it; collapsed panels before the first expanded one
/// join the first member. A collapsed panel therefore never gets a divider of its own.
fn stack_members(collapsed: &[bool]) -> Vec<Range<usize>> {
    let expanded: Vec<usize> = (0..collapsed.len()).filter(|&ix| !collapsed[ix]).collect();
    expanded
        .iter()
        .enumerate()
        .map(|(k, &panel)| {
            let start = if k == 0 { 0 } else { panel };
            let end = expanded.get(k + 1).copied().unwrap_or(collapsed.len());
            start..end
        })
        .collect()
}

impl Render for AppShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        let (has_left, has_right) = (!self.left.panels.is_empty(), !self.right.panels.is_empty());
        let left = has_left.then(|| self.side_column(Side::Left, cx));
        let right = has_right.then(|| self.side_column(Side::Right, cx));
        let main = resizable_panel()
            .size(px(MIN_MAIN_WIDTH))
            .size_range(px(MIN_MAIN_WIDTH)..Pixels::MAX)
            .child(div().size_full().min_w_0().child(self.main.clone()));
        // One `children` call: the group's `children` replaces the panels it was given before.
        let columns = h_resizable("app-shell-columns")
            .with_state(&self.columns)
            .children(left.into_iter().chain([main]).chain(right))
            .on_resize(move |state, _, cx| {
                let sizes = state.read(cx).sizes().clone();
                shell
                    .update(cx, |this, _| this.remember_widths(&sizes))
                    .ok();
            });
        let (left_items, right_items) = self.status.clone();
        let status = left_items.iter().fold(StatusBar::new(), |bar, item| {
            bar.left(self.status_item(item, cx))
        });
        let status = right_items
            .iter()
            .fold(status, |bar, item| bar.right(self.status_item(item, cx)));

        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(div().flex_1().min_h_0().child(columns))
            .child(status)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::stack_members;

    #[test]
    fn collapsed_panels_join_the_expanded_panel_before_them() {
        assert_eq!(stack_members(&[false, true, false]), [0..2, 2..3]);
        assert_eq!(
            stack_members(&[true, false, true, false, true]),
            [0..3, 3..5]
        );
        assert_eq!(stack_members(&[false, false]), [0..1, 1..2]);
    }

    #[test]
    fn a_stack_without_expanded_panels_has_no_members() {
        assert_eq!(
            stack_members(&[true, true]),
            [] as [std::ops::Range<usize>; 0]
        );
        assert_eq!(stack_members(&[]), [] as [std::ops::Range<usize>; 0]);
    }
}
