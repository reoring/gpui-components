//! Opening a group changes the view, not the group's collapse bit or the running graph.

use super::*;
use gpui_kit::component::button::ButtonVariants as _;
use std::collections::HashMap;

struct Level {
    group: NodeId,
    label: SharedString,
    parent: FlowState,
}

#[derive(Default)]
pub(super) struct Navigation {
    levels: Vec<Level>,
}

impl Navigation {
    fn scope(&self) -> Option<NodeId> {
        self.levels.last().map(|level| level.group)
    }

    fn enter(&mut self, group: NodeId, state: &mut FlowState) {
        self.levels.push(Level {
            group,
            label: format!("Group #{}", group.0).into(),
            parent: std::mem::take(state),
        });
    }

    fn restore(&mut self, depth: usize, flow: &Document, state: &mut FlowState) {
        let level = self.levels.drain(depth..).next().expect("ancestor view");
        *state = level.parent;
        // Structural history edits rebuild Flow, even when the selected IDs survive.
        // Rebind the saved selection before the new projection filters hidden owners.
        if let Some(edge) = state.selected_edge() {
            state.press(flow, Press::Edge(edge), Vec2::ZERO);
        } else {
            let ids: smallvec::SmallVec<[NodeId; 4]> = state.selection().iter().copied().collect();
            state.select_nodes(flow, ids);
        }
    }

    // A directly opened group can be several expanded frames below the last scope.
    // Undo can remove a frame, reparent it, or fold an intervening ancestor.
    fn reconcile(&mut self, flow: &Document, state: &mut FlowState) {
        let mut outer = None;
        let mut valid = 0;
        'levels: for level in &self.levels {
            let Some(group) = flow
                .node(level.group)
                .filter(|n| n.shape == NodeShape::Group)
            else {
                break;
            };
            let mut parent = group.parent;
            while parent != outer {
                let Some(frame) = parent.and_then(|id| flow.node(id)) else {
                    break 'levels;
                };
                if frame.collapsed {
                    break 'levels;
                }
                parent = frame.parent;
            }
            outer = Some(group.id);
            valid += 1;
        }
        if valid < self.levels.len() {
            self.restore(valid, flow, state);
        }
    }
}

/// A projection-local index of hidden executable nodes. A compact card reflects its
/// members, never a new execution step. Animation frames reuse the last aggregation.
#[derive(Default)]
pub(super) struct GroupActivity {
    members: Vec<(NodeId, NodeId)>,
    statuses: HashMap<NodeId, NodeStatus>,
    sample: Option<(u64, RunPhase, usize)>,
    empty_scope: bool,
}

impl GroupActivity {
    fn prepare(
        &mut self,
        flow: &Document,
        projection: &gc_flow::Projection<Option<Draft>, ()>,
        scope: Option<NodeId>,
    ) {
        self.members.clear();
        self.statuses.clear();
        self.sample = None;
        self.empty_scope = scope.is_some();
        if std::ptr::eq(projection.view(flow), flow) {
            return;
        }
        for node in flow.nodes() {
            if node.shape == NodeShape::Group {
                continue;
            }
            if let Some(owner) = projection.project_node(node.id) {
                self.empty_scope = false;
                if owner != node.id {
                    self.members.push((owner, node.id));
                }
            }
        }
    }

    pub(super) fn empty_scope(&self) -> bool {
        self.empty_scope
    }

    pub(super) fn status(&self, group: NodeId) -> NodeStatus {
        self.statuses.get(&group).copied().unwrap_or_default()
    }

    pub(super) fn sync(&mut self, serial: u64, run: &dyn gc_flow::ExecutionRun) {
        let sample = (serial, run.phase(), run.events().len());
        if self.members.is_empty() || self.sample == Some(sample) {
            return;
        }
        self.sample = Some(sample);
        self.statuses.clear();
        // Show a breakpoint or active work before reporting the final group outcome.
        let priority = |status| match status {
            NodeStatus::Paused => 8,
            NodeStatus::Running => 7,
            NodeStatus::Retrying => 6,
            NodeStatus::Failed => 5,
            NodeStatus::Cancelled => 4,
            NodeStatus::Queued => 3,
            NodeStatus::Succeeded => 2,
            NodeStatus::Skipped => 1,
            NodeStatus::Idle => 0,
        };
        for &(group, member) in &self.members {
            let status = run.status(member);
            let current = self.statuses.entry(group).or_default();
            if priority(status) > priority(*current) {
                *current = status;
            }
        }
    }
}

impl Example {
    pub(super) fn visible(&self) -> &Document {
        self.projection.view(&self.flow)
    }

    pub(super) fn scope(&self) -> Option<NodeId> {
        self.navigation.scope()
    }

    pub(super) fn local_position(&self, world: Vec2) -> Vec2 {
        match self.scope() {
            Some(group) => world - self.flow.world_position(group).expect("live scope"),
            None => world,
        }
    }

    pub(super) fn root_viewport(&self) -> Viewport {
        let root = self
            .navigation
            .levels
            .first()
            .map_or(&self.state, |level| &level.parent);
        Viewport {
            zoom: root.zoom(),
            translation: root.screen(Vec2::ZERO),
            route: self.route,
        }
    }

    pub(super) fn refresh_projection(&mut self) {
        self.navigation.reconcile(&self.flow, &mut self.state);
        let scope = self.scope();
        self.projection
            .prepare(&self.flow, scope)
            .expect("validated document and live group scope");
        self.state.reconcile(self.projection.view(&self.flow));
        self.activity.prepare(&self.flow, &self.projection, scope);
    }

    pub(super) fn fit(&mut self, window: &Window) {
        let pane = pane_size(window);
        let visible = self.projection.view(&self.flow);
        if visible.nodes().is_empty()
            && let Some(id) = self.scope()
        {
            // In an empty group the first center-drop should still land inside its frame.
            let frame = self.flow.node(id).expect("live scope");
            let center = self.flow.world_position(id).unwrap() + frame.size * 0.5;
            self.state.pan_by(pane * 0.5 - self.state.screen(center));
        } else {
            self.state.fit_view(visible, pane, 40.);
        }
    }

    pub(super) fn open_group(&mut self, group: NodeId, window: &Window) {
        self.navigation.enter(group, &mut self.state);
        self.refresh_projection();
        self.fit(window);
        self.status = "Ready".into();
    }

    fn back_to(&mut self, depth: usize) {
        self.navigation.restore(depth, &self.flow, &mut self.state);
        self.refresh_projection();
        self.status = "Ready".into();
    }

    pub(super) fn back(&mut self) {
        self.back_to(self.navigation.levels.len() - 1);
    }

    pub(super) fn reveal(&mut self, id: NodeId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.flow.node(id) else {
            return;
        };
        let mut parent = node.parent;
        self.dismiss_overlays(window, cx);
        if self.visible().node(id).is_none() {
            // Keep the deepest shared camera. Enter only folded ancestors blocking the
            // destination; revealing a group selects its frame rather than entering it.
            let mut ancestors = Vec::new();
            while let Some(group) = parent {
                ancestors.push(group);
                parent = self.flow.node(group).expect("validated parent").parent;
            }
            ancestors.reverse();
            let mut depth = 0;
            for &group in &ancestors {
                if self
                    .navigation
                    .levels
                    .get(depth)
                    .is_some_and(|l| l.group == group)
                {
                    depth += 1;
                }
            }
            if depth < self.navigation.levels.len() {
                self.back_to(depth);
            }
            for group in ancestors {
                if self.composite(group) {
                    self.open_group(group, window);
                }
            }
        }
        let visible = self.projection.view(&self.flow);
        let node = visible.node(id).expect("revealed all folded ancestors");
        self.state.select_nodes(visible, [id]);
        let center = self.state.position(visible, node) + self.state.size(visible, node) * 0.5;
        self.state
            .pan_by(pane_size(window) * 0.5 - self.state.screen(center));
    }

    pub(super) fn breadcrumbs(&self, cx: &mut Context<Self>) -> Div {
        let mut row = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .gap_1();
        let Some((current, parents)) = self.navigation.levels.split_last() else {
            return row;
        };
        let base = self.visible().revision();
        let jump = |depth: usize, label: SharedString| {
            Button::new(("flow-ancestor", depth))
                .ghost()
                .xsmall()
                .label(label)
                .tooltip("Restore this view")
                .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                    if base == host.visible().revision() {
                        host.dismiss_overlays(window, cx);
                        host.back_to(depth);
                    }
                }))
        };
        row = row.child(jump(0, "Flow".into())).child("/");
        let skip = parents.len().saturating_sub(2);
        if skip > 0 {
            row = row.child("… /");
        }
        for (index, parent) in parents.iter().enumerate().skip(skip) {
            row = row.child(jump(index + 1, parent.label.clone())).child("/");
        }
        row.child(
            div()
                .min_w_0()
                .truncate()
                .text_color(cx.theme().foreground)
                .font_weight(FontWeight::SEMIBOLD)
                .child(current.label.clone()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Change, Document, Draft, FlowState, History, Navigation, Node, NodeId, NodeShape, Vec2,
    };

    fn group(id: u64, parent: Option<u64>) -> Node<Option<Draft>> {
        Node {
            shape: NodeShape::Group,
            collapsed: false,
            id: NodeId(id),
            kind: "Group".into(),
            parent: parent.map(NodeId),
            min_size: Vec2::new(1., 1.),
            position: Vec2::new(10., 15.),
            size: Vec2::new(320., 250.),
            handles: vec![],
            data: None,
        }
    }

    #[test]
    fn undoing_entered_group_creation_restores_the_surviving_parent_camera() {
        let mut flow = Document::try_new(vec![group(1, None)], vec![]).unwrap();
        let mut history = History::new(4);
        let mut nav = Navigation::default();
        let mut state = FlowState::default();
        state.select_nodes(&flow, [NodeId(1)]);
        state.zoom_at(Vec2::ZERO, 0.5);
        nav.enter(NodeId(1), &mut state);
        let mut change = Change::new(flow.revision());
        change.add.nodes.push(group(2, Some(1)));
        history.change(&mut flow, change).unwrap();
        state.pan_by(Vec2::new(80., 60.));
        state.select_nodes(&flow, [NodeId(2)]);
        nav.enter(NodeId(2), &mut state);
        assert!(history.undo(&mut flow));
        nav.reconcile(&flow, &mut state);
        state.reconcile(&flow);
        assert_eq!(nav.scope(), Some(NodeId(1)));
        assert_eq!(state.screen(Vec2::ZERO), Vec2::new(80., 60.));
        assert!(state.selection().is_empty());
        nav.restore(0, &flow, &mut state);
        state.reconcile(&flow);
        assert!(state.selected(NodeId(1)));
        assert_eq!(state.zoom(), 0.5);
    }
}
