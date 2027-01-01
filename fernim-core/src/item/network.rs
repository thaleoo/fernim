//! [`struct@Network`]: vertices joined by edges, as those of graph theory.

use super::geometry::{fill_setter, stroke_setter};
use super::style::{color_setters, outline_setters};
use super::{
    Circle, Fill, Interpolate, IntoItem, IntoPaint, Item, Point, RenderList, Stroke, VItem, Visual,
};
use crate::anim::AnimBuilder;
use crate::anim::step;
use crate::math::bezier::line_bezier;
use crate::math::consts::{GRAY, WHITE};
use crate::scene::{FrameRect, Target};
use crate::timeline::Handle;
use glam::{Quat, Vec3};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::OnceLock;

/// The children of the root.
const EDGES: usize = 0;
const VERTICES: usize = 1;

/// The radius of a vertex, without a label and with one.
const DOT: f32 = 0.12;
const RING: f32 = 0.35;

/// How long and how wide the tip of an edge is.
const TIP: (f32, f32) = (0.24, 0.2);

/// Where the vertices of a [`Network`](struct@Network) are.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "files", derive(serde::Serialize, serde::Deserialize))]
pub enum Layout {
    /// Around a circle, clockwise from the top.
    #[default]
    Circle,
    /// As if the edges were springs and the vertices went away from each other. It is always the
    /// same for the same edges.
    Spring,
    /// This vertex at the top, those next to it below, and so on. What cannot be reached from it
    /// goes at its side, as another tree.
    Tree(usize),
    /// Each one at its point, whatever the [size](Network::size) is.
    At(#[cfg_attr(feature = "files", serde(with = "crate::file::points"))] Vec<Vec3>),
}

impl Layout {
    /// Each vertex at its point; see [`Layout::At`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let net = Network(2, [(0, 1)]).layout(Layout::at([(-2.0, 0.0), (2.0, 1.0)]));
    /// # let _ = net;
    /// ```
    pub fn at(places: impl IntoIterator<Item: Into<Point>>) -> Self {
        Self::At(places.into_iter().map(|p| p.into().0).collect())
    }
}

/// Vertices joined by edges: a graph, as those of graph theory. The one of a function is
/// [`Graph`](struct@crate::coords::Graph).
///
/// It takes how many vertices there are, which are counted from 0, and the pairs that are joined.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let net = Network(4, [(0, 1), (1, 2), (2, 3), (3, 0), (0, 2)]).on(&mut sc);
/// sc.play(Create(net));
/// sc.play((net.vertex(2).anim().color(RED), net.edge_between(0, 2).anim().color(RED)));
/// ```
///
/// The edges follow the vertices, whatever moves them:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let net = sc.add(Network(3, [(0, 1), (1, 2)]).layout(Layout::Spring));
/// sc.play(net.vertex(0).anim().shift(UP));
/// sc.play(net.anim().layout(Layout::Tree(1)));
/// ```
///
/// With [`labels`](Self::labels) each vertex is a ring with something inside. An edge with a
/// direction, from the first of its pair to the second, has a tip: see [`directed`](Self::directed).
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Network {
    vertices: usize,
    edges: Vec<(usize, usize)>,
    #[cfg_attr(feature = "files", serde(default))]
    layout: Layout,
    size: (f32, f32),
    #[cfg_attr(feature = "files", serde(default))]
    directed: bool,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    radius: Option<f32>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    labels: Vec<VItem>,
    stroke: Stroke,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    backdrop: Option<Stroke>,
    fill: Fill,
    edge_stroke: Stroke,
}

impl Network {
    /// White dots around a circle, joined by gray edges.
    ///
    /// # Panics
    ///
    /// If there are no vertices, or an edge joins one with itself or with one that there is not.
    #[track_caller]
    pub fn new(vertices: usize, edges: impl IntoIterator<Item = (usize, usize)>) -> Self {
        let net = Self {
            vertices,
            edges: edges.into_iter().collect(),
            layout: Layout::Circle,
            size: (5.0, 5.0),
            directed: false,
            radius: None,
            labels: Vec::new(),
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::new(WHITE, 1.0),
            edge_stroke: Stroke::new(GRAY, 4.0),
        };
        net.check();
        net
    }

    /// Sets where the vertices are (default [`Layout::Circle`]).
    ///
    /// # Panics
    ///
    /// If the root of a tree is not one of the vertices, or there are not as many points as them.
    #[track_caller]
    pub fn layout(mut self, layout: Layout) -> Self {
        self.check_layout(&layout);
        self.layout = layout;
        self
    }

    /// Sets the width and the height that the centers of the vertices are in (default `5.0` and
    /// `5.0`).
    ///
    /// # Panics
    ///
    /// If one is not positive and finite.
    #[track_caller]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = (width, height);
        self.check();
        self
    }

    /// Gives a tip to each edge, at the second of its vertices.
    pub fn directed(mut self) -> Self {
        self.directed = true;
        self
    }

    /// Sets the radius of the vertices (default `0.12`, or `0.35` with labels).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn radius(mut self, r: f32) -> Self {
        self.radius = Some(r);
        self.check();
        self
    }

    /// Puts an item in the middle of each vertex, in order: a `Tex`, a `Text` or any other. The
    /// vertices are then rings without a fill, if none is set after this.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// // with text: `["a", "b", "c"].map(Tex)`
    /// let shapes = [Square(0.2).build(), Triangle(0.1).build(), Circle(0.1).build()];
    /// let net = Network(3, [(0, 1), (1, 2)]).labels(shapes).stroke(BLUE, 4.0);
    /// # let _ = net;
    /// ```
    ///
    /// # Panics
    ///
    /// If there are not as many as vertices.
    #[track_caller]
    pub fn labels(mut self, labels: impl IntoIterator<Item: Into<VItem>>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self.fill.opacity = 0.0;
        self.check();
        self
    }

    /// Sets the paint and the width of the edges (default gray and `4.0`).
    #[track_caller]
    pub fn edge_stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.edge_stroke = Stroke::new(paint, width);
        self
    }
    stroke_setter!();
    fill_setter!();

    #[track_caller]
    fn check(&self) {
        let n = self.vertices;
        assert!(n > 0, "fernim: a network needs at least one vertex");
        for &(a, b) in &self.edges {
            assert!(
                a < n && b < n && a != b,
                "fernim: an edge joins two vertices, from 0 to {}, got ({a}, {b})",
                n - 1
            );
        }
        let (w, h) = self.size;
        assert!(
            w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0,
            "fernim: the size of a network must be positive and finite, got {w} and {h}"
        );
        let r = self.vertex_radius();
        assert!(
            r.is_finite() && r > 0.0,
            "fernim: the radius of a vertex must be positive and finite, got {r}"
        );
        let labels = self.labels.len();
        assert!(
            labels == 0 || labels == n,
            "fernim: a network needs a label for each of its {n} vertices, got {labels}"
        );
        self.check_layout(&self.layout);
    }

    #[track_caller]
    fn check_layout(&self, layout: &Layout) {
        let n = self.vertices;
        match layout {
            Layout::Tree(root) => assert!(
                *root < n,
                "fernim: there is no vertex {root} for a tree in a network of {n}"
            ),
            Layout::At(places) => assert!(
                places.len() == n,
                "fernim: a network of {n} vertices needs as many points, got {}",
                places.len()
            ),
            Layout::Circle | Layout::Spring => {}
        }
    }

    fn vertex_radius(&self) -> f32 {
        let usual = if self.labels.is_empty() { DOT } else { RING };
        self.radius.unwrap_or(usual)
    }

    /// Where `layout` puts the vertices, around the origin.
    fn places(&self, layout: &Layout) -> Vec<Vec3> {
        let (w, h) = self.size;
        let n = self.vertices;
        match layout {
            Layout::At(places) => places.clone(),
            _ if n == 1 => vec![Vec3::ZERO],
            Layout::Circle => {
                let half = Vec3::new(w / 2.0, h / 2.0, 0.0);
                around(n).map(|p| p * half).collect()
            }
            Layout::Spring => {
                let mut places = spring(n, &self.edges);
                let (lo, hi) = ends(&places);
                let k = fits(w, hi.x - lo.x).min(fits(h, hi.y - lo.y));
                let k = if k.is_finite() { k } else { 1.0 };
                for p in &mut places {
                    *p = (*p - (lo + hi) / 2.0) * k;
                }
                places
            }
            Layout::Tree(root) => {
                let mut places = tree(n, &self.edges, *root);
                let (lo, hi) = ends(&places);
                let k = [fits(w, hi.x - lo.x), fits(h, hi.y - lo.y)];
                let [x, y] = k.map(|k| if k.is_finite() { k } else { 1.0 });
                for p in &mut places {
                    *p = (*p - (lo + hi) / 2.0) * Vec3::new(x, y, 1.0);
                }
                places
            }
        }
    }

    fn drawing(&self) -> NetworkItem {
        self.check();
        let places = self.places(&self.layout);
        let r = self.vertex_radius();
        let edge = |&(a, b): &(usize, usize)| self.edge(places[a], places[b], r);
        let edges = self.edges.iter().map(edge).collect();
        let vertex = |(i, at): (usize, &Vec3)| {
            let mut v = Circle::new(r).build();
            v.stroke = self.stroke.clone();
            v.backdrop = self.backdrop.clone();
            v.fill = self.fill.clone();
            v.marks = vec![Vec3::ZERO];
            if let Some(label) = self.labels.get(i) {
                let mut label = label.clone();
                label.move_to(Vec3::ZERO);
                v.children.push(label);
            }
            v.shift(*at);
            v
        };
        let vertices = places.iter().enumerate().map(vertex).collect();
        let mut root = VItem::group(vec![VItem::group(edges), VItem::group(vertices)]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
        NetworkItem {
            root,
            made: self.clone(),
        }
    }

    /// The edge between two vertices of radius `r`. Its marks are their centers, and the ends of
    /// the line without the tip: what is needed to [fit](fit) it to other places.
    fn edge(&self, from: Vec3, to: Vec3, r: f32) -> VItem {
        let way = (to - from).normalize_or_zero();
        let tip = if self.directed { TIP.0 } else { 0.0 };
        let length = from.distance(to);
        // if they touch, there is nothing between them
        let free = (length - 2.0 * r).max(0.0);
        let tip = tip.min(free);
        let first = r.min(length / 2.0);
        let start = from + way * first;
        let end = from + way * (first + free - tip);
        let mut v = VItem::empty();
        v.points = line_bezier(start, end).to_vec();
        v.stroke = self.edge_stroke.clone();
        v.marks = vec![from, to, start, end];
        if self.directed {
            let side = Vec3::new(-way.y, way.x, 0.0) * (TIP.1 / 2.0);
            let corners = [end + side, end + way * tip, end - side, end + side];
            let mut head = VItem::empty();
            let sides = corners.windows(2).flat_map(|s| line_bezier(s[0], s[1]));
            head.points = sides.collect();
            head.stroke = Stroke::new(self.edge_stroke.paint.clone(), 0.0);
            head.fill = Fill::new(self.edge_stroke.paint.clone(), 1.0);
            v.children.push(head);
        }
        v
    }
}

/// How much `length` has to grow to be `room`.
fn fits(room: f32, length: f32) -> f32 {
    if length > 1e-5 {
        room / length
    } else {
        f32::INFINITY
    }
}

fn ends(places: &[Vec3]) -> (Vec3, Vec3) {
    let first = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    let more = |(lo, hi): (Vec3, Vec3), p: &Vec3| (lo.min(*p), hi.max(*p));
    places.iter().fold(first, more)
}

/// `n` points around the circle of radius 1, clockwise from the top.
fn around(n: usize) -> impl Iterator<Item = Vec3> {
    (0..n).map(move |i| {
        let (x, y) = (TAU * i as f32 / n as f32).sin_cos();
        Vec3::new(x, y, 0.0)
    })
}

/// The method of Fruchterman and Reingold, with a pull to the middle so that what is not joined
/// does not go away.
fn spring(n: usize, edges: &[(usize, usize)]) -> Vec<Vec3> {
    const ROUNDS: usize = 300;
    // not a perfect circle, where the forces may be balanced
    let uneven = |(i, p): (usize, Vec3)| p * (1.0 + 0.2 * (i as f32 * 0.618).fract());
    let mut places: Vec<Vec3> = around(n).enumerate().map(uneven).collect();
    let ideal = 2.0 / (n as f32).sqrt();
    for round in 0..ROUNDS {
        let mut forces: Vec<Vec3> = places.iter().map(|p| *p * -0.3 * ideal).collect();
        for i in 0..n {
            for j in i + 1..n {
                let apart = places[i] - places[j];
                let push = apart * (ideal * ideal / apart.length_squared().max(1e-6));
                forces[i] += push;
                forces[j] -= push;
            }
        }
        for &(a, b) in edges {
            let apart = places[a] - places[b];
            let pull = apart * (apart.length() / ideal);
            forces[a] -= pull;
            forces[b] += pull;
        }
        let most = 0.2 * (1.0 - round as f32 / ROUNDS as f32);
        for (p, force) in places.iter_mut().zip(&forces) {
            *p += force.clamp_length_max(most);
        }
    }
    places
}

/// The vertices by how far they are from the root, with each one over the middle of those that
/// hang from it.
fn tree(n: usize, edges: &[(usize, usize)], root: usize) -> Vec<Vec3> {
    let mut near = vec![Vec::new(); n];
    for &(a, b) in edges {
        near[a].push(b);
        near[b].push(a);
    }
    let mut places = vec![Vec3::ZERO; n];
    let mut seen = vec![false; n];
    let mut leaves = 0.0;
    for top in std::iter::once(root).chain(0..n) {
        if std::mem::replace(&mut seen[top], true) {
            continue;
        }
        let mut below: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut next = VecDeque::from([(top, 0.0)]);
        while let Some((v, depth)) = next.pop_front() {
            places[v].y = -depth;
            for &w in &near[v] {
                if !std::mem::replace(&mut seen[w], true) {
                    below[v].push(w);
                    next.push_back((w, depth + 1.0));
                }
            }
        }
        // from the left, each one before those that hang from it
        let (mut order, mut left) = (Vec::new(), vec![top]);
        while let Some(v) = left.pop() {
            order.push(v);
            left.extend(below[v].iter().rev());
        }
        for &v in &order {
            if below[v].is_empty() {
                places[v].x = leaves;
                leaves += 1.0;
            }
        }
        for &v in order.iter().rev() {
            if let (Some(&first), Some(&last)) = (below[v].first(), below[v].last()) {
                places[v].x = f32::midpoint(places[first].x, places[last].x);
            }
        }
    }
    places
}

/// Takes `edge` to where its vertices are now: only what is between them gets longer or shorter,
/// and not its tip.
fn fit(edge: &mut VItem, from: Vec3, to: Vec3) {
    let [a, b, start, end] = edge.marks[..] else {
        return; // it is something else by now
    };
    let still = |p: Vec3, q: Vec3| p.distance(q) <= 1e-6 * (1.0 + q.length());
    if still(a, from) && still(b, to) {
        return;
    }
    let (Some(way), Some(new_way)) = ((b - a).try_normalize(), (to - from).try_normalize()) else {
        return; // one over the other: it has no direction until they are apart
    };
    let (length, new_length) = (a.distance(b), from.distance(to));
    let (first, last) = ((start - a).dot(way), (end - a).dot(way));
    let after = length - last;
    let (mut new_first, mut new_last) = (first, new_length - after);
    if new_first > new_last {
        let middle = new_length * first / (first + after).max(1e-6);
        (new_first, new_last) = (middle, middle);
    }
    let turn = Quat::from_rotation_arc(way, new_way);
    edge.map_points(&|p| {
        let along = (p - a).dot(way);
        let aside = p - a - way * along;
        let along = if p == a || p == b {
            along * new_length / length
        } else if along <= first {
            along - first + new_first
        } else if along >= last {
            along - last + new_last
        } else {
            let t = (along - first) / (last - first);
            new_first + (new_last - new_first) * t
        };
        from + new_way * along + turn * aside
    });
    // as they are, without what is lost on the way
    (edge.marks[0], edge.marks[1]) = (from, to);
}

/// A drawn [`Network`](struct@Network), whose edges follow its vertices.
#[derive(Clone, Debug)]
pub struct NetworkItem {
    root: VItem,
    made: Network,
}

impl NetworkItem {
    /// Where a vertex is, if there is one.
    pub fn place(&self, vertex: usize) -> Option<Vec3> {
        let vertices = self.root.children.get(VERTICES)?;
        vertices.children.get(vertex)?.marks.first().copied()
    }

    fn vertex_path(&self, i: usize) -> Result<[usize; 2], String> {
        let n = self.made.vertices;
        if i >= n {
            return Err(format!("there is no vertex {i} in a network of {n}"));
        }
        Ok([VERTICES, i])
    }

    fn edge_path(&self, a: usize, b: usize) -> Result<[usize; 2], String> {
        let edges = &self.made.edges;
        let exact = edges.iter().position(|e| *e == (a, b));
        let back = || edges.iter().position(|e| *e == (b, a));
        let found = exact.or_else(|| back().filter(|_| !self.made.directed));
        let i = found.ok_or_else(|| format!("there is no edge ({a}, {b}) in the network"))?;
        Ok([EDGES, i])
    }

    /// Takes the vertices to where `places`, around the origin, are now, or only `part` of the way
    /// from where they are in `start`.
    fn go_to(&mut self, start: &Self, places: &[Vec3], part: f32) {
        let [o, x, y, z] = self.root.marks[..] else {
            return;
        };
        let Some(vertices) = self.root.children.get_mut(VERTICES) else {
            return;
        };
        for (i, (v, p)) in vertices.children.iter_mut().zip(places).enumerate() {
            let goal = o + (x - o) * p.x + (y - o) * p.y + (z - o) * p.z;
            if let Some(from) = start.place(i) {
                v.shift((goal - from) * part);
            }
        }
        self.part_changed();
    }
}

impl Item for NetworkItem {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    crate::anim::fields::saved_visual!();

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        match name {
            "layout" => Ok(b.layout(crate::file::args(name, args)?)),
            _ => Err(crate::file::no_step(name)),
        }
    }

    #[cfg(feature = "files")]
    fn pieces(&self, how: &str, what: &serde_json::Value) -> Result<Vec<Vec<usize>>, String> {
        let path = match how {
            "vertex" => self.vertex_path(crate::file::args(how, what)?)?,
            "edge" => {
                let (a, b) = crate::file::args(how, what)?;
                self.edge_path(a, b)?
            }
            _ => return Err(format!("a network has no {how:?}")),
        };
        Ok(vec![path.to_vec()])
    }
}

impl Visual for NetworkItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        use crate::file::{describe_as, describe_changed, describe_made};
        let made = describe_made(&self.root).or_else(|_| describe_as(&self.made, &self.root));
        made.or_else(|_| describe_changed(&self.made, &self.root))
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }

    fn part_changed(&mut self) {
        let [edges, vertices] = &mut self.root.children[..] else {
            return;
        };
        let at = |i: usize| vertices.children.get(i)?.marks.first().copied();
        for (edge, &(a, b)) in edges.children.iter_mut().zip(&self.made.edges) {
            if let (Some(a), Some(b)) = (at(a), at(b)) {
                fit(edge, a, b);
            }
        }
    }
}

impl Interpolate for NetworkItem {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let near = if t < 1.0 { self } else { other };
        Self {
            root: self.root.interpolate(&other.root, t),
            made: near.made.clone(),
        }
    }
}

impl From<NetworkItem> for VItem {
    fn from(net: NetworkItem) -> VItem {
        net.root
    }
}

impl From<Network> for VItem {
    fn from(net: Network) -> VItem {
        net.into_item().root
    }
}

impl IntoItem for Network {
    type Item = NetworkItem;
    fn into_item(self) -> NetworkItem {
        #[cfg(feature = "files")]
        {
            crate::file::made(self)
        }
        #[cfg(not(feature = "files"))]
        {
            self.drawing()
        }
    }
}

#[cfg(feature = "files")]
impl crate::file::Object for Network {
    const NAME: &'static str = "Network";
    type Item = NetworkItem;
    fn draw(&self) -> NetworkItem {
        self.drawing()
    }
}

impl AnimBuilder<NetworkItem> {
    /// Takes the vertices to another [`Layout`], and the edges with them.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let net = sc.add(Network(4, [(0, 1), (0, 2), (2, 3)]));
    /// sc.play(net.anim().layout(Layout::Tree(0)).duration(2.0));
    /// assert!((sc.get(net).place(0).unwrap().y - 2.5).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// When it is played, as [`Network::layout`].
    pub fn layout(self, layout: Layout) -> Self {
        step!(self, layout(layout), {
            let places = OnceLock::new();
            self.op(move |start: &NetworkItem, a, out: &mut NetworkItem| {
                let places = places.get_or_init(|| {
                    start.made.check_layout(&layout);
                    start.made.places(&layout)
                });
                out.go_to(start, places, a);
                if a >= 1.0 {
                    out.made.layout = layout.clone();
                    #[cfg(feature = "files")]
                    crate::file::forget(&mut out.root);
                }
            })
        })
    }
}

impl Handle<NetworkItem> {
    /// A vertex, from 0, with its label, as a part. The edges follow it.
    ///
    /// # Panics
    ///
    /// Using it panics if there is no such vertex.
    pub fn vertex(self, i: usize) -> Target<VItem> {
        let target = self.piece(move |net| net.vertex_path(i));
        #[cfg(feature = "files")]
        let target = target.said(self, "vertex", serde_json::json!(i));
        target
    }

    /// The edge between two vertices, as a part. If it is [directed](Network::directed), it goes
    /// from `a` to `b`.
    ///
    /// # Panics
    ///
    /// Using it panics if there is no such edge.
    pub fn edge_between(self, a: usize, b: usize) -> Target<VItem> {
        let target = self.piece(move |net| net.edge_path(a, b));
        #[cfg(feature = "files")]
        let target = target.said(self, "edge", serde_json::json!([a, b]));
        target
    }

    /// All the vertices.
    pub fn vertices(self) -> Target<VItem> {
        self.part(&[VERTICES])
    }

    /// All the edges.
    pub fn edges(self) -> Target<VItem> {
        self.part(&[EDGES])
    }

    fn piece(
        self,
        path: impl Fn(&NetworkItem) -> Result<[usize; 2], String> + Send + Sync + 'static,
    ) -> Target<VItem> {
        Target::new(move |sc| {
            let path = path(sc.get(self))?;
            let another = || "the network has turned into something else".to_owned();
            sc.try_resolve(self.part(&path)).ok_or_else(another)
        })
    }
}

/// Short for [`Network::new`].
#[allow(non_snake_case)]
#[track_caller]
pub fn Network(vertices: usize, edges: impl IntoIterator<Item = (usize, usize)>) -> Network {
    Network::new(vertices, edges)
}
