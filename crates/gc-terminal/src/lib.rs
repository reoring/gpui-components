//! A terminal in two halves (docs/DESIGN.md §17).
//!
//! - The emulator ([`Emulator`]): bytes in, a finished [`Screen`] out. It knows no GPUI and is
//!   `Send`, so an application feeds it off the UI thread.
//! - The view ([`TerminalView`]): draws the screen it is given, reports what the person types
//!   as the bytes a terminal sends, and reports its size in cells.
//!
//! It is the one part of this repository an application links instead of copying: it needs a
//! terminal-emulation crate, which a template may not (rule 1 of `gc-templates`).
//!
//! # Use
//!
//! The application owns an [`Emulator`] and the far end (a pty, a WebSocket to a container);
//! the view owns nothing but the picture.
//!
//! ```ignore
//! let view = cx.new(TerminalView::new);
//! cx.subscribe(&view, |this, _, event: &TerminalEvent, cx| match event {
//!     TerminalEvent::Input(bytes) => this.far_end.write(bytes),
//!     TerminalEvent::Resized { columns, rows } => {
//!         this.far_end.resize(*columns, *rows);
//!         this.emulator.resize(*columns, *rows); // then hand over a new screen
//!     }
//!     TerminalEvent::ScrollRequested(lines) => this.emulator.scroll(*lines),
//!     TerminalEvent::Copied => {}
//! });
//! // For each chunk the far end writes, on a background executor:
//! emulator.feed(&chunk);
//! let screen = emulator.screen();
//! // back on the UI thread, at most once a frame:
//! view.update(cx, |view, cx| view.set_screen(screen, cx));
//! ```
//!
//! The host window is a GPUI Kit window (`gpui_kit::init`, a theme). Nothing else is
//! registered: the view claims its keys through a keystroke interceptor it holds. Its key
//! context is [`KEY_CONTEXT`].
//!
//! Colours: `Default` is the theme's foreground on its background; the sixteen ANSI colours
//! are theme tokens chosen per mode: the six colours and their bright variants read as text on
//! the theme's background, black and white are its dark and light ends
//! ([`Palette::from_tokens`] has the table); 16–231 are the xterm 6×6×6 cube, 232–255 its grey
//! ramp; true colour is drawn as given. Bold is the font's bold, faint is 60% of the text
//! colour, inverse swaps text and fill. Box-drawing and block characters are drawn as
//! rectangles, so tables join across cells and rows.
//!
//! # Adapt
//!
//! - The scrollback length is the application's (`Emulator::new`); so is when to feed and
//!   how often to hand over a screen (once per frame is enough).
//! - Mouse reporting is not sent: [`Modes::mouse`] says what the far end asked for, and an
//!   application that wants it reports through its own input. Device queries (a cursor
//!   position report, device attributes) are not answered.
//! - The word a double click selects stops at blanks and `"'`()[]{}<>|,;`.
//! - The view draws in the theme's mono font and size, line height 1.3, with 6 px around the
//!   grid; change the constants at the top of `view/mod.rs` for another look.
//!
//! # Keys
//!
//! - The view takes the keyboard when clicked or [`TerminalView::focus`]ed. While it has it,
//!   every key that sends something goes to [`TerminalEvent::Input`] (through [`key_bytes`]
//!   in the screen's modes) and stops there, before any key binding of the window sees it:
//!   Tab, Shift+Tab, Control+C and an application's own shortcuts reach the far end, not the
//!   host. Command (macOS) and Super keys send nothing, so they go on to the host's bindings.
//! - An application keeps a shortcut of its own with [`leave_to_host`]: those keystrokes go
//!   to the window's bindings and send nothing. So does a keystroke that continues a
//!   multi-stroke binding the host started.
//! - Copy: Command+C on macOS, Control+Shift+C elsewhere, when there is a selection; without
//!   one Control+Shift+C sends `^C` as xterm does and Command+C goes on to the host. Paste:
//!   Command+V, Control+Shift+V; the clipboard's text goes through [`paste_bytes`].
//! - A key typed while the view is moved back into the scrollback first asks to return to
//!   the live screen ([`TerminalEvent::ScrollRequested`] with a negative count).
//! - Pointer: drag selects a stream of cells, a double click a word. The wheel scrolls the
//!   scrollback; on the alternate screen (a full-screen program) it sends Up and Down.

mod emulator;
mod view;

pub use emulator::{
    CellRef, Color, Cursor, Emulator, Key, KeyCode, KeyModifiers, Line, Modes, MouseMode, Run,
    Screen, Style, key_bytes, line_text, paste_bytes,
};
pub use view::{KEY_CONTEXT, Palette, TerminalEvent, TerminalView, leave_to_host};
