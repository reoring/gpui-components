use std::sync::{Arc, LazyLock};

use super::{Card, Editor, Field, MUTED, Studio, TEXT, graph};
use gc_flow::{
    Edit, EditRequest, FlowHost as _, HEADER_HEIGHT, Node, NodeContent, NodeId, NodeView,
    Role as Port, Vec2,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, h_flex,
    input::{Textarea, TextareaState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{prelude::*, *};

const LABEL: u32 = 0xb9bdbe;
const INSET: u32 = 0x2f3234;
const FIELD_GROUP: &str = "studio-field";
const FULL: f32 = 0.65;
const COMPACT: f32 = 0.42;
static DIGITS: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));

#[derive(Clone, Copy)]
struct Steps {
    min: i32,
    max: i32,
    step: i32,
}

impl Steps {
    fn offset(self, initial: i32, count: i32) -> i32 {
        let value = i64::from(initial) + i64::from(count) * i64::from(self.step);
        value.clamp(i64::from(self.min), i64::from(self.max)) as i32
    }

    fn dragged(self, initial: i32, distance: Pixels) -> i32 {
        // Count complete steps in either direction. No rounding on sub-step jitter.
        self.offset(initial, (f32::from(distance) / 8.) as i32)
    }
}

pub(super) struct Scrub {
    value: Entity<i32>,
    steps: Steps,
    press: Pixels,
    initial: i32,
    preview: i32,
}

impl Scrub {
    fn at(&self, x: Pixels) -> i32 {
        self.steps.dragged(self.initial, x - self.press)
    }
}

fn capture<E: MouseEvent>(
    window: &mut Window,
    listener: impl Fn(&E, &mut Window, &mut App) + 'static,
) {
    window.on_mouse_event(move |event: &E, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            listener(event, window, cx);
        }
    });
}

impl Studio {
    pub(super) fn track_scrub(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.scrub.is_some();
        let moved = cx.listener(|host, e: &MouseMoveEvent, _, cx| {
            let Some(scrub) = &mut host.scrub else { return };
            if !e.dragging() {
                host.scrub = None;
                cx.notify();
                return;
            }
            cx.stop_propagation();
            let next = scrub.at(e.position.x);
            if next != scrub.preview {
                scrub.preview = next;
                cx.notify();
            }
        });
        let released = cx.listener(|host, e: &MouseUpEvent, _, cx| {
            if e.button != MouseButton::Left {
                return;
            }
            let Some(scrub) = host.scrub.take() else {
                return;
            };
            cx.stop_propagation();
            // The final motion may have been coalesced into the release.
            let next = scrub.at(e.position.x);
            if next != scrub.initial {
                scrub.value.update(cx, |value, _| *value = next);
                host.changed(cx);
            } else {
                cx.notify();
            }
        });
        let pressed = cx.listener(|host, _: &MouseDownEvent, _, cx| {
            // A fresh press without an intervening release supersedes a lost drag.
            if host.scrub.take().is_some() {
                cx.notify();
            }
        });
        // Register even on idle frames: the first move or release can precede a repaint.
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                capture(window, pressed);
                capture(window, moved);
                capture(window, released);
                if active {
                    window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                    capture(window, |_: &ScrollEvent, _, cx| cx.stop_propagation());
                }
            },
        )
        .absolute()
        .size_full()
    }

    fn preview(&self, value: &Entity<i32>) -> Option<i32> {
        self.scrub
            .as_ref()
            .filter(|s| &s.value == value)
            .map(|s| s.preview)
    }
}

// The first field follows the lowest actual socket, including a live resize.
fn fields_y(node: &Node<Card>, height: f32, z: f32) -> f32 {
    node.handles.iter().fold(54. * z, |top, handle| {
        top.max(handle.offset * height + 25. * z)
    })
}

pub(super) fn render(
    host: &Studio,
    view: NodeView<'_, Card>,
    window: &mut Window,
    cx: &mut Context<Studio>,
) -> NodeContent {
    let node = view.node;
    let z = view.zoom;
    if z < FULL && node.data.fields.iter().any(|field| {
        matches!(&field.editor, Editor::Prompt(state) if state.focus_handle(cx).is_focused(window))
    }) {
        // A zoomed-out prompt no longer mounts its editor.
        window.focus(&host.focus, cx);
    }
    let title = node.kind.clone().into();
    let mut body = div().relative().size_full();
    let origin = HEADER_HEIGHT * z + 1.;
    if z < COMPACT {
        // Short swatches echo the actual socket types, not miniature text or inputs.
        if z >= 0.23 {
            let thickness = (8. * z).max(2.);
            for handle in &node.handles {
                let y = handle.offset * view.frame.y - origin;
                body = body.child(
                    div()
                        .absolute()
                        .top(px(y - thickness * 0.5))
                        .when(handle.role == Port::Target, |bar| bar.left(px(8.)))
                        .when(handle.role == Port::Source, |bar| bar.right(px(8.)))
                        .w(px((view.frame.x * 0.14).min(24.)))
                        .h(px(thickness))
                        .rounded_full()
                        .bg(graph::color(handle.socket).opacity(0.55)),
                );
            }
        }
        return NodeContent {
            title,
            body: body.into_any_element(),
        };
    }
    let inset = (15. * z).max(10.);
    let line = (20. * z).max(10.);
    body = body
        .text_color(rgb(LABEL))
        .text_size(px((15. * z).max(9.)))
        .line_height(px(line));
    for (side, labels) in [
        (Port::Target, &node.data.inputs),
        (Port::Source, &node.data.outputs),
    ] {
        let handles = node.handles.iter().filter(|h| h.role == side);
        for (handle, &label) in handles.zip(labels) {
            let center = handle.offset * view.frame.y;
            body = body.child(
                div()
                    .absolute()
                    .top(px((center - origin - line * 0.5).max(0.)))
                    .w(px(view.frame.x * 0.5 - inset - 3. * z))
                    .h(px(line))
                    .when(side == Port::Target, |row| row.left(px(inset)))
                    .when(side == Port::Source, |row| {
                        row.right(px(inset)).text_right()
                    })
                    .truncate()
                    .child(label),
            );
        }
    }
    if !node.data.fields.is_empty() {
        let rows = v_flex()
            .absolute()
            .top(px(fields_y(node, view.frame.y, z) - origin))
            .w_full();
        body = body.child(if z >= FULL {
            rows.children(
                node.data
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(i, field)| field_row(host, node.id, i, field, z, false, cx)),
            )
        } else {
            rows.px(px(inset))
                .text_size(px((17. * z).max(10.)))
                .line_height(px((22. * z).max(13.)))
                .children(
                    node.data
                        .fields
                        .iter()
                        .map(|field| summary(host, field, z, cx)),
                )
        });
    }
    NodeContent {
        title,
        body: body.into_any_element(),
    }
}

fn summary(host: &Studio, field: &Field, zoom: f32, cx: &App) -> Div {
    let label = div()
        .min_w_0()
        .truncate()
        .text_color(rgb(MUTED))
        .child(field.label);
    let value = div().min_w_0().truncate().text_color(rgb(TEXT));
    let row = h_flex().flex_none().h(px(35. * zoom)).gap(px(4.));
    match &field.editor {
        Editor::Number {
            value: entity,
            decimals,
            ..
        } => {
            let current = host.preview(entity).unwrap_or_else(|| *entity.read(cx));
            row.child(label.flex_1()).child(
                value
                    .flex_none()
                    .font_features(DIGITS.clone())
                    .child(reading(current, *decimals)),
            )
        }
        Editor::Choice { selected, options } => {
            row.child(label.flex_none().max_w(relative(0.42))).child(
                value
                    .flex_1()
                    .text_right()
                    .child(options[*selected.read(cx)]),
            )
        }
        Editor::Prompt(state) => v_flex()
            .flex_none()
            .justify_center()
            .h(px(86. * zoom))
            .child(label)
            .child(value.child(excerpt(state, cx))),
    }
}

impl Studio {
    pub(super) fn favorite(&mut self, id: NodeId, index: usize, cx: &mut Context<Self>) {
        let pins = &mut self.sheet_mut().favorites;
        if let Some(i) = pins.iter().position(|&key| key == (id, index)) {
            pins.remove(i);
        } else {
            pins.push((id, index));
        }
        cx.notify();
    }
}

pub(super) fn field_row(
    host: &Studio,
    id: NodeId,
    index: usize,
    field: &Field,
    zoom: f32,
    panel: bool,
    cx: &mut Context<Studio>,
) -> AnyElement {
    let pinned = host.sheet().favorites.contains(&(id, index));
    let action = if pinned {
        "Remove from favorites"
    } else {
        "Add to favorites"
    };
    let gutter = if panel {
        28. * zoom
    } else {
        (15. * zoom).max(10.)
    };
    let star = h_flex()
        .id("favorite")
        .role(Role::Button)
        .aria_label(action)
        .flex_none()
        .w(px(gutter))
        .h_full()
        .justify_center()
        .cursor_pointer()
        .text_color(rgb(if pinned { 0xffc561 } else { LABEL }))
        .when(!panel && !pinned, |star| {
            star.opacity(0.).group_hover(FIELD_GROUP, |s| s.opacity(1.))
        })
        .hover(|s| s.text_color(rgb(TEXT)))
        .tooltip(move |window, cx| Tooltip::new(action).build(window, cx))
        .on_click(cx.listener(move |host, _, _, cx| {
            cx.stop_propagation();
            host.favorite(id, index, cx);
        }))
        .child(Icon::new(IconName::Star).with_size(px(if panel {
            18. * zoom
        } else {
            gutter - 1.
        })));
    // Scope all child IDs by the persistent editor and its mount, independent of list order.
    let key = match &field.editor {
        Editor::Number { value, .. } => value.entity_id(),
        Editor::Choice { selected, .. } => selected.entity_id(),
        Editor::Prompt(input) => input.entity_id(),
    };
    let mount = if panel {
        "studio-panel-field"
    } else {
        "studio-card-field"
    };
    let row = h_flex()
        .id((mount, key))
        .group(FIELD_GROUP)
        .role(Role::Group)
        .aria_label(field.label)
        .flex_none()
        .w_full()
        .when(!panel, |row| row.pr(px(gutter)))
        .text_size(px(15. * zoom))
        .line_height(px(20. * zoom))
        .text_color(rgb(LABEL))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(star);
    let control = match &field.editor {
        Editor::Number {
            value,
            min,
            max,
            step,
            decimals,
        } => number(
            host,
            value,
            Steps {
                min: *min,
                max: *max,
                step: *step,
            },
            *decimals,
            zoom,
            cx,
        )
        .into_any_element(),
        Editor::Choice { selected, options } => {
            let selected = selected.clone();
            let current = options[*selected.read(cx)];
            let count = options.len();
            inset(zoom)
                .id("choice")
                .role(Role::Button)
                .aria_label(current)
                .px(px(10. * zoom))
                .gap(px(4. * zoom))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x383c40)))
                .child(div().flex_1().min_w_0().truncate().child(current))
                .child(
                    Icon::new(IconName::ChevronDown)
                        .with_size(px(14. * zoom))
                        .text_color(rgb(MUTED)),
                )
                .tooltip(move |window, cx| {
                    Tooltip::new(format!(
                        "{current} · Click for next, Shift-click for previous"
                    ))
                    .build(window, cx)
                })
                .on_click(cx.listener(move |host, e: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&host.focus, cx);
                    let offset = if e.modifiers().shift { count - 1 } else { 1 };
                    selected.update(cx, |i, _| *i = (*i + offset) % count);
                    host.changed(cx);
                }))
                .into_any_element()
        }
        Editor::Prompt(state) => {
            return row
                .h(px(86. * zoom))
                .child(prompt(state, field.label, id, zoom, panel, cx))
                .into_any_element();
        }
    };
    row.h(px(35. * zoom))
        .child(
            div()
                .flex_none()
                .w(px(119. * zoom))
                .pr(px(5. * zoom))
                .truncate()
                .child(field.label),
        )
        .child(control)
        .into_any_element()
}

fn inset(zoom: f32) -> Div {
    h_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(31. * zoom))
        .rounded(px(7. * zoom))
        .overflow_hidden()
        .bg(rgb(INSET))
        .text_color(rgb(TEXT))
        .font_weight(FontWeight::MEDIUM)
}

fn reading(current: i32, decimals: u8) -> String {
    if decimals == 0 {
        current.to_string()
    } else {
        format!(
            "{:.*}",
            decimals as usize,
            f64::from(current) / 10f64.powi(i32::from(decimals))
        )
    }
}

fn number(
    host: &Studio,
    value: &Entity<i32>,
    steps: Steps,
    decimals: u8,
    zoom: f32,
    cx: &Context<Studio>,
) -> Div {
    let preview = host.preview(value);
    let current = preview.unwrap_or_else(|| *value.read(cx));
    let level = (current as f32 - steps.min as f32) / (steps.max as f32 - steps.min as f32);
    let button = |icon: IconName, label: &'static str, delta: i32, enabled: bool| {
        h_flex()
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .justify_center()
            .w(px(32. * zoom))
            .h_full()
            .text_color(rgb(MUTED))
            .child(Icon::new(icon).with_size(px(18. * zoom)))
            .when(!enabled, |button| button.opacity(0.35))
            .when(enabled, |button| {
                let value = value.clone();
                button
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x43484b)).text_color(rgb(TEXT)))
                    .on_click(cx.listener(move |host, _, window, cx| {
                        cx.stop_propagation();
                        window.focus(&host.focus, cx);
                        value.update(cx, |v, _| *v = steps.offset(*v, delta));
                        host.changed(cx);
                    }))
            })
    };
    let readout = h_flex()
        .id("scrub")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .justify_between()
        .cursor(CursorStyle::ResizeLeftRight)
        .font_features(DIGITS.clone())
        .hover(|s| s.bg(rgba(0xffffff0c)))
        .when(preview.is_some(), |s| s.bg(rgba(0x47a7f53a)))
        .when(preview.is_none(), |s| {
            s.tooltip(|window, cx| {
                Tooltip::new("Drag left or right to adjust · Esc to cancel").build(window, cx)
            })
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let value = value.clone();
                move |host, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&host.focus, cx);
                    host.sheet_mut().state.cancel();
                    let initial = *value.read(cx);
                    host.scrub = Some(Scrub {
                        value: value.clone(),
                        steps,
                        press: e.position.x,
                        initial,
                        preview: initial,
                    });
                    cx.notify();
                }
            }),
        )
        .child(div().flex_none().child(reading(current, decimals)))
        .child(
            Icon::new(IconName::GripVertical)
                .with_size(px(14. * zoom))
                .text_color(rgb(MUTED))
                .opacity(0.7),
        );
    inset(zoom)
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(relative(level))
                .bg(rgba(0x47a7f52d)),
        )
        .child(button(IconName::Minus, "Decrease", -1, current > steps.min))
        .child(readout)
        .child(button(IconName::Plus, "Increase", 1, current < steps.max))
}

fn excerpt(state: &Entity<TextareaState>, cx: &App) -> String {
    state
        .read(cx)
        .text()
        .chars()
        .take(64)
        .take_while(|&ch| ch != '\n')
        .collect()
}

fn prompt(
    state: &Entity<TextareaState>,
    label: &'static str,
    id: NodeId,
    zoom: f32,
    panel: bool,
    cx: &Context<Studio>,
) -> AnyElement {
    let mono = cx.theme().mono_font_family.clone();
    let frame = v_flex()
        .flex_1()
        .min_w_0()
        .h(px(82. * zoom))
        .rounded(px(7. * zoom))
        .overflow_hidden()
        .bg(rgb(INSET));
    // A textarea owns its caret layout and bounds. Only mount it on the graph.
    if panel {
        let excerpt = excerpt(state, cx);
        let state = state.clone();
        return frame
            .id("edit-prompt")
            .role(Role::Button)
            .aria_label("Edit prompt on graph")
            .justify_center()
            .px(px(12.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x383c40)))
            .child(
                h_flex()
                    .justify_between()
                    .child(label)
                    .child(div().text_color(rgb(0x67baff)).child("Edit on graph")),
            )
            .child(
                div()
                    .w_full()
                    .font_family(mono)
                    .text_size(px(13.))
                    .truncate()
                    .child(excerpt),
            )
            .on_click(cx.listener(move |host, _, window, cx| {
                cx.stop_propagation();
                let flow = &host.sheet().flow;
                if flow.node(id).is_some_and(|node| node.collapsed) {
                    host.request(
                        EditRequest {
                            base: flow.revision(),
                            edit: Edit::Collapse {
                                node: id,
                                collapsed: false,
                            },
                        },
                        window,
                        cx,
                    );
                }
                host.reveal(id, window);
                // Fitting an oversized card can still leave it in summary mode.
                // Keep the start of the prompt in view when restoring the editor.
                let sheet = host.sheet_mut();
                if sheet.state.zoom() < FULL
                    && let Some(node) = sheet.flow.node(id)
                {
                    let size = sheet.state.size(&sheet.flow, node);
                    let mut y = fields_y(node, size.y, 1.);
                    for field in &node.data.fields {
                        match &field.editor {
                            Editor::Prompt(input) if input == &state => break,
                            Editor::Prompt(_) => y += 86.,
                            _ => y += 35.,
                        }
                    }
                    let at = sheet.state.position(&sheet.flow, node) + Vec2::new(150., y + 43.);
                    sheet.state.zoom_at(sheet.state.screen(at), FULL);
                }
                state.update(cx, |editor, cx| editor.focus(window, cx));
                cx.notify();
            }))
            .into_any_element();
    }
    frame
        .px(px(10. * zoom))
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_none()
                .pl(px(4.))
                .h(px(23. * zoom))
                .text_size(px(12. * zoom))
                .line_height(px(23. * zoom))
                .text_color(rgb(MUTED))
                .child(label),
        )
        .child(
            Textarea::new(state)
                .aria_label(label)
                .appearance(false)
                .xsmall()
                .h(px(59. * zoom))
                .font_family(mono)
                .text_size(px(13. * zoom))
                .text_color(rgb(TEXT))
                .line_height(px(18. * zoom)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Steps, reading};
    use gpui_kit::px;

    #[test]
    fn scrub_counts_whole_screen_steps_from_the_press_in_both_directions() {
        let strength = Steps {
            min: -200,
            max: 200,
            step: 5,
        };
        let drag = |distance| strength.dragged(70, px(distance));
        assert_eq!(drag(7.9), 70);
        assert_eq!(drag(-7.9), 70);
        assert_eq!(drag(8.), 75);
        assert_eq!(drag(-8.), 65);
        assert_eq!(reading(drag(32.), 2), "0.90");
        assert_eq!(drag(-32.), 50);
        assert_eq!(drag(0.), 70);
    }

    #[test]
    fn scrub_clamps_without_losing_the_initial_value_or_overflowing() {
        let width = Steps {
            min: 64,
            max: 4096,
            step: 16,
        };
        let drag = |distance| width.dragged(576, px(distance));
        assert_eq!(drag(2_000_000_000.), 4096);
        assert_eq!(drag(-2_000_000_000.), 64);
        assert_eq!(drag(-8.), 560);
        assert_eq!(drag(16.), 608);
    }
}
