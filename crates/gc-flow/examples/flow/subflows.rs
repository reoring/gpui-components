use std::collections::VecDeque;

use super::*;
use catalog::DraftValue;
use storage::{MAX_BYTES, Portable, freeze, hydrate, payload_bytes};

const LIMIT: usize = 8;

struct Template {
    name: String,
    graph: Portable,
    root: usize,
    stagger: u8,
}

impl Template {
    fn instantiate(
        &self,
        first: u64,
        state: &FlowState,
        pane: Vec2,
        locked: bool,
    ) -> Result<(Portable, u64), String> {
        if locked && !self.graph.edges.is_empty() {
            return Err("Connections locked".into());
        }
        // Stagger successive copies in pane pixels. Keep the header reachable even
        // when a zoomed group is larger than the pane.
        let centered = (pane - self.graph.nodes[self.root].size * state.zoom()) * 0.5;
        let shift = 24. * f32::from(self.stagger);
        let at = Vec2::new(centered.x.max(8.) + shift, centered.y.max(8.) + shift);
        self.graph
            .clone()
            .remap(first, state.world(at))
            .map_err(|err| format!("Cannot insert subflow: {err:?}"))
    }
}

/// Session snapshots contain values only, never the live editor entities held by undo.
#[derive(Default)]
pub(super) struct Templates {
    items: VecDeque<Template>,
    serial: usize,
}

impl Templates {
    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (usize, &str)> {
        self.items
            .iter()
            .enumerate()
            .map(|(index, item)| (index, item.name.as_str()))
    }

    fn save(&mut self, mut graph: Portable) -> Result<(), String> {
        // A single selected subtree has one detached root, not necessarily first in paint order.
        let root = graph
            .nodes
            .iter()
            .position(|node| node.parent.is_none() && node.shape == NodeShape::Group)
            .ok_or("Select a group to save")?;
        graph.nodes[root].position = Vec2::ZERO;

        // Bound retained allocations without serializing a second copy of the graph.
        let mut bytes = graph.nodes.capacity() * size_of::<Node<Option<DraftValue>>>()
            + graph.edges.capacity() * size_of::<Edge<()>>();
        let mut count = 0;
        for node in &graph.nodes {
            bytes += node.kind.capacity() + node.handles.capacity() * size_of::<Handle>();
            bytes += payload_bytes(node.data.as_ref());
            if node.shape != NodeShape::Group {
                count += 1;
            }
        }
        if count == 0 {
            return Err("Group has no executable nodes".into());
        }
        if bytes > MAX_BYTES {
            return Err("Subflow exceeds 8 MiB".into());
        }

        self.serial += 1;
        let unit = if count == 1 { "node" } else { "nodes" };
        if self.len() == LIMIT {
            self.items.pop_back();
        }
        self.items.push_front(Template {
            name: format!("Subflow {} · {count} {unit}", self.serial),
            graph,
            root,
            stagger: 0,
        });
        Ok(())
    }
}

impl Example {
    pub(super) fn save_group(&mut self, id: NodeId, cx: &App) -> Result<&'static str, String> {
        let fragment = Fragment::from_selection(&self.flow, &HashSet::from([id]))
            .map_err(|err| format!("Cannot save subflow: {err:?}"))?;
        self.templates.save(freeze(fragment, cx))?;
        self.library.refresh(&self.templates, cx);
        Ok("Saved subflow to library")
    }

    pub(super) fn insert_group(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<&'static str, String> {
        let template = self
            .templates
            .items
            .get(index)
            .ok_or("Subflow no longer available")?;
        let (graph, next) =
            template.instantiate(self.next_id, &self.state, pane_size(window), self.locked)?;
        let root = graph.nodes[template.root].id;
        let stagger = (template.stagger + 1) % 5;
        let mut change = Change::new(self.flow.revision());
        change.add = hydrate(graph, window, cx);
        self.change(change, next, [root])?;
        self.templates.items[index].stagger = stagger;
        Ok("Inserted subflow")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BRANCH, Change, Connection, DraftValue, Edge, EdgeId, Endpoint, Flow, FlowState, Fragment,
        HashSet, History, LIMIT, LOG, MAX_BYTES, Node, NodeId, NodeShape, Portable, Role, Route,
        Templates, Vec2, Viewport, catalog, operations, storage,
    };

    fn snapshot() -> Portable {
        let card = |id, spec: &catalog::Spec, data| Node {
            id: NodeId(id),
            kind: spec.name.into(),
            shape: NodeShape::Card,
            parent: None,
            collapsed: false,
            position: Vec2::new(id as f32 * 260., 40.),
            size: spec.size,
            min_size: spec.min,
            handles: spec.ports.to_vec(),
            data,
        };
        let wire = |target, key| Edge {
            id: EdgeId(10 + target),
            connection: Connection {
                source: Endpoint {
                    node: NodeId(1),
                    role: Role::Source,
                    key,
                },
                target: Endpoint {
                    node: NodeId(target),
                    role: Role::Target,
                    key: 0,
                },
            },
            data: (),
        };
        let mut flow = Flow::try_new(
            vec![
                card(1, &BRANCH, Some(DraftValue::Text("true".into()))),
                card(2, &LOG, None),
                card(3, &LOG, None),
            ],
            vec![wire(2, 1), wire(3, 0)],
        )
        .unwrap();
        let mut history = History::new(2);
        for (a, b, group) in [(1, 2, 4), (4, 3, 5)] {
            let pair = HashSet::from([NodeId(a), NodeId(b)]);
            let change = flow.plan_group(&pair, NodeId(group), None).unwrap();
            history.change(&mut flow, change).unwrap();
        }
        Fragment::from_selection(&flow, &HashSet::from([NodeId(4)])).unwrap()
    }

    #[test]
    fn nested_snapshot_reuses_neither_drafts_nor_external_wires() {
        let mut templates = Templates::default();
        templates.save(snapshot()).unwrap();
        let item = &templates.items[0];
        let mut state = FlowState::default();
        state.zoom_at(Vec2::ZERO, 0.5);
        state.pan_by(Vec2::new(-80., 20.));
        let pane = Vec2::new(800., 600.);
        assert_eq!(
            item.instantiate(20, &state, pane, true).unwrap_err(),
            "Connections locked"
        );
        let (mut first, next) = item.instantiate(20, &state, pane, false).unwrap();
        first.nodes[0].data = Some(DraftValue::Text("false".into()));
        let (second, _) = item.instantiate(next, &state, pane, false).unwrap();
        assert_eq!(second.nodes[0].data, Some(DraftValue::Text("true".into())));
        assert_ne!(first.nodes[0].id, second.nodes[0].id);
        assert_ne!(first.edges[0].id, second.edges[0].id);
        let root = &second.nodes[item.root];
        assert_eq!(root.parent, None);
        assert_eq!(state.screen(root.position + root.size * 0.5), pane * 0.5);
        assert_eq!(second.nodes[0].parent, Some(root.id));
        assert_eq!(second.nodes[1].parent, Some(root.id));
        assert_eq!(second.nodes[0].handles, BRANCH.ports);
        assert_eq!(second.edges.len(), 1);
        let wire = second.edges[0].connection;
        assert_eq!(wire.source.node, second.nodes[0].id);
        assert_eq!(wire.source.key, 1);
        assert_eq!(wire.target.node, second.nodes[1].id);
    }

    #[test]
    fn folded_template_in_a_drilled_group_keeps_world_placement_and_child_offsets() {
        let mut source = snapshot();
        let scope = NodeId(4);
        let outer = source.nodes.iter_mut().find(|n| n.id == scope).unwrap();
        outer.collapsed = true;
        let origin = outer.position;
        let mut flow = Flow::try_new(source.nodes.clone(), source.edges.clone()).unwrap();
        let mut templates = Templates::default();
        templates.save(source).unwrap();
        let template = &templates.items[0];
        let (mut graph, _) = template
            .instantiate(20, &FlowState::default(), Vec2::new(800., 600.), false)
            .unwrap();
        let root = graph.nodes[template.root].id;
        let world = graph.nodes[template.root].position;
        let child = graph.nodes[0].id;
        let local = graph.nodes[0].position;
        operations::attach_roots(&mut graph.nodes, scope, |p| p - origin);
        let mut change = Change::new(flow.revision());
        change.add = graph;
        let mut history = History::new(1);
        history.change(&mut flow, change).unwrap();
        assert_eq!(flow.world_position(scope), Some(origin));
        assert_eq!(flow.world_position(root), Some(world));
        assert_eq!(flow.world_position(child), Some(world + local));
        assert!(history.undo(&mut flow));
        assert!(flow.node(root).is_none());
        assert!(history.redo(&mut flow));

        let document = Fragment::from_selection(&flow, &HashSet::from([scope])).unwrap();
        let text = document
            .to_document_json(Viewport {
                zoom: 1.,
                translation: Vec2::ZERO,
                route: Route::default(),
            })
            .unwrap();
        let (restored, _) = Portable::from_document_json(&text).unwrap();
        let restored = Flow::try_new(restored.nodes, restored.edges).unwrap();
        let frame = restored.node(root).unwrap();
        assert_eq!(frame.parent, Some(scope));
        assert!(frame.collapsed && frame.handles.is_empty());
        assert_eq!(restored.world_position(child), Some(world + local));
    }

    #[test]
    fn templates_copy_extension_settings_and_count_nested_configuration_storage() {
        let mut graph = snapshot();
        let mut card = storage::plugin_cards().next().unwrap();
        card.id = NodeId(90);
        card.parent = Some(NodeId(4));
        let settings = card.data.clone();
        graph.nodes.push(card);
        let mut templates = Templates::default();
        templates.save(graph).unwrap();
        let template = &templates.items[0];
        let (mut copy, _) = template
            .instantiate(100, &FlowState::default(), Vec2::new(800., 600.), false)
            .unwrap();
        let parent = copy.nodes[template.root].id;
        let inserted = copy.nodes.last_mut().unwrap();
        assert_eq!(inserted.parent, Some(parent));
        assert_eq!(inserted.data, settings);
        let Some(DraftValue::Plugin { config, .. }) = &mut inserted.data else {
            panic!("missing plugin settings")
        };
        *config = serde_json::json!({"nested": [null]});
        config["nested"][0] = serde_json::Value::String("x".repeat(MAX_BYTES));
        assert_eq!(template.graph.nodes.last().unwrap().data, settings);
        assert_eq!(templates.save(copy).unwrap_err(), "Subflow exceeds 8 MiB");
    }

    #[test]
    fn eviction_keeps_names_stable_and_rejected_saves_keep_the_oldest_entry() {
        let mut templates = Templates::default();
        for _ in 0..LIMIT {
            templates.save(snapshot()).unwrap();
        }
        let names = |templates: &Templates| {
            templates
                .entries()
                .map(|(_, name)| name.to_owned())
                .collect::<Vec<_>>()
        };
        let before = names(&templates);
        let mut large = snapshot();
        large.nodes[0].data = Some(DraftValue::Text("x".repeat(MAX_BYTES)));
        assert_eq!(templates.save(large).unwrap_err(), "Subflow exceeds 8 MiB");
        assert_eq!(names(&templates), before);
        templates.save(snapshot()).unwrap();
        let after = names(&templates);
        assert_eq!(after[1..], before[..LIMIT - 1]);
        assert!(!before.contains(&after[0]));
    }
}
