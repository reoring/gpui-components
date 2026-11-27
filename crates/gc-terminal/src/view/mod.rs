//! The view half: draws the [`Screen`] it is given on a cell grid of the theme's mono font,
//! reports what the person types as the bytes a terminal sends, and reports its size in
//! cells. It never parses an escape sequence.

mod glyphs;
mod input;
mod paint;
mod palette;
mod selection;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, Bounds, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, Global,
    InteractiveElement as _, IntoElement, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, Render, Role, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, font, px,
};

pub use palette::Palette;

use crate::emulator::{Key, KeyCode, Screen, key_bytes, paste_bytes};
use input::Claim;
use paint::{CursorLook, Frame, Metrics, Size};
use selection::{Selection, locate, selected_text, word_at};

/// The key context of the view, for an application's own key predicates (`!Terminal`).
pub const KEY_CONTEXT: &str = "Terminal";
/// Line height as a part of the mono font's size, rounded to whole pixels.
const LINE_HEIGHT: f32 = 1.3;
/// Room between the view's edge and its grid, logical pixels.
const PADDING: f32 = 6.;
/// The screen a view shows before it is given one.
const FIRST_SIZE: (u16, u16) = (80, 24);

/// What the view reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// Bytes for the far end: a key press (through [`key_bytes`]) or a paste (through
    /// [`paste_bytes`]), in the modes of the screen shown.
    Input(Vec<u8>),
    /// The whole cells that fit the view changed; reported once per change. An application
    /// resizes its emulator and tells the far end.
    Resized { columns: u16, rows: u16 },
    /// The wheel asked to move the view through the scrollback by this many lines (positive:
    /// back), or a key was typed while the view was moved back (back to the live screen).
    ScrollRequested(i32),
    /// The selection was put on the clipboard.
    Copied,
}

/// The keystrokes a focused view leaves to the window's key bindings ([`leave_to_host`]).
#[derive(Default)]
struct HostKeys(Vec<Keystroke>);

impl Global for HostKeys {}

/// Leaves `keystrokes` to the window's key bindings while a view has the keyboard: the view
/// sends nothing for them, so an application keeps a shortcut of its own (a key that hides
/// the terminal, say). Every other key the terminal sends something for reaches the far end
/// first. Application-wide; adding a keystroke twice keeps one.
pub fn leave_to_host(cx: &mut App, keystrokes: impl IntoIterator<Item = Keystroke>) {
    let keys = &mut cx.default_global::<HostKeys>().0;
    for keystroke in keystrokes {
        if !keys.iter().any(|kept| input::same_key(kept, &keystroke)) {
            keys.push(keystroke);
        }
    }
}

/// A terminal view: give it screens, subscribe to [`TerminalEvent`].
pub struct TerminalView {
    focus: FocusHandle,
    screen: Arc<Screen>,
    metrics: Option<Metrics>,
    /// Where the grid was last painted, for the pointer.
    grid: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The grid size last reported.
    reported: Option<(u16, u16)>,
    selection: Option<Selection>,
    dragging: bool,
    /// Wheel pixels not yet a whole line.
    wheel: f32,
    /// Claims the keys the view takes before any key binding of the window sees them.
    _keys: Subscription,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let view = cx.weak_entity();
        let _keys = cx.intercept_keystrokes(move |event, window, cx| {
            view.update(cx, |view, cx| view.intercept(&event.keystroke, window, cx))
                .ok();
        });
        Self {
            focus: cx.focus_handle(),
            screen: Arc::new(Screen::blank(FIRST_SIZE.0, FIRST_SIZE.1)),
            metrics: None,
            grid: Rc::default(),
            reported: None,
            selection: None,
            dragging: false,
            wheel: 0.,
            _keys,
        }
    }

    /// Shows `screen`. The selection stays on its cells unless the grid size changed.
    pub fn set_screen(&mut self, screen: Arc<Screen>, cx: &mut Context<Self>) {
        if Arc::ptr_eq(&self.screen, &screen) {
            return;
        }
        if (screen.columns, screen.rows) != (self.screen.columns, self.screen.rows) {
            self.selection = None;
            self.dragging = false;
        }
        self.screen = screen;
        cx.notify();
    }

    /// The screen shown.
    pub fn screen(&self) -> &Arc<Screen> {
        &self.screen
    }

    /// The grid size last reported by [`TerminalEvent::Resized`]; `None` before the first
    /// frame.
    pub fn grid_size(&self) -> Option<(u16, u16)> {
        self.reported
    }

    /// Gives the view the keyboard.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    /// The selected text, if anything is selected.
    pub fn selected_text(&self) -> Option<String> {
        let selection = self.selection.filter(|selection| !selection.is_empty())?;
        Some(selected_text(&self.screen, &selection))
    }

    /// Puts the selection on the clipboard; whether there was one.
    pub fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.selected_text() else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(TerminalEvent::Copied);
        true
    }

    /// Sends the clipboard's text as a paste.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.send(paste_bytes(&text, self.screen.modes), cx);
        }
    }

    fn send(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if self.screen.scrolled > 0 {
            let back = i32::try_from(self.screen.scrolled).unwrap_or(i32::MAX);
            cx.emit(TerminalEvent::ScrollRequested(-back));
        }
        cx.emit(TerminalEvent::Input(bytes));
    }

    /// The cell grid of the theme's mono font, measured again when the font changes.
    fn measure(&mut self, window: &Window, cx: &App) -> Metrics {
        let theme = cx.theme();
        if let Some(metrics) = &self.metrics
            && metrics.family == theme.mono_font_family
            && metrics.font_size == theme.mono_font_size
        {
            return metrics.clone();
        }
        let family = theme.mono_font_family.clone();
        let font_size = theme.mono_font_size;
        let text_system = window.text_system();
        let id = text_system.resolve_font(&font(family.clone()));
        let advance = text_system
            .advance(id, font_size, 'M')
            .map(|size| f32::from(size.width))
            .or_else(|_| text_system.em_advance(id, font_size).map(f32::from))
            .unwrap_or(f32::from(font_size) / 2.);
        let metrics = Metrics {
            family,
            font_size,
            advance,
            line_height: (f32::from(font_size) * LINE_HEIGHT).round(),
        };
        self.metrics = Some(metrics.clone());
        metrics
    }

    /// Called while painting with the grid that fits; reports it when it changed.
    fn fitted(&mut self, grid: (u16, u16), cx: &mut Context<Self>) {
        if self.reported == Some(grid) {
            return;
        }
        self.reported = Some(grid);
        self.selection = None;
        self.dragging = false;
        let (columns, rows) = grid;
        cx.emit(TerminalEvent::Resized { columns, rows });
    }

    /// The boundary and the cell under a window position.
    fn locate(&self, position: Point<Pixels>) -> Option<(selection::Boundary, u16)> {
        let bounds = self.grid.get()?;
        let metrics = self.metrics.as_ref()?;
        let offset = position - bounds.origin;
        Some(locate(
            f32::from(offset.x),
            f32::from(offset.y),
            metrics.advance,
            metrics.line_height,
            self.screen.columns,
            self.screen.rows,
        ))
    }

    /// Every keystroke of the window comes here before key bindings see it. While the view has
    /// the keyboard it takes each one [`input::claim`] gives it, so no binding of the host
    /// (focus movement, copy, a shortcut) gets it; the rest go on as usual. A keystroke that
    /// continues a multi-stroke binding the host started is the host's.
    fn intercept(&mut self, keystroke: &Keystroke, window: &Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) || window.has_pending_keystrokes() {
            return;
        }
        let selected = self
            .selection
            .is_some_and(|selection| !selection.is_empty());
        let host = cx
            .try_global::<HostKeys>()
            .map_or(&[][..], |keys| &keys.0[..]);
        let mac = cfg!(target_os = "macos");
        match input::claim(keystroke, self.screen.modes, selected, mac, host) {
            Claim::Pass => return,
            Claim::Copy => {
                self.copy(cx);
            }
            Claim::Paste => self.paste(cx),
            Claim::Send(bytes) => self.send(bytes, cx),
        }
        cx.stop_propagation();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        let Some((boundary, cell)) = self.locate(event.position) else {
            return;
        };
        if event.click_count >= 2 {
            self.selection = word_at(&self.screen, boundary.row, cell);
            self.dragging = false;
        } else {
            self.selection = Some(Selection {
                anchor: boundary,
                head: boundary,
            });
            self.dragging = true;
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.dragging || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some((boundary, _)) = self.locate(event.position) else {
            return;
        };
        if let Some(selection) = &mut self.selection
            && selection.head != boundary
        {
            selection.head = boundary;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        if self.selection.is_some_and(|selection| selection.is_empty()) {
            self.selection = None;
        }
        cx.notify();
    }

    fn scroll_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(metrics) = &self.metrics else {
            return;
        };
        let line_height = metrics.line_height;
        let delta = f32::from(event.delta.pixel_delta(px(line_height)).y);
        let (lines, rest) = input::wheel_lines(self.wheel, delta, line_height);
        self.wheel = rest;
        if lines == 0 {
            return;
        }
        cx.stop_propagation();
        let modes = self.screen.modes;
        if !modes.alternate_screen {
            cx.emit(TerminalEvent::ScrollRequested(lines));
            return;
        }
        // A full-screen program has no scrollback: the wheel is its arrow keys.
        let arrow = Key::new(if lines > 0 {
            KeyCode::Up
        } else {
            KeyCode::Down
        });
        if let Some(bytes) = key_bytes(&arrow, modes) {
            cx.emit(TerminalEvent::Input(
                bytes.repeat(lines.unsigned_abs() as usize),
            ));
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let metrics = self.measure(window, cx);
        let theme = cx.theme();
        let focused = self.focus.is_focused(window);
        let frame = Frame {
            screen: self.screen.clone(),
            metrics: metrics.clone(),
            palette: Palette::of(theme),
            selection: self.selection.filter(|selection| !selection.is_empty()),
            selection_color: theme.selection,
            cursor: if focused {
                CursorLook::Block
            } else {
                CursorLook::Outline
            },
            caret: theme.caret,
        };
        let label: SharedString = if self.screen.title.is_empty() {
            "Terminal".into()
        } else {
            SharedString::from(self.screen.title.to_string())
        };
        let grid = self.grid.clone();
        let view = cx.entity().downgrade();
        let reported = self.reported;
        div()
            .id("terminal")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .role(Role::Terminal)
            .aria_label(label)
            .size_full()
            .p(px(PADDING))
            .overflow_hidden()
            .bg(theme.background)
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll_wheel))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        grid.set(Some(bounds));
                        let fit = metrics.fit(Size {
                            width: f32::from(bounds.size.width),
                            height: f32::from(bounds.size.height),
                        });
                        if reported != Some(fit) {
                            view.update(cx, |view, cx| view.fitted(fit, cx)).ok();
                        }
                    },
                    move |bounds, (), window, cx| frame.paint(bounds, window, cx),
                )
                .size_full(),
            )
    }
}
