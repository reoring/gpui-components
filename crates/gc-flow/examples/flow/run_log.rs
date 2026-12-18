use std::ops::Range;

use super::{Example, status_color};
use gc_flow::RunEvent;
use gpui_kit::component::{ActiveTheme as _, h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::{prelude::*, *};

impl Example {
    pub(super) fn run_log(&self, cx: &mut Context<Self>) -> AnyElement {
        let events = self.trace().map(|run| run.events());
        let count = events.map_or(0, |events| events.len());
        let muted = cx.theme().muted_foreground;
        let body = if count == 0 {
            div()
                .text_sm()
                .text_color(muted)
                .child(if events.is_some() {
                    "No events for this run."
                } else {
                    "Press Run to see node events."
                })
                .into_any_element()
        } else {
            // Return to the newest row on a transition, not on animation frames.
            uniform_list(
                ("run-events", count),
                count,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    let Some(run) = this.trace() else {
                        return Vec::new();
                    };
                    let events = run.events();
                    range
                        .filter_map(|offset| {
                            let index = count - 1 - offset;
                            let event = events.get(index)?;
                            Some(this.run_log_row(index, event, cx))
                        })
                        .collect()
                }),
            )
            .size_full()
            .into_any_element()
        };
        v_flex()
            .id("run-log")
            .role(Role::Log)
            .aria_label("Run log")
            .w_full()
            .flex_1()
            .min_h_0()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .p_3()
            .gap_2()
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Run log"),
                    )
                    .when(count > 0, |header| {
                        header.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("{count} · Newest first")),
                        )
                    }),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .into_any_element()
    }

    fn run_log_row(&self, index: usize, event: &RunEvent, cx: &mut Context<Self>) -> AnyElement {
        let base = (self.flow.revision(), self.draft_revision);
        let (id, step, status) = (event.node, event.step, event.status);
        let kind = self.flow.node(id).map_or("Node", |node| node.kind.as_str());
        let title = format!("{kind} #{}", id.0);
        let label = SharedString::from(format!(
            "Reveal {title} · Step {step} · {status:?}: {}",
            event.detail
        ));
        let hover = cx.theme().list_hover;
        let muted = cx.theme().muted_foreground;
        v_flex()
            .id(("run-event", index))
            .role(Role::Button)
            .aria_label(label.clone())
            .w_full()
            .h(px(50.))
            .justify_center()
            .px_1()
            .rounded_md()
            .text_xs()
            .line_height(px(18.))
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_color(muted).child(format!("Step {step}")))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .size(px(7.))
                            .rounded_full()
                            .bg(status_color(status, cx)),
                    )
                    .child(format!("{status:?}")),
            )
            .child(
                div()
                    .truncate()
                    .text_color(muted)
                    .child(event.detail.clone()),
            )
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                // A new frontier can move rows between press and release. Check the
                // original event in append order, not its current visual offset.
                if base == (this.flow.revision(), this.draft_revision)
                    && this
                        .trace()
                        .and_then(|run| run.events().get(index))
                        .is_some_and(|event| {
                            (event.node, event.step, event.status) == (id, step, status)
                        })
                {
                    this.reveal(id, window, cx);
                }
            }))
            .into_any_element()
    }
}
