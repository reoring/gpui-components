//! The Kit's `TextView` rendering Markdown: headings, emphasis, inline code and a link, a bullet
//! list, a numbered list, a quote, a fenced code block and a table, styled from the theme. The
//! view scrolls its own content and its text can be selected with the mouse. The segmented
//! control switches between the rendered view and the Markdown it was given.

use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::tab::TabBar;
use gc_showcase::gpui_kit::component::text::TextView;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const MARKDOWN: &str = r#"# Release notes

Version **0.2** adds *component showcases* and the `gpc render` command. See the [design notes](https://example.com/design).

## Highlights

- Twenty new showcases
- Light and dark themes
- Deterministic renders

1. Build the renderer
2. Render a showcase
3. Open the PNG

> Showcases are examples first: people and agents copy them.

```rust
fn main() {
    println!("Hello, Kit!");
}
```

| Command | Purpose |
|---------|---------|
| `gpc component` | Look up an API |
| `gpc render` | Draw a showcase |
"#;

struct TextViewMarkdown {
    source: bool,
}

impl Render for TextViewMarkdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let body = if self.source {
            div()
                .id("source")
                .size_full()
                .p_4()
                .font_family(theme.mono_font_family.clone())
                .text_sm()
                .child(MARKDOWN)
                .overflow_y_scrollbar()
                .into_any_element()
        } else {
            TextView::markdown("notes", MARKDOWN)
                .selectable(true)
                .scrollable(true)
                .size_full()
                .p_4()
                .into_any_element()
        };

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(
                    TabBar::new("mode")
                        .segmented()
                        .small()
                        .children(["Rendered", "Markdown"])
                        .selected_index(usize::from(self.source))
                        .on_click(cx.listener(|this, ix: &usize, _, cx| {
                            this.source = *ix == 1;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .child(body),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| TextViewMarkdown { source: false }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "text-view-markdown",
        title: "Text view, Markdown",
        subject: Subject::Component("TextView"),
        size: (640, 760),
        source: include_str!("text_view_markdown.rs"),
        build,
    }
}
