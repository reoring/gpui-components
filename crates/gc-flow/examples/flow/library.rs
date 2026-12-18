use std::{cell::Cell, rc::Rc};

use super::*;
use catalog::{Operation, Spec};
use gpui_kit::component::{
    ElementExt as _, Icon, IconName, button::ButtonVariants as _, input::Input,
};

/// Includes the gutter between the library and the pane.
pub(super) const WIDTH: f32 = 212.;

pub(super) struct Library {
    search: Entity<InputState>,
    visible: Vec<&'static Spec>,
    subflows: Vec<(usize, SharedString)>,
    scroll: ScrollHandle,
    pane: Rc<Cell<Bounds<Pixels>>>,
}

impl Library {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Example>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search library"));
        cx.subscribe(&search, |host, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                host.library.refresh(&host.templates, cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            search,
            visible: CATALOG.to_vec(),
            subflows: Vec::new(),
            scroll: ScrollHandle::new(),
            pane: Rc::default(),
        }
    }

    pub(super) fn refresh(&mut self, templates: &subflows::Templates, cx: &App) {
        let query = self.search.read(cx).value();
        self.visible.clear();
        self.visible.extend(picker::matching_specs(&query));
        let query = query.trim().to_lowercase();
        self.subflows.clear();
        self.subflows.extend(
            templates
                .entries()
                .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query))
                .map(|(index, name)| (index, SharedString::from(name.to_owned()))),
        );
        self.scroll.scroll_to_item(0);
    }
}

/// GPUI retains the initiating row's value even if the document changes under the drag.
#[derive(Clone, Copy)]
struct CardDrag {
    spec: &'static Spec,
    base: Revision,
}

struct DragPreview {
    name: &'static str,
    offset: Point<Pixels>,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // GPUI positions the preview at the row origin. Leave the drop point visible.
        div()
            .pl(self.offset.x + px(12.))
            .pt(self.offset.y + px(12.))
            .child(
                h_flex()
                    .w(px(116.))
                    .h(px(34.))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .shadow_md()
                    .border_1()
                    .border_color(cx.theme().ring)
                    .bg(cx.theme().background)
                    .text_color(cx.theme().foreground)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::new(IconName::Plus).small())
                    .child(self.name),
            )
    }
}

impl Example {
    fn library_enabled(&self) -> bool {
        self.picker.is_none() && self.menu.is_none() && !self.state.active()
    }

    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let enabled = self.library_enabled();
        let muted = cx.theme().muted_foreground;
        let mut rows = v_flex()
            .id("library-rows")
            .flex_1()
            .min_h_0()
            .mt(px(6.))
            .gap(px(6.))
            .overflow_y_scroll()
            .track_scroll(&self.library.scroll);
        let heading = |title: &'static str| {
            div()
                .flex_none()
                .h(px(24.))
                .pt(px(6.))
                .text_xs()
                .text_color(muted)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title)
        };
        if !self.library.subflows.is_empty() {
            rows = rows.child(heading("Subflows"));
            for &(index, ref name) in &self.library.subflows {
                let action = Action::InsertGroup(index);
                rows = rows.child(
                    h_flex()
                        .id(name.clone())
                        .flex_none()
                        .h(px(40.))
                        .px(px(8.))
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .child(name.clone()),
                        )
                        .child(
                            Button::new("add")
                                .ghost()
                                .with_size(px(24.))
                                .icon(IconName::Plus)
                                .accessibility_label(name.clone())
                                .tooltip("Insert subflow at center")
                                .disabled(!enabled || self.disabled(action))
                                .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                                    if host.library_enabled() {
                                        host.run(action, window, cx);
                                    }
                                })),
                        ),
                );
            }
        }
        let sections: [(&str, &[Operation]); 3] = [
            (
                "Sources",
                &[
                    Operation::Branch,
                    Operation::Text,
                    Operation::Number,
                    Operation::Signal,
                ],
            ),
            ("Transform", &[Operation::Length, Operation::Relay]),
            ("Outputs", &[Operation::Log, Operation::Meter]),
        ];
        for (title, operations) in sections {
            let mut matches = self
                .library
                .visible
                .iter()
                .copied()
                .filter(|spec| operations.contains(&spec.operation))
                .peekable();
            if matches.peek().is_none() {
                continue;
            }
            rows = rows.child(heading(title));
            for spec in matches {
                rows = rows.child(self.library_row(spec, enabled, cx));
            }
        }
        if self.library.visible.is_empty() && self.library.subflows.is_empty() {
            rows = rows.child(
                div()
                    .pt_3()
                    .text_sm()
                    .text_color(muted)
                    .child("No matching nodes"),
            );
        }
        let panel = v_flex()
            .size_full()
            .p(px(10.))
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted.opacity(0.35))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Node library"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Drag to place or click +"),
            )
            .child(
                div().mt(px(10.)).child(
                    Input::new(&self.library.search)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).small().text_color(muted))
                        .aria_label("Search library")
                        .disabled(!enabled),
                ),
            )
            .child(rows);
        div()
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .pr(px(12.))
            .child(panel)
    }

    fn library_row(
        &self,
        spec: &'static Spec,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hint = match spec.operation {
            Operation::Branch => "Route to Yes or No",
            Operation::Signal => "Wait for a signal",
            Operation::Text => "Choose preset text",
            Operation::Number => "Set a number",
            Operation::Length => "Text → Number",
            Operation::Log => "Display text",
            Operation::Meter => "Display a number",
            Operation::Relay => "Forward a value",
        };
        let mut title = h_flex()
            .gap_1()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(spec.name);
        for port in spec.ports {
            let color = self.socket_color(port.socket, cx);
            title = title.child(
                div()
                    .size(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(color)
                    .when(port.role == Role::Source, |dot| dot.bg(color)),
            );
        }
        let card = CardDrag {
            spec,
            base: self.flow.revision(),
        };
        let ring = cx.theme().ring;
        h_flex()
            .id(spec.name)
            .flex_none()
            .h(px(56.))
            .px(px(8.))
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                v_flex().flex_1().min_w_0().child(title).child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                ),
            )
            .child(
                Button::new("add")
                    .ghost()
                    .with_size(px(24.))
                    .icon(IconName::Plus)
                    .accessibility_label(spec.name)
                    .tooltip("Add at center")
                    .disabled(!enabled)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                        host.add_from_library(card, None, window, cx);
                    })),
            )
            .when(enabled, |row| {
                row.cursor_grab()
                    .hover(move |s| s.border_color(ring))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|host, _: &MouseDownEvent, window, cx| {
                            window.focus(&host.focus, cx);
                        }),
                    )
                    .on_drag(card, |card, offset, _, cx| {
                        cx.new(|_| DragPreview {
                            name: card.spec.name,
                            offset,
                        })
                    })
            })
    }

    pub(super) fn drop_zone(&self, pane: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let bounds = self.library.pane.clone();
        // Keep the drop target behind the cards: their occluding hitboxes own widget input.
        div()
            .size_full()
            .on_drop(cx.listener(|host, card: &CardDrag, window, cx| {
                host.add_from_library(*card, Some(window.mouse_position()), window, cx);
            }))
            .child(pane)
            .on_prepaint(move |frame, _, _| bounds.set(frame))
            .into_any_element()
    }

    fn add_from_library(
        &mut self,
        card: CardDrag,
        drop: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.library_enabled() || card.base != self.flow.revision() {
            return;
        }
        let pane = self.library.pane.get();
        let size = Vec2::new(f32::from(pane.size.width), f32::from(pane.size.height));
        let local = if let Some(point) = drop {
            if !pane.contains(&point) {
                return;
            }
            let p = point - pane.origin;
            let at = Vec2::new(f32::from(p.x), f32::from(p.y));
            if gc_flow::over_minimap(size, at) {
                return;
            }
            at
        } else {
            size * 0.5
        };
        let point = self.state.world(local);
        self.insert_spec(card.base, card.spec, point, None, window, cx);
    }
}
