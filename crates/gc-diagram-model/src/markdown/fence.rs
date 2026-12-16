//! Fence geometry and normalized parser text shared by diagram readers and code highlighters.

use std::borrow::Cow;
use std::ops::Range;

use pulldown_cmark::CowStr;

/// A fenced code block gathered from `Text` events. In a quote or list item the parser
/// omits the container prefixes and can emit a separate piece for each line.
pub struct FencedCode<'a> {
    info: CowStr<'a>,
    pub open: Range<usize>,
    close: Option<Range<usize>>,
    /// Each text event and its byte range in the document, in parser order.
    pub pieces: Vec<(CowStr<'a>, Range<usize>)>,
}

impl<'a> FencedCode<'a> {
    pub fn new(text: &str, range: &Range<usize>, info: CowStr<'a>) -> Self {
        let (open, close) = fence_markers(text, range);
        Self {
            info,
            open,
            close,
            pieces: Vec::new(),
        }
    }

    /// First word of the info string (`rust`, `rust,ignore`, `py title="x"`).
    pub fn language(&self) -> &str {
        self.info
            .split(|c: char| c.is_whitespace() || c == ',')
            .next()
            .unwrap_or_default()
    }

    /// After the last text event, the parser has decided whether indentation or container
    /// context makes the final fence-looking row body text rather than a closing delimiter.
    pub fn closing_marker(&self) -> Option<Range<usize>> {
        self.close
            .as_ref()
            .filter(|close| {
                self.pieces
                    .last()
                    .is_none_or(|(_, body)| body.end <= close.start)
            })
            .cloned()
    }

    /// The code as one string: the single piece, or the pieces joined.
    pub fn body(&self) -> Cow<'_, str> {
        match self.pieces.as_slice() {
            [(piece, _)] => Cow::Borrowed(piece),
            pieces => pieces.iter().map(|(piece, _)| &**piece).collect(),
        }
    }
}

/// Opening line and possible closing line of a fenced code event, excluding any quote
/// prefix. Use [`FencedCode::closing_marker`] with the parser's text events to confirm it.
pub fn fence_markers(text: &str, range: &Range<usize>) -> (Range<usize>, Option<Range<usize>>) {
    let body = text[range.clone()].trim_end_matches('\n');
    let first_len = body.find('\n').unwrap_or(body.len());
    let open = range.start..range.start + first_len;
    let opening = body.trim_start_matches(' ');
    let Some(marker) = opening.chars().next() else {
        return (open, None);
    };
    let Some(last_start) = body.rfind('\n') else {
        return (open, None);
    };
    let opening_width = opening.chars().take_while(|&c| c == marker).count();
    let line_start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let last = &body[last_start + 1..];
    let fence = if text[line_start..range.start].contains('>') {
        last.trim_start_matches([' ', '\t', '>'])
    } else {
        last
    };
    let trimmed = fence.trim();
    let end = range.start + body.len();
    let close = (trimmed.len() >= opening_width && trimmed.chars().all(|c| c == marker))
        .then_some(end - fence.len()..end);
    (open, close)
}
