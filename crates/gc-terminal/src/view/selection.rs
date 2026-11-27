//! Selecting cells as a terminal does: a stream from one cell boundary to another, read
//! row by row, and the text it covers.

use std::ops::Range;

use crate::emulator::{Line, Screen};

/// A boundary between cells: before `column` on `row` (`column == columns` is the row's end).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Boundary {
    pub row: u16,
    pub column: u16,
}

/// The cells between where a drag started and where it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Boundary,
    pub head: Boundary,
}

impl Selection {
    /// Start and end in reading order.
    pub fn ordered(&self) -> (Boundary, Boundary) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// The columns selected on `row` of a screen `columns` wide, if any.
    pub fn columns_on(&self, row: u16, columns: u16) -> Option<Range<u16>> {
        let (start, end) = self.ordered();
        if row < start.row || row > end.row {
            return None;
        }
        let from = if row == start.row { start.column } else { 0 };
        let to = if row == end.row { end.column } else { columns };
        (from < to).then_some(from..to)
    }
}

/// Where a pointer `x`, `y` logical pixels from the grid's top left is, on a grid of cells
/// `advance` × `line_height` and `columns` × `rows`: the nearest boundary (which a drag
/// selects up to) and the column of the cell under it (which a double click selects around).
pub fn locate(
    x: f32,
    y: f32,
    advance: f32,
    line_height: f32,
    columns: u16,
    rows: u16,
) -> (Boundary, u16) {
    let clamp = |value: f32, max: u16| value.clamp(0., f32::from(max)) as u16;
    let row = clamp((y / line_height).floor(), rows.saturating_sub(1));
    let column = clamp((x / advance).round(), columns);
    let cell = clamp((x / advance).floor(), columns.saturating_sub(1));
    (Boundary { row, column }, cell)
}

/// Whether `c` belongs to a word a double click selects: anything but blanks and the
/// punctuation that surrounds words in shell output.
fn is_word(c: char) -> bool {
    !c.is_whitespace() && !"\"'`()[]{}<>|,;".contains(c)
}

/// The word around the cell at `column` on `row`, as a selection; `None` on a blank.
pub fn word_at(screen: &Screen, row: u16, column: u16) -> Option<Selection> {
    let line = screen.lines.get(usize::from(row))?;
    let cells: Vec<_> = line.cells().collect();
    let at = cells
        .iter()
        .position(|cell| column >= cell.column && column < cell.column + cell.width)?;
    let word = |index: &usize| cells[*index].text.chars().all(is_word);
    if !word(&at) {
        return None;
    }
    let first = (0..at)
        .rev()
        .take_while(|index| word(index))
        .last()
        .unwrap_or(at);
    let last = (at + 1..cells.len())
        .take_while(|index| word(index))
        .last()
        .unwrap_or(at);
    Some(Selection {
        anchor: Boundary {
            row,
            column: cells[first].column,
        },
        head: Boundary {
            row,
            column: cells[last].column + cells[last].width,
        },
    })
}

/// The text of the selected cells: each row's part with its trailing blanks trimmed, rows
/// joined by `\n`, except that a row the far end wrapped runs on into the next one.
pub fn selected_text(screen: &Screen, selection: &Selection) -> String {
    let (start, end) = selection.ordered();
    let mut text = String::new();
    for row in start.row..=end.row {
        let Some(line) = screen.lines.get(usize::from(row)) else {
            break;
        };
        let Some(columns) = selection.columns_on(row, screen.columns) else {
            continue;
        };
        let part = cells_text(line, columns.clone());
        let runs_on = line.wrapped && row < end.row && columns.end == screen.columns;
        if runs_on {
            text.push_str(&part);
        } else {
            text.push_str(part.trim_end());
            if row < end.row {
                text.push('\n');
            }
        }
    }
    text
}

/// The text of the cells of `line` whose first column is in `columns`; blank cells are spaces.
fn cells_text(line: &Line, columns: Range<u16>) -> String {
    let mut text = String::new();
    let mut next = columns.start;
    for cell in line.cells() {
        if cell.column < columns.start {
            continue;
        }
        if cell.column >= columns.end {
            break;
        }
        for _ in next..cell.column {
            text.push(' ');
        }
        text.push_str(cell.text);
        next = cell.column + cell.width;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{Boundary, Selection, locate, selected_text, word_at};
    use crate::emulator::{Emulator, Screen};
    use std::sync::Arc;

    fn screen(columns: u16, rows: u16, bytes: &[u8]) -> Arc<Screen> {
        let mut emulator = Emulator::new(columns, rows, 0);
        emulator.feed(bytes);
        emulator.screen()
    }

    fn select(anchor: (u16, u16), head: (u16, u16)) -> Selection {
        Selection {
            anchor: Boundary {
                row: anchor.0,
                column: anchor.1,
            },
            head: Boundary {
                row: head.0,
                column: head.1,
            },
        }
    }

    #[test]
    fn a_pointer_selects_up_to_the_nearest_boundary() {
        let at = |x, y| locate(x, y, 8., 16., 80, 24);
        assert_eq!(at(11., 20.), (Boundary { row: 1, column: 1 }, 1));
        assert_eq!(at(13., 20.), (Boundary { row: 1, column: 2 }, 1));
        assert_eq!(at(-5., -5.), (Boundary { row: 0, column: 0 }, 0));
        assert_eq!(
            at(9999., 9999.),
            (
                Boundary {
                    row: 23,
                    column: 80
                },
                79
            )
        );
    }

    #[test]
    fn a_stream_takes_the_end_of_its_first_row_and_the_start_of_its_last() {
        let screen = screen(20, 4, b"alpha beta\r\ngamma   \r\ndelta epsilon");
        let text = selected_text(&screen, &select((0, 6), (2, 5)));
        assert_eq!(text, "beta\ngamma\ndelta");
        let backwards = selected_text(&screen, &select((2, 5), (0, 6)));
        assert_eq!(backwards, text, "dragging up selects the same cells");
    }

    #[test]
    fn columns_on_a_row_follow_the_stream() {
        let selection = select((1, 4), (3, 2));
        assert_eq!(selection.columns_on(0, 10), None);
        assert_eq!(selection.columns_on(1, 10), Some(4..10));
        assert_eq!(selection.columns_on(2, 10), Some(0..10));
        assert_eq!(selection.columns_on(3, 10), Some(0..2));
        assert_eq!(select((1, 3), (1, 3)).columns_on(1, 10), None);
    }

    #[test]
    fn a_wrapped_row_runs_on_without_a_line_break() {
        let screen = screen(5, 3, b"abcdefgh\r\nij");
        assert_eq!(
            selected_text(&screen, &select((0, 0), (2, 5))),
            "abcdefgh\nij"
        );
    }

    #[test]
    fn wide_characters_are_copied_once() {
        let screen = screen(20, 2, "a日本b".as_bytes());
        assert_eq!(selected_text(&screen, &select((0, 0), (0, 20))), "a日本b");
        assert_eq!(selected_text(&screen, &select((0, 1), (0, 3))), "日");
    }

    #[test]
    fn a_double_click_selects_the_word_under_it() {
        let screen = screen(40, 2, b"cat /var/log/app.log | grep 'error'");
        let word = word_at(&screen, 0, 8).unwrap();
        assert_eq!(selected_text(&screen, &word), "/var/log/app.log");
        let quoted = word_at(&screen, 0, 30).unwrap();
        assert_eq!(selected_text(&screen, &quoted), "error");
        assert_eq!(word_at(&screen, 0, 3), None, "a blank selects nothing");
        assert_eq!(
            word_at(&screen, 1, 0),
            None,
            "past the text selects nothing"
        );
    }
}
