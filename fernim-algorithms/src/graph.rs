//! [`Edges`]: ways to go through vertices that are joined by edges.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Vertices joined by edges, which may cost something, as those of a
/// [`Network`](struct@fernim_core::item::Network).
///
/// ```
/// use fernim_algorithms::Edges;
/// use fernim_core::prelude::*;
///
/// let edges = [(0, 1), (1, 2), (2, 3), (0, 3)];
/// let graph = Edges::new(4, edges);
/// let mut sc = Scene::new(SceneConfig::default());
/// let net = sc.add(Network(4, edges));
/// // each vertex when it is reached, and the way to the last one
/// for vertex in graph.breadth_first(0).order {
///     sc.play(net.vertex(vertex).anim().color(YELLOW).duration(0.3));
/// }
/// let way = graph.shortest(0).way_to(2);
/// assert_eq!(way, [0, 1, 2]);
/// for pair in way.windows(2) {
///     sc.play(net.edge_between(pair[0], pair[1]).anim().color(RED).duration(0.3));
/// }
/// ```
///
/// The edges go both ways, unless it is [`directed`](Self::directed). Of those that could go next,
/// the first one is that of the edge that was given before.
#[derive(Clone, Debug)]
pub struct Edges {
    edges: Vec<(usize, usize, f64)>,
    vertices: usize,
    is_directed: bool,
}

/// How an [`Edges`] was gone through, from one of its vertices.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    /// The vertices, in the order in which they were reached. Those that cannot be are not here.
    pub order: Vec<usize>,
    /// For each vertex of the graph, the one that it was reached from. `None` for the first one, and
    /// for those that were not reached.
    pub before: Vec<Option<usize>>,
    /// For each vertex of the graph, what it cost to reach it, which is infinite if it was not.
    pub cost: Vec<f64>,
}

impl Walk {
    /// The vertices from the first one to this one, with both. Empty if it was not reached.
    pub fn way_to(&self, vertex: usize) -> Vec<usize> {
        if !self.order.contains(&vertex) {
            return Vec::new();
        }
        let mut way: Vec<usize> =
            std::iter::successors(Some(vertex), |v| self.before[*v]).collect();
        way.reverse();
        way
    }

    /// The edges that were used, each one when its vertex was reached.
    pub fn edges(&self) -> Vec<(usize, usize)> {
        let edge = |v: &usize| Some((self.before[*v]?, *v));
        self.order.iter().filter_map(edge).collect()
    }
}

/// A cost with a total order.
#[derive(Clone, Copy, PartialEq)]
struct Cost(f64);

impl Eq for Cost {}

impl PartialOrd for Cost {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Cost {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Edges {
    /// This many `vertices`, from 0 on, joined by `edges` that cost 1.
    ///
    /// # Panics
    ///
    /// If an edge is of a vertex that there is not.
    #[track_caller]
    pub fn new(vertices: usize, edges: impl IntoIterator<Item = (usize, usize)>) -> Self {
        Self::weighted(vertices, edges.into_iter().map(|(a, b)| (a, b, 1.0)))
    }

    /// The same with what each edge costs.
    ///
    /// # Panics
    ///
    /// If an edge is of a vertex that there is not, or a cost is negative or not finite.
    #[track_caller]
    pub fn weighted(vertices: usize, edges: impl IntoIterator<Item = (usize, usize, f64)>) -> Self {
        let edges: Vec<_> = edges.into_iter().collect();
        for (a, b, cost) in &edges {
            assert!(
                a.max(b) < &vertices,
                "fernim: there is no edge from {a} to {b} in a graph with {vertices} vertices"
            );
            assert!(
                cost.is_finite() && *cost >= 0.0,
                "fernim: what an edge costs is finite and not negative, got {cost}"
            );
        }
        Self {
            edges,
            vertices,
            is_directed: false,
        }
    }

    /// Makes each edge go only from its first vertex to the second one.
    pub fn directed(mut self) -> Self {
        self.is_directed = true;
        self
    }

    fn near(&self, vertex: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.edges.iter().filter_map(move |&(a, b, cost)| {
            if a == vertex {
                Some((b, cost))
            } else {
                (b == vertex && !self.is_directed).then_some((a, cost))
            }
        })
    }

    #[track_caller]
    fn start(&self, start: usize) -> Walk {
        let n = self.vertices;
        assert!(
            start < n,
            "fernim: there is no vertex {start} in a graph with {n} of them"
        );
        let mut cost = vec![f64::INFINITY; n];
        cost[start] = 0.0;
        Walk {
            order: Vec::new(),
            before: vec![None; n],
            cost,
        }
    }

    /// First those next to `start`, then those next to them, and so on. The cost is in edges.
    ///
    /// # Panics
    ///
    /// If there is no such vertex.
    #[track_caller]
    pub fn breadth_first(&self, start: usize) -> Walk {
        let mut walk = self.start(start);
        walk.order.push(start);
        let mut next = 0;
        while let Some(&v) = walk.order.get(next) {
            next += 1;
            for (to, _) in self.near(v) {
                if walk.cost[to].is_infinite() {
                    walk.cost[to] = walk.cost[v] + 1.0;
                    walk.before[to] = Some(v);
                    walk.order.push(to);
                }
            }
        }
        walk
    }

    /// As far as it can go each time, and then back. The cost is in edges.
    ///
    /// # Panics
    ///
    /// If there is no such vertex.
    #[track_caller]
    pub fn depth_first(&self, start: usize) -> Walk {
        let mut walk = self.start(start);
        let mut seen = vec![false; self.vertices];
        let mut stack = vec![(start, None)];
        while let Some((v, before)) = stack.pop() {
            if std::mem::replace(&mut seen[v], true) {
                continue;
            }
            walk.order.push(v);
            walk.before[v] = before;
            walk.cost[v] = before.map_or(0.0, |b: usize| walk.cost[b] + 1.0);
            let near: Vec<usize> = self.near(v).map(|n| n.0).filter(|to| !seen[*to]).collect();
            stack.extend(near.into_iter().rev().map(|to| (to, Some(v))));
        }
        walk
    }

    /// The nearest one each time, by what the edges cost, as Dijkstra did: the ways are the shortest.
    ///
    /// # Panics
    ///
    /// If there is no such vertex.
    #[track_caller]
    pub fn shortest(&self, start: usize) -> Walk {
        self.nearest(start, |so_far, edge| so_far + edge)
    }

    /// The one with the cheapest edge to those already reached, as Prim did: the
    /// [`edges`](Walk::edges) are the tree that costs the least of those that join all of them. The
    /// cost of each vertex is that of its edge.
    ///
    /// # Panics
    ///
    /// If there is no such vertex.
    #[track_caller]
    pub fn smallest_tree(&self, start: usize) -> Walk {
        self.nearest(start, |_, edge| edge)
    }

    #[track_caller]
    fn nearest(&self, start: usize, cost: impl Fn(f64, f64) -> f64) -> Walk {
        let mut walk = self.start(start);
        let mut seen = vec![false; self.vertices];
        let mut next = BinaryHeap::from([Reverse((Cost(0.0), start))]);
        while let Some(Reverse((Cost(so_far), v))) = next.pop() {
            if std::mem::replace(&mut seen[v], true) {
                continue;
            }
            walk.order.push(v);
            for (to, edge) in self.near(v) {
                let all = cost(so_far, edge);
                if !seen[to] && all < walk.cost[to] {
                    walk.cost[to] = all;
                    walk.before[to] = Some(v);
                    next.push(Reverse((Cost(all), to)));
                }
            }
        }
        walk
    }
}
