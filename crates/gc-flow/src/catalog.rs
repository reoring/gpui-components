use crate::core::finite;
use crate::{Attachment, Flow, FlowError, History, Node, NodeId, NodeShape, Revision, Vec2};

/// Owned card definitions in registration order, independent of any document.
///
/// A key identifies a preset, not a node ID or a kind. Several presets may share
/// a kind. The host supplies the renderer and evaluator for that kind separately.
/// Store portable data here: instances copy the payload using `D::clone`.
pub struct NodeCatalog<D> {
    entries: Vec<(u64, Node<D>)>,
}

impl<D> Default for NodeCatalog<D> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<D> NodeCatalog<D> {
    /// Register a named card without replacing an existing key. A duplicate key,
    /// blank kind or non-card returns [`FlowError::InvalidStructure`]. Geometry
    /// and handles follow [`Flow::try_new`]. A captured card's parent need not
    /// exist in the catalog; the caller supplies a new parent for each instance.
    pub fn register(&mut self, key: u64, mut prototype: Node<D>) -> Result<(), FlowError> {
        if prototype.shape != NodeShape::Card
            || prototype.kind.trim().is_empty()
            || self.get(key).is_some()
        {
            return Err(FlowError::InvalidStructure);
        }
        if prototype.parent == Some(prototype.id) {
            return Err(FlowError::ParentCycle(prototype.id));
        }

        // Move the detached card through the document validator without cloning
        // its kind, handles or payload. Keep the original for get/remove.
        let parent = prototype.parent.take();
        let (mut nodes, _) = Flow::<D, ()>::try_new(vec![prototype], Vec::new())?.into_parts();
        let mut prototype = nodes.pop().unwrap();
        prototype.parent = parent;
        self.entries.push((key, prototype));
        Ok(())
    }

    /// Borrow the original definition, including its captured placement.
    pub fn get(&self, key: u64) -> Option<&Node<D>> {
        self.entries()
            .find_map(|(k, node)| (k == key).then_some(node))
    }

    /// Unregister a definition without affecting existing nodes or their history.
    pub fn remove(&mut self, key: u64) -> Option<Node<D>> {
        let index = self.entries.iter().position(|(k, _)| *k == key)?;
        Some(self.entries.remove(index).1)
    }

    /// Borrow definitions in registration order.
    pub fn entries(&self) -> impl Iterator<Item = (u64, &Node<D>)> {
        self.entries.iter().map(|(key, node)| (*key, node))
    }
}

impl<D: Clone> NodeCatalog<D> {
    /// Copy a definition with a new identity and parent-relative top left.
    /// An unknown key returns [`FlowError::InvalidStructure`]. The destination
    /// flow checks ID availability, parent existence and world coordinates on
    /// insertion. Use [`Node::map_data`] to turn portable data into host state.
    pub fn instantiate(
        &self,
        key: u64,
        id: NodeId,
        parent: Option<NodeId>,
        position: Vec2,
    ) -> Result<Node<D>, FlowError> {
        let prototype = self.get(key).ok_or(FlowError::InvalidStructure)?;
        if parent == Some(id) {
            return Err(FlowError::ParentCycle(id));
        }
        if !finite(position + prototype.size) {
            return Err(FlowError::InvalidGeometry(id));
        }
        Ok(Node {
            id,
            parent,
            position,
            ..prototype.clone()
        })
    }

    /// Insert an instance and optional new or redirected wire as one undo step.
    /// Pass the revision from the original request, not a refreshed revision.
    /// A stale request is rejected before cloning the definition. The attachment
    /// must reference `id` and is validated by [`History::insert`].
    pub fn insert<E: Clone>(
        &self,
        history: &mut History<D, E>,
        flow: &mut Flow<D, E>,
        base: Revision,
        key: u64,
        id: NodeId,
        parent: Option<NodeId>,
        position: Vec2,
        attachment: Option<Attachment<E>>,
    ) -> Result<(), FlowError> {
        if base != flow.revision() {
            return Err(FlowError::StaleRevision);
        }
        let node = self.instantiate(key, id, parent, position)?;
        history.insert(flow, base, node, attachment)
    }
}
