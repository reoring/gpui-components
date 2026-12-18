use super::*;

/// Detached additions are in world space. Children and relays with a shared
/// parent already have local coordinates, even when they precede their parent.
pub(super) fn attach_roots<N>(
    nodes: &mut [Node<N>],
    scope: NodeId,
    local_position: impl Fn(Vec2) -> Vec2,
) {
    for node in nodes.iter_mut().filter(|n| n.parent.is_none()) {
        node.position = local_position(node.position);
        node.parent = Some(scope);
    }
}

impl Example {
    pub(super) fn arrange(&mut self, window: &Window) -> Result<&'static str, String> {
        let scope = self.scope();
        let origin = scope.map_or(Vec2::ZERO, |group| {
            self.flow.world_position(group).expect("live scope") + Document::GROUP_INSET
        });
        let Some(request) = self
            .visible()
            .auto_layout_at(origin)
            .map_err(|err| format!("Cannot arrange: {err:?}"))?
        else {
            return Ok("Already arranged");
        };
        let mut request = self
            .projection
            .translate(&self.flow, request)
            .map_err(|err| format!("Cannot arrange: {err:?}"))?;
        if scope.is_some()
            && let Edit::Move(moves) = &mut request.edit
        {
            // A world-space difference can round away in the group's local coordinates.
            moves.retain(|&(id, at)| self.flow.node(id).unwrap().position != at);
            if moves.is_empty() {
                return Ok("Already arranged");
            }
        }
        self.history
            .apply(&mut self.flow, request, None)
            .map_err(|err| format!("Cannot arrange: {err:?}"))?;
        self.reconcile_edit();
        self.fit(window);
        Ok("Arranged left to right")
    }

    pub(super) fn selected_group(&self) -> Option<NodeId> {
        let selection = self.state.selection();
        if selection.len() != 1 {
            return None;
        }
        let &id = selection.iter().next()?;
        (self.flow.node(id)?.shape == NodeShape::Group).then_some(id)
    }

    pub(super) fn change(
        &mut self,
        mut change: Change<Option<Draft>, ()>,
        next: u64,
        selection: impl IntoIterator<Item = NodeId>,
    ) -> Result<(), String> {
        if let Some(scope) = self.scope() {
            attach_roots(&mut change.add.nodes, scope, |world| {
                self.local_position(world)
            });
        }
        self.history
            .change(&mut self.flow, change)
            .map_err(|err| format!("Change declined: {err:?}"))?;
        self.next_id = next;
        self.reconcile_edit();
        self.state
            .select_nodes(self.projection.view(&self.flow), selection);
        Ok(())
    }

    pub(super) fn group(&mut self) -> Result<&'static str, String> {
        let id = NodeId(self.next_id);
        let plan = self
            .flow
            .plan_group(self.state.selection(), id, None)
            .map_err(|_| "Select two or more nodes with the same parent")?;
        self.change(
            plan,
            self.next_id.checked_add(1).ok_or("No free identifiers")?,
            [id],
        )?;
        Ok("Grouped")
    }

    pub(super) fn ungroup(&mut self) -> Result<&'static str, String> {
        let id = self.selected_group().ok_or("Select one group")?;
        let plan = self
            .flow
            .plan_ungroup(id)
            .map_err(|err| format!("Cannot ungroup: {err:?}"))?;
        let children: Vec<_> = plan.reparent.iter().map(|&(id, _, _)| id).collect();
        self.change(plan, self.next_id, children)?;
        Ok("Ungrouped")
    }

    pub(super) fn split(&mut self, edge: EdgeId, point: Vec2) -> Result<&'static str, String> {
        if self.locked {
            return Err("Connections locked".into());
        }
        // Only visible wires may be split, but their real endpoints belong to the document.
        self.visible().edge(edge).ok_or("Select a wire")?;
        let id = NodeId(self.next_id);
        let next = self.next_id.checked_add(2).ok_or("No free identifiers")?;
        let plan = self
            .flow
            .plan_reroute(edge, point, id, None, EdgeId(self.next_id + 1), ())
            .map_err(|err| format!("Cannot reroute: {err:?}"))?;
        self.change(plan, next, [id])?;
        Ok("Reroute added")
    }

    pub(super) fn split_selected(&mut self) -> Result<&'static str, String> {
        let view = self.visible();
        let edge = self
            .state
            .selected_edge()
            .and_then(|id| view.edge(id))
            .ok_or("Select a wire")?;
        let at = |ep| {
            self.state
                .world_anchor(view, ep)
                .expect("validated endpoint")
        };
        let path = self
            .router(Some(edge))
            .route(at(edge.connection.source), at(edge.connection.target));
        self.split(edge.id, path.label)
    }
}
