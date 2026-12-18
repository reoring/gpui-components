use std::{cell::Cell, collections::VecDeque, rc::Rc};

use super::*;
use catalog::{DraftValue, Operation, Spec};
use gc_flow::NodeCatalog;
use gpui_kit::component::{
    ElementExt as _, Icon, IconName, button::ButtonVariants as _, input::Input, tooltip::Tooltip,
};

/// Includes the gutter between the library and the pane.
pub(super) const WIDTH: f32 = 212.;

const PRESET_LIMIT: usize = 8;

#[derive(Clone, Copy)]
pub(super) enum Card {
    Catalog(&'static Spec),
    Preset(u64),
}

pub(super) struct Preset {
    pub(super) key: u64,
    pub(super) spec: &'static Spec,
    pub(super) name: SharedString,
    hint: SharedString,
    search: String,
    stagger: u8,
}

/// Session-only definitions. Never retain a live editor in the library.
#[derive(Default)]
pub(super) struct Presets {
    pub(super) catalog: NodeCatalog<Option<DraftValue>>,
    rows: VecDeque<Preset>,
}

impl Presets {
    pub(super) fn contains(&self, key: u64) -> bool {
        self.catalog.get(key).is_some()
    }

    pub(super) fn matching<'a>(&'a self, query: &'a str) -> impl Iterator<Item = &'a Preset> {
        self.rows
            .iter()
            .filter(move |row| row.search.contains(query))
    }

    fn save(&mut self, mut node: Node<Option<DraftValue>>) -> Result<(), String> {
        let bytes = storage::payload_bytes(node.data.as_ref());
        if bytes > storage::MAX_BYTES {
            return Err("Preset exceeds 8 MiB".into());
        }
        let spec = storage::card_spec(&node).ok_or("Invalid preset type or payload")?;
        // Never recycle a key: an evicted row can still be in a native drag.
        let key = self
            .rows
            .front()
            .map_or(0, |row| row.key)
            .checked_add(1)
            .ok_or("No free preset identifiers")?;
        let name = format!("{} preset {key}", spec.name);
        let hint: SharedString = match &node.data {
            Some(DraftValue::Text(text) | DraftValue::Choice { choice: text }) => {
                text.chars().take(128).collect::<String>().into()
            }
            Some(DraftValue::Number { number, enabled }) => {
                format!("{number} · {}", if *enabled { "on" } else { "off" }).into()
            }
            // Show small settings without serializing an arbitrarily large configuration.
            Some(DraftValue::Plugin { config, .. }) if !config.is_null() && bytes <= 128 => {
                config.to_string().into()
            }
            Some(DraftValue::Plugin { .. }) | None => description(spec).into(),
        };
        // A placed preset starts open so its saved value can be edited immediately.
        node.collapsed = false;
        self.catalog
            .register(key, node)
            .map_err(|err| format!("Cannot save preset: {err:?}"))?;
        if self.rows.len() == PRESET_LIMIT {
            let oldest = self.rows.pop_back().unwrap();
            self.catalog.remove(oldest.key);
        }
        self.rows.push_front(Preset {
            key,
            spec,
            search: format!("{name} {hint}").to_lowercase(),
            name: name.into(),
            hint,
            stagger: 0,
        });
        Ok(())
    }
}

fn description(spec: &Spec) -> &'static str {
    match spec.operation {
        Operation::Branch => "Route to Yes or No",
        Operation::Signal => "Wait for a signal",
        Operation::Text => "Choose preset text",
        Operation::Number => "Set a number",
        Operation::Length => "Text → Number",
        Operation::Log => "Display text",
        Operation::Meter => "Display a number",
        Operation::Relay => "Forward a value",
        Operation::Plugin(kind) => plugins::registry().get(kind).unwrap().0.description,
    }
}

/// Library and picker both receive a trimmed, lower-case search term.
pub(super) fn matching_specs(query: &str) -> impl Iterator<Item = &'static Spec> {
    catalog::specs().filter(move |spec| {
        query.is_empty()
            || spec.name.to_lowercase().contains(query)
            || (matches!(spec.operation, Operation::Plugin(_))
                && ("extensions".starts_with(query)
                    || description(spec).to_lowercase().contains(query)))
    })
}

pub(super) struct Library {
    search: Entity<InputState>,
    query: String,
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
            query: String::new(),
            visible: catalog::specs().collect(),
            subflows: Vec::new(),
            scroll: ScrollHandle::new(),
            pane: Rc::default(),
        }
    }

    pub(super) fn refresh(&mut self, templates: &subflows::Templates, cx: &App) {
        self.query = self.search.read(cx).value().trim().to_lowercase();
        let query = self.query.as_str();
        self.visible.clear();
        self.visible.extend(matching_specs(query));
        self.subflows.clear();
        self.subflows.extend(
            templates
                .entries()
                .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(query))
                .map(|(index, name)| (index, SharedString::from(name.to_owned()))),
        );
        self.scroll.scroll_to_item(0);
    }
}

/// GPUI retains the initiating row's value even if the document changes under the drag.
#[derive(Clone, Copy)]
struct CardDrag {
    card: Card,
    base: Revision,
    scope: Option<NodeId>,
}

struct DragPreview {
    name: SharedString,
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
                    .w(px(168.))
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
                    .child(div().min_w_0().truncate().child(self.name.clone())),
            )
    }
}

impl Example {
    pub(super) fn save_preset(&mut self, id: NodeId, cx: &App) -> Result<&'static str, String> {
        let card = self
            .flow
            .node(id)
            .filter(|node| node.shape == NodeShape::Card)
            .ok_or("Select a card to save")?;
        self.presets.save(
            card.clone()
                .map_data(|data| data.map(|draft| draft.save(cx))),
        )?;
        self.library.refresh(&self.templates, cx);
        Ok("Saved preset to library")
    }

    pub(super) fn insert_preset(
        &mut self,
        key: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<&'static str, String> {
        let index = self
            .presets
            .rows
            .iter()
            .position(|row| row.key == key)
            .ok_or("Preset no longer available")?;
        let stagger = self.presets.rows[index].stagger;
        let shift = 24. * f32::from(stagger);
        let point = self
            .state
            .world(pane_size(window) * 0.5 + Vec2::new(shift, shift));
        let status = self.insert_card(
            self.flow.revision(),
            Card::Preset(key),
            point,
            None,
            window,
            cx,
        )?;
        self.presets.rows[index].stagger = (stagger + 1) % 5;
        Ok(status)
    }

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
        let mut presets = self.presets.matching(&self.library.query).peekable();
        let has_presets = presets.peek().is_some();
        if has_presets {
            rows = rows.child(heading("Presets"));
            for preset in presets {
                rows = rows.child(self.library_row(preset.spec, Some(preset), enabled, cx));
            }
        }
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
        let sections: [(&str, fn(Operation) -> bool); 4] = [
            ("Sources", |op| {
                matches!(
                    op,
                    Operation::Branch | Operation::Text | Operation::Number | Operation::Signal
                )
            }),
            ("Transform", |op| {
                matches!(op, Operation::Length | Operation::Relay)
            }),
            ("Extensions", |op| matches!(op, Operation::Plugin(_))),
            ("Outputs", |op| {
                matches!(op, Operation::Log | Operation::Meter)
            }),
        ];
        for (title, includes) in sections {
            let mut matches = self
                .library
                .visible
                .iter()
                .copied()
                .filter(|spec| includes(spec.operation))
                .peekable();
            if matches.peek().is_none() {
                continue;
            }
            rows = rows.child(heading(title));
            for spec in matches {
                rows = rows.child(self.library_row(spec, None, enabled, cx));
            }
        }
        if !has_presets && self.library.visible.is_empty() && self.library.subflows.is_empty() {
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
        preset: Option<&Preset>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (card, name, hint) = match preset {
            Some(row) => (Card::Preset(row.key), row.name.clone(), row.hint.clone()),
            None => (
                Card::Catalog(spec),
                spec.name.into(),
                description(spec).into(),
            ),
        };
        let mut title = h_flex()
            .gap_1()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().min_w_0().truncate().child(name.clone()));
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
            card,
            base: self.flow.revision(),
            scope: self.scope(),
        };
        let ring = cx.theme().ring;
        h_flex()
            .id(name.clone())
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
                        .id("hint")
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint.clone())
                        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx)),
                ),
            )
            .child(
                Button::new("add")
                    .ghost()
                    .with_size(px(24.))
                    .icon(IconName::Plus)
                    .accessibility_label(name.clone())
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
                    .on_drag(card, move |_, offset, _, cx| {
                        cx.new(|_| DragPreview {
                            name: name.clone(),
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
        if !self.library_enabled()
            || card.base != self.flow.revision()
            || card.scope != self.scope()
        {
            return;
        }
        if let (Card::Preset(key), None) = (card.card, drop) {
            self.run(Action::InsertPreset(key), window, cx);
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
        self.status = message(self.insert_card(card.base, card.card, point, None, window, cx));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BRANCH, DraftValue, Node, NodeId, NodeShape, PRESET_LIMIT, Presets, Vec2, matching_specs,
        plugins, storage,
    };

    #[test]
    fn extensions_are_discoverable_by_section_name_and_description() {
        for (plugin, spec) in plugins::registry().entries() {
            for term in ["extensions", spec.name, plugin.description] {
                assert!(
                    matching_specs(&term.to_lowercase()).any(|found| found.name == spec.name),
                    "missing {} for {term}",
                    spec.name
                );
            }
        }
    }

    #[test]
    fn a_configured_preset_creates_independent_scoped_instances() {
        let mut card = storage::plugin_cards()
            .find(|node| matches!(&node.data, Some(DraftValue::Plugin { config, .. }) if config.get("factor").is_some()))
            .unwrap();
        let Some(DraftValue::Plugin { config, .. }) = &mut card.data else {
            unreachable!()
        };
        config["factor"] = 0.5.into();
        let mut presets = Presets::default();
        presets.save(card).unwrap();
        let key = presets.matching("0.5").next().unwrap().key;
        let instantiate = |id| {
            presets
                .catalog
                .instantiate(key, NodeId(id), Some(NodeId(10)), Vec2::ZERO)
                .unwrap()
        };
        let mut first = instantiate(11);
        let Some(DraftValue::Plugin { config, .. }) = &mut first.data else {
            panic!("missing plugin settings")
        };
        config["factor"] = 4.0.into();
        let second = instantiate(12);
        assert_eq!(second.parent, Some(NodeId(10)));
        let Some(DraftValue::Plugin { config, .. }) = second.data else {
            panic!("missing plugin settings")
        };
        assert_eq!(config["factor"], 0.5);
    }

    #[test]
    fn filtering_and_eviction_do_not_retarget_a_dragged_preset() {
        let card = |value: &str| Node {
            shape: NodeShape::Card,
            collapsed: false,
            id: NodeId(12),
            kind: BRANCH.name.into(),
            parent: Some(NodeId(11)),
            min_size: BRANCH.min,
            position: Vec2::ZERO,
            size: BRANCH.size,
            handles: BRANCH.ports.to_vec(),
            data: Some(DraftValue::Text(value.into())),
        };
        let mut presets = Presets::default();
        presets.save(card("branch == Release")).unwrap();
        let key = presets.matching("release").next().unwrap().key;
        for _ in 1..PRESET_LIMIT {
            presets.save(card("branch == main")).unwrap();
        }
        assert_eq!(presets.matching("release").next().unwrap().key, key);
        let mut invalid = card("branch == invalid");
        invalid.size = Vec2::ZERO;
        assert!(presets.save(invalid).is_err());
        assert!(presets.contains(key));
        presets.save(card("branch == hotfix")).unwrap();
        assert!(!presets.contains(key));
        assert!(presets.matching("release").next().is_none());
        assert_eq!(presets.matching("branch preset").count(), PRESET_LIMIT);
    }
}
