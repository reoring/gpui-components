//! Run with `cargo run -p gc-markdown --features diagrams,syntax --example diagrams`.
#![forbid(unsafe_code)]

use gc_markdown::diagrams;
use gpui_kit::{component::ActiveTheme as _, prelude::*, *};

const SOURCE: SharedString = SharedString::new_static(
    r#"# Offline diagrams

A **Mermaid** flowchart and an equation, rendered locally.

```mermaid
flowchart LR
    A[Markdown] --> B[SVG] --> C[GPUI]
```

$$x^2 + y^2 = z^2$$

```svg
<svg viewBox="0 0 240 48"><rect x="1" y="1" width="238" height="46" rx="8" fill="var(--surface)" stroke="var(--accent)"/><text fill="currentColor" x="16" y="30">Theme-aware SVG</text></svg>
```

```rust
fn area(width: u32, height: u32) -> u32 { width * height }
```

Unsupported input stays visible as source:

```mermaid
not a diagram
```
"#,
);

struct Example;

impl Render for Example {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(cx.theme().background).p_6().child(
            diagrams::render("document", SOURCE, window, cx)
                .scrollable(true)
                .size_full(),
        )
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Example))
            .expect("open diagram example");
        cx.activate(true);
    });
}
