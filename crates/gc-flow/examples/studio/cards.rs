use super::{Card, Editor, Field, MUTED, Studio, TEXT};
use gc_flow::{
    Edit, EditRequest, FlowHost as _, HEADER_HEIGHT, NodeContent, NodeId, NodeView, Role as Port,
};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, h_flex,
    input::{Textarea, TextareaState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{prelude::*, *};

const LABEL: u32 = 0xb9bdbe;
const INSET: u32 = 0x2f3234;
const FIELD_GROUP: &str = "studio-field";

pub(super) fn render(
    host: &Studio,
    view: NodeView<'_, Card>,
    _: &mut Window,
    cx: &mut Context<Studio>,
) -> NodeContent {
    let node = view.node;
    let z = view.zoom;
    let inset = (15. * z).max(10.);
    let line = 20. * z;
    // The body starts inside the one-pixel shell. Follow the actual sockets during resize.
    let origin = HEADER_HEIGHT * z + 1.;
    let mut fields_y = 54. * z;
    let mut body = div()
        .relative()
        .size_full()
        .text_color(rgb(LABEL))
        .text_size(px(15. * z))
        .line_height(px(line));
    for (side, labels) in [
        (Port::Target, &node.data.inputs),
        (Port::Source, &node.data.outputs),
    ] {
        let handles = node.handles.iter().filter(|h| h.role == side);
        for (handle, &label) in handles.zip(labels) {
            let center = handle.offset * view.frame.y;
            fields_y = fields_y.max(center + 25. * z);
            body = body.child(
                div()
                    .absolute()
                    .top(px(center - origin - line * 0.5))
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
    // At overview scale leave the port labels, not tiny editor hit targets.
    if z >= 0.42 && !node.data.fields.is_empty() {
        body = body.child(
            v_flex()
                .absolute()
                .top(px(fields_y - origin))
                .w_full()
                .children(
                    node.data
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(i, field)| field_row(host, node.id, i, field, z, false, cx)),
                ),
        );
    }
    NodeContent {
        title: node.kind.clone().into(),
        body: body.into_any_element(),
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
        } => number(value, *min, *max, *step, *decimals, zoom, cx).into_any_element(),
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

fn number(
    value: &Entity<i32>,
    min: i32,
    max: i32,
    step: i32,
    decimals: u8,
    zoom: f32,
    cx: &Context<Studio>,
) -> Div {
    let current = *value.read(cx);
    let reading = if decimals == 0 {
        current.to_string()
    } else {
        format!(
            "{:.*}",
            decimals as usize,
            f64::from(current) / 10f64.powi(i32::from(decimals))
        )
    };
    let level = (current as f32 - min as f32) / (max as f32 - min as f32);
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
                        value.update(cx, |v, _| *v = v.saturating_add(delta).clamp(min, max));
                        host.changed(cx);
                    }))
            })
    };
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
        .child(button(IconName::Minus, "Decrease", -step, current > min))
        .child(div().flex_1().min_w_0().truncate().child(reading))
        .child(button(IconName::Plus, "Increase", step, current < max))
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
        let excerpt: String = state
            .read(cx)
            .text()
            .chars()
            .take(64)
            .take_while(|&ch| ch != '\n')
            .collect();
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
