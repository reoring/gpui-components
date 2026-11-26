//! Application shell: the frame of a desktop application — a title bar with a sidebar toggle, a
//! product mark, a breadcrumb, a search trigger and the application's actions; a resizable left
//! column of panels with collapsible headers that collapses away or to a navigation rail; a main
//! region; an optional resizable right column (a detail view); and a status bar with left and
//! right items and a transient message.
//!
//! The shell lays out views the application owns and draws the chrome from plain data. Each panel
//! is a [`Panel`] descriptor carrying its body as an `AnyView`; the main region, the rail and the
//! title bar's actions are `AnyView`s; the product mark is a [`ProductMark`], the breadcrumb
//! [`Crumb`]s, the search trigger a [`SearchTrigger`], the status bar [`StatusItem`]s. The title
//! bar is the Kit's `TitleBar`, and its first control is the Kit's sidebar toggle: it collapses
//! the left column and brings it back at the width it had. Columns are the Kit's resizable
//! panels: drag a divider to resize a column or the panels stacked in it. A panel header's title
//! collapses the panel to its header; a panel with neither title nor actions has no header (a
//! navigation list, a detail view that draws its own). A panel body fills the panel below its
//! header and paints over the column's sidebar fill only where it wants to. For assistive
//! technologies the left column and the rail are a navigation landmark and the right column a
//! complementary one, each with a name ([`AppShell::set_column_label`]).
//!
//! A side exists only while it has panels. A side whose list is empty (at [`AppShell::new`], or
//! after [`AppShell::set_panels`] with an empty list) has no column, no divider, no rail and, for
//! the left side, no sidebar toggle in the title bar: the main region takes the width, as on a
//! home screen that has nothing to navigate yet. Giving it panels again brings all of that back,
//! at the width the column had and, for the left side, collapsed or not as it was. This is how
//! an application hides a side (a View menu, a detail view that closes).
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
//! shell.update(cx, |shell, cx| {
//!     shell.set_product(Some(ProductMark { name: "Notes".into(), icon: IconName::BookOpen }), cx);
//!     shell.set_breadcrumb(vec![folder_crumb, document_crumb], cx);
//!     let keys = Some("secondary-k".into()); // Cmd-K on macOS, Ctrl-K elsewhere
//!     shell.set_search(Some(SearchTrigger { placeholder: "Search notes".into(), keys }), cx);
//!     shell.set_actions(Some(share_button.into()), cx);
//!     shell.set_status(left_items, right_items, cx);
//!     // The application decides; the template never looks at the platform. On macOS, with
//!     // `TitleBar::window_options()`, the system draws the traffic lights over the title bar:
//!     shell.set_traffic_light_inset(cfg!(target_os = "macos"), cx);
//! });
//! // A selection opens a detail view on the right; closing it passes an empty list:
//! shell.update(cx, |shell, cx| shell.set_panels(Side::Right, vec![detail_panel], cx));
//! cx.subscribe(&shell, |this, _, event: &AppShellEvent, cx| match event {
//!     AppShellEvent::PanelAction { panel, action } => this.run(panel, action, cx),
//!     AppShellEvent::StatusItemClicked(id) => this.status_clicked(id, cx),
//!     AppShellEvent::PanelToggled { panel, collapsed } => this.save_layout(panel, *collapsed),
//!     AppShellEvent::LeftColumnToggled { collapsed } => this.save_sidebar(*collapsed, cx),
//!     AppShellEvent::ProductClicked => this.go_home(cx),
//!     AppShellEvent::CrumbClicked(id) => this.go_to(id, cx),
//!     AppShellEvent::SearchRequested => this.open_command_palette(cx),
//! })
//! .detach();
//! ```
//!
//! The shell is the window's root view, or fills a parent with a definite size. Open the window
//! with `TitleBar::window_options()` so the title bar owns dragging and the window controls. Kit
//! components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that
//! up. Icons are `gpui_kit::assets::IconName`s; those outside the Kit's default set need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - Panel bodies and the main region: the application's views. Bodies read best at the
//!   shell's density: Kit `ListItem::new(id).text_sm()` rows in a `px_1().py_1()` column, and
//!   centred `text_sm` muted text when there is nothing to list. A sidebar of sections with a
//!   filter is the `nav-list` template in a headless panel.
//! - The title bar, left to right: room for the system's window controls as the application says
//!   ([`AppShell::set_traffic_light_inset`]: `TRAFFIC_LIGHT_INSET`, else `TITLE_BAR_EDGE`), the
//!   sidebar toggle (while the left column has panels), the product mark (pressing it emits
//!   [`AppShellEvent::ProductClicked`]), the breadcrumb (every step but the last can be pressed),
//!   the search trigger centred in the room between the breadcrumb and the actions, and, at the
//!   end, the actions view. An application that keeps the system's title bar puts a plain
//!   `h_flex` bar of the same children in place of the Kit `TitleBar`. The breadcrumb is drawn
//!   here rather than with the Kit's `Breadcrumb`, whose items are labels only (no icon, no id of
//!   the application's).
//! - Search trigger ([`AppShell::set_search`]): a quiet button shaped like an input — the search
//!   icon, the placeholder in muted text and the key hint as Kit `Kbd`s at its end — at most
//!   `SEARCH_WIDTH` rems wide. It takes only the room the breadcrumb leaves, so as the window
//!   narrows it shrinks first, down to `SEARCH_MIN_WIDTH` (its icon), before the breadcrumb is
//!   cut. Pressing it emits [`AppShellEvent::SearchRequested`]; the application opens its
//!   search or command palette. The key hint is only shown: the application binds the keys.
//! - Surfaces and type: the bars are the chrome tier (the Kit's `title_bar` and `status_bar`
//!   fills), the side columns and the rail the side tier (`sidebar`), the main region the
//!   content tier; they meet at hairlines and none is framed. A panel header sits on its
//!   column's fill with a hairline under it, its title the `heading` role (`text_sm`, medium,
//!   muted).
//! - Collapsed left column: hidden, or with [`AppShell::set_rail`] a `RAIL_WIDTH` column showing
//!   the rail view, e.g. the `nav-list` template switched to its compact form on
//!   [`AppShellEvent::LeftColumnToggled`]. The same entity can be the left panel's body and the
//!   rail: only one of them is drawn at a time.
//! - Landmark names: a side column, and the rail for the left column, is named by
//!   [`AppShell::set_column_label`], else by the title of its only panel, else `LEFT_LABEL` or
//!   `RIGHT_LABEL`. Name a column for what it holds ("Files", "Mailboxes", "Details").
//! - Status items: short facts. [`StatusTone`] colours the icon; `Busy` replaces it with the
//!   Kit's spinner. The message ([`AppShell::set_message`]) follows the left items until the
//!   application clears it; the shell never times it out.
//! - `LEFT_WIDTH`, `RIGHT_WIDTH`, `MIN_*`: the starting widths and the limits of a drag. The
//!   shell keeps widths for as long as it lives; to restore them across runs, store the sizes
//!   `on_resize` reads and [`AppShellEvent::LeftColumnToggled`], and start from them.
//! - `STATUS_BAR_HEIGHT`: the status bar's fixed height (see `# Cost`); it fits a line of the
//!   status bar's small text or an extra-small Kit button in the default theme.
//!
//! # Cost
//!
//! A frame in which only the main view changed (a list scrolled, new rows arrived) redraws the
//! main view and the few elements that frame it, and reuses everything else as it was drawn: the
//! title bar (with the actions view), the panel bodies, the rail and the status bar are cached
//! views. A cached view is drawn again only when it, or a view inside it, called `cx.notify()`:
//! the views the application passes must notify when what they draw changes (GPUI's rule for
//! every view), and the shell's setters redraw the bar they change. The two bars therefore have
//! fixed heights: the Kit's `TITLE_BAR_HEIGHT` and `STATUS_BAR_HEIGHT`.
//!
//! # Keys
//!
//! The sidebar toggle, the search trigger, the panel actions and the clickable status items are
//! Kit buttons: Tab reaches them, Enter or Space presses them. Panel titles, the product mark
//! and the breadcrumb steps are pressed with the pointer or an assistive technology's press. The
//! dividers are moved with the pointer. An application that binds a key to Toggle Sidebar calls
//! [`AppShell::set_left_collapsed`]; one that binds a key to search does what
//! [`AppShellEvent::SearchRequested`] does.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::sidebar::SidebarToggleButton;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{
    ActiveTheme as _, Icon, ResizablePanel, ResizableState, Sizable as _, TITLE_BAR_HEIGHT,
    TitleBar, h_flex, h_resizable, resizable_panel, v_flex, v_resizable,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, Div, ElementId, Entity,
    EventEmitter, FontWeight, InteractiveElement as _, IntoElement, Keystroke, ParentElement as _,
    Pixels, Render, Role, SharedString, Stateful, StatefulInteractiveElement as _, StyleRefinement,
    Styled as _, WeakEntity, Window, div, px, rems,
};

const LEFT_WIDTH: f32 = 240.;
const RIGHT_WIDTH: f32 = 260.;
const MIN_COLUMN_WIDTH: f32 = 160.;
const MIN_MAIN_WIDTH: f32 = 320.;
const RAIL_WIDTH: f32 = 48.;
const HEADER_HEIGHT: f32 = 30.;
/// A collapsed panel: its header and the panel's bottom border.
const COLLAPSED_HEIGHT: f32 = HEADER_HEIGHT + 1.;
const MIN_PANEL_HEIGHT: f32 = 80.;
/// The room the title bar leaves for window controls the system draws over the window.
const TRAFFIC_LIGHT_INSET: f32 = 78.;
/// The title bar's start padding when there is no such room.
const TITLE_BAR_EDGE: f32 = 8.;
const MARK_SIZE: f32 = 20.;
/// The search trigger's widest, in rems: about 40 characters of its placeholder.
const SEARCH_WIDTH: f32 = 24.;
/// The search trigger's narrowest, in rems: its icon and padding.
const SEARCH_MIN_WIDTH: f32 = 2.;
/// The status bar's height: what the Kit's `StatusBar` takes for a line of its small text in the
/// default theme, kept whatever it shows.
const STATUS_BAR_HEIGHT: f32 = 28.5;
const HIDE_SIDEBAR: &str = "Hide sidebar";
const SHOW_SIDEBAR: &str = "Show sidebar";
/// The landmark names of the side columns when the application names neither the column nor its
/// only panel (see `# Adapt`).
const LEFT_LABEL: &str = "Sidebar";
const RIGHT_LABEL: &str = "Details";
/// The element ids of the landmarks; the rail and the left column are never drawn together.
const LEFT_ID: &str = "app-shell-left";
const RIGHT_ID: &str = "app-shell-right";
const RAIL_ID: &str = "app-shell-rail";

/// One panel of a side column. `id` must be unique in the shell. A panel with an empty `title`
/// and no `actions` is headless: its body fills the panel and it cannot be collapsed.
pub struct Panel {
    pub id: SharedString,
    pub title: SharedString,
    /// Buttons at the right end of the header.
    pub actions: Vec<PanelAction>,
    /// Only the header shows; the body is not rendered.
    pub collapsed: bool,
    pub body: AnyView,
}

impl Panel {
    fn headless(&self) -> bool {
        self.title.is_empty() && self.actions.is_empty()
    }

    /// Collapsed to its header; a headless panel never is.
    fn folded(&self) -> bool {
        self.collapsed && !self.headless()
    }
}

/// An icon button in a panel header; a click emits [`AppShellEvent::PanelAction`].
#[derive(Clone)]
pub struct PanelAction {
    pub id: SharedString,
    pub icon: IconName,
    pub tooltip: SharedString,
}

/// One status bar item; `id` is unique among the items and the message. A clickable item is a
/// button and emits [`AppShellEvent::StatusItemClicked`]; an empty `text` with an icon is an icon
/// button, named by its `id` for assistive technologies.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusItem {
    pub id: SharedString,
    pub text: SharedString,
    pub icon: Option<IconName>,
    pub tone: StatusTone,
    pub clickable: bool,
}

/// How a status item's icon is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusTone {
    /// The icon in the status bar's text colour.
    #[default]
    Normal,
    Success,
    Warning,
    Danger,
    /// Work in progress: the Kit's spinner in place of the icon.
    Busy,
}

/// The product at the start of the title bar: its icon on the theme's primary fill, then its
/// name. Pressing it emits [`AppShellEvent::ProductClicked`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProductMark {
    pub name: SharedString,
    pub icon: IconName,
}

/// One step of the breadcrumb, e.g. a folder, then a document. `id` is the application's and
/// comes back in [`AppShellEvent::CrumbClicked`].
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub id: SharedString,
    pub text: SharedString,
    pub icon: Option<IconName>,
}

/// The search trigger in the middle of the title bar ([`AppShell::set_search`]); pressing it
/// emits [`AppShellEvent::SearchRequested`].
#[derive(Clone, Debug, PartialEq)]
pub struct SearchTrigger {
    /// What the trigger says it searches, e.g. `Search or jump to…`, in muted text.
    pub placeholder: SharedString,
    /// The keys the application bound to the same search, as a GPUI keystroke (`secondary-k`:
    /// Cmd-K on macOS, Ctrl-K elsewhere; a sequence separated by spaces), shown as Kit `Kbd`s.
    /// `None`, or keys that do not parse, show none.
    pub keys: Option<SharedString>,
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
    /// The sidebar toggle was pressed; the left column is now collapsed or shown.
    LeftColumnToggled {
        collapsed: bool,
    },
    /// The product mark was pressed.
    ProductClicked,
    /// A breadcrumb step other than the last was pressed.
    CrumbClicked(SharedString),
    /// The search trigger was pressed (pointer, Enter or Space).
    SearchRequested,
}

struct Column {
    panels: Vec<Panel>,
    width: Pixels,
    /// The Kit state of the column's panel stack, and which panels were collapsed when it was
    /// made: another pattern needs a fresh state, the members differ.
    stack: Entity<ResizableState>,
    stack_for: Vec<bool>,
    /// The landmark name the application set, if any.
    label: Option<SharedString>,
}

impl Column {
    /// The title of the column's only panel, when it has exactly one and that one has a title.
    fn only_title(&self) -> Option<&SharedString> {
        match self.panels.as_slice() {
            [panel] if !panel.title.is_empty() => Some(&panel.title),
            _ => None,
        }
    }
}

/// Which side columns take part in the resizable group with the main region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    left: bool,
    right: bool,
}

impl Shown {
    /// The side columns the shell draws: a side while it has panels, the left one only while it
    /// is not collapsed.
    fn sides(left_panels: bool, left_collapsed: bool, right_panels: bool) -> Self {
        Self {
            left: left_panels && !left_collapsed,
            right: right_panels,
        }
    }
}

pub struct AppShell {
    left: Column,
    right: Column,
    main: AnyView,
    status: (Vec<StatusItem>, Vec<StatusItem>),
    message: Option<StatusItem>,
    product: Option<ProductMark>,
    crumbs: Vec<Crumb>,
    search: Option<SearchTrigger>,
    actions: Option<AnyView>,
    rail: Option<AnyView>,
    left_collapsed: bool,
    traffic_light_inset: bool,
    /// The Kit state of the columns; rebuilt when a side column appears or goes, so the columns
    /// start at the kept widths.
    columns: Entity<ResizableState>,
    /// The title bar and the status bar as views of their own (see `# Cost`).
    title_bar: Entity<Bar>,
    status_bar: Entity<Bar>,
}

/// A bar of the frame drawn as a view of its own, from the shell's data, so that a frame which
/// redraws only the views inside the shell reuses it as it was drawn. The shell redraws it when a
/// setter changes what it shows.
struct Bar {
    shell: WeakEntity<AppShell>,
    draw: fn(&AppShell, &mut Context<AppShell>) -> AnyElement,
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = self.draw;
        // A column, so that the bar stretches across the width the shell laid out for it.
        // Fails only while the window closes, and the bar with it.
        let bar = self.shell.update(cx, |shell, cx| draw(shell, cx)).ok();
        v_flex().size_full().children(bar)
    }
}

impl EventEmitter<AppShellEvent> for AppShell {}

impl AppShell {
    /// An empty `left` or `right` leaves that side out: no column, no divider and, for the left
    /// side, no sidebar toggle, until [`AppShell::set_panels`] gives it panels.
    pub fn new(left: Vec<Panel>, main: AnyView, right: Vec<Panel>, cx: &mut Context<Self>) -> Self {
        let shell = cx.weak_entity();
        let title_bar = cx.new(|_| Bar {
            shell: shell.clone(),
            draw: |shell, cx| shell.render_title_bar(cx).into_any_element(),
        });
        let status_bar = cx.new(|_| Bar {
            shell,
            draw: |shell, cx| shell.render_status(cx).into_any_element(),
        });
        let mut column = |panels, width| Column {
            panels,
            width: px(width),
            stack: cx.new(|_| ResizableState::default()),
            stack_for: Vec::new(),
            label: None,
        };
        Self {
            left: column(left, LEFT_WIDTH),
            right: column(right, RIGHT_WIDTH),
            main,
            status: (Vec::new(), Vec::new()),
            message: None,
            product: None,
            crumbs: Vec::new(),
            search: None,
            actions: None,
            rail: None,
            left_collapsed: false,
            traffic_light_inset: false,
            columns: cx.new(|_| ResizableState::default()),
            title_bar,
            status_bar,
        }
    }

    /// Draws `bar` again at the next frame.
    fn redraw(bar: &Entity<Bar>, cx: &mut Context<Self>) {
        bar.update(cx, |_, cx| cx.notify());
    }

    /// Replaces the panels of a side column; an empty list removes the side (its column, its
    /// divider, and for the left side the rail and the sidebar toggle), and panels bring it back
    /// at the width it had.
    pub fn set_panels(&mut self, side: Side, panels: Vec<Panel>, cx: &mut Context<Self>) {
        let before = self.shown();
        self.column_mut(side).panels = panels;
        self.relayout(before, cx);
        if side == Side::Left {
            Self::redraw(&self.title_bar, cx);
        }
        cx.notify();
    }

    pub fn set_main(&mut self, main: AnyView, cx: &mut Context<Self>) {
        self.main = main;
        cx.notify();
    }

    pub fn set_status(
        &mut self,
        left: Vec<StatusItem>,
        right: Vec<StatusItem>,
        cx: &mut Context<Self>,
    ) {
        self.status = (left, right);
        Self::redraw(&self.status_bar, cx);
    }

    /// Shows a transient message after the left status items, or clears it. The shell keeps it
    /// until the application replaces or clears it.
    pub fn set_message(&mut self, message: Option<StatusItem>, cx: &mut Context<Self>) {
        self.message = message;
        Self::redraw(&self.status_bar, cx);
    }

    /// The product mark at the start of the title bar; `None` draws none.
    pub fn set_product(&mut self, product: Option<ProductMark>, cx: &mut Context<Self>) {
        self.product = product;
        Self::redraw(&self.title_bar, cx);
    }

    /// The breadcrumb after the product mark, outermost first; empty draws none.
    pub fn set_breadcrumb(&mut self, crumbs: Vec<Crumb>, cx: &mut Context<Self>) {
        self.crumbs = crumbs;
        Self::redraw(&self.title_bar, cx);
    }

    /// The application's controls at the end of the title bar; `None` draws none.
    pub fn set_actions(&mut self, actions: Option<AnyView>, cx: &mut Context<Self>) {
        self.actions = actions;
        Self::redraw(&self.title_bar, cx);
    }

    /// The search trigger in the middle of the title bar; `None` draws none. Redraws the title
    /// bar only.
    pub fn set_search(&mut self, search: Option<SearchTrigger>, cx: &mut Context<Self>) {
        self.search = search;
        Self::redraw(&self.title_bar, cx);
    }

    /// Leaves `TRAFFIC_LIGHT_INSET` at the start of the title bar for window controls the system
    /// draws over the window (macOS with a transparent title bar), or starts the title bar at
    /// `TITLE_BAR_EDGE`, which is the default.
    pub fn set_traffic_light_inset(&mut self, inset: bool, cx: &mut Context<Self>) {
        self.traffic_light_inset = inset;
        Self::redraw(&self.title_bar, cx);
    }

    /// The view a collapsed left column leaves in a `RAIL_WIDTH` column; `None` hides the
    /// collapsed column entirely.
    pub fn set_rail(&mut self, rail: Option<AnyView>, cx: &mut Context<Self>) {
        self.rail = rail;
        cx.notify();
    }

    /// Names the landmark of a side column (and, for the left one, of the rail) for assistive
    /// technologies; `None` goes back to the default (see `# Adapt`).
    pub fn set_column_label(
        &mut self,
        side: Side,
        label: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.column_mut(side).label = label;
        cx.notify();
    }

    /// The landmark name of a side column and of the rail for the left one.
    fn column_label(&self, side: Side) -> SharedString {
        let column = self.column(side);
        let fallback = match side {
            Side::Left => LEFT_LABEL,
            Side::Right => RIGHT_LABEL,
        };
        landmark_label(column.label.as_ref(), column.only_title(), fallback)
    }

    /// Collapses or shows the left column without emitting an event. It comes back at the width
    /// it had.
    pub fn set_left_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        if self.left_collapsed == collapsed {
            return;
        }
        let before = self.shown();
        self.left_collapsed = collapsed;
        self.relayout(before, cx);
        Self::redraw(&self.title_bar, cx);
        cx.notify();
    }

    fn shown(&self) -> Shown {
        Shown::sides(
            !self.left.panels.is_empty(),
            self.left_collapsed,
            !self.right.panels.is_empty(),
        )
    }

    /// A fresh column state when a side column came or went, so the columns start at the kept
    /// widths.
    fn relayout(&mut self, before: Shown, cx: &mut Context<Self>) {
        if self.shown() != before {
            self.columns = cx.new(|_| ResizableState::default());
        }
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

    fn toggle_left(&mut self, cx: &mut Context<Self>) {
        let collapsed = !self.left_collapsed;
        self.set_left_collapsed(collapsed, cx);
        cx.emit(AppShellEvent::LeftColumnToggled { collapsed });
    }

    /// Keep the widths a divider drag settled on, so a hidden column comes back at them.
    fn remember_widths(&mut self, shown: Shown, sizes: &[Pixels]) {
        let (left, right) = side_widths(shown, sizes);
        if let Some(width) = left {
            self.left.width = width;
        }
        if let Some(width) = right {
            self.right.width = width;
        }
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> TitleBar {
        let inset = px(if self.traffic_light_inset {
            TRAFFIC_LIGHT_INSET
        } else {
            TITLE_BAR_EDGE
        });
        let toggle = (!self.left.panels.is_empty()).then(|| {
            let label = if self.left_collapsed {
                SHOW_SIDEBAR
            } else {
                HIDE_SIDEBAR
            };
            SidebarToggleButton::new()
                .collapsed(self.left_collapsed)
                .accessibility_label(label)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_left(cx)))
        });
        let product = self
            .product
            .as_ref()
            .map(|product| product_mark(product, cx));
        let crumbs = self.render_breadcrumb(cx);
        // With a search trigger, the room between the breadcrumb and the actions is its region;
        // without one, a spacer.
        let middle = self
            .render_search(cx)
            .unwrap_or_else(|| div().flex_1().min_w_0());
        TitleBar::new().pl(inset).child(
            h_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .gap_1()
                .children(toggle)
                .children(product)
                .children(crumbs)
                .child(middle)
                .children(
                    self.actions
                        .clone()
                        .map(|actions| h_flex().flex_shrink_0().h_full().pr_2().child(actions)),
                ),
        )
    }

    /// The search trigger centred in a region that takes only the room left over (its basis is
    /// zero), so it is the first to narrow; the region never goes below the trigger's
    /// `SEARCH_MIN_WIDTH`, so after that the breadcrumb shrinks.
    fn render_search(&self, cx: &mut Context<Self>) -> Option<Div> {
        let search = self.search.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let keys = search.keys.as_deref().map(key_hint).unwrap_or_default();
        let trigger = Button::new("app-shell-search")
            .outline()
            .small()
            .accessibility_label(search.placeholder.clone())
            .w_full()
            .min_w(rems(SEARCH_MIN_WIDTH))
            .max_w(rems(SEARCH_WIDTH))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(
                        Icon::new(IconName::Search)
                            .xsmall()
                            .flex_shrink_0()
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(muted)
                            .child(search.placeholder.clone()),
                    )
                    .children(keys.into_iter().map(|key| Kbd::new(key).flex_shrink_0())),
            )
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(AppShellEvent::SearchRequested);
            }));
        Some(
            h_flex()
                .flex_1()
                .h_full()
                .justify_center()
                .px_2()
                .child(trigger),
        )
    }

    /// The steps, each after a chevron; the last is where the window is and cannot be pressed.
    fn render_breadcrumb(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.crumbs.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (muted, foreground, hover, radius) = (
            theme.muted_foreground,
            theme.foreground,
            theme.secondary_hover,
            theme.radius,
        );
        let last = self.crumbs.len() - 1;
        let steps = self.crumbs.iter().enumerate().map(|(ix, crumb)| {
            let step = h_flex()
                .id(("app-shell-crumb", ix))
                .accessibility_id(SharedString::from(format!("shell.crumb.{}", crumb.id)))
                .aria_label(crumb.text.clone())
                .min_w_0()
                .gap_1p5()
                .px_1p5()
                .py_0p5()
                .rounded(radius)
                .children(
                    crumb
                        .icon
                        .map(|icon| Icon::new(icon).xsmall().text_color(muted)),
                )
                .child(div().truncate().child(crumb.text.clone()));
            let step = if ix == last {
                step.role(Role::Label)
                    .text_color(foreground)
                    .font_weight(FontWeight::MEDIUM)
            } else {
                let id = crumb.id.clone();
                step.role(Role::Link)
                    .text_color(muted)
                    .cursor_pointer()
                    .hover(move |step| step.bg(hover).text_color(foreground))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(AppShellEvent::CrumbClicked(id.clone()));
                    }))
            };
            h_flex()
                .min_w_0()
                .gap_0p5()
                .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                .child(step)
        });
        Some(
            h_flex()
                .id("app-shell-breadcrumb")
                .role(Role::Navigation)
                .aria_label("Breadcrumb")
                .min_w_0()
                .gap_0p5()
                .text_sm()
                .children(steps)
                .into_any_element(),
        )
    }

    fn render_panel(&self, side: Side, ix: usize, cx: &mut Context<Self>) -> Div {
        let panel = &self.column(side).panels[ix];
        let theme = cx.theme();
        let folded = panel.folded();
        let header = (!panel.headless()).then(|| {
            let chevron = if folded {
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
                    .accessibility_label(action.tooltip.clone())
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(AppShellEvent::PanelAction {
                            panel: panel.clone(),
                            action: id.clone(),
                        })
                    }))
            });
            h_flex()
                .h(px(HEADER_HEIGHT))
                .flex_shrink_0()
                .gap_1()
                .pl_2()
                .pr_1()
                .when(!folded, |el| el.border_b_1())
                .border_color(theme.border)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(
                    h_flex()
                        .id(SharedString::from(format!("panel-title-{}", panel.id)))
                        .role(Role::Button)
                        .accessibility_id(SharedString::from(format!("shell.panel.{}", panel.id)))
                        .aria_label(panel.title.clone())
                        .aria_expanded(!folded)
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
                .children(actions)
        });
        // The status bar draws the line under a column's last panel.
        let last = ix + 1 == self.column(side).panels.len();
        let element = v_flex()
            .when(!last, |el| el.border_b_1())
            .border_color(theme.border)
            .children(header);
        if folded {
            element.flex_none()
        } else {
            element.flex_1().min_h_0().child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(panel.body.clone().cached(fill())),
            )
        }
    }

    /// A side column: its panels, with a Kit divider between expanded ones.
    fn render_column(&mut self, side: Side, cx: &mut Context<Self>) -> AnyElement {
        let folded: Vec<bool> = self.column(side).panels.iter().map(Panel::folded).collect();
        if self.column(side).stack_for != folded {
            let column = self.column_mut(side);
            column.stack = cx.new(|_| ResizableState::default());
            column.stack_for = folded.clone();
        }
        let groups = stack_members(&folded);
        let body = if groups.len() < 2 {
            let panels: Vec<Div> = (0..folded.len())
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
        let id = match side {
            Side::Left => LEFT_ID,
            Side::Right => RIGHT_ID,
        };
        landmark(id, side, self.column_label(side))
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

    /// The rail a collapsed left column leaves, when the application gave one.
    fn render_rail(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let rail = self
            .rail
            .clone()
            .filter(|_| self.left_collapsed && !self.left.panels.is_empty())?;
        let theme = cx.theme();
        Some(
            landmark(RAIL_ID, Side::Left, self.column_label(Side::Left))
                .w(px(RAIL_WIDTH))
                .h_full()
                .flex_shrink_0()
                .bg(theme.sidebar)
                .border_r_1()
                .border_color(theme.sidebar_border)
                .child(rail.cached(fill())),
        )
    }

    fn status_item(&self, item: &StatusItem, message: bool, cx: &mut Context<Self>) -> AnyElement {
        let name = if item.text.is_empty() {
            item.id.clone()
        } else {
            item.text.clone()
        };
        if item.clickable {
            let id = item.id.clone();
            let button = Button::new(ElementId::from(item.id.clone()))
                .ghost()
                .xsmall()
                .accessibility_label(name)
                .when(!item.text.is_empty(), |button| {
                    button.label(item.text.clone())
                });
            let button = match (item.tone, item.icon) {
                (StatusTone::Busy, _) => button.icon(Spinner::new()),
                (tone, Some(icon)) => button.icon(status_icon(icon, tone, cx)),
                (_, None) => button,
            };
            return button
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(AppShellEvent::StatusItemClicked(id.clone()))
                }))
                .into_any_element();
        }
        let mark = match (item.tone, item.icon) {
            (StatusTone::Busy, _) => Some(Spinner::new().xsmall().into_any_element()),
            (tone, Some(icon)) => Some(status_icon(icon, tone, cx).into_any_element()),
            (_, None) => None,
        };
        h_flex()
            .id(ElementId::from(item.id.clone()))
            .role(if message { Role::Status } else { Role::Label })
            .aria_label(name)
            .min_w_0()
            .gap_1()
            .when(message, |el| el.text_color(cx.theme().foreground))
            .children(mark)
            .child(div().truncate().child(item.text.clone()))
            .into_any_element()
    }

    fn render_status(&self, cx: &mut Context<Self>) -> StatusBar {
        let (left, right) = &self.status;
        let bar = left.iter().chain(self.message.as_ref()).enumerate().fold(
            StatusBar::new().h(px(STATUS_BAR_HEIGHT)),
            |bar, (ix, item)| bar.left(self.status_item(item, ix == left.len(), cx)),
        );
        right.iter().fold(bar, |bar, item| {
            bar.right(self.status_item(item, false, cx))
        })
    }
}

/// The keystrokes of a key hint: one GPUI keystroke (`secondary-k`) or a sequence of them
/// separated by spaces; none when one of them does not parse.
fn key_hint(keys: &str) -> Vec<Keystroke> {
    keys.split_whitespace()
        .map(Keystroke::parse)
        .collect::<Result<_, _>>()
        .unwrap_or_default()
}

/// A status item's icon in its tone's colour; `Normal` keeps the status bar's text colour.
fn status_icon(icon: IconName, tone: StatusTone, cx: &App) -> Icon {
    let theme = cx.theme();
    let color = match tone {
        StatusTone::Normal | StatusTone::Busy => None,
        StatusTone::Success => Some(theme.success),
        StatusTone::Warning => Some(theme.warning),
        StatusTone::Danger => Some(theme.danger),
    };
    Icon::new(icon)
        .xsmall()
        .when_some(color, |icon, color| icon.text_color(color))
}

/// The product's icon on the primary fill and its name; pressing it emits
/// [`AppShellEvent::ProductClicked`].
fn product_mark(product: &ProductMark, cx: &mut Context<AppShell>) -> AnyElement {
    let theme = cx.theme();
    let hover = theme.secondary_hover;
    h_flex()
        .id("app-shell-product")
        .role(Role::Button)
        .accessibility_id("shell.product")
        .aria_label(product.name.clone())
        .flex_shrink_0()
        .gap_2()
        .pl_1()
        .pr_1p5()
        .py_0p5()
        .rounded(theme.radius)
        .cursor_pointer()
        .hover(move |mark| mark.bg(hover))
        .child(
            h_flex()
                .size(px(MARK_SIZE))
                .justify_center()
                .rounded(theme.radius)
                .bg(theme.primary)
                .child(
                    Icon::new(product.icon)
                        .xsmall()
                        .text_color(theme.primary_foreground),
                ),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(product.name.clone()),
        )
        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(AppShellEvent::ProductClicked)))
        .into_any_element()
}

/// A landmark of the frame: the left column and the rail are where the person navigates, the
/// right column complements the main region. `id` keeps the landmark's node stable.
fn landmark(id: &'static str, side: Side, label: SharedString) -> Stateful<Div> {
    let role = match side {
        Side::Left => Role::Navigation,
        Side::Right => Role::Complementary,
    };
    div().id(id).role(role).aria_label(label)
}

/// A landmark's name: the one the application set, else the title of the column's only panel,
/// else `fallback`.
fn landmark_label(
    set: Option<&SharedString>,
    only_title: Option<&SharedString>,
    fallback: &'static str,
) -> SharedString {
    set.or(only_title)
        .cloned()
        .unwrap_or_else(|| SharedString::from(fallback))
}

/// The widths a divider drag settled on for the shown side columns: the left column is the
/// group's first member and the right column its last, the main region between them.
fn side_widths(shown: Shown, sizes: &[Pixels]) -> (Option<Pixels>, Option<Pixels>) {
    let left = shown.left.then(|| sizes.first().copied()).flatten();
    let right = match sizes {
        [_, .., last] if shown.right => Some(*last),
        _ => None,
    };
    (left, right)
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

/// The layout of a cached view that fills its region.
fn fill() -> StyleRefinement {
    StyleRefinement::default().size_full()
}

/// The layout of a cached bar `height` tall across the window.
fn bar_style(height: Pixels) -> StyleRefinement {
    StyleRefinement::default()
        .w_full()
        .h(height)
        .flex_shrink_0()
}

impl Render for AppShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        let shown = self.shown();
        let left = shown.left.then(|| self.side_column(Side::Left, cx));
        let right = shown.right.then(|| self.side_column(Side::Right, cx));
        let main = resizable_panel()
            .size(px(MIN_MAIN_WIDTH))
            .size_range(px(MIN_MAIN_WIDTH)..Pixels::MAX)
            // The main view alone is drawn uncached: it is what changes, and a view inside a
            // cached one is drawn again whenever that one is.
            .child(div().size_full().min_w_0().child(self.main.clone()));
        // One `children` call: the group's `children` replaces the panels it was given before.
        let columns = h_resizable("app-shell-columns")
            .with_state(&self.columns)
            .children(left.into_iter().chain([main]).chain(right))
            .on_resize(move |state, _, cx| {
                let sizes = state.read(cx).sizes().clone();
                shell
                    .update(cx, |this, _| this.remember_widths(shown, &sizes))
                    .ok();
            });
        let rail = self.render_rail(cx);

        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(self.title_bar.clone().cached(bar_style(TITLE_BAR_HEIGHT)))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .children(rail)
                    .child(div().flex_1().min_w_0().h_full().child(columns)),
            )
            .child(
                self.status_bar
                    .clone()
                    .cached(bar_style(px(STATUS_BAR_HEIGHT))),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        LEFT_ID, LEFT_LABEL, RAIL_ID, RIGHT_ID, Shown, Side, key_hint, landmark, landmark_label,
        side_widths, stack_members,
    };
    use gpui_kit::{Element as _, Keystroke, Role, SharedString, accesskit, px};

    #[test]
    fn a_side_without_panels_has_no_column_whether_collapsed_or_not() {
        let both = Shown {
            left: true,
            right: true,
        };
        assert_eq!(Shown::sides(true, false, true), both);
        // An empty left side: no column, as if it were collapsed, and no toggle brings it back.
        let right_only = Shown {
            left: false,
            right: true,
        };
        assert_eq!(Shown::sides(false, false, true), right_only);
        assert_eq!(Shown::sides(false, true, true), right_only);
        assert_eq!(Shown::sides(true, true, true), right_only);
        let none = Shown {
            left: false,
            right: false,
        };
        assert_eq!(Shown::sides(false, false, false), none);
    }

    #[test]
    fn a_key_hint_is_one_keystroke_or_a_sequence_and_nothing_when_one_does_not_parse() {
        let parse = |keys: &str| Keystroke::parse(keys).unwrap();
        assert_eq!(key_hint("secondary-k"), [parse("secondary-k")]);
        assert_eq!(
            key_hint("ctrl-k  ctrl-p"),
            [parse("ctrl-k"), parse("ctrl-p")]
        );
        assert!(key_hint("").is_empty());
        assert!(key_hint("ctrl-k k-x").is_empty());
    }

    #[test]
    fn the_side_columns_and_the_rail_are_named_landmarks_with_distinct_ids() {
        let landmarks = [
            (LEFT_ID, Side::Left, Role::Navigation, "Files"),
            (RAIL_ID, Side::Left, Role::Navigation, "Files"),
            (RIGHT_ID, Side::Right, Role::Complementary, "Details"),
        ];
        for (id, side, role, label) in landmarks {
            let element = landmark(id, side, label.into());
            assert_eq!(element.a11y_role(), Some(role), "{id}");
            let mut node = accesskit::Node::new(role);
            element.write_a11y_info(&mut node);
            assert_eq!(node.label(), Some(label), "{id}");
        }
        let ids: std::collections::BTreeSet<&str> = landmarks.iter().map(|(id, ..)| *id).collect();
        assert_eq!(ids.len(), landmarks.len());
    }

    #[test]
    fn a_landmark_is_named_by_the_application_then_its_only_panel_then_the_default() {
        let (set, title) = (SharedString::from("Mailboxes"), SharedString::from("Files"));
        assert_eq!(
            landmark_label(Some(&set), Some(&title), LEFT_LABEL).as_ref(),
            "Mailboxes"
        );
        assert_eq!(
            landmark_label(None, Some(&title), LEFT_LABEL).as_ref(),
            "Files"
        );
        assert_eq!(landmark_label(None, None, LEFT_LABEL).as_ref(), "Sidebar");
    }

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

    #[test]
    fn side_widths_are_the_ends_of_the_group_for_the_shown_columns_only() {
        let sizes = [px(240.), px(600.), px(300.)];
        let both = Shown {
            left: true,
            right: true,
        };
        assert_eq!(side_widths(both, &sizes), (Some(px(240.)), Some(px(300.))));
        let right_only = Shown {
            left: false,
            right: true,
        };
        assert_eq!(
            side_widths(right_only, &[px(600.), px(300.)]),
            (None, Some(px(300.)))
        );
        let left_only = Shown {
            left: true,
            right: false,
        };
        assert_eq!(
            side_widths(left_only, &[px(240.), px(600.)]),
            (Some(px(240.)), None)
        );
        let none = Shown {
            left: false,
            right: false,
        };
        assert_eq!(side_widths(none, &[px(900.)]), (None, None));
    }

    #[test]
    fn without_a_main_region_reported_no_width_is_taken() {
        let both = Shown {
            left: true,
            right: true,
        };
        assert_eq!(side_widths(both, &[]), (None, None));
        assert_eq!(side_widths(both, &[px(240.)]), (Some(px(240.)), None));
    }
}
