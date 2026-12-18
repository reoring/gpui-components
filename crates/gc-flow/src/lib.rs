//! Directed, named connections and host-approved edits. All coordinates are logical
//! pixels relative to the pane unless explicitly described as world coordinates.
#![forbid(unsafe_code)]

pub use gc_diagram_model::Vec2;

mod core;
pub use core::{Flow, FlowError, FlowState};

#[cfg(feature = "ui")]
mod ui;
#[cfg(feature = "ui")]
pub use ui::{FlowHost, HEADER_HEIGHT, flow_element};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EdgeId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Source,
    Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Endpoint {
    pub node: NodeId,
    pub role: Role,
    pub key: u32,
}

/// The proof uses right-hand outputs and left-hand inputs.
#[derive(Clone, Copy, Debug)]
pub struct Handle {
    pub role: Role,
    pub key: u32,
    /// Fraction of the node height, measured from the top.
    pub offset: f32,
}

#[derive(Debug)]
pub struct Node<N> {
    pub id: NodeId,
    pub position: Vec2,
    pub size: Vec2,
    pub handles: Vec<Handle>,
    pub data: N,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connection {
    pub source: Endpoint,
    pub target: Endpoint,
}

#[derive(Debug)]
pub struct Edge<E> {
    pub id: EdgeId,
    pub connection: Connection,
    pub data: E,
}

/// An edit is valid only for the exact document revision it started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision(u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Move { node: NodeId, position: Vec2 },
    Connect(Connection),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditRequest {
    pub base: Revision,
    pub edit: Edit,
}

/// The native adapter identifies the press owner, never the destination of a drop.
#[derive(Clone, Copy, Debug)]
pub enum Press {
    Pane,
    Header(NodeId),
    Handle(Endpoint),
}

/// Pane-local positions for an in-progress connection, ordered source to target.
#[derive(Clone, Copy, Debug)]
pub struct Preview {
    pub start: Vec2,
    pub end: Vec2,
    pub candidate: Option<Endpoint>,
    pub valid: bool,
}

pub const HANDLE_RADIUS: f32 = 6.;
