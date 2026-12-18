//! Directed, named connections and host-approved edits. All coordinates are logical
//! pixels relative to the pane unless explicitly described as world coordinates.
#![forbid(unsafe_code)]

pub use gc_diagram_model::Vec2;
use serde::{Deserialize, Serialize};

mod catalog;
mod core;
mod plugin;
mod projection;
mod validation;
pub use catalog::NodeCatalog;
pub use plugin::PluginRegistry;
pub use projection::Projection;
mod geometry;
mod history;
mod layout;
mod scene;
mod session;
mod structure;
mod subflow;
mod transfer;
pub use geometry::fit_transform;
pub use history::History;
pub use scene::Scene;
pub use session::RunSession;

#[cfg(feature = "ui")]
mod registry;
pub use core::{Flow, FlowError, FlowState};
#[cfg(feature = "ui")]
pub use registry::{NodeContent, NodeRegistry, NodeRenderer, NodeView};

#[cfg(feature = "ui")]
mod ui;
#[cfg(feature = "ui")]
pub use ui::{FlowHost, flow_element, over_minimap};

/// Optional native surface presentation. Host colors do not affect graph semantics.
#[cfg(feature = "ui")]
#[derive(Clone, Copy)]
pub struct FlowAppearance {
    pub pane: gpui_kit::Hsla,
    pub card: gpui_kit::Hsla,
    pub header: gpui_kit::Hsla,
    pub border: gpui_kit::Hsla,
    pub ink: gpui_kit::Hsla,
    pub accent: gpui_kit::Hsla,
    pub grid: gpui_kit::Hsla,
    /// Pitch of the line grid in world units. None hides the grid.
    pub grid_pitch: Option<f32>,
    pub wire_width: f32,
    pub socket_radius: f32,
    pub wire_midpoints: bool,
    pub title_dot: bool,
    /// Map size and inset from the bottom-right corner, in screen units.
    pub minimap: Option<(Vec2, Vec2)>,
    pub map_ink: gpui_kit::Hsla,
}

/// Title grip height in world units.
pub const HEADER_HEIGHT: f32 = 40.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdgeId(pub u64);

/// A host's transient execution projection. Never persisted in a flow document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeStatus {
    #[default]
    Idle,
    Queued,
    Paused,
    Retrying,
    Running,
    Succeeded,
    Skipped,
    Failed,
    Cancelled,
}

/// One transition at a logical step, not a wall-clock timestamp or animation frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunEvent {
    pub step: usize,
    pub node: NodeId,
    pub status: NodeStatus,
    pub detail: String,
}

/// A bounded, single-line observation. The execution value itself is never truncated.
#[derive(Clone, Debug, PartialEq)]
pub enum Sample {
    Text { text: String, chars: usize },
    Number(f64),
    Inactive,
}

/// An absent sample means nothing has been observed on that port.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodePreview {
    pub inputs: Vec<(u32, Sample)>,
    pub outputs: Vec<(u32, Sample)>,
}

/// Application port. The returned run owns its snapshot and outlives the input borrow.
pub trait ExecutionEngine<N, E, I: ?Sized = ()> {
    fn start(&self, flow: &Flow<N, E>, input: &I) -> Box<dyn ExecutionRun>;
}

/// The host drives computation without blocking, then paces visible value transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunPhase {
    Computing,
    Transferring,
    Paused,
    Finished,
}

/// Interactive controls supported by a debugger-capable run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugCommand {
    Pause,
    Continue,
    Step,
    Breakpoint(NodeId, bool),
    Signal,
}

/// A single run. Hosts drive `advance` at their own cadence, never from the model.
/// Terminal runs keep their log and must report no active transfers.
pub trait ExecutionRun {
    /// Synchronous engines are host-paced unless they expose a compute phase.
    fn phase(&self) -> RunPhase {
        if self.active() {
            RunPhase::Transferring
        } else {
            RunPhase::Finished
        }
    }
    /// Return false for an unsupported command or an invalid transition.
    fn control(&mut self, _: DebugCommand) -> bool {
        false
    }
    /// True only while the runner can accept a local signal.
    fn awaiting_signal(&self) -> bool {
        false
    }
    fn advance(&mut self);
    fn active(&self) -> bool;
    fn stop(&mut self);
    fn status(&self, id: NodeId) -> NodeStatus;
    fn transferring(&self, id: EdgeId) -> bool;
    fn summary(&self) -> &str;
    fn events(&self) -> &[RunEvent];
    /// Typed samples from this run, independent of editable node drafts.
    fn preview(&self, _: NodeId) -> Option<&NodePreview> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Source,
    Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Endpoint {
    pub node: NodeId,
    pub role: Role,
    pub key: u32,
}

/// Application-defined data type. Zero accepts all types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Socket(pub u32);

impl Socket {
    pub fn accepts(self, other: Self) -> bool {
        self.0 == 0 || other.0 == 0 || self == other
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Handle {
    pub socket: Socket,
    /// Restrict this target to one incoming wire. Sources always permit fan-out.
    pub single: bool,
    pub role: Role,
    pub key: u32,
    /// Fraction of the node height, measured from the top.
    pub offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeShape {
    Card,
    Group,
    Reroute,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node<N> {
    pub shape: NodeShape,
    /// Hide a card body or project a group as a composite without losing the expanded frame.
    #[serde(default)]
    pub collapsed: bool,
    pub id: NodeId,
    pub kind: String,
    pub parent: Option<NodeId>,
    pub min_size: Vec2,
    pub position: Vec2,
    pub size: Vec2,
    pub handles: Vec<Handle>,
    pub data: N,
}

impl<N> Node<N> {
    pub fn map_data<T>(self, f: impl FnOnce(N) -> T) -> Node<T> {
        Node {
            shape: self.shape,
            collapsed: self.collapsed,
            id: self.id,
            kind: self.kind,
            parent: self.parent,
            position: self.position,
            size: self.size,
            min_size: self.min_size,
            handles: self.handles,
            data: f(self.data),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub source: Endpoint,
    pub target: Endpoint,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Edge<E> {
    pub id: EdgeId,
    pub connection: Connection,
    pub data: E,
}

/// Values a unary extension can exchange with an execution engine.
#[derive(Clone, Debug, PartialEq)]
pub enum PluginValue {
    Text(std::sync::Arc<String>),
    Number(f64),
}

/// Trusted Rust code, paired with a host-supplied editor when registered.
/// The graph stores configuration and a version, never executable code.
pub struct NodePlugin {
    pub kind: &'static str,
    pub version: u32,
    pub description: &'static str,
    pub input: Socket,
    pub output: Socket,
    pub converter: bool,
    pub defaults: fn() -> serde_json::Value,
    pub validate: fn(&serde_json::Value) -> Result<(), &'static str>,
    pub evaluate: fn(&serde_json::Value, PluginValue) -> Result<PluginValue, &'static str>,
}

/// A document-bound finding. Only cycles and missing inputs are structural;
/// the host supplies semantic checks for its own operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowIssue {
    pub node: NodeId,
    pub port: Option<u32>,
    pub message: String,
}

/// A visible socket on a compact group. Only the leaf endpoint belongs to the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupPort {
    pub proxy: Endpoint,
    pub leaf: Endpoint,
    pub socket: Socket,
}

/// A runnable group and the upstream producers required by its boundary inputs.
#[derive(Clone, Debug)]
pub struct Subflow {
    pub group: NodeId,
    /// Executable descendants, excluding group frames.
    pub members: std::collections::HashSet<NodeId>,
    /// Members plus transitive producers, excluding group frames.
    pub required: std::collections::HashSet<NodeId>,
    /// Edges crossing into the group, in document order.
    pub inputs: Vec<EdgeId>,
    /// Edges crossing out of the group, in document order.
    pub outputs: Vec<EdgeId>,
}

/// Ordered document data. Contains no view or interaction state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fragment<N, E> {
    pub nodes: Vec<Node<N>>,
    pub edges: Vec<Edge<E>>,
}

/// A structural edit. Removals are explicit, not recursive. Positions are relative
/// to the new parent. All references are checked against the resulting document.
pub struct Change<N, E> {
    pub base: Revision,
    pub add: Fragment<N, E>,
    pub remove_nodes: Vec<NodeId>,
    pub remove_edges: Vec<EdgeId>,
    pub reparent: Vec<(NodeId, Option<NodeId>, Vec2)>,
    pub reconnect: Vec<(EdgeId, Connection)>,
}

impl<N, E> Change<N, E> {
    pub fn new(base: Revision) -> Self {
        Self {
            base,
            add: Fragment {
                nodes: Vec::new(),
                edges: Vec::new(),
            },
            remove_nodes: Vec::new(),
            remove_edges: Vec::new(),
            reparent: Vec::new(),
            reconnect: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Viewport {
    pub zoom: f32,
    pub translation: Vec2,
    pub route: Route,
}

/// An edit is valid only for the exact document revision it started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision(u64);

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Final parent-relative positions, one per selected root.
    Move(Vec<(NodeId, Vec2)>),
    Collapse {
        node: NodeId,
        collapsed: bool,
    },
    Resize {
        node: NodeId,
        size: Vec2,
    },
    Delete(Vec<NodeId>),
    Connect(Connection),
    /// An opt-in host proposal, never a legal untyped wire in the document.
    Convert {
        connection: Connection,
        edge: Option<EdgeId>,
    },
    Disconnect(EdgeId),
    Reconnect {
        edge: EdgeId,
        connection: Connection,
    },
    /// A request to the host picker, never applied directly.
    InsertAt {
        position: Vec2,
        wire: Option<Wire>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditRequest {
    pub base: Revision,
    pub edit: Edit,
}

/// The endpoint retained while the pointer moves the other end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wire {
    pub fixed: Endpoint,
    pub edge: Option<EdgeId>,
}

/// A node insertion can create a wire or move an existing end in the same edit.
#[derive(Debug)]
pub enum Attachment<E> {
    New(Edge<E>),
    Reconnect {
        edge: EdgeId,
        connection: Connection,
    },
}

/// Target of a contextual command. A group is targeted by its header or grip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuTarget {
    Pane,
    Node(NodeId),
    Edge(EdgeId),
}

/// The native adapter identifies the press owner, never the destination of a drop.
#[derive(Clone, Copy, Debug)]
pub enum Press {
    Pane,
    Header(NodeId),
    Toggle(NodeId),
    Marquee,
    Resize(NodeId),
    Minimap(MiniMap),
    Handle(Endpoint),
    Edge(EdgeId),
    /// Start a new wire even at an occupied input.
    Fresh(Endpoint),
}

/// Pane-local positions for an in-progress connection, ordered source to target.
#[derive(Clone, Copy, Debug)]
pub struct Preview {
    pub wire: Wire,
    pub start: Vec2,
    pub end: Vec2,
    pub candidate: Option<Endpoint>,
    pub valid: bool,
}

pub const HANDLE_RADIUS: f32 = 6.;

/// Axis-aligned bounds in a single coordinate system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

/// World to local: `world * scale + translation`.
#[derive(Clone, Copy, Debug)]
pub struct MiniMap {
    pub scale: f32,
    pub translation: Vec2,
    pub pane_size: Vec2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    Straight,
    #[default]
    Bezier,
    Step,
    SmoothStep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Line(Vec2),
    Quadratic(Vec2, Vec2),
    Cubic(Vec2, Vec2, Vec2),
}

/// Four rounded bends and five straight runs fit inline. Custom paths can grow.
pub type Segments = smallvec::SmallVec<[Segment; 9]>;

#[derive(Clone, Debug)]
pub struct EdgePath {
    pub start: Vec2,
    /// Control points first, destination last.
    pub segments: Segments,
    pub bounds: Rect,
    pub label: Vec2,
}

pub trait EdgeRouter {
    fn route(&self, source: Vec2, target: Vec2) -> EdgePath;
}
