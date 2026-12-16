use std::ops::Range;
use std::sync::Arc;

use gpui_kit::base::Theme as BaseTheme;
use gpui_kit::base::text::{CodeBlock, TextView, TextViewState, TextViewStyle};
use gpui_kit::component::Theme;
use gpui_kit::{
    App, ElementId, Entity, HighlightStyle, Hsla, SharedString, StyleRefinement, Styled as _, px,
};

/// Fenced code blocks to body text: 13px at the Kit's default 14px.
const CODE_BLOCK_RATIO: f32 = 13.0 / 14.0;

/// Scale fenced code with the unscaled body `font_size` in pixels and the window's `ui_scale`.
///
/// Base reads the app-wide `mono_md` token when laying out code blocks. Call this during each
/// window's render, after installing its theme and before layout. This also affects other Base
/// text views in that window. The token is written only when the size changes.
pub fn sync_code_block_size(font_size: f32, ui_scale: f32, cx: &mut App) {
    let size = px(font_size * CODE_BLOCK_RATIO * ui_scale);
    let current = cx
        .try_global::<BaseTheme>()
        .map(|theme| theme.tokens.typography.mono_md.size);
    if current != Some(size) {
        BaseTheme::global_mut(cx).tokens.typography.mono_md.size = size;
    }
}

pub(crate) type CodeHighlighter =
    Arc<dyn Fn(&CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> + Send + Sync>;

/// Markdown text views styled for a page, even when its theme differs from the active theme.
/// Build once per theme and reuse across frames. The returned Base [`TextView`] accepts the
/// caller's image source, link handlers, selection and scrolling options.
#[derive(Clone)]
pub struct Markdown {
    style: TextViewStyle,
    code_highlighter: Option<CodeHighlighter>,
}

impl Markdown {
    /// Resolve the page's text, code and table styles from `theme`.
    pub fn new(theme: &Theme) -> Self {
        Self {
            style: text_view_style(theme),
            #[cfg(not(feature = "syntax"))]
            code_highlighter: None,
            #[cfg(feature = "syntax")]
            code_highlighter: Some(syntax_highlighter(gc_syntax::Palette::from_theme(theme))),
        }
    }

    /// Highlight fenced code with byte ranges relative to [`CodeBlock::code`]. All views and
    /// clones share one callback so Base can reuse cached highlights across frames.
    pub fn with_code_block_highlighter<F>(mut self, highlighter: F) -> Self
    where
        F: Fn(&CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> + Send + Sync + 'static,
    {
        self.code_highlighter = Some(Arc::new(highlighter));
        self
    }

    /// Render Markdown using `id` for the view's state. An explicit page style disables the
    /// Kit's inherited text colour; pass `foreground` to override the page's body text colour.
    pub fn render(
        &self,
        id: impl Into<ElementId>,
        source: impl Into<SharedString>,
        foreground: Option<Hsla>,
    ) -> TextView {
        self.styled(TextView::markdown(id, source), foreground)
    }

    /// Render a caller-managed Markdown state with the same colours as [`Self::render`].
    pub fn view(&self, state: &Entity<TextViewState>, foreground: Option<Hsla>) -> TextView {
        self.styled(TextView::new(state), foreground)
    }

    fn styled(&self, view: TextView, foreground: Option<Hsla>) -> TextView {
        let view = view.style(self.view_style(foreground));
        match &self.code_highlighter {
            Some(highlighter) => view.shared_code_block_highlighter(highlighter.clone()),
            None => view,
        }
    }

    fn view_style(&self, foreground: Option<Hsla>) -> TextViewStyle {
        let style = self.style.clone();
        match foreground {
            Some(color) => style.with_foreground(color),
            None => style,
        }
    }
}

#[cfg(feature = "syntax")]
pub(crate) fn syntax_highlighter(palette: gc_syntax::Palette) -> CodeHighlighter {
    Arc::new(move |block| palette.highlight(block))
}

/// Match `gpui-component`'s private `base_text_view_style`, but fill table bodies with this
/// theme's `popover` instead of the active theme's `surface` (its `popover`).
fn text_view_style(theme: &Theme) -> TextViewStyle {
    let rounded = StyleRefinement::default().rounded(theme.semantic_tokens().radius.md);
    TextViewStyle::default()
        .with_foreground(theme.foreground)
        .with_muted_foreground(theme.muted_foreground)
        .with_link(theme.link)
        .with_selection(theme.selection)
        .with_code_background(theme.muted)
        .with_border(theme.border)
        .with_code_block(rounded.clone())
        .with_table(rounded.bg(theme.popover))
        .with_table_head(
            StyleRefinement::default()
                .bg(theme.table_head)
                .text_color(theme.table_head_foreground),
        )
        .with_inline_code(HighlightStyle {
            background_color: Some(theme.accent),
            ..Default::default()
        })
        .with_dark(theme.is_dark())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::ThemeColor;

    #[test]
    fn cloned_pages_keep_cached_code_highlights() {
        let page = Markdown::new(&Theme::default()).with_code_block_highlighter(|_| Vec::new());
        let cloned = page.clone();
        assert!(Arc::ptr_eq(
            page.code_highlighter.as_ref().unwrap(),
            cloned.code_highlighter.as_ref().unwrap()
        ));
    }

    #[test]
    fn a_foreground_override_leaves_page_colours_intact() {
        for theme in [
            Theme::from(&*ThemeColor::light()),
            Theme::from(&*ThemeColor::dark()),
        ] {
            let page = Markdown::new(&theme);
            let tinted = page.view_style(Some(theme.red));
            assert_eq!(tinted.foreground(), theme.red);
            assert_eq!(page.view_style(None).foreground(), theme.foreground);
            assert_eq!(tinted.muted_foreground(), theme.muted_foreground);
            assert_eq!(tinted.link(), theme.link);
            assert_eq!(tinted.code_background(), theme.muted);
            assert_eq!(tinted.inline_code().background_color, Some(theme.accent));
            assert_eq!(tinted.table().background, Some(theme.popover.into()));
            assert_eq!(
                tinted.table_head().background,
                Some(theme.table_head.into())
            );
            assert_eq!(tinted.is_dark(), theme.is_dark());
        }
    }
}
