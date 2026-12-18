use std::ops::Range;

use super::timeline::{Entry, Outcome, Page};
use super::{BRANCH, Example, inspector::sample_text, status_color};
use gc_flow::RunEvent;
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{prelude::*, *};

fn step_rail(entry: &Entry, selected: Option<usize>, cx: &mut Context<Example>) -> Div {
    let number = entry.number;
    let compact = entry.bins.len() > 7;
    let foreground = cx.theme().foreground;
    h_flex()
        .w_full()
        .h(px(24.))
        .gap(px(2.))
        .child(
            div()
                .mr_1()
                .text_color(cx.theme().muted_foreground)
                .child("Steps"),
        )
        .children(entry.bins.iter().map(|bin| {
            let first = entry.events[bin.first].step;
            let last = entry.events[bin.last].step;
            let event = bin.target;
            let focus = &entry.events[event];
            let color = status_color(focus.status, cx);
            let active = selected.is_some_and(|index| (bin.first..=bin.last).contains(&index));
            let range = if first == last {
                format!("Step {first}")
            } else {
                format!("Steps {first}–{last}")
            };
            let label = SharedString::from(format!(
                "{range} · {} events · {:?} at step {} · Node #{}",
                bin.last + 1 - bin.first,
                focus.status,
                focus.step,
                focus.node.0,
            ));
            v_flex()
                .id(("run-step", bin.first))
                .aria_label(label.clone())
                .flex_1()
                .min_w_0()
                .h(px(20.))
                .items_center()
                .justify_center()
                .rounded_sm()
                .overflow_hidden()
                .bg(color.opacity(if active { 0.26 } else { 0.12 }))
                .when(active, |cell| cell.border_1().border_color(foreground))
                .when(!compact, |cell| {
                    cell.child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .child(first.to_string()),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .h(px(if compact { 9. } else { 4. }))
                        .bg(color),
                )
                .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
                .when(selected.is_some(), |cell| {
                    cell.role(Role::Button)
                        .cursor_pointer()
                        .hover(move |cell| cell.bg(color.opacity(0.32)))
                        .on_click(cx.listener(move |host, _: &ClickEvent, _, cx| {
                            host.timeline.select(Page::Run { number, event });
                            cx.notify();
                        }))
                })
        }))
}

fn summary(entry: &Entry, selected: Option<usize>, cx: &mut Context<Example>) -> Div {
    let color = match entry.outcome {
        Outcome::Running => cx.theme().info,
        Outcome::Paused | Outcome::Stopped => cx.theme().warning,
        Outcome::Completed => cx.theme().success,
        Outcome::Failed => cx.theme().danger,
        Outcome::Superseded => cx.theme().muted_foreground,
    };
    let scope = match entry.group {
        Some(id) => format!("Group #{}", id.0),
        None => "Full flow".into(),
    };
    let context = SharedString::from(format!("{scope} · branch: {}", entry.branch));
    let elapsed = if entry.elapsed.as_secs() == 0 {
        format!("Elapsed {} ms", entry.elapsed.as_millis())
    } else {
        format!("Elapsed {:.1} s", entry.elapsed.as_secs_f64())
    };
    v_flex()
        .flex_none()
        .w_full()
        .child(
            h_flex()
                .gap_2()
                .child(format!("Run #{}", entry.number))
                .child(
                    div()
                        .text_color(color)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{:?}", entry.outcome)),
                )
                .child(div().flex_1())
                .child(elapsed),
        )
        .child(
            h_flex()
                .gap_1()
                .text_color(cx.theme().muted_foreground)
                .child(
                    div()
                        .id(("run-context", entry.number))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(context.clone())
                        .tooltip(move |window, cx| Tooltip::new(context.clone()).build(window, cx)),
                )
                .child(format!("{} events", entry.event_count)),
        )
        .when(!entry.bins.is_empty(), |row| {
            row.child(step_rail(entry, selected, cx))
        })
        .when(entry.truncated(), |row| {
            row.child(div().text_color(cx.theme().warning).child(format!(
                "Truncated · {} events, {} nodes saved",
                entry.events.len(),
                entry.nodes.len()
            )))
        })
}

impl Example {
    pub(super) fn run_log(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = self.timeline.page();
        let body = match page {
            Page::Current => self.event_list(None, cx),
            Page::History => self.run_history(cx),
            Page::Run { number, event } => {
                let entry = self.timeline.get(number).expect("selected run is retained");
                v_flex()
                    .size_full()
                    .gap_1()
                    .child(summary(entry, Some(event), cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .child(self.event_list(Some(entry), cx)),
                    )
                    .when_some(entry.events.get(event), |body, selected| {
                        body.child(self.archived_values(entry, selected, cx))
                    })
                    .into_any_element()
            }
        };
        let history = if matches!(page, Page::Run { .. }) {
            "‹ History".to_owned()
        } else {
            format!("History · {}", self.timeline.runs().len())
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
            .text_xs()
            .line_height(px(18.))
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
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("current-run")
                                    .xsmall()
                                    .label("Current")
                                    .selected(page == Page::Current)
                                    .on_click(cx.listener(|host, _: &ClickEvent, _, cx| {
                                        host.timeline.select(Page::Current);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("run-history")
                                    .xsmall()
                                    .label(history)
                                    .selected(page == Page::History)
                                    .on_click(cx.listener(|host, _: &ClickEvent, _, cx| {
                                        host.timeline.select(Page::History);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .into_any_element()
    }

    fn run_history(&self, cx: &mut Context<Self>) -> AnyElement {
        let hover = cx.theme().list_hover;
        let entries = self.timeline.runs();
        v_flex()
            .id("run-history-list")
            .size_full()
            .overflow_y_scroll()
            .gap_1()
            .when(entries.is_empty(), |body| {
                body.text_color(cx.theme().muted_foreground)
                    .child("Run the flow to start a history.")
            })
            .children(entries.iter().map(|entry| {
                let number = entry.number;
                div()
                    .id(("history-run", number))
                    .role(Role::Button)
                    .aria_label(format!("Review run {number} · {:?}", entry.outcome))
                    .flex_none()
                    .rounded_md()
                    .p_1()
                    .cursor_pointer()
                    .hover(move |row| row.bg(hover))
                    .child(summary(entry, None, cx))
                    .on_click(cx.listener(move |host, _: &ClickEvent, _, cx| {
                        host.timeline.select(Page::Run { number, event: 0 });
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    fn event_list(&self, archived: Option<&Entry>, cx: &mut Context<Self>) -> AnyElement {
        let (key, count) = if let Some(entry) = archived {
            (("history-events", entry.number), entry.events.len())
        } else {
            // Only the live list jumps to the newest event on a transition.
            let count = self.trace().map_or(0, |run| run.events().len());
            (("run-events", count as u64), count)
        };
        let number = archived.map(|entry| entry.number);
        if count == 0 {
            return div()
                .text_color(cx.theme().muted_foreground)
                .child(if number.is_none() && self.trace().is_none() {
                    "Press Run to see node events."
                } else {
                    "No events for this run."
                })
                .into_any_element();
        }
        let list = uniform_list(
            key,
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let (events, archive) = if let Some(number) = number {
                    let Some(entry) = this.timeline.get(number) else {
                        return Vec::new();
                    };
                    (entry.events.as_slice(), Some(entry))
                } else {
                    let Some(run) = this.trace() else {
                        return Vec::new();
                    };
                    (run.events(), None)
                };
                range
                    .filter_map(|offset| {
                        let index = if archive.is_some() {
                            offset
                        } else {
                            count - 1 - offset
                        };
                        Some(this.run_log_row(index, events.get(index)?, archive, cx))
                    })
                    .collect()
            }),
        );
        let list = if number.is_some() {
            list.track_scroll(&self.timeline.scroll)
        } else {
            list
        };
        v_flex()
            .size_full()
            .when(number.is_none(), |body| {
                body.child(
                    div()
                        .flex_none()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{count} events · Newest first")),
                )
            })
            .child(div().flex_1().min_h_0().child(list.size_full()))
            .into_any_element()
    }

    fn run_log_row(
        &self,
        index: usize,
        event: &RunEvent,
        archive: Option<&Entry>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let base = (
            self.flow.revision(),
            self.draft_revision,
            self.timeline.latest_number(),
        );
        let (id, step, status) = (event.node, event.step, event.status);
        let (kind, action) = match archive {
            Some(entry) => (
                entry.nodes.get(&id).map(|node| node.kind.as_str()),
                "Inspect",
            ),
            None => (self.flow.node(id).map(|node| node.kind.as_str()), "Reveal"),
        };
        let page = archive.map(|entry| Page::Run {
            number: entry.number,
            event: index,
        });
        let title = format!("{} #{}", kind.unwrap_or("Node"), id.0);
        let label = SharedString::from(format!(
            "{action} {title} · Step {step} · {status:?}: {}",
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
            .when(page == Some(self.timeline.page()), |row| {
                row.bg(cx.theme().primary.opacity(0.12))
            })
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
                if let Some(page) = page {
                    this.timeline.select(page);
                    cx.notify();
                    return;
                }
                // A new frontier can move rows between press and release. Check the
                // original run and append index, not the current visual offset.
                if this.timeline.page() == Page::Current
                    && base
                        == (
                            this.flow.revision(),
                            this.draft_revision,
                            this.timeline.latest_number(),
                        )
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

    fn archived_values(&self, entry: &Entry, event: &RunEvent, cx: &mut Context<Self>) -> Div {
        let id = event.node;
        let Some(node) = entry.nodes.get(&id) else {
            return div()
                .text_color(cx.theme().muted_foreground)
                .child("Node data not archived.");
        };
        let number = entry.number;
        let page = self.timeline.page();
        // Measurements belong to a node, not each transition (e.g. a pause before
        // computation). Navigation is explicit and rechecks identity on release.
        let mut panel = v_flex()
            .flex_none()
            .min_h(px(66.))
            .pt_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Last values · {} #{}", node.kind, id.0)),
                    )
                    .when(
                        entry.matches(self.flow.revision(), self.draft_revision),
                        |row| {
                            row.child(
                                Button::new(("reveal-archived", number))
                                    .ghost()
                                    .xsmall()
                                    .label("Reveal")
                                    .on_click(cx.listener(
                                        move |host, _: &ClickEvent, window, cx| {
                                            if host.timeline.page() == page
                                                && host.timeline.get(number).is_some_and(|entry| {
                                                    entry.matches(
                                                        host.flow.revision(),
                                                        host.draft_revision,
                                                    )
                                                })
                                            {
                                                host.reveal(id, window, cx);
                                            }
                                        },
                                    )),
                            )
                        },
                    ),
            );
        let samples = &node.preview;
        if samples.inputs.is_empty() && samples.outputs.is_empty() {
            return panel.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("No samples."),
            );
        }
        for (direction, ports) in [("In", &samples.inputs), ("Out", &samples.outputs)] {
            for (key, sample) in ports {
                let port = if direction == "Out" && node.kind == BRANCH.name {
                    format!("Out {}", BRANCH.labels[*key as usize])
                } else {
                    format!("{direction} {key}")
                };
                let value = SharedString::from(format!("{port} · {}", sample_text(sample)));
                panel = panel.child(
                    div()
                        .id((direction, *key as u64))
                        .truncate()
                        .child(value.clone())
                        .tooltip(move |window, cx| Tooltip::new(value.clone()).build(window, cx)),
                );
            }
        }
        panel
    }
}
