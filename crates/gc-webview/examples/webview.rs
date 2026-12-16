//! cargo run -p gc-webview --example webview (add --features webkitgtk on X11)
#![forbid(unsafe_code)]

use gc_webview::{Permissions, WebView};
use gpui_kit::{
    component::{button::Button, h_flex, v_flex},
    prelude::*,
    *,
};
use std::sync::Arc;

const PAGE: &str = r#"<!doctype html><html lang="en"><meta charset="utf-8">
<style>
:root { color-scheme: light dark; font: 16px system-ui; }
body { margin: 3rem; } section {display:grid; grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:16px}
article {border:1px solid currentColor; border-radius:16px; padding:24px} svg {width:100%;height:100px}
</style>
<h1>Native HTML</h1><section>
<article><h2>CSS Grid</h2>Resize the window to reflow the cards.</article>
<article><h2>Inline SVG</h2><svg viewBox="0 0 200 100"><path d="M0 90 Q50 0 100 50 T200 10" stroke="royalblue" fill="none" stroke-width="5"/></svg></article>
<article><h2>Interaction</h2><details><summary>Show more</summary>No scripts or external resources are needed.</details></article>
</section></html>"#;

struct Example {
    page: Result<WebView, String>,
    visible: bool,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match &self.page {
            Ok(page) => page,
            Err(error) => return div().p_4().child(error.clone()).into_any_element(),
        };
        let bar = h_flex()
            .gap_3()
            .p_2()
            .child(
                Button::new("toggle")
                    .accessibility_id("example.toggle")
                    .label(if self.visible {
                        "Hide document"
                    } else {
                        "Show document"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.visible = !this.visible;
                        cx.notify();
                    })),
            )
            .child(format!("{:?}", page.status()));
        v_flex()
            .size_full()
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .when(self.visible, |slot| slot.child(page.element())),
            )
            .into_any_element()
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let page = WebView::new(
                Arc::new(PAGE.to_owned()),
                Permissions::default(),
                window,
                cx,
            );
            cx.new(|_| Example {
                page,
                visible: true,
            })
        })
        .expect("open the example window");
        cx.activate(true);
    });
}
