use std::ops::Range;

use gpui_kit::{HighlightStyle, Hsla, base::text::CodeBlock, component::Theme};

use crate::{CodeToken, highlight_code};

/// One snapshot per theme, safe to send to a background renderer. No global theme reads
/// during highlighting: the application may be drawing another window by then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    keyword: Hsla,
    string: Hsla,
    comment: Hsla,
    number: Hsla,
    ty: Hsla,
    function: Hsla,
    variable: Hsla,
    constant: Hsla,
    operator: Hsla,
    punctuation: Hsla,
    attribute: Hsla,
}

impl Palette {
    /// Use explicit `highlight.syntax` entries first, then the theme's base colours.
    pub fn from_theme(theme: &Theme) -> Self {
        let syntax = &theme.highlight_theme.style.syntax;
        let color = |name: &str, fallback: Hsla| {
            syntax
                .style(name)
                .and_then(|style| style.color)
                .unwrap_or(fallback)
        };
        Self {
            keyword: color("keyword", theme.cyan),
            string: color("string", theme.green),
            comment: color("comment", theme.muted_foreground),
            number: color("number", theme.yellow),
            ty: color("type", theme.magenta),
            function: color("function", theme.blue),
            variable: color("variable", theme.foreground),
            constant: color("constant", theme.yellow),
            operator: color("operator", theme.foreground),
            punctuation: color("punctuation", theme.muted_foreground),
            attribute: color("attribute", theme.cyan_light),
        }
    }

    pub fn color(&self, token: CodeToken) -> Hsla {
        match token {
            CodeToken::Keyword => self.keyword,
            CodeToken::String => self.string,
            CodeToken::Comment => self.comment,
            CodeToken::Number => self.number,
            CodeToken::Type => self.ty,
            CodeToken::Function => self.function,
            CodeToken::Variable => self.variable,
            CodeToken::Constant => self.constant,
            CodeToken::Operator => self.operator,
            CodeToken::Punctuation => self.punctuation,
            CodeToken::Attribute => self.attribute,
        }
    }

    /// Highlight a fenced code block using byte offsets relative to its code, not its fence.
    pub fn highlight(&self, block: &CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> {
        let Some(lang) = block.lang() else {
            return Vec::new();
        };
        self.highlights(&lang, &block.code())
    }

    /// Colour a literal snippet. Returned ranges are relative to `code`.
    pub fn highlights(&self, language: &str, code: &str) -> Vec<(Range<usize>, HighlightStyle)> {
        highlight_code(language, code)
            .into_iter()
            .map(|(range, token)| {
                (
                    range,
                    HighlightStyle {
                        color: Some(self.color(token)),
                        ..Default::default()
                    },
                )
            })
            .collect()
    }
}
