use std::collections::HashMap;

use gpui_kit::{AnyElement, Context, SharedString, Window, div, prelude::*};

use crate::{FlowHost, Node, Vec2};

/// A renderer owns the native body; the surface owns the header and drag targets.
pub struct NodeContent {
    pub title: SharedString,
    pub body: AnyElement,
}

/// Borrowed inputs for one frame. `frame` includes the header and any resize preview.
pub struct NodeView<'a, N> {
    pub node: &'a Node<N>,
    pub zoom: f32,
    pub frame: Vec2,
}

pub type NodeRenderer<H> =
    fn(&H, NodeView<'_, <H as FlowHost>::N>, &mut Window, &mut Context<H>) -> NodeContent;

/// Per-host registration. Renderers read their persistent editor entities from the host.
pub struct NodeRegistry<H: FlowHost> {
    renderers: HashMap<String, NodeRenderer<H>>,
}

impl<H: FlowHost> Default for NodeRegistry<H> {
    fn default() -> Self {
        Self {
            renderers: HashMap::new(),
        }
    }
}

impl<H: FlowHost> NodeRegistry<H> {
    /// Returns the previous renderer if this replaces a registration.
    pub fn register(
        &mut self,
        kind: impl Into<String>,
        renderer: NodeRenderer<H>,
    ) -> Option<NodeRenderer<H>> {
        self.renderers.insert(kind.into(), renderer)
    }

    pub(crate) fn render(
        &self,
        host: &H,
        node: &Node<H::N>,
        zoom: f32,
        frame: Vec2,
        window: &mut Window,
        cx: &mut Context<H>,
    ) -> NodeContent {
        match self.renderers.get(&node.kind) {
            Some(render) => render(host, NodeView { node, zoom, frame }, window, cx),
            None => NodeContent {
                title: "Unknown node".into(),
                body: div()
                    .p_2()
                    .text_sm()
                    .child(format!("No renderer for {}", node.kind))
                    .into_any_element(),
            },
        }
    }
}
