//! A finished picture of a terminal: plain data the view draws and nothing else.

use std::sync::Arc;

/// A colour as the far end names it. The view resolves it against the theme
/// (`Default` is the theme's foreground or background, `Indexed(0..=15)` theme tokens,
/// `Indexed(16..=255)` the xterm cube and grey ramp, `Rgb` as given).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// How the cells of a run are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub foreground: Color,
    pub background: Color,
    pub bold: bool,
    /// Faint (SGR 2).
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    /// Foreground and background swapped (SGR 7).
    pub inverse: bool,
}

impl Style {
    /// Whether a blank cell of this style shows nothing: it has the default background and
    /// is not inverted.
    pub fn is_plain_blank(&self) -> bool {
        self.background == Color::Default && !self.inverse && !self.underline
    }
}

/// Cells of one style next to each other on a line.
///
/// A run is one of two shapes, which is what lets a view place every character on its cell
/// without measuring text:
/// - `cluster == false`: every `char` of `text` is one cell (`cells == text.chars().count()`);
///   a blank cell is a space.
/// - `cluster == true`: `text` is the content of one cell, `cells` wide: a wide character
///   (two cells) or a character with combining marks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: Style,
    /// Width in cells.
    pub cells: u16,
    pub cluster: bool,
}

/// One row of the screen: runs from column 0, trailing blank cells trimmed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub runs: Vec<Run>,
    /// The text continues on the next row: the far end wrote past the last column.
    pub wrapped: bool,
}

/// One cell of a line, as [`Line::cells`] yields it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRef<'a> {
    pub column: u16,
    /// The cell's content: one character, or a cluster.
    pub text: &'a str,
    /// Width in cells: 2 for a wide character.
    pub width: u16,
    pub style: &'a Style,
}

impl Line {
    /// The cells that carry text or a style, left to right. A wide character is one item of
    /// width 2; columns past the end are blank.
    pub fn cells(&self) -> impl Iterator<Item = CellRef<'_>> + '_ {
        let mut column = 0u16;
        self.runs.iter().flat_map(move |run| {
            let start = column;
            column = column.saturating_add(run.cells);
            let style = &run.style;
            let whole = run.cluster.then_some(CellRef {
                column: start,
                text: run.text.as_str(),
                width: run.cells,
                style,
            });
            let each = (!run.cluster).then(|| {
                run.text
                    .char_indices()
                    .zip(start..)
                    .map(move |((at, c), column)| CellRef {
                        column,
                        text: &run.text[at..at + c.len_utf8()],
                        width: 1,
                        style,
                    })
            });
            whole.into_iter().chain(each.into_iter().flatten())
        })
    }

    /// The number of cells the runs cover.
    pub fn width(&self) -> u16 {
        self.runs
            .iter()
            .fold(0u16, |width, run| width.saturating_add(run.cells))
    }
}

/// Where the cursor is drawn, in cells of the screen as shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub row: u16,
    pub column: u16,
}

/// Mouse reporting the far end asked for. The view reports no mouse events; an application
/// that wants them reads this.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseMode {
    #[default]
    Off,
    /// Presses only (X10).
    Press,
    /// Presses and releases (VT200).
    PressRelease,
    /// Presses, releases and moves while a button is held.
    ButtonMotion,
    /// Presses, releases and every move.
    AnyMotion,
}

/// Modes the far end set that change what keys and pastes send, and how the screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    /// Arrow keys, Home and End send `ESC O` sequences (DECCKM).
    pub application_cursor: bool,
    /// The numeric keypad sends application sequences (DECKPAM). Keys of [`crate::Key`] are
    /// not keypad keys, so this changes nothing they send.
    pub application_keypad: bool,
    /// A paste is wrapped in `ESC [200~` … `ESC [201~`.
    pub bracketed_paste: bool,
    /// A full-screen program is on the alternate screen: there is no scrollback.
    pub alternate_screen: bool,
    pub hide_cursor: bool,
    pub mouse: MouseMode,
}

/// A finished picture of the terminal. Cheap to share (`Arc`), never changed after it is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub columns: u16,
    pub rows: u16,
    /// Exactly `rows` lines, top to bottom.
    pub lines: Vec<Line>,
    /// `None` while the far end hides it or it is below the lines shown.
    pub cursor: Option<Cursor>,
    pub modes: Modes,
    /// The window title the far end set (OSC 0 or 2); empty until it sets one.
    pub title: Arc<str>,
    /// Lines of scrollback above the live screen the view is moved back by; 0 shows the live
    /// screen.
    pub scrolled: usize,
    /// Changes whenever the picture may have changed; equal revisions of one emulator are
    /// the same picture.
    pub revision: u64,
}

impl Screen {
    /// An empty screen of the given size, as before the far end wrote anything.
    pub fn blank(columns: u16, rows: u16) -> Self {
        Self {
            columns,
            rows,
            lines: vec![Line::default(); usize::from(rows)],
            cursor: Some(Cursor::default()),
            modes: Modes::default(),
            title: Arc::from(""),
            scrolled: 0,
            revision: 0,
        }
    }

    /// The text of every line, trailing blanks trimmed, joined by `\n`; for tests and
    /// accessibility.
    pub fn text(&self) -> String {
        let lines: Vec<String> = self.lines.iter().map(line_text).collect();
        lines.join("\n")
    }
}

/// The text of one line, trailing blanks trimmed.
pub fn line_text(line: &Line) -> String {
    let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
    text.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::{Line, Run, Style};

    fn run(text: &str, cells: u16, cluster: bool) -> Run {
        Run {
            text: text.into(),
            style: Style::default(),
            cells,
            cluster,
        }
    }

    #[test]
    fn cells_place_every_character_on_its_column() {
        let line = Line {
            runs: vec![run("ab", 2, false), run("日", 2, true), run("c", 1, false)],
            wrapped: false,
        };
        let cells: Vec<(u16, &str, u16)> = line
            .cells()
            .map(|cell| (cell.column, cell.text, cell.width))
            .collect();
        assert_eq!(
            cells,
            vec![(0, "a", 1), (1, "b", 1), (2, "日", 2), (4, "c", 1)]
        );
        assert_eq!(line.width(), 5);
    }
}
