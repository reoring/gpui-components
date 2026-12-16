//! Run `cargo run -p gc-diff --example compare` (optionally with `--features syntax`).
#![forbid(unsafe_code)]

use gc_diff::{DiffText, DiffView};
use gpui_kit::{
    component::{ActiveTheme as _, v_flex},
    prelude::*,
    *,
};

const BEFORE: &str = "# Changelog\n\n[open](https://example.org)\n```rust\nlet n = 1;\n```\n";
const AFTER: &str = "# Changelog\n\n![image](file:///not-loaded)\n````rust\nlet n = 2;\n````";

struct Compare {
    changes: DiffView,
    fragment: DiffText,
}

impl Render for Compare {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .p_4()
            .gap_3()
            .child("Select and copy the literal text. Links and images stay inert.")
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.changes.render(cx).size_full()),
            )
            .child(self.fragment.render("compare.fragment", cx))
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            #[cfg(feature = "syntax")]
            let changes = DiffView::code(BEFORE, AFTER, 3, "markdown", cx);
            #[cfg(not(feature = "syntax"))]
            let changes = DiffView::new(BEFORE, AFTER, 3, cx);
            cx.new(|_| Compare {
                changes: changes.expect("compare source text"),
                fragment: DiffText::card("`one`\n", "**two**"),
            })
        })
        .expect("open comparison example");
        cx.activate(true);
    });
}
