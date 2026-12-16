//! Interactive, keyed, undirected graphs. Disable the default `ui` feature for the
//! clock-free layout, viewport, pointer handling and serializable scene alone.
//!
//! ```
//! use gc_graph::{Graph, GraphState, Vec2};
//!
//! let network = Graph::from_edges([10, 20, 30], [(10, 20), (20, 30)]);
//! let mut state = GraphState::new(network);
//! state.set_viewport(Vec2::new(320., 240.), Vec2::new(640., 480.));
//! state.advance_steps(usize::MAX);
//! let scene = state.scene(Some(&10), true, |id, node| (*id, node)).unwrap();
//! let at = scene.nodes[1].1.centre;
//! state.mouse_down(at);
//! assert_eq!(state.mouse_up(at), Some(20));
//! ```
//!
//! The GPUI Kit element binds directly to an entity that owns this state. Try the
//! standalone interactive example with `cargo run -p gc-graph --example network`.
#![forbid(unsafe_code)]
#![cfg_attr(
    feature = "ui",
    doc = r#"
```no_run
use gc_graph::{Graph, GraphElement, GraphHost, GraphState, StepBudget};
use gpui_kit::*;

struct Network {
    state: GraphState<u32>,
    budget: StepBudget,
    active: Option<u32>,
}

impl GraphHost for Network {
    type Key = u32;
    fn graph_state(&self) -> &GraphState<u32> { &self.state }
    fn graph_mut(&mut self) -> (&mut GraphState<u32>, &mut StepBudget) {
        (&mut self.state, &mut self.budget)
    }
    fn graph_label(&self, id: &u32) -> SharedString { id.to_string().into() }
    fn graph_active(&self) -> Option<&u32> { self.active.as_ref() }
    fn graph_activate(&mut self, id: u32, _: &mut Window, cx: &mut Context<Self>) {
        self.active = Some(id);
        cx.notify();
    }
}

impl Render for Network {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        GraphElement::new(cx.entity())
    }
}

application().run(|cx| {
    gpui_kit::init(cx);
    gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Network {
        state: GraphState::new(Graph::from_edges([1, 2, 3], [(1, 2), (1, 3)])),
        budget: StepBudget::default(),
        active: None,
    })).expect("open graph");
    cx.activate(true);
});
```
"#
)]

mod graph;
mod layout;
#[cfg(feature = "ui")]
mod ui;
mod view;

pub use gc_diagram_model::Vec2;
pub use graph::{Graph, GraphNode};
pub use layout::ForceLayout;
#[cfg(feature = "ui")]
pub use ui::{GraphElement, GraphHost, GraphStyle, StepBudget};
pub use view::{
    ACTIVE_RING, CLICK_SLOP, DIM_ALPHA, EDGE_WIDTH, FIT_MARGIN, GraphCursor, GraphScene,
    GraphState, HOT_EDGE_WIDTH, LABEL_FONT_SIZE, LABEL_GAP, LABEL_LINE_HEIGHT, LabelTone,
    NodeStyle, NodeTone, STEP_BUDGET_MS, WHEEL_PIXELS_PER_LINE,
};
