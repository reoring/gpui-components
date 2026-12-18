use super::*;

impl Example {
    pub(super) fn arrange(&mut self, window: &Window) -> Result<&'static str, String> {
        let Some(request) = self
            .flow
            .auto_layout()
            .map_err(|err| format!("Cannot arrange: {err:?}"))?
        else {
            return Ok("Already arranged");
        };
        self.history
            .apply(&mut self.flow, request, None)
            .map_err(|err| format!("Cannot arrange: {err:?}"))?;
        self.state.reconcile(&self.flow);
        self.state.fit_view(&self.flow, pane_size(window), 40.);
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
        change: Change<Option<Draft>, ()>,
        next: u64,
        selection: impl IntoIterator<Item = NodeId>,
    ) -> Result<(), String> {
        self.history
            .change(&mut self.flow, change)
            .map_err(|err| format!("Change declined: {err:?}"))?;
        self.next_id = next;
        self.state.select_nodes(&self.flow, selection);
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
        let edge = self
            .state
            .selected_edge()
            .and_then(|id| self.flow.edge(id))
            .ok_or("Select a wire")?;
        let at = |ep| {
            self.state
                .world_anchor(&self.flow, ep)
                .expect("validated endpoint")
        };
        let path = self
            .router(Some(edge))
            .route(at(edge.connection.source), at(edge.connection.target));
        self.split(edge.id, path.label)
    }
}
