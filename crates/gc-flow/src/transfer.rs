use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::core::{MAX_ZOOM, MIN_ZOOM, finite};
use crate::{Edge, EdgeId, Flow, FlowError, Fragment, Node, NodeId, Vec2, Viewport};

impl<N: Clone, E: Clone> Fragment<N, E> {
    /// Copy whole subtrees in paint order, retaining only internal connections.
    pub fn from_selection(
        flow: &Flow<N, E>,
        selection: &HashSet<NodeId>,
    ) -> Result<Self, FlowError> {
        if selection.is_empty() {
            return Err(FlowError::InvalidStructure);
        }
        for &id in selection {
            flow.node(id).ok_or(FlowError::MissingNode(id))?;
        }
        let mut included = selection.clone();
        for &id in flow.parents_first() {
            let node = flow.node(id).unwrap();
            if node.parent.is_some_and(|p| included.contains(&p)) {
                included.insert(id);
            }
        }

        let mut nodes = Vec::with_capacity(included.len());
        for node in flow.nodes() {
            if !included.contains(&node.id) {
                continue;
            }
            let mut copy = node.clone();
            if copy.parent.is_some_and(|p| !included.contains(&p)) {
                copy.position = flow.world_position(copy.id).unwrap();
                copy.parent = None;
            }
            nodes.push(copy);
        }
        let edges = flow
            .edges()
            .iter()
            .filter(|edge| {
                included.contains(&edge.connection.source.node)
                    && included.contains(&edge.connection.target.node)
            })
            .cloned()
            .collect();
        Ok(Self { nodes, edges })
    }
}

impl<N, E> Fragment<N, E> {
    fn validated(self) -> Result<Self, FlowError> {
        let (nodes, edges) = Flow::try_new(self.nodes, self.edges)?.into_parts();
        Ok(Self { nodes, edges })
    }

    /// Allocate node IDs, then edge IDs, in document order. The caller reserves
    /// the range starting at `first`; the returned number is the next unused ID.
    pub fn remap(mut self, first: u64, offset: Vec2) -> Result<(Self, u64), FlowError> {
        let first_edge = first
            .checked_add(self.nodes.len() as u64)
            .ok_or(FlowError::InvalidStructure)?;
        let next = first_edge
            .checked_add(self.edges.len() as u64)
            .ok_or(FlowError::InvalidStructure)?;
        for node in &mut self.nodes {
            if node.parent.is_none() {
                node.position += offset;
            }
        }
        // Check descendant world geometry and the original IDs before replacing them.
        let mut graph = self.validated()?;
        let mut ids = HashMap::with_capacity(graph.nodes.len());
        for (node, id) in graph.nodes.iter_mut().zip(first..first_edge) {
            ids.insert(node.id, NodeId(id));
            node.id = NodeId(id);
        }
        for node in &mut graph.nodes {
            node.parent = node.parent.map(|id| ids[&id]);
        }
        for (edge, id) in graph.edges.iter_mut().zip(first_edge..next) {
            edge.id = EdgeId(id);
            let c = &mut edge.connection;
            c.source.node = ids[&c.source.node];
            c.target.node = ids[&c.target.node];
        }
        Ok((graph, next))
    }
}

const VERSION: u32 = 1;
const CLIPBOARD: &str = "gc-flow-clipboard";
const DOCUMENT: &str = "gc-flow-document";

// Borrow the graph for encoding and take ownership directly on decode.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Clipboard<'a, G> {
    format: &'a str,
    version: u32,
    graph: G,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<'a, G> {
    format: &'a str,
    version: u32,
    graph: G,
    viewport: Viewport,
}

fn check_viewport(viewport: Viewport) -> Result<(), String> {
    if !(MIN_ZOOM..=MAX_ZOOM).contains(&viewport.zoom) || !finite(viewport.translation) {
        return Err("invalid flow viewport".into());
    }
    Ok(())
}

fn graph_error(error: FlowError) -> String {
    format!("invalid flow graph: {error:?}")
}

impl<N, E> Fragment<N, E> {
    fn check_clipboard(&self) -> Result<(), String> {
        if self.nodes.is_empty() {
            return Err("empty flow clipboard".into());
        }
        Ok(())
    }

    /// Decode and validate a nonempty clipboard graph. Application payload
    /// validation remains the host's responsibility.
    pub fn from_clipboard_json<'a>(text: &'a str) -> Result<Self, String>
    where
        N: Deserialize<'a>,
        E: Deserialize<'a>,
    {
        let clip: Clipboard<'_, Self> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if clip.format != CLIPBOARD || clip.version != VERSION {
            return Err("unsupported flow clipboard format or version".into());
        }
        clip.graph.check_clipboard()?;
        clip.graph.validated().map_err(graph_error)
    }

    /// Decode a complete document, including its view but no interaction state.
    pub fn from_document_json<'a>(text: &'a str) -> Result<(Self, Viewport), String>
    where
        N: Deserialize<'a>,
        E: Deserialize<'a>,
    {
        let doc: Document<'_, Self> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if doc.format != DOCUMENT || doc.version != VERSION {
            return Err("unsupported flow document format or version".into());
        }
        check_viewport(doc.viewport)?;
        Ok((doc.graph.validated().map_err(graph_error)?, doc.viewport))
    }
}

impl<N: Serialize, E: Serialize> Fragment<N, E> {
    // The core validator owns its inputs. Project only structural fields here;
    // neither application payloads nor kind strings need to be copied.
    fn check_graph(&self) -> Result<(), String> {
        let nodes = self
            .nodes
            .iter()
            .map(|n| Node {
                shape: n.shape,
                collapsed: n.collapsed,
                id: n.id,
                kind: String::new(),
                parent: n.parent,
                min_size: n.min_size,
                position: n.position,
                size: n.size,
                handles: n.handles.clone(),
                data: (),
            })
            .collect();
        let edges = self
            .edges
            .iter()
            .map(|e| Edge {
                id: e.id,
                connection: e.connection,
                data: (),
            })
            .collect();
        Flow::try_new(nodes, edges).map_err(graph_error)?;
        Ok(())
    }

    pub fn to_clipboard_json(&self) -> Result<String, String> {
        self.check_clipboard()?;
        self.check_graph()?;
        serde_json::to_string(&Clipboard {
            format: CLIPBOARD,
            version: VERSION,
            graph: self,
        })
        .map_err(|e| e.to_string())
    }

    pub fn to_document_json(&self, viewport: Viewport) -> Result<String, String> {
        check_viewport(viewport)?;
        self.check_graph()?;
        serde_json::to_string(&Document {
            format: DOCUMENT,
            version: VERSION,
            graph: self,
            viewport,
        })
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Connection, Endpoint, Handle, NodeShape, Role, Route, Socket};
    use serde_json::{Value, json};

    type Graph = Fragment<String, u64>;
    const VIEW: Viewport = Viewport {
        zoom: 0.5,
        translation: Vec2::new(-40., 13.),
        route: Route::SmoothStep,
    };

    fn card(id: u64, parent: Option<u64>) -> Node<String> {
        Node {
            id: NodeId(id),
            shape: NodeShape::Card,
            collapsed: false,
            kind: "Text".into(),
            parent: parent.map(NodeId),
            position: Vec2::new(id as f32, 1.),
            min_size: Vec2::new(40., 30.),
            size: Vec2::new(120., 60.),
            handles: [Role::Source, Role::Target]
                .map(|role| Handle {
                    role,
                    socket: Socket(7),
                    key: 9,
                    offset: 0.25,
                    single: role == Role::Target,
                })
                .into(),
            data: format!("draft {id}"),
        }
    }

    fn wire(id: u64, from: u64, to: u64) -> Edge<u64> {
        let endpoint = |node, role| Endpoint {
            node: NodeId(node),
            role,
            key: 9,
        };
        Edge {
            id: EdgeId(id),
            connection: Connection {
                source: endpoint(from, Role::Source),
                target: endpoint(to, Role::Target),
            },
            data: id * 10,
        }
    }

    fn selection() -> Graph {
        let group = Node {
            shape: NodeShape::Group,
            kind: "Group".into(),
            handles: vec![],
            ..card(2, Some(1))
        };
        // Children paint before parents. Node 3 is implicit; node 5 is also selected.
        let nodes = vec![
            card(5, Some(3)),
            card(4, None),
            card(3, Some(2)),
            group,
            card(1, None),
        ];
        let edges = vec![wire(7, 1, 3), wire(8, 3, 4), wire(9, 4, 1), wire(10, 4, 5)];
        let flow = Flow::try_new(nodes, edges).unwrap();
        Graph::from_selection(&flow, &HashSet::from([NodeId(2), NodeId(4), NodeId(5)])).unwrap()
    }

    #[test]
    fn copy_detaches_only_roots_and_drops_wires_crossing_either_boundary() {
        let graph = selection();
        let nodes: Vec<_> = graph
            .nodes
            .iter()
            .map(|n| (n.id.0, n.parent, n.position))
            .collect();
        assert_eq!(
            nodes,
            [
                (5, Some(NodeId(3)), Vec2::new(5., 1.)),
                (4, None, Vec2::new(4., 1.)),
                (3, Some(NodeId(2)), Vec2::new(3., 1.)),
                (2, None, Vec2::new(3., 2.)),
            ]
        );
        assert_eq!(
            graph.edges.iter().map(|e| e.id.0).collect::<Vec<_>>(),
            [8, 10]
        );
    }

    #[test]
    fn remap_preserves_local_offsets_and_forward_references() {
        let (graph, next) = selection().remap(40, Vec2::new(10., -2.)).unwrap();
        assert_eq!(next, 46);
        assert_eq!(graph.nodes[0].parent, Some(NodeId(42)));
        assert_eq!(graph.nodes[2].parent, Some(NodeId(43)));
        assert_eq!(graph.nodes[0].position, Vec2::new(5., 1.));
        assert_eq!(graph.nodes[1].position, Vec2::new(14., -1.));
        assert_eq!(graph.nodes[3].position, Vec2::new(13., 0.));
        assert_eq!(graph.edges[0].id, EdgeId(44));
        assert_eq!(graph.edges[1].id, EdgeId(45));
        assert_eq!(graph.edges[0].connection, wire(8, 42, 41).connection);
        assert_eq!(graph.edges[1].connection, wire(10, 41, 40).connection);
        assert_eq!(graph.edges[1].data, 100);
        let flow = Flow::try_new(graph.nodes, graph.edges).unwrap();
        assert_eq!(flow.world_position(NodeId(40)), Some(Vec2::new(21., 2.)));
    }

    #[test]
    fn remap_checks_next_id_and_descendant_world_overflow() {
        assert_eq!(
            selection().remap(u64::MAX - 6, Vec2::ZERO).unwrap().1,
            u64::MAX
        );
        for first in [u64::MAX - 5, u64::MAX] {
            assert_eq!(
                selection().remap(first, Vec2::ZERO).unwrap_err(),
                FlowError::InvalidStructure
            );
        }
        let mut graph = selection();
        graph.nodes[0].position.x = f32::MAX;
        assert_eq!(
            graph.remap(1, Vec2::new(f32::MAX, 0.)).unwrap_err(),
            FlowError::InvalidGeometry(NodeId(5))
        );
    }

    #[test]
    fn document_and_clipboard_round_trip_but_are_not_interchangeable() {
        let graph = selection();
        let clip = graph.to_clipboard_json().unwrap();
        let file = graph.to_document_json(VIEW).unwrap();
        let pasted = Graph::from_clipboard_json(&clip).unwrap();
        let (loaded, view) = Graph::from_document_json(&file).unwrap();
        assert_eq!(json!(pasted), json!(graph));
        assert_eq!(json!(loaded), json!(graph));
        assert_eq!(json!(view), json!(VIEW));
        assert!(Graph::from_clipboard_json(&file).is_err());
        assert!(Graph::from_document_json(&clip).is_err());
    }

    #[test]
    fn version_one_without_fold_state_opens_expanded_and_copies_folded_cards() {
        let mut graph = selection();
        let mut file: Value = serde_json::from_str(&graph.to_document_json(VIEW).unwrap()).unwrap();
        for node in file["graph"]["nodes"].as_array_mut().unwrap() {
            node.as_object_mut().unwrap().remove("collapsed");
        }
        let (legacy, _) = Graph::from_document_json(&file.to_string()).unwrap();
        assert!(legacy.nodes.iter().all(|node| !node.collapsed));
        graph.nodes[0].collapsed = true;
        let clip = graph.to_clipboard_json().unwrap();
        let (copy, _) = Graph::from_clipboard_json(&clip)
            .unwrap()
            .remap(60, Vec2::ZERO)
            .unwrap();
        assert!(copy.nodes[0].collapsed);
        assert_eq!(copy.nodes[0].size, graph.nodes[0].size);
        assert_eq!(copy.nodes[0].data, graph.nodes[0].data);
    }

    #[test]
    fn rejects_invalid_graphs_versions_and_views_in_both_directions() {
        let mut graph = selection();
        let mut clip: Value = serde_json::from_str(&graph.to_clipboard_json().unwrap()).unwrap();
        let mut file: Value = serde_json::from_str(&graph.to_document_json(VIEW).unwrap()).unwrap();
        assert!(Graph::from_clipboard_json("{").is_err());
        clip["version"] = json!(2);
        assert!(Graph::from_clipboard_json(&clip.to_string()).is_err());
        clip["version"] = json!(1);
        clip["graph"]["nodes"][0]["parent"] = json!(5);
        assert!(Graph::from_clipboard_json(&clip.to_string()).is_err());
        file["format"] = json!("other");
        assert!(Graph::from_document_json(&file.to_string()).is_err());
        file["format"] = json!(DOCUMENT);
        for zoom in [0.49, 2.01] {
            file["viewport"]["zoom"] = json!(zoom);
            assert!(Graph::from_document_json(&file.to_string()).is_err());
        }
        file["viewport"]["zoom"] = json!(2.);
        assert!(Graph::from_document_json(&file.to_string()).is_ok());
        file["graph"]["edges"][0]["connection"]["source"]["node"] = json!(99);
        assert!(Graph::from_document_json(&file.to_string()).is_err());
        let invalid = Viewport {
            translation: Vec2::new(f32::INFINITY, 0.),
            ..VIEW
        };
        assert!(graph.to_document_json(invalid).is_err());
        graph.nodes[0].position.x = f32::NAN;
        assert!(graph.to_clipboard_json().is_err());
        assert!(graph.to_document_json(VIEW).is_err());
    }

    #[test]
    fn empty_graph_is_valid_only_as_a_file() {
        let empty = Graph {
            nodes: vec![],
            edges: vec![],
        };
        let file = empty.to_document_json(VIEW).unwrap();
        assert!(Graph::from_document_json(&file).unwrap().0.nodes.is_empty());
        assert!(empty.to_clipboard_json().is_err());
        let clip = json!({"format": CLIPBOARD, "version": 1, "graph": empty});
        assert!(Graph::from_clipboard_json(&clip.to_string()).is_err());
    }
}
