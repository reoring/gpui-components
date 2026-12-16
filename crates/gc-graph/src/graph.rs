//! Undirected graphs with stable keys and compact edge indices.

use std::collections::VecDeque;

/// A node in a [`Graph`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphNode<K> {
    pub id: K,
    /// Number of distinct neighbours in this graph.
    pub degree: usize,
}

/// Simple undirected graph. Construct it with [`Graph::from_edges`] or [`Graph::build`].
/// Nodes are sorted by key and unique. Every edge `(a, b)` has `a < b < nodes.len()`;
/// edges are sorted and unique. Keep those invariants if mutating the vectors directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph<K> {
    pub nodes: Vec<GraphNode<K>>,
    pub edges: Vec<(usize, usize)>,
}

impl<K> Default for Graph<K> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }
}

impl<K: Clone> From<&Graph<K>> for Graph<K> {
    fn from(graph: &Graph<K>) -> Self {
        graph.clone()
    }
}

impl<K: Ord> Graph<K> {
    /// Build a graph from keys and keyed pairs. Self-loops, duplicate edges (in either
    /// direction) and pairs with missing endpoints are ignored. Isolated nodes are kept.
    pub fn from_edges(
        nodes: impl IntoIterator<Item = K>,
        edges: impl IntoIterator<Item = (K, K)>,
    ) -> Self {
        let ids = sorted_keys(nodes);
        let edges = edges
            .into_iter()
            .filter_map(|(a, b)| {
                let a = ids.binary_search(&a).ok()?;
                let b = ids.binary_search(&b).ok()?;
                (a != b).then_some((a.min(b), a.max(b)))
            })
            .collect();
        Self::from_parts(ids, edges)
    }

    /// Like [`Self::from_edges`], with an outgoing adjacency list per key instead.
    pub fn build(nodes: impl IntoIterator<Item = K>, outgoing: impl Fn(&K) -> Vec<K>) -> Self {
        let ids = sorted_keys(nodes);
        let mut edges = Vec::new();
        for (from, id) in ids.iter().enumerate() {
            for target in outgoing(id) {
                if let Ok(to) = ids.binary_search(&target)
                    && to != from
                {
                    edges.push((from.min(to), from.max(to)));
                }
            }
        }
        Self::from_parts(ids, edges)
    }

    /// The subgraph induced by the nodes within `depth` hops of `center` (depth 0 is `center`
    /// alone). Degrees count only edges inside the subgraph. Empty when `center` is not a node.
    pub fn neighbourhood(&self, center: &K, depth: usize) -> Self
    where
        K: Clone,
    {
        let Some(start) = self.index_of(center) else {
            return Self::default();
        };
        let mut adjacency = vec![Vec::new(); self.nodes.len()];
        for &(a, b) in &self.edges {
            adjacency[a].push(b);
            adjacency[b].push(a);
        }
        let mut hops = vec![usize::MAX; self.nodes.len()];
        hops[start] = 0;
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            if hops[node] == depth {
                continue;
            }
            for &next in &adjacency[node] {
                if hops[next] == usize::MAX {
                    hops[next] = hops[node] + 1;
                    queue.push_back(next);
                }
            }
        }

        // Keeping the original (id-sorted) order keeps the new node list sorted.
        let mut remap = vec![usize::MAX; self.nodes.len()];
        let mut ids = Vec::new();
        for (old, node) in self.nodes.iter().enumerate() {
            if hops[old] != usize::MAX {
                remap[old] = ids.len();
                ids.push(node.id.clone());
            }
        }
        let edges = self
            .edges
            .iter()
            .filter(|&&(a, b)| remap[a] != usize::MAX && remap[b] != usize::MAX)
            .map(|&(a, b)| (remap[a], remap[b]))
            .collect();
        Self::from_parts(ids, edges)
    }

    /// Position of `id` in `nodes`.
    pub fn index_of(&self, id: &K) -> Option<usize> {
        self.nodes.binary_search_by(|node| node.id.cmp(id)).ok()
    }

    /// Nodes sharing an edge with `node`, in ascending order.
    pub fn neighbours(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        self.edges.iter().filter_map(move |&(a, b)| {
            if a == node {
                Some(b)
            } else if b == node {
                Some(a)
            } else {
                None
            }
        })
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn from_parts(ids: Vec<K>, mut edges: Vec<(usize, usize)>) -> Self {
        edges.sort_unstable();
        edges.dedup();
        let mut nodes: Vec<_> = ids
            .into_iter()
            .map(|id| GraphNode { id, degree: 0 })
            .collect();
        for &(a, b) in &edges {
            nodes[a].degree += 1;
            nodes[b].degree += 1;
        }
        Self { nodes, edges }
    }
}

fn sorted_keys<K: Ord>(nodes: impl IntoIterator<Item = K>) -> Vec<K> {
    let mut ids: Vec<_> = nodes.into_iter().collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}
