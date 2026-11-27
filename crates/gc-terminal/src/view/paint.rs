//! Painting a screen on a cell grid: fills, the selection, text and the cursor, for the rows
//! of the screen only, so a frame costs what the visible grid holds.

use std::sync::Arc;

use gpui_kit::{
    App, BorderStyle, Bounds, ContentMask, Font, FontStyle, FontWeight, Hsla, Pixels, Point,
    SharedString, TextAlign, TextRun, UnderlineStyle, Window, fill, font, outline, point, px, size,
};

use super::glyphs;
use super::palette::Palette;
use super::selection::Selection;
use crate::emulator::{CellRef, Line, Screen, Style};

/// The cell grid of the theme's mono font: a cell is `advance` × `line_height` logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    pub family: SharedString,
    pub font_size: Pixels,
    pub advance: f32,
    pub line_height: f32,
}

impl Metrics {
    /// The columns and rows of whole cells that fit in `bounds`, each at least 1.
    pub fn fit(&self, bounds: Size) -> (u16, u16) {
        let count = |length: f32, cell: f32| {
            if cell <= 0. {
                1
            } else {
                (length / cell).floor().clamp(1., f32::from(u16::MAX)) as u16
            }
        };
        (
            count(bounds.width, self.advance),
            count(bounds.height, self.line_height),
        )
    }
}

/// A size in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

/// How the cursor shows: a filled block while the view has the keyboard, an outline when not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorLook {
    Block,
    Outline,
}

/// Everything one frame paints, taken in `render` so painting reads no entity.
pub struct Frame {
    pub screen: Arc<Screen>,
    pub metrics: Metrics,
    pub palette: Palette,
    pub selection: Option<Selection>,
    pub selection_color: Hsla,
    pub cursor: CursorLook,
    pub caret: Hsla,
}

/// Text of neighbouring one-cell characters laid out as one line: the font's advance is the
/// cell's, so its glyphs land on their cells.
#[derive(Default)]
struct Stretch {
    start: u16,
    end: u16,
    text: String,
    runs: Vec<TextRun>,
}

impl Frame {
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (row, line) in self.screen.lines.iter().enumerate() {
                let y = self.y(bounds, row);
                self.paint_fills(line, bounds.origin.x, y, window);
                self.paint_selection(row, bounds.origin.x, y, window);
            }
            for (row, line) in self.screen.lines.iter().enumerate() {
                self.paint_text(
                    line,
                    point(bounds.origin.x, self.y(bounds, row)),
                    window,
                    cx,
                );
            }
            self.paint_cursor(bounds, window, cx);
        });
    }

    fn y(&self, bounds: Bounds<Pixels>, row: usize) -> Pixels {
        bounds.origin.y + px(row as f32 * self.metrics.line_height)
    }

    fn x(&self, left: Pixels, column: u16) -> Pixels {
        left + px(f32::from(column) * self.metrics.advance)
    }

    fn cells(&self, left: Pixels, y: Pixels, column: u16, width: u16) -> Bounds<Pixels> {
        Bounds::new(
            point(self.x(left, column), y),
            size(
                px(f32::from(width) * self.metrics.advance),
                px(self.metrics.line_height),
            ),
        )
    }

    /// Fills of the runs whose background is not the theme's; neighbouring runs of one colour
    /// are one rectangle, so no seam shows between their cells.
    fn paint_fills(&self, line: &Line, left: Pixels, y: Pixels, window: &mut Window) {
        let mut pending: Option<(u16, u16, Hsla)> = None;
        let mut column = 0u16;
        for run in &line.runs {
            let (_, background) = self.palette.colors(&run.style);
            let end = column + run.cells;
            pending = match pending {
                Some((start, _, color)) if color == background => Some((start, end, color)),
                previous => {
                    if let Some((start, until, color)) = previous {
                        window.paint_quad(fill(self.cells(left, y, start, until - start), color));
                    }
                    (background != self.palette.background).then_some((column, end, background))
                }
            };
            column = end;
        }
        if let Some((start, until, color)) = pending {
            window.paint_quad(fill(self.cells(left, y, start, until - start), color));
        }
    }

    fn paint_selection(&self, row: usize, left: Pixels, y: Pixels, window: &mut Window) {
        let Some(selection) = &self.selection else {
            return;
        };
        let Some(columns) = selection.columns_on(row as u16, self.screen.columns) else {
            return;
        };
        let bounds = self.cells(left, y, columns.start, columns.end - columns.start);
        window.paint_quad(fill(bounds, self.selection_color));
    }

    fn font(&self, style: &Style) -> Font {
        let mut font = font(self.metrics.family.clone());
        if style.bold {
            font.weight = FontWeight::BOLD;
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        font
    }

    fn text_run(&self, len: usize, style: &Style, color: Hsla) -> TextRun {
        TextRun {
            len,
            font: self.font(style),
            color,
            background_color: None,
            underline: style.underline.then_some(UnderlineStyle {
                thickness: px(1.),
                color: Some(color),
                wavy: false,
            }),
            strikethrough: None,
        }
    }

    fn paint_text(&self, line: &Line, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let mut stretch = Stretch::default();
        for cell in line.cells() {
            let (color, _) = self.palette.colors(cell.style);
            let ascii = cell.width == 1 && cell.text.len() == 1 && cell.text.is_ascii();
            if ascii && (stretch.text.is_empty() || stretch.end == cell.column) {
                self.extend(&mut stretch, cell, color);
                continue;
            }
            self.flush(&mut stretch, origin, window, cx);
            if ascii {
                self.extend(&mut stretch, cell, color);
            } else {
                self.paint_cell(cell, color, origin, window, cx);
            }
        }
        self.flush(&mut stretch, origin, window, cx);
    }

    fn extend(&self, stretch: &mut Stretch, cell: CellRef<'_>, color: Hsla) {
        if stretch.text.is_empty() {
            stretch.start = cell.column;
        }
        stretch.end = cell.column + 1;
        stretch.text.push_str(cell.text);
        let run = self.text_run(cell.text.len(), cell.style, color);
        match stretch.runs.last_mut() {
            Some(last)
                if last.font == run.font
                    && last.color == run.color
                    && last.underline == run.underline =>
            {
                last.len += run.len;
            }
            _ => stretch.runs.push(run),
        }
    }

    fn flush(
        &self,
        stretch: &mut Stretch,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let stretch = std::mem::take(stretch);
        let blank = stretch.text.trim().is_empty();
        if blank && stretch.runs.iter().all(|run| run.underline.is_none()) {
            return;
        }
        let shaped = window.text_system().shape_line(
            stretch.text.into(),
            self.metrics.font_size,
            &stretch.runs,
            None,
        );
        let at = point(self.x(origin.x, stretch.start), origin.y);
        let line_height = px(self.metrics.line_height);
        shaped
            .paint(at, line_height, TextAlign::Left, None, window, cx)
            .ok();
    }

    /// One cell's content on its own: a box-drawing or block character as rectangles, any
    /// other character shaped alone and centred on its cells.
    fn paint_cell(
        &self,
        cell: CellRef<'_>,
        color: Hsla,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let left = self.x(origin.x, cell.column);
        let mut chars = cell.text.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            let (width, height) = (self.metrics.advance, self.metrics.line_height);
            let drawn = glyphs::draw(c, width, height, &mut |rect| {
                let bounds = Bounds::new(
                    point(left + px(rect.x), origin.y + px(rect.y)),
                    size(px(rect.width), px(rect.height)),
                );
                window.paint_quad(fill(bounds, color.opacity(rect.alpha)));
            });
            if drawn || c == ' ' {
                return;
            }
        }
        let run = self.text_run(cell.text.len(), cell.style, color);
        let shaped = window.text_system().shape_line(
            SharedString::from(cell.text.to_owned()),
            self.metrics.font_size,
            &[run],
            None,
        );
        let room = f32::from(cell.width) * self.metrics.advance;
        let inset = ((room - f32::from(shaped.width)) / 2.).max(0.);
        let line_height = px(self.metrics.line_height);
        shaped
            .paint(
                point(left + px(inset), origin.y),
                line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
    }

    fn paint_cursor(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(cursor) = self.screen.cursor else {
            return;
        };
        let Some(line) = self.screen.lines.get(usize::from(cursor.row)) else {
            return;
        };
        let y = self.y(bounds, usize::from(cursor.row));
        let under = line.cells().find(|cell| cell.column == cursor.column);
        let width = under.map_or(1, |cell| cell.width);
        let block = self.cells(bounds.origin.x, y, cursor.column, width);
        match self.cursor {
            CursorLook::Outline => {
                window.paint_quad(outline(block, self.caret, BorderStyle::Solid));
            }
            CursorLook::Block => {
                window.paint_quad(fill(block, self.caret));
                if let Some(cell) = under {
                    let (_, background) = self.palette.colors(cell.style);
                    let origin = point(bounds.origin.x, y);
                    if cell.text.len() == 1 && cell.text.is_ascii() {
                        let mut stretch = Stretch::default();
                        self.extend(&mut stretch, cell, background);
                        self.flush(&mut stretch, origin, window, cx);
                    } else {
                        self.paint_cell(cell, background, origin, window, cx);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Metrics, Size};

    #[test]
    fn the_grid_is_the_whole_cells_that_fit() {
        let metrics = Metrics {
            family: "mono".into(),
            font_size: gpui_kit::px(13.),
            advance: 8.,
            line_height: 16.,
        };
        let fit = |width, height| metrics.fit(Size { width, height });
        assert_eq!(fit(640., 320.), (80, 20));
        assert_eq!(fit(639.9, 335.9), (79, 20));
        assert_eq!(fit(0., 0.), (1, 1));
    }
}
