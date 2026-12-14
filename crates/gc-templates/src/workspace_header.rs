//! Workspace header: the row above a document — panel toggles, Back and Forward, the path to
//! what is open as crumbs, a view-mode switch (e.g. Read / Markdown) and the owner's panel
//! actions — that gives way in a narrow column without losing any of them.
//!
//! [`WorkspaceHeader`] is plain data in, events out: the owner gives a [`HeaderContent`] (whether
//! Back and Forward can go anywhere, [`Crumb`]s from the root to what is open, [`HeaderMode`]s
//! and the selected one, [`HeaderAction`]s before Back and at the right end, an optional
//! [`HeaderStatus`]) and hears [`WorkspaceHeaderEvent`]s: `Back`, `Forward`, `PathSelected` with
//! an ancestor crumb's key, `ModeSelected` with a mode's id and `ActionInvoked` with an action's
//! id. The header changes nothing itself: the owner navigates, switches the mode or toggles its
//! panel and sets the content again ([`WorkspaceHeader::set_content`] skips an equal one).
//!
//! # Use
//!
//! ```ignore
//! let header = cx.new(|_| WorkspaceHeader::new(HeaderContent {
//!     back: true,
//!     forward: false,
//!     crumbs: vec![Crumb::new("folder:projects", "Projects"), Crumb::new("note:atlas", "Project Atlas")],
//!     modes: vec![
//!         HeaderMode::new("read", "Read").icon(IconName::Eye),
//!         HeaderMode::new("source", "Markdown").icon(IconName::FileText),
//!     ],
//!     mode: Some("read".into()),
//!     leading: vec![HeaderAction::new("files", "Hide files", IconName::PanelLeftClose)],
//!     actions: vec![HeaderAction::new("related", "Hide related", IconName::PanelRightClose)],
//!     status: None,
//! }));
//! cx.subscribe(&header, |this, _, event: &WorkspaceHeaderEvent, cx| match event {
//!     WorkspaceHeaderEvent::Back => this.go_back(cx),
//!     WorkspaceHeaderEvent::Forward => this.go_forward(cx),
//!     WorkspaceHeaderEvent::PathSelected(key) => this.reveal(key, cx),
//!     WorkspaceHeaderEvent::ModeSelected(id) => this.set_mode(id, cx),
//!     WorkspaceHeaderEvent::ActionInvoked(id) => this.run(id, cx),
//! })
//! .detach();
//! // After any change: header.update(cx, |header, cx| header.set_content(content, cx));
//! v_flex().size_full().child(header.clone()).child(div().flex_1().min_h_0().child(document))
//! ```
//!
//! The header is a block of fixed height (`HEIGHT`) across its column. Kit components need the
//! window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that up. Icons are
//! `gpui_kit::assets::IconName`s; Back, Forward and the path menu use the Kit's default set, as
//! do the panel icons (`PanelLeftClose`, `PanelRightOpen`, …); others need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - The wording: `LABEL` (the toolbar's accessible name), `BACK`, `FORWARD`, `NO_BACK` and
//!   `NO_FORWARD` (why they are disabled), `MORE_PATH` (the menu of hidden crumbs),
//!   `MODES_LABEL` (the switch's group name) and `SEPARATOR` between crumbs.
//! - Ids: crumb keys, mode ids and action ids are the owner's and are reported back unchanged.
//!   Action ids are unique across `leading` and `actions` (they share accessibility ids).
//! - A [`HeaderAction`] with `pressed` is a toggle (announced as on or off, drawn in the link
//!   colour when on); one with `disabled` says why in its tooltip and accessible description;
//!   `busy` shows a spinner in place of its icon and takes no press until it is cleared.
//! - [`HeaderStatus`] is one short condition of what is open — `Read-only`, `Offline`,
//!   `Opening…` ([`StatusTone::Busy`]), `Couldn't load` ([`StatusTone::Critical`]). It is never
//!   hidden to make room; it is cut at `STATUS_MAX` and shown whole in its accessible name.
//! - [`fit`] decides what gives way, from the labels' widths laid out in the theme's font (so
//!   CJK, emoji and the weights drawn are measured, not guessed). Change the order there, e.g.
//!   to fold crumbs before the mode labels give way; `CURRENT_MIN` is how much of the current
//!   crumb is kept before anything else gives way.
//!
//! # Look
//!
//! One row `HEIGHT` high with a hairline under it on the page background. Icon buttons are
//! `TARGET` square with `ICON` glyphs in the muted text colour, the foreground on hover.
//! Ancestor crumbs are muted and cut at `CRUMB_MAX`; the current one is semibold in the
//! foreground and takes the room that is left, cut at its end. The modes are a segmented switch
//! on the theme's segmented track: the selected segment is raised on the page colour with its
//! icon in the link colour. When the row is too narrow, the current crumb is cut first, down to
//! `CURRENT_MIN`; then the mode labels give way to their icons (each keeps its name and tooltip);
//! then ancestor crumbs fold, root first, into a `…` menu; last the status is cut down to its
//! mark. Back, Forward, the modes and every action stay.
//!
//! # Keys
//!
//! Every control is a button: Tab and Shift+Tab move through the leading actions, Back, Forward,
//! the path menu, the ancestor crumbs, the modes and the actions in order; Enter or Space presses
//! one; the path menu opens on Enter and closes on Escape. A disabled control is skipped by Tab
//! and shows why under the pointer. Back and Forward shortcuts (Cmd+[ and Cmd+], Alt+Left and
//! Alt+Right) belong to the owner's keymap: the header holds no focus of its own.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::Button as Pressable;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, EventEmitter, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TextRun, Toggled, WeakEntity, Window,
    container_query, div, font, relative, rems, transparent_black,
};

/// The toolbar's accessible name.
const LABEL: &str = "Workspace header";
const BACK: &str = "Back";
const FORWARD: &str = "Forward";
const NO_BACK: &str = "Nothing to go back to";
const NO_FORWARD: &str = "Nothing to go forward to";
/// The button that lists the crumbs folded away in a narrow row.
const MORE_PATH: &str = "Show the full path";
/// The accessible name of the mode switch.
const MODES_LABEL: &str = "View mode";
/// What stands between two crumbs.
pub const SEPARATOR: &str = "/";

/// Sizes in rems (16 px at the reference rem): the row and its edges.
const HEIGHT: f32 = 2.875;
const PAD_START: f32 = 0.5;
const PAD_END: f32 = 0.625;
/// An icon button's square, its glyph, and the gap between buttons of one group.
const TARGET: f32 = 1.75;
const ICON: f32 = 1.;
const TOOL_GAP: f32 = 0.125;
/// Space before Back, before the crumbs and before the right group.
const NAV_MARGIN: f32 = 0.25;
const CRUMBS_MARGIN: f32 = 0.5;
const RIGHT_MARGIN: f32 = 0.625;
/// Space between the status, the switch and the actions.
const RIGHT_GAP: f32 = 0.625;
/// Crumbs: text size, the gap on each side of a separator, the separator's width, the widest
/// an ancestor grows, the path menu's button, the height and side padding of an ancestor's hit
/// area.
const CRUMB_SIZE: f32 = 0.8125;
const CRUMB_GAP: f32 = 0.375;
const SEPARATOR_WIDTH: f32 = 0.375;
const CRUMB_MAX: f32 = 10.;
const MORE_WIDTH: f32 = 1.25;
const CRUMB_HEIGHT: f32 = 1.5;
const CRUMB_PAD: f32 = 0.25;
/// The least of the current crumb kept before the mode labels or ancestor crumbs give way.
const CURRENT_MIN: f32 = 6.;
/// The mode switch: track padding, segment height, segment padding with and without its label,
/// glyph, gap between glyph and label, text size.
const SEG_PAD: f32 = 0.125;
const SEG_HEIGHT: f32 = 1.5;
const SEG_BTN_PAD: f32 = 0.5625;
const SEG_BTN_PAD_TIGHT: f32 = 0.4375;
const SEG_ICON: f32 = 0.875;
const SEG_ICON_GAP: f32 = 0.3125;
const SEG_SIZE: f32 = 0.75;
/// The line height of the crumbs' and segments' labels, so no descender is clipped.
const LINE_HEIGHT: f32 = 1.25;
/// The status: text size, height, side padding, mark and its gap, the widest it grows.
const STATUS_SIZE: f32 = 0.71875;
const STATUS_HEIGHT: f32 = 1.5;
const STATUS_PAD: f32 = 0.5625;
const STATUS_MARK: f32 = 0.375;
const STATUS_MARK_GAP: f32 = 0.3125;
const STATUS_MAX: f32 = 12.;
/// The least the status is cut to when nothing else is left to give way: its mark and a little
/// of its word.
const STATUS_MIN: f32 = 3.;
/// How a disabled control is dimmed.
const DISABLED_OPACITY: f32 = 0.4;
/// How much of the text colour is mixed into the warning and danger colours where they colour
/// text, so the status reads on its tint in every theme.
const TONE_INK: f32 = 0.45;
/// The warning and danger tints behind the status.
const TONE_TINT: f32 = 0.14;

/// One step of the path, from the root to what is open. `key` is the owner's and is reported in
/// [`WorkspaceHeaderEvent::PathSelected`].
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub key: SharedString,
    pub label: SharedString,
}

impl Crumb {
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
        }
    }
}

/// One segment of the mode switch.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderMode {
    /// Unique among the modes; reported in [`WorkspaceHeaderEvent::ModeSelected`].
    pub id: SharedString,
    pub label: SharedString,
    /// Without an icon the label never gives way.
    pub icon: Option<IconName>,
    /// Why it cannot be chosen now, one sentence: drawn disabled with the reason as its tooltip
    /// and accessible description.
    pub disabled: Option<SharedString>,
}

impl HeaderMode {
    /// An enabled mode without an icon.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Disabled, saying why.
    pub fn disabled(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = Some(reason.into());
        self
    }
}

/// One icon button. Pressing it emits [`WorkspaceHeaderEvent::ActionInvoked`] with `id`.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderAction {
    /// Unique across the header's leading and trailing actions.
    pub id: SharedString,
    /// Its accessible name and tooltip, e.g. `Hide files`.
    pub label: SharedString,
    pub icon: IconName,
    /// `Some` makes it a toggle that is on or off.
    pub pressed: Option<bool>,
    /// Why it cannot be pressed now, one sentence.
    pub disabled: Option<SharedString>,
    /// Its work is under way: a spinner in place of the icon, no press.
    pub busy: bool,
}

impl HeaderAction {
    /// An enabled push button.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: IconName,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            pressed: None,
            disabled: None,
            busy: false,
        }
    }

    /// A toggle, on or off.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Disabled, saying why.
    pub fn disabled(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = Some(reason.into());
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
}

/// One short condition of what is open, before the mode switch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderStatus {
    pub text: SharedString,
    pub tone: StatusTone,
}

/// How a [`HeaderStatus`] reads: a mark before the word and a tint behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusTone {
    /// A muted dot, e.g. `Read-only`.
    #[default]
    Neutral,
    /// A spinner, e.g. `Opening…`.
    Busy,
    /// The warning colour, e.g. `Offline`.
    Warning,
    /// The danger colour, e.g. `Couldn't load`.
    Critical,
}

/// What the header shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderContent {
    /// Back can go somewhere.
    pub back: bool,
    /// Forward can go somewhere.
    pub forward: bool,
    /// From the root to what is open; the last is the current one. Empty shows no path.
    pub crumbs: Vec<Crumb>,
    /// The switch's segments in order; empty shows no switch.
    pub modes: Vec<HeaderMode>,
    /// The selected mode's id; `None` (or an id not among `modes`) selects none.
    pub mode: Option<SharedString>,
    /// Icon buttons before Back, e.g. a toggle for the navigation column.
    pub leading: Vec<HeaderAction>,
    /// Icon buttons at the right end, e.g. a toggle for the related column.
    pub actions: Vec<HeaderAction>,
    pub status: Option<HeaderStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceHeaderEvent {
    /// Back was pressed.
    Back,
    /// Forward was pressed.
    Forward,
    /// The ancestor crumb with this key was chosen, on the row or in the path menu.
    PathSelected(SharedString),
    /// A mode other than the selected one was chosen.
    ModeSelected(SharedString),
    /// The action with this id was pressed.
    ActionInvoked(SharedString),
}

/// What gives way at a width: see [`fit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// The modes show their labels; otherwise only their icons.
    pub mode_labels: bool,
    /// How many crumbs from the root are folded into the path menu.
    pub hidden_crumbs: usize,
}

/// The width of a label in the header's font, in rems: its text, its size in rems and its weight.
/// The header measures with the window's text system; a test can pass an estimate.
pub type Measure<'a> = &'a dyn Fn(&str, f32, FontWeight) -> f32;

/// The width of `text` laid out in `family` at `size` rems and `weight`, in rems.
fn measure_text(
    window: &Window,
    family: &SharedString,
    text: &str,
    size: f32,
    weight: FontWeight,
) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let mut run_font = font(family.clone());
    run_font.weight = weight;
    let run = TextRun {
        len: text.len(),
        font: run_font,
        color: transparent_black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let rem = window.rem_size();
    let line = window
        .text_system()
        .layout_line(text, rems(size).to_pixels(rem), &[run], None);
    f32::from(line.width) / f32::from(rem)
}

/// The width of one mode segment, in rems.
fn mode_width(mode: &HeaderMode, labels: bool, measure: Measure) -> f32 {
    let shows_label = labels || mode.icon.is_none();
    let pad = if shows_label {
        SEG_BTN_PAD
    } else {
        SEG_BTN_PAD_TIGHT
    };
    let icon = if mode.icon.is_some() { SEG_ICON } else { 0. };
    let label = if shows_label {
        let gap = if mode.icon.is_some() {
            SEG_ICON_GAP
        } else {
            0.
        };
        gap + measure(&mode.label, SEG_SIZE, FontWeight::MEDIUM)
    } else {
        0.
    };
    // The segment's transparent border, one pixel on each side, is a sixteenth of a rem.
    2. * pad + icon + label + 0.125
}

/// The width of the status, in rems.
fn status_width(status: &HeaderStatus, measure: Measure) -> f32 {
    let text = measure(&status.text, STATUS_SIZE, FontWeight::MEDIUM);
    (2. * STATUS_PAD + STATUS_MARK + STATUS_MARK_GAP + text).min(STATUS_MAX)
}

/// The width of the right group, in rems: status, switch, actions and the gaps among them.
fn right_width(content: &HeaderContent, labels: bool, measure: Measure) -> f32 {
    let mut parts = Vec::with_capacity(3);
    if let Some(status) = &content.status {
        parts.push(status_width(status, measure));
    }
    if !content.modes.is_empty() {
        let segments: f32 = content
            .modes
            .iter()
            .map(|mode| mode_width(mode, labels, measure))
            .sum();
        parts.push(2. * SEG_PAD + segments);
    }
    if !content.actions.is_empty() {
        let count = content.actions.len() as f32;
        parts.push(count * TARGET + (count - 1.) * TOOL_GAP);
    }
    if parts.is_empty() {
        return 0.;
    }
    RIGHT_MARGIN + parts.iter().sum::<f32>() + (parts.len() - 1) as f32 * RIGHT_GAP
}

/// Everything on the row but the crumbs, in rems.
fn chrome_width(content: &HeaderContent, labels: bool, measure: Measure) -> f32 {
    let leading = content.leading.len() as f32;
    // The row's items: each leading action, the Back/Forward pair, the crumbs, the right group.
    let items = leading + 3.;
    PAD_START
        + PAD_END
        + leading * TARGET
        + NAV_MARGIN
        + 2. * TARGET
        + CRUMBS_MARGIN
        + (items - 1.) * TOOL_GAP
        + right_width(content, labels, measure)
}

/// The crumbs with the first `hidden` folded into the path menu, in rems; with `cut`, the
/// current crumb counts at most `CURRENT_MIN`.
fn crumbs_width(crumbs: &[Crumb], hidden: usize, cut: bool, measure: Measure) -> f32 {
    let Some(last) = crumbs.len().checked_sub(1) else {
        return 0.;
    };
    let joint = SEPARATOR_WIDTH + 2. * CRUMB_GAP;
    let shown = &crumbs[hidden.min(last)..];
    let text: f32 = shown
        .iter()
        .enumerate()
        .map(|(ix, crumb)| {
            if ix + 1 == shown.len() {
                let width = measure(&crumb.label, CRUMB_SIZE, FontWeight::SEMIBOLD);
                if cut { width.min(CURRENT_MIN) } else { width }
            } else {
                let width = measure(&crumb.label, CRUMB_SIZE, FontWeight::NORMAL);
                // The hit area's padding and transparent border.
                (width + 2. * CRUMB_PAD + 0.125).min(CRUMB_MAX)
            }
        })
        .sum();
    let menu = if hidden > 0 { MORE_WIDTH + joint } else { 0. };
    menu + text + (shown.len() - 1) as f32 * joint
}

/// What the header shows at `width` rems: everything when it fits; else the current crumb cut,
/// down to `CURRENT_MIN`; else also the modes as icons; else also the crumbs from the root
/// folded into the path menu, one at a time, until the rest fits or only the current crumb is
/// left. What still does not fit is taken from the current crumb and then the status.
pub fn fit(content: &HeaderContent, width: f32, measure: Measure) -> Fit {
    let crumbs = &content.crumbs;
    for (labels, cut) in [(true, false), (true, true), (false, true)] {
        if chrome_width(content, labels, measure) + crumbs_width(crumbs, 0, cut, measure) <= width {
            return Fit {
                mode_labels: labels,
                hidden_crumbs: 0,
            };
        }
    }
    let chrome = chrome_width(content, false, measure);
    let last = crumbs.len().saturating_sub(1);
    let hidden_crumbs = (1..last)
        .find(|&hidden| chrome + crumbs_width(crumbs, hidden, true, measure) <= width)
        .unwrap_or(last);
    Fit {
        mode_labels: false,
        hidden_crumbs,
    }
}

/// The colours and radii the row draws with, read from the theme once per frame.
#[derive(Clone, Copy)]
struct Palette {
    foreground: Hsla,
    muted: Hsla,
    faint: Hsla,
    hover: Hsla,
    active: Hsla,
    ring: Hsla,
    link: Hsla,
    page: Hsla,
    track: Hsla,
    tint: Hsla,
    warning: Hsla,
    danger: Hsla,
    radius: Pixels,
    shadow: bool,
}

impl Palette {
    fn new(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            foreground: theme.foreground,
            muted: theme.muted_foreground,
            faint: theme.muted_foreground.opacity(0.5),
            hover: theme.list_hover,
            active: theme.list_active,
            ring: theme.ring,
            link: theme.link,
            page: theme.background,
            track: theme.tab_bar_segmented,
            tint: theme.muted,
            warning: theme.warning,
            danger: theme.danger,
            radius: theme.radius,
            shadow: theme.shadow,
        }
    }

    /// `tone` for text on its tint.
    fn ink(&self, tone: Hsla) -> Hsla {
        tone.blend(self.foreground.opacity(TONE_INK))
    }
}

/// A click handler that tells the header's owner `event`.
fn emit(
    view: &WeakEntity<WorkspaceHeader>,
    event: WorkspaceHeaderEvent,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, _, cx| {
        // Fails only once the header is gone, when nobody is left to tell.
        view.update(cx, |_, cx| cx.emit(event.clone())).ok();
    }
}

/// An icon button of the row: an action, Back or Forward.
fn tool_button(
    accessibility_id: SharedString,
    action: &HeaderAction,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    p: Palette,
) -> Pressable {
    let pressed = action.pressed == Some(true);
    let rest = if pressed { p.link } else { p.muted };
    let hovered = if pressed { p.link } else { p.foreground };
    let tooltip = action
        .disabled
        .clone()
        .unwrap_or_else(|| action.label.clone());
    let glyph: AnyElement = if action.busy {
        Spinner::new().small().color(rest).into_any_element()
    } else {
        Icon::new(action.icon).size(rems(ICON)).into_any_element()
    };
    Pressable::new(accessibility_id.clone())
        .accessibility_id(accessibility_id)
        .accessibility_label(action.label.clone())
        .when_some(action.pressed, |button, pressed| {
            button.aria_toggled(if pressed {
                Toggled::True
            } else {
                Toggled::False
            })
        })
        .when_some(action.disabled.clone(), |button, reason| {
            button.aria_description(reason)
        })
        .disabled(action.disabled.is_some() || action.busy)
        .size(rems(TARGET))
        .flex_shrink_0()
        .rounded(p.radius)
        .border_1()
        .border_color(transparent_black())
        .text_color(rest)
        .when(action.disabled.is_some(), |button| {
            button.opacity(DISABLED_OPACITY)
        })
        .hover(move |style| style.bg(p.hover).text_color(hovered))
        .active(move |style| style.bg(p.active))
        .focus_visible(move |style| style.border_color(p.ring))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .child(glyph)
        .on_click(on_click)
}

/// One segment of the mode switch.
fn mode_button(
    mode: &HeaderMode,
    selected: bool,
    labels: bool,
    view: &WeakEntity<WorkspaceHeader>,
    p: Palette,
) -> Pressable {
    let accessibility_id = SharedString::from(format!("workspace-header.mode.{}", mode.id));
    let show_label = labels || mode.icon.is_none();
    let pad = if show_label {
        SEG_BTN_PAD
    } else {
        SEG_BTN_PAD_TIGHT
    };
    let tooltip = mode.disabled.clone().unwrap_or_else(|| mode.label.clone());
    let view = view.clone();
    let id = mode.id.clone();
    Pressable::new(accessibility_id.clone())
        .accessibility_id(accessibility_id)
        .accessibility_label(mode.label.clone())
        .aria_toggled(if selected {
            Toggled::True
        } else {
            Toggled::False
        })
        .when_some(mode.disabled.clone(), |button, reason| {
            button.aria_description(reason)
        })
        .selected(selected)
        .disabled(mode.disabled.is_some())
        .h(rems(SEG_HEIGHT))
        .px(rems(pad))
        .gap(rems(SEG_ICON_GAP))
        .flex_shrink_0()
        .rounded(p.radius)
        .border_1()
        .border_color(transparent_black())
        .text_size(rems(SEG_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(LINE_HEIGHT))
        .whitespace_nowrap()
        .text_color(if selected { p.foreground } else { p.muted })
        .when(selected, |button| {
            button
                .bg(p.page)
                .when(p.shadow, |button| button.shadow_xs())
        })
        .when(!selected, |button| {
            button.hover(move |style| style.text_color(p.foreground))
        })
        .when(mode.disabled.is_some(), |button| {
            button.opacity(DISABLED_OPACITY)
        })
        .focus_visible(move |style| style.border_color(p.ring))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .when_some(mode.icon, |button, icon| {
            button.child(
                Icon::new(icon)
                    .size(rems(SEG_ICON))
                    .when(selected, |icon| icon.text_color(p.link)),
            )
        })
        .when(show_label, |button| button.child(mode.label.clone()))
        .on_click(move |_, _, cx| {
            // Choosing the selected mode again changes nothing, so it tells nobody.
            if !selected {
                view.update(cx, |_, cx| {
                    cx.emit(WorkspaceHeaderEvent::ModeSelected(id.clone()))
                })
                .ok();
            }
        })
}

fn separator(p: Palette) -> Div {
    div().flex_shrink_0().text_color(p.faint).child(SEPARATOR)
}

/// An ancestor crumb: a button that reports its key.
fn ancestor_crumb(crumb: &Crumb, view: &WeakEntity<WorkspaceHeader>, p: Palette) -> Pressable {
    let accessibility_id = SharedString::from(format!("workspace-header.crumb.{}", crumb.key));
    let tooltip = crumb.label.clone();
    Pressable::new(accessibility_id.clone())
        .accessibility_id(accessibility_id)
        .accessibility_label(crumb.label.clone())
        .h(rems(CRUMB_HEIGHT))
        .min_w_0()
        .max_w(rems(CRUMB_MAX))
        .line_height(relative(LINE_HEIGHT))
        // `fit` made room for every ancestor shown; only the current crumb is cut.
        .flex_shrink_0()
        .px(rems(CRUMB_PAD))
        .rounded(p.radius)
        .border_1()
        .border_color(transparent_black())
        .text_color(p.muted)
        .hover(move |style| style.bg(p.hover).text_color(p.foreground))
        .active(move |style| style.bg(p.active))
        .focus_visible(move |style| style.border_color(p.ring))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .child(div().min_w_0().truncate().child(crumb.label.clone()))
        .on_click(emit(
            view,
            WorkspaceHeaderEvent::PathSelected(crumb.key.clone()),
        ))
}

/// The path: the menu of folded crumbs, the ancestors, the current crumb.
fn render_crumbs(
    crumbs: &[Crumb],
    hidden: usize,
    view: &WeakEntity<WorkspaceHeader>,
    p: Palette,
) -> Div {
    let row = h_flex()
        .flex_1()
        // The path may ellipsize, but the disclosure must remain a complete hit target.
        .min_w(rems(if hidden > 0 {
            MORE_WIDTH + CRUMB_GAP
        } else {
            0.
        }))
        .ml(rems(CRUMBS_MARGIN))
        .gap(rems(CRUMB_GAP))
        .overflow_hidden()
        .text_size(rems(CRUMB_SIZE))
        .whitespace_nowrap();
    let Some((current, ancestors)) = crumbs.split_last() else {
        return row;
    };
    let hidden = hidden.min(ancestors.len());
    let (folded, shown) = ancestors.split_at(hidden);
    let row = row.when(!folded.is_empty(), |row| {
        let folded = folded.to_vec();
        let view = view.clone();
        row.child(
            Button::new("workspace-header-more-path")
                .ghost()
                .xsmall()
                .icon(IconName::Ellipsis)
                .tooltip(MORE_PATH)
                .accessibility_label(MORE_PATH)
                .accessibility_id("workspace-header.crumbs-more")
                // The Kit opens the menu on a pointer press and gives the trigger no click
                // handler, so it would offer assistive technology no press; with an empty one
                // it does, and a press is delivered as the pointer's, which opens the menu.
                .on_click(|_, _, _| {})
                .dropdown_menu(move |mut menu, _, _| {
                    for crumb in &folded {
                        let view = view.clone();
                        let key = crumb.key.clone();
                        menu = menu.item(PopupMenuItem::new(crumb.label.clone()).on_click(
                            move |_, _, cx| {
                                view.update(cx, |_, cx| {
                                    cx.emit(WorkspaceHeaderEvent::PathSelected(key.clone()))
                                })
                                .ok();
                            },
                        ));
                    }
                    menu
                }),
        )
        .child(separator(p))
    });
    let tooltip = current.label.clone();
    row.children(shown.iter().flat_map(|crumb| {
        [
            ancestor_crumb(crumb, view, p).into_any_element(),
            separator(p).into_any_element(),
        ]
    }))
    .child(
        div()
            .id("workspace-header-current")
            .accessibility_id(SharedString::from(format!(
                "workspace-header.crumb.{}",
                current.key
            )))
            .role(Role::Label)
            .aria_label(current.label.clone())
            .min_w_0()
            .flex_shrink(1.)
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.foreground)
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .child(current.label.clone()),
    )
}

fn render_status(status: &HeaderStatus, p: Palette) -> impl IntoElement + use<> {
    let (tint, ink, mark) = match status.tone {
        StatusTone::Neutral => (p.tint, p.muted, Some(p.muted)),
        StatusTone::Busy => (p.tint, p.muted, None),
        StatusTone::Warning => (
            p.warning.opacity(TONE_TINT),
            p.ink(p.warning),
            Some(p.warning),
        ),
        StatusTone::Critical => (p.danger.opacity(TONE_TINT), p.ink(p.danger), Some(p.danger)),
    };
    h_flex()
        .id("workspace-header-status")
        .accessibility_id("workspace-header.status")
        .role(Role::Status)
        .aria_label(status.text.clone())
        // The last thing to give way: cut down to its mark, whole in its accessible name.
        .min_w(rems(STATUS_MIN))
        .max_w(rems(STATUS_MAX))
        .h(rems(STATUS_HEIGHT))
        .px(rems(STATUS_PAD))
        .gap(rems(STATUS_MARK_GAP))
        .rounded_full()
        .bg(tint)
        .text_size(rems(STATUS_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink)
        .map(|pill| match mark {
            Some(color) => pill.child(
                div()
                    .size(rems(STATUS_MARK))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(color),
            ),
            None => pill.child(Spinner::new().xsmall().color(ink)),
        })
        .child(div().min_w_0().truncate().child(status.text.clone()))
}

/// The status, the mode switch and the trailing actions.
fn render_right(
    content: &HeaderContent,
    labels: bool,
    view: &WeakEntity<WorkspaceHeader>,
    rem: Pixels,
    p: Palette,
) -> Div {
    let modes = (!content.modes.is_empty()).then(|| {
        let selected = content.mode.as_ref();
        h_flex()
            .id("workspace-header-modes")
            .accessibility_id("workspace-header.modes")
            .role(Role::Group)
            .aria_label(MODES_LABEL)
            .flex_shrink_0()
            .p(rems(SEG_PAD))
            // Concentric with the segments inside it.
            .rounded(p.radius + rem * SEG_PAD)
            .bg(p.track)
            .children(
                content
                    .modes
                    .iter()
                    .map(|mode| mode_button(mode, selected == Some(&mode.id), labels, view, p)),
            )
    });
    let actions = (!content.actions.is_empty()).then(|| {
        h_flex()
            .flex_shrink_0()
            .gap(rems(TOOL_GAP))
            .children(content.actions.iter().map(|action| {
                tool_button(
                    SharedString::from(format!("workspace-header.action.{}", action.id)),
                    action,
                    emit(view, WorkspaceHeaderEvent::ActionInvoked(action.id.clone())),
                    p,
                )
            }))
    });
    h_flex()
        .min_w_0()
        .ml(rems(RIGHT_MARGIN))
        .gap(rems(RIGHT_GAP))
        .children(
            content
                .status
                .as_ref()
                .map(|status| render_status(status, p)),
        )
        .children(modes)
        .children(actions)
}

fn render_row(
    content: &HeaderContent,
    fit: Fit,
    view: &WeakEntity<WorkspaceHeader>,
    rem: Pixels,
    p: Palette,
) -> Div {
    let back = HeaderAction {
        disabled: (!content.back).then(|| NO_BACK.into()),
        ..HeaderAction::new("back", BACK, IconName::ArrowLeft)
    };
    let forward = HeaderAction {
        disabled: (!content.forward).then(|| NO_FORWARD.into()),
        ..HeaderAction::new("forward", FORWARD, IconName::ArrowRight)
    };
    h_flex()
        .size_full()
        .gap(rems(TOOL_GAP))
        .pl(rems(PAD_START))
        .pr(rems(PAD_END))
        .overflow_hidden()
        .children(content.leading.iter().map(|action| {
            tool_button(
                SharedString::from(format!("workspace-header.action.{}", action.id)),
                action,
                emit(view, WorkspaceHeaderEvent::ActionInvoked(action.id.clone())),
                p,
            )
        }))
        .child(
            h_flex()
                .flex_shrink_0()
                .ml(rems(NAV_MARGIN))
                .child(tool_button(
                    "workspace-header.back".into(),
                    &back,
                    emit(view, WorkspaceHeaderEvent::Back),
                    p,
                ))
                .child(tool_button(
                    "workspace-header.forward".into(),
                    &forward,
                    emit(view, WorkspaceHeaderEvent::Forward),
                    p,
                )),
        )
        .child(render_crumbs(&content.crumbs, fit.hidden_crumbs, view, p))
        .child(render_right(content, fit.mode_labels, view, rem, p))
}

/// The header. See the module documentation.
pub struct WorkspaceHeader {
    /// Shared with the frame's layout callback, which runs after this view's render.
    content: Rc<HeaderContent>,
}

impl EventEmitter<WorkspaceHeaderEvent> for WorkspaceHeader {}

impl WorkspaceHeader {
    /// A header showing `content`.
    pub fn new(content: HeaderContent) -> Self {
        Self {
            content: Rc::new(content),
        }
    }

    /// What the header shows.
    pub fn content(&self) -> &HeaderContent {
        &self.content
    }

    /// Shows something else, or the same with new values; an equal content changes nothing.
    pub fn set_content(&mut self, content: HeaderContent, cx: &mut Context<Self>) {
        if *self.content != content {
            self.content = Rc::new(content);
            cx.notify();
        }
    }
}

impl Render for WorkspaceHeader {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content.clone();
        let view = cx.weak_entity();
        let theme = cx.theme();
        div()
            .id("workspace-header")
            .accessibility_id("workspace-header")
            .role(Role::Toolbar)
            .aria_label(LABEL)
            .w_full()
            .h(rems(HEIGHT))
            .flex_shrink_0()
            .bg(theme.background)
            .text_color(theme.foreground)
            .border_b_1()
            .border_color(theme.border)
            // What gives way depends on the width the row is given, known only after layout.
            .child(container_query(move |size, window, cx| {
                let rem = window.rem_size();
                let family = cx.theme().font_family.clone();
                let measure = |text: &str, size: f32, weight: FontWeight| {
                    measure_text(window, &family, text, size, weight)
                };
                let fit = fit(&content, f32::from(size.width) / f32::from(rem), &measure);
                render_row(&content, fit, &view, rem, Palette::new(cx))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Crumb, Fit, HeaderAction, HeaderContent, HeaderMode, HeaderStatus, StatusTone,
        chrome_width, crumbs_width, fit,
    };
    use gpui_kit::FontWeight;
    use gpui_kit::assets::IconName;

    /// An estimate in place of the text system: half an em a character, a full em for CJK.
    fn measure(text: &str, size: f32, _: FontWeight) -> f32 {
        text.chars()
            .map(|c| if c.is_ascii() { 0.5 } else { 1. })
            .sum::<f32>()
            * size
    }

    fn content() -> HeaderContent {
        HeaderContent {
            back: true,
            forward: false,
            crumbs: vec![
                Crumb::new("space", "Design Team"),
                Crumb::new("folder", "Projects"),
                Crumb::new("note", "Project Atlas, the long-form planning document"),
            ],
            modes: vec![
                HeaderMode::new("read", "Read").icon(IconName::Eye),
                HeaderMode::new("source", "Markdown").icon(IconName::FileText),
            ],
            mode: Some("read".into()),
            leading: vec![HeaderAction::new(
                "files",
                "Hide files",
                IconName::PanelLeft,
            )],
            actions: vec![HeaderAction::new(
                "related",
                "Hide related",
                IconName::PanelRight,
            )],
            status: None,
        }
    }

    fn shown(labels: bool, hidden_crumbs: usize) -> Fit {
        Fit {
            mode_labels: labels,
            hidden_crumbs,
        }
    }

    #[test]
    fn everything_shows_when_it_fits() {
        assert_eq!(fit(&content(), 80., &measure), shown(true, 0));
    }

    #[test]
    fn the_current_crumb_is_cut_before_the_mode_labels_give_way() {
        let content = content();
        let full = chrome_width(&content, true, &measure)
            + crumbs_width(&content.crumbs, 0, false, &measure);
        let cut = chrome_width(&content, true, &measure)
            + crumbs_width(&content.crumbs, 0, true, &measure);
        assert!(cut < full);
        assert_eq!(fit(&content, cut, &measure), shown(true, 0));
        assert_eq!(fit(&content, full - 0.1, &measure), shown(true, 0));
    }

    #[test]
    fn mode_labels_give_way_before_any_crumb() {
        let content = content();
        let all = crumbs_width(&content.crumbs, 0, true, &measure);
        let width = chrome_width(&content, false, &measure) + all;
        assert!(width < chrome_width(&content, true, &measure) + all);
        assert_eq!(fit(&content, width, &measure), shown(false, 0));
    }

    #[test]
    fn crumbs_fold_from_the_root_and_the_current_one_stays() {
        let content = content();
        let chrome = chrome_width(&content, false, &measure);
        let one = chrome + crumbs_width(&content.crumbs, 1, true, &measure);
        assert!(one < chrome + crumbs_width(&content.crumbs, 0, true, &measure));
        assert_eq!(fit(&content, one, &measure).hidden_crumbs, 1);
        assert_eq!(fit(&content, chrome + 0.5, &measure).hidden_crumbs, 2);
        assert_eq!(fit(&content, 1., &measure).hidden_crumbs, 2);
    }

    #[test]
    fn a_mode_without_an_icon_keeps_its_label() {
        let mut content = content();
        content.modes = vec![
            HeaderMode::new("read", "Read"),
            HeaderMode::new("edit", "Edit"),
        ];
        assert_eq!(
            chrome_width(&content, true, &measure),
            chrome_width(&content, false, &measure)
        );
    }

    #[test]
    fn a_status_is_counted_and_capped() {
        let mut content = content();
        let without = chrome_width(&content, true, &measure);
        content.status = Some(HeaderStatus {
            text: "Offline".into(),
            tone: StatusTone::Warning,
        });
        let with = chrome_width(&content, true, &measure);
        assert!(with > without);
        content.status = Some(HeaderStatus {
            text: "x".repeat(400).into(),
            tone: StatusTone::Critical,
        });
        assert!(chrome_width(&content, true, &measure) - without <= 12. + 0.625 + 1e-4);
    }

    #[test]
    fn wide_text_folds_sooner() {
        let mut content = content();
        let latin = chrome_width(&content, false, &measure)
            + crumbs_width(&content.crumbs, 0, true, &measure);
        content.crumbs[1] = Crumb::new("folder", "プロジェクト資料");
        assert_eq!(fit(&content, latin, &measure).hidden_crumbs, 1);
    }

    #[test]
    fn a_single_crumb_never_folds_and_no_crumbs_take_no_room() {
        let mut content = content();
        content.crumbs = vec![Crumb::new("note", "A very long note title that cannot fit")];
        assert_eq!(fit(&content, 1., &measure).hidden_crumbs, 0);
        content.crumbs.clear();
        assert_eq!(crumbs_width(&content.crumbs, 0, true, &measure), 0.);
        assert_eq!(fit(&content, 1., &measure).hidden_crumbs, 0);
    }
}
