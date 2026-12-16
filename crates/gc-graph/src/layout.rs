//! Deterministic force-directed layout (Fruchterman–Reingold with temperature cooling).
//!
//! Every pair of nodes repels with `k²/d`, every edge attracts its ends with `d²/k`, and a weak
//! linear gravity pulls everything towards the origin so disconnected components stay in view.
//! A node moves along its net force by at most the current *temperature*, which decays
//! geometrically each step; the simulation is settled once no node moves more than
//! [`EPSILON`] units (at the latest when the temperature falls below it). Positions are abstract
//! units: two linked nodes settle about `k` = 60 units apart.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::{Graph, Vec2};

/// Ideal edge length (`k`).
const REST_LENGTH: f32 = 60.0;
/// Linear pull towards the origin per unit of distance.
const GRAVITY: f32 = 0.05;
/// Temperature of a fresh layout: the largest step a node may take at first.
const INITIAL_TEMPERATURE: f32 = REST_LENGTH;
/// Temperature after [`ForceLayout::reheat`] or a graph change: enough to settle locally without
/// scrambling the existing picture.
const REHEAT_TEMPERATURE: f32 = REST_LENGTH * 0.5;
/// Geometric temperature decay per step.
const COOLING: f32 = 0.97;
/// A step whose largest displacement is below this (in units) counts as settled.
const EPSILON: f32 = 0.01;
/// Pair distances are clamped to this so coincident nodes get a finite push.
const MIN_DISTANCE: f32 = 0.01;
/// Radial spacing of the initial golden-angle spiral.
const SPIRAL_SPACING: f32 = REST_LENGTH * 0.5;
/// The golden angle in radians (`π·(3 − √5)`).
const GOLDEN_ANGLE: f32 = 2.399_963;

/// Positions of a [`Graph`]'s nodes, indexed like `graph.nodes`. Owns the graph so that
/// callers can hand over a new topology without cloning keys or edges during animation.
#[derive(Debug, Clone, PartialEq)]
pub struct ForceLayout<K> {
    graph: Graph<K>,
    positions: Vec<Vec2>,
    pinned: Vec<bool>,
    temperature: f32,
    /// Reused across simulation steps.
    forces: Vec<Vec2>,
}

impl<K: Ord + Hash> ForceLayout<K> {
    /// Lay out a graph on a golden-angle spiral around the origin, ready to be stepped.
    /// Pass an owned graph to avoid copying it, or a reference to retain a separate copy.
    pub fn new(graph: impl Into<Graph<K>>) -> Self {
        let graph = graph.into();
        let count = graph.nodes.len();
        Self {
            graph,
            positions: (0..count).map(spiral).collect(),
            pinned: vec![false; count],
            temperature: INITIAL_TEMPERATURE,
            forces: Vec::new(),
        }
    }

    pub fn graph(&self) -> &Graph<K> {
        &self.graph
    }

    /// Keep surviving nodes' positions and pins. Place new nodes by existing neighbours
    /// (or just outside the current picture if isolated). Returns whether the topology
    /// changed and the layout was reheated.
    pub fn retarget(&mut self, graph: impl Into<Graph<K>>) -> bool {
        let graph = graph.into();
        if graph == self.graph {
            return false;
        }
        let count = graph.nodes.len();
        let mut positions = Vec::with_capacity(count);
        let mut pinned = Vec::with_capacity(count);
        for node in &graph.nodes {
            if let Some(old) = self.graph.index_of(&node.id) {
                positions.push(Some(self.positions[old]));
                pinned.push(self.pinned[old]);
            } else {
                positions.push(None);
                pinned.push(false);
            }
        }

        let (centre, radius) = self.extent();
        for node in 0..count {
            if positions[node].is_some() {
                continue;
            }
            let (sum, count) = graph
                .neighbours(node)
                .filter_map(|n| positions[n])
                .fold((Vec2::ZERO, 0u32), |(sum, count), p| (sum + p, count + 1));
            let angle = unit_angle(key_hash(&graph.nodes[node].id));
            positions[node] = Some(if count > 0 {
                sum * (1.0 / count as f32) + Vec2::polar(angle, REST_LENGTH * 0.5)
            } else {
                centre + Vec2::polar(angle, radius + REST_LENGTH)
            });
        }

        self.graph = graph;
        self.positions = positions.into_iter().map(Option::unwrap).collect();
        self.pinned = pinned;
        self.reheat();
        true
    }

    /// Advance the simulation by one iteration. Returns `true` while the layout is still moving
    /// (some node moved more than [`EPSILON`] units), `false` once it has settled.
    pub fn step(&mut self) -> bool {
        let n = self.positions.len();
        if n == 0 || self.temperature < EPSILON {
            return false;
        }
        let k2 = REST_LENGTH * REST_LENGTH;
        let forces = &mut self.forces;
        forces.clear();
        forces.resize(n, Vec2::ZERO);
        for i in 0..n {
            for j in i + 1..n {
                let mut delta = self.positions[i] - self.positions[j];
                let mut distance = delta.length();
                if distance < MIN_DISTANCE {
                    // Below `MIN_DISTANCE · ε` rescaling `delta` would overflow (subnormal
                    // distances), so such pairs take the hash direction like coincident ones.
                    delta = if distance > MIN_DISTANCE * f32::EPSILON {
                        delta * (MIN_DISTANCE / distance)
                    } else {
                        let pair = key_hash(&self.graph.nodes[i].id)
                            ^ key_hash(&self.graph.nodes[j].id).rotate_left(16);
                        Vec2::polar(unit_angle(pair), MIN_DISTANCE)
                    };
                    distance = MIN_DISTANCE;
                }
                // Direction (delta / d) times magnitude k²/d.
                let push = delta * (k2 / (distance * distance));
                forces[i] += push;
                forces[j] -= push;
            }
        }
        for &(a, b) in &self.graph.edges {
            // Direction (delta / d) times magnitude d²/k.
            let delta = self.positions[a] - self.positions[b];
            let pull = delta * (delta.length() / REST_LENGTH);
            forces[a] -= pull;
            forces[b] += pull;
        }

        let mut max_move: f32 = 0.0;
        for (node, &force) in forces.iter().enumerate() {
            if self.pinned[node] {
                continue;
            }
            let force = force - self.positions[node] * GRAVITY;
            let magnitude = force.length();
            if magnitude > 0.0 && magnitude.is_finite() {
                let distance = magnitude.min(self.temperature);
                self.positions[node] += force * (distance / magnitude);
                max_move = max_move.max(distance);
            }
        }
        self.temperature *= COOLING;
        max_move > EPSILON
    }

    /// Node positions, indexed like the graph's `nodes`.
    pub fn positions(&self) -> &[Vec2] {
        &self.positions
    }

    /// Fix `node` at `at` (e.g. while it is dragged) until [`unpin`](Self::unpin). A pinned node still
    /// pushes and pulls the others. Out-of-range indices and non-finite positions are ignored, so
    /// every position stays finite.
    pub fn pin(&mut self, node: usize, at: Vec2) {
        if !(at.x.is_finite() && at.y.is_finite()) {
            return;
        }
        if let (Some(position), Some(pinned)) =
            (self.positions.get_mut(node), self.pinned.get_mut(node))
        {
            *position = at;
            *pinned = true;
        }
    }

    /// Let `node` move with the simulation again. Out-of-range indices are ignored.
    pub fn unpin(&mut self, node: usize) {
        if let Some(pinned) = self.pinned.get_mut(node) {
            *pinned = false;
        }
    }

    pub fn is_pinned(&self, node: usize) -> bool {
        self.pinned.get(node).copied().unwrap_or(false)
    }

    /// Restart cooling (never lowers the temperature) so the layout re-settles after a drag or a
    /// graph change; follow with `step` calls until it returns `false`.
    pub fn reheat(&mut self) {
        self.temperature = self.temperature.max(REHEAT_TEMPERATURE);
    }

    /// Component-wise minimum and maximum over all positions; both zero when there are no nodes.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        let Some(&first) = self.positions.first() else {
            return (Vec2::ZERO, Vec2::ZERO);
        };
        self.positions.iter().fold((first, first), |(min, max), p| {
            (
                Vec2::new(min.x.min(p.x), min.y.min(p.y)),
                Vec2::new(max.x.max(p.x), max.y.max(p.y)),
            )
        })
    }

    /// Centroid of the current positions and the largest distance from it.
    fn extent(&self) -> (Vec2, f32) {
        if self.positions.is_empty() {
            return (Vec2::ZERO, 0.0);
        }
        let sum = self.positions.iter().fold(Vec2::ZERO, |sum, &p| sum + p);
        let centre = sum * (1.0 / self.positions.len() as f32);
        let radius = self
            .positions
            .iter()
            .map(|&p| (p - centre).length())
            .fold(0.0, f32::max);
        (centre, radius)
    }
}

/// Position of the `index`-th node on the initial golden-angle spiral (even density, no overlaps).
fn spiral(index: usize) -> Vec2 {
    let t = index as f32;
    Vec2::polar(t * GOLDEN_ANGLE, SPIRAL_SPACING * (t + 0.5).sqrt())
}

/// A deterministic angle in `[0, 2π)` derived from a hash.
fn unit_angle(hash: u32) -> f32 {
    (hash as f32 / u32::MAX as f32) * std::f32::consts::TAU
}

/// A fixed seed, independent of the process's randomized hash maps. Needed only when a
/// new node is inserted or a coincident pair needs a tie-breaking direction.
fn key_hash(key: &impl Hash) -> u32 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish() as u32
}
