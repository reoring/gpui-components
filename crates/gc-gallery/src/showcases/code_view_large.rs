//! The `code-view` block over 10,000 lines: a JSON export of shipments, one record per line,
//! built from arithmetic so that two builds are identical. The text is set once, when the view
//! is built; a frame draws the visible lines only, so scrolling to the end stays smooth. Copy
//! all copies every line: the line under the view says so.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::code_view::{CodeView, CodeViewEvent};

/// Lines of the text.
const LINES: usize = 10_000;
/// The lines around the records: the opening brace and key, the closing bracket and brace.
const FRAME_LINES: usize = 4;
const REGIONS: [&str; 5] = [
    "eu-west-1",
    "eu-central-1",
    "us-east-1",
    "us-west-2",
    "ap-south-1",
];
const STATES: [&str; 4] = ["delivered", "in-transit", "delayed", "returned"];

/// `LINES` lines of JSON: `{`, `"shipments": [`, one record per line, `]`, `}`.
fn document() -> SharedString {
    let records = LINES - FRAME_LINES;
    let mut text = String::with_capacity(LINES * 112);
    text.push_str("{\n  \"shipments\": [\n");
    for index in 0..records {
        let region = REGIONS[index % REGIONS.len()];
        let state = STATES[(index * 7 / 3) % STATES.len()];
        let weight = (index * 37) % 9_000 + 120;
        let separator = if index + 1 == records { "" } else { "," };
        text.push_str(&format!(
            "    {{ \"id\": {}, \"reference\": \"SHP-{:06}\", \"region\": \"{region}\", \
             \"state\": \"{state}\", \"weightGrams\": {weight} }}{separator}\n",
            index + 1,
            (index * 7_919) % 1_000_000,
        ));
    }
    text.push_str("  ]\n}\n");
    text.into()
}

struct CodeViewLarge {
    code: Entity<CodeView>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl CodeViewLarge {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let code = cx.new(|cx| {
            let mut code = CodeView::new("json".into(), window, cx);
            code.set_text(document(), window, cx);
            code
        });
        let _events = cx.subscribe(&code, |this, _, event: &CodeViewEvent, cx| {
            match event {
                CodeViewEvent::Copied => this.last = Some(format!("Copied {LINES} lines").into()),
            }
            cx.notify();
        });
        Self {
            code,
            last: None,
            _events,
        }
    }
}

impl Render for CodeViewLarge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.code.clone()),
                )
                .child(
                    div()
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .children(self.last.clone()),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| CodeViewLarge::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "code-view-large",
        title: "Code view, ten thousand lines",
        subject: Subject::Template("code-view"),
        size: (900, 640),
        source: include_str!("code_view_large.rs"),
        build,
    }
}

#[cfg(test)]
mod tests {
    use super::{LINES, document};
    use gc_templates::code_view::line_count;

    #[test]
    fn the_document_has_its_lines() {
        let text = document();
        assert_eq!(line_count(&text), LINES);
        assert_eq!(document(), text);
    }
}
