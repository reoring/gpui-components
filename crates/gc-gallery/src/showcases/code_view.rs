//! The `code-view` block showing a JSON document read-only: line numbers, the line count in the
//! bar, Copy all. The language is `json`, the one grammar that comes with the Kit's `tree-sitter`
//! feature; this gallery builds the Kit without a highlighter, so here the text shows plain, as
//! any language without its grammar does. Copy all: the line under the view says so.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::code_view::{CodeView, CodeViewEvent};

const DOCUMENT: &str = r#"{
  "name": "storefront-gateway",
  "version": "2.14.1",
  "listen": { "host": "0.0.0.0", "port": 8080 },
  "metrics": { "enabled": true, "port": 9090, "path": "/metrics" },
  "routes": [
    { "prefix": "/api/cart", "upstream": "cart:8080", "timeoutMs": 2000 },
    { "prefix": "/api/catalog", "upstream": "catalog:8080", "timeoutMs": 1500 },
    { "prefix": "/api/checkout", "upstream": "checkout:8080", "timeoutMs": 5000, "retries": 0 },
    { "prefix": "/", "upstream": "web:3000", "timeoutMs": 10000 }
  ],
  "rateLimit": { "requestsPerSecond": 400, "burst": 800 },
  "tls": null,
  "logLevel": "info"
}
"#;

struct CodeViewDemo {
    code: Entity<CodeView>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl CodeViewDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let code = cx.new(|cx| {
            let mut code = CodeView::new("json".into(), window, cx);
            code.set_text(DOCUMENT.into(), window, cx);
            code
        });
        let _events = cx.subscribe(&code, |this, _, event: &CodeViewEvent, cx| {
            match event {
                CodeViewEvent::Copied => this.last = Some("Copied the document".into()),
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

impl Render for CodeViewDemo {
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
    cx.new(|cx| CodeViewDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "code-view",
        title: "Code view",
        subject: Subject::Template("code-view"),
        size: (760, 520),
        source: include_str!("code_view.rs"),
        build,
    }
}
