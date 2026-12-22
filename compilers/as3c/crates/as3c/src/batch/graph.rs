//! `PlugDependencyGraph` on ASC's `macromedia.asc.util.graph` classes, as legacy 5.5's batch
//! compiler uses them to order plugs.

use std::collections::{HashMap, HashSet};

/// An edge weight. ASC compares weights by identity: the names that come from
/// `resolveDependenciesForNode` are interned strings (equal content, same object); the others
/// are fresh strings that never compare equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Interned(String),
    Fresh(u64),
}

#[derive(Debug, Default)]
struct Vertex {
    plug: usize,
    /// (tail vertex, weight): `incidentEdges` is a HashSet of edges equal by head, tail and weight.
    incident: HashSet<(usize, Weight)>,
    /// `successors` is a List: duplicates kept, in edge order.
    successors: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct PlugGraph {
    vertices: Vec<Vertex>,
    by_plug: HashMap<usize, usize>,
}

impl PlugGraph {
    /// `addVertexForPlug` (idempotent; the vertex id is the creation order).
    pub fn add_vertex(&mut self, plug: usize) -> usize {
        if let Some(&v) = self.by_plug.get(&plug) {
            return v;
        }
        let v = self.vertices.len();
        self.vertices.push(Vertex { plug, ..Default::default() });
        self.by_plug.insert(plug, v);
        v
    }

    /// `addDependency(dep, def, name)`: an edge def → dep (def must come first).
    pub fn add_dependency(&mut self, dep: usize, def: usize, w: Weight) {
        let dv = self.add_vertex(dep);
        let fv = self.add_vertex(def);
        // Edge(tail = fv, head = dv): tail.addSuccessor(head) (list), head.addIncidentEdge(e) (set).
        self.vertices[fv].successors.push(dv);
        self.vertices[dv].incident.insert((fv, w));
    }

    /// `Algorithms.topologicalSort` (Kahn, FIFO): the plugs in visiting order. Vertices on a
    /// cycle (or after one) are not visited.
    pub fn topological_sort(&self) -> Vec<usize> {
        let mut in_degree: Vec<usize> = self.vertices.iter().map(|v| v.incident.len()).collect();
        let mut queue: std::collections::VecDeque<usize> = (0..self.vertices.len()).filter(|&i| in_degree[i] == 0).collect();
        let mut out = Vec::with_capacity(self.vertices.len());
        while let Some(v) = queue.pop_front() {
            out.push(self.vertices[v].plug);
            for &h in &self.vertices[v].successors {
                // ASC decrements without a floor; a duplicate successor entry can take the count
                // below zero, and only an exact zero queues the vertex.
                in_degree[h] = in_degree[h].wrapping_sub(1);
                if in_degree[h] == 0 {
                    queue.push_back(h);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kahn_fifo_by_creation_order() {
        let mut g = PlugGraph::default();
        for p in 0..4 {
            g.add_vertex(p);
        }
        // 0 extends 2, 1 extends 2, 2 extends 3.
        g.add_dependency(0, 2, Weight::Interned("C".into()));
        g.add_dependency(1, 2, Weight::Interned("C".into()));
        g.add_dependency(2, 3, Weight::Interned("D".into()));
        assert_eq!(g.topological_sort(), vec![3, 2, 0, 1]);
    }

    #[test]
    fn cycle_is_not_visited() {
        let mut g = PlugGraph::default();
        g.add_dependency(0, 1, Weight::Fresh(0));
        g.add_dependency(1, 0, Weight::Fresh(1));
        g.add_vertex(2);
        assert_eq!(g.topological_sort(), vec![2]);
    }
}
