//! The emulator half: bytes the far end wrote in, a finished [`Screen`] out. It names nothing
//! of GPUI and is `Send`, so an application feeds it on a background thread and hands the
//! screen to the view.

mod keys;
mod screen;

use std::cell::OnceCell;
use std::sync::Arc;

pub use keys::{Key, KeyCode, KeyModifiers, key_bytes, paste_bytes};
pub use screen::{CellRef, Color, Cursor, Line, Modes, MouseMode, Run, Screen, Style, line_text};

/// A terminal emulator: a `vt100` parser and the screen it keeps.
///
/// - [`feed`](Self::feed) takes what the far end wrote, in chunks of any size: an escape
///   sequence or a UTF-8 character split over two chunks gives the same screen as unsplit.
/// - [`scroll`](Self::scroll) moves the view through the scrollback. While it is moved back,
///   new output keeps the same lines in view (the offset grows with each line that scrolls
///   off the live screen); scrolling to 0 shows the live screen again.
/// - [`screen`](Self::screen) is the finished picture; taking it again before anything
///   changed returns the same `Arc`.
pub struct Emulator {
    parser: vt100::Parser<Reports>,
    revision: u64,
    picture: OnceCell<Arc<Screen>>,
}

/// What the parser reports besides the screen.
#[derive(Default)]
struct Reports {
    title: Option<Arc<str>>,
}

impl vt100::Callbacks for Reports {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = Some(String::from_utf8_lossy(title).into());
    }
}

/// A size of at least one cell.
fn cells(count: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(count.max(1)).unwrap_or(std::num::NonZeroU16::MIN)
}

impl Emulator {
    /// An empty terminal `columns` × `rows` cells (each at least 1) that keeps `scrollback`
    /// lines above the live screen.
    pub fn new(columns: u16, rows: u16, scrollback: usize) -> Self {
        Self {
            parser: vt100::Parser::new_with_callbacks(
                cells(rows),
                cells(columns),
                scrollback,
                Reports::default(),
            ),
            revision: 0,
            picture: OnceCell::new(),
        }
    }

    /// Takes what the far end wrote.
    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.parser.process(bytes);
        self.changed();
    }

    /// Changes the size in cells (each at least 1). Rows are cut or padded as `vt100` does: a
    /// shorter screen pushes its top rows into the scrollback, a narrower one cuts rows.
    pub fn resize(&mut self, columns: u16, rows: u16) {
        let (current_rows, current_columns) = self.parser.screen().size();
        if (current_columns.get(), current_rows.get()) == (columns.max(1), rows.max(1)) {
            return;
        }
        self.parser.set_size(cells(rows), cells(columns));
        self.changed();
    }

    /// Moves the view `lines` back into the scrollback (negative: towards the live screen),
    /// clamped to the scrollback there is. The alternate screen has none.
    pub fn scroll(&mut self, lines: i32) {
        let screen = self.parser.screen_mut();
        let current = screen.scrollback();
        let target = if lines >= 0 {
            current.saturating_add(lines.unsigned_abs() as usize)
        } else {
            current.saturating_sub(lines.unsigned_abs() as usize)
        };
        screen.set_scrollback(target);
        if screen.scrollback() != current {
            self.changed();
        }
    }

    /// The finished picture.
    pub fn screen(&self) -> Arc<Screen> {
        self.picture
            .get_or_init(|| {
                Arc::new(picture(
                    self.parser.screen(),
                    self.parser.callbacks(),
                    self.revision,
                ))
            })
            .clone()
    }

    fn changed(&mut self) {
        self.revision += 1;
        self.picture = OnceCell::new();
    }
}

fn picture(screen: &vt100::Screen, reports: &Reports, revision: u64) -> Screen {
    let (rows, columns) = screen.size();
    let (rows, columns) = (rows.get(), columns.get());
    let scrolled = screen.scrollback();
    let lines = (0..rows).map(|row| line(screen, row, columns)).collect();
    let (cursor_row, cursor_column) = screen.cursor_position();
    let shown_row = usize::from(cursor_row) + scrolled;
    let cursor = (!screen.hide_cursor() && shown_row < usize::from(rows)).then(|| Cursor {
        row: shown_row as u16,
        column: cursor_column.min(columns - 1),
    });
    Screen {
        columns,
        rows,
        lines,
        cursor,
        modes: modes(screen),
        title: reports.title.clone().unwrap_or_else(|| Arc::from("")),
        scrolled,
        revision,
    }
}

fn modes(screen: &vt100::Screen) -> Modes {
    Modes {
        application_cursor: screen.application_cursor(),
        application_keypad: screen.application_keypad(),
        bracketed_paste: screen.bracketed_paste(),
        alternate_screen: screen.alternate_screen(),
        hide_cursor: screen.hide_cursor(),
        mouse: match screen.mouse_protocol_mode() {
            vt100::MouseProtocolMode::None => MouseMode::Off,
            vt100::MouseProtocolMode::Press => MouseMode::Press,
            vt100::MouseProtocolMode::PressRelease => MouseMode::PressRelease,
            vt100::MouseProtocolMode::ButtonMotion => MouseMode::ButtonMotion,
            vt100::MouseProtocolMode::AnyMotion => MouseMode::AnyMotion,
        },
    }
}

fn color(color: vt100::Color) -> Color {
    match color {
        vt100::Color::Default => Color::Default,
        vt100::Color::Idx(index) => Color::Indexed(index),
        vt100::Color::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
    }
}

fn style(cell: &vt100::Cell) -> Style {
    Style {
        foreground: color(cell.fgcolor()),
        background: color(cell.bgcolor()),
        bold: cell.bold(),
        dim: cell.dim(),
        italic: cell.italic(),
        underline: cell.underline(),
        inverse: cell.inverse(),
    }
}

/// One row as runs: cells of one style that are one character each share a run; a wide
/// character or a cluster is a run of its own. Trailing blank cells are left out.
fn line(screen: &vt100::Screen, row: u16, columns: u16) -> Line {
    let mut runs: Vec<Run> = Vec::new();
    let mut column = 0;
    while column < columns {
        let Some(cell) = screen.cell(row, column) else {
            break;
        };
        let width = if cell.is_wide() { 2 } else { 1 }.min(columns - column);
        column += width;
        if cell.is_wide_continuation() {
            continue;
        }
        let style = style(cell);
        let text = if cell.has_contents() {
            cell.contents()
        } else {
            " "
        };
        let cluster = width > 1 || text.chars().nth(1).is_some();
        match runs.last_mut() {
            Some(last) if !cluster && !last.cluster && last.style == style => {
                last.text.push_str(text);
                last.cells += 1;
            }
            _ => runs.push(Run {
                text: text.to_owned(),
                style,
                cells: width,
                cluster,
            }),
        }
    }
    trim_trailing_blanks(&mut runs);
    Line {
        runs,
        wrapped: screen.row_wrapped(row),
    }
}

fn trim_trailing_blanks(runs: &mut Vec<Run>) {
    while let Some(last) = runs.last_mut() {
        if last.cluster || !last.style.is_plain_blank() {
            return;
        }
        let kept = last.text.trim_end_matches(' ').len();
        let removed = (last.text.len() - kept) as u16;
        last.text.truncate(kept);
        last.cells -= removed;
        if last.cells > 0 {
            return;
        }
        runs.pop();
    }
}

#[cfg(test)]
mod tests;
