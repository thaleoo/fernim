//! Surface builders: triangle meshes sampled from a function of two parameters,
//! turned into a [`VItem`] with `.build()` or `.into()`.

use super::kind::{MeshTopology, Places};
use super::{Fill, Kind, Paint, VItem};
use crate::coords::Interval;
use crate::math::color::Color;
use crate::math::consts::{PI, TAU};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Cells of a [`Surface`] along each parameter, unless it is told otherwise.
const RESOLUTION: (usize, usize) = (32, 32);

/// Two points on the edges of a surface are the same if they differ less than this
/// fraction of its size, or of their coordinates where they are smaller: see [`joined`].
/// It is some 170 times the rounding of an `f32`. The sine of an angle of several turns
/// may be wrong by half of it.
const ROUNDING: f32 = 1e-5;

macro_rules! mesh_setters {
    () => {
        /// Sets how many cells there are along `u` and along `v`, each of two
        /// triangles. A `0` counts as `1`.
        ///
        /// All the surfaces of a frame together can have some 3 million vertices, or
        /// less on some GPUs: one of 1700 by 1700 cells is near the limit. With more, the
        /// frame cannot be rendered, and the error does not say which item it is.
        ///
        /// Give it more cells if a camera with perspective goes very near: on its concave
        /// side, the curves drawn on it may sink into cells that are too large.
        pub fn resolution(mut self, nu: usize, nv: usize) -> Self {
            self.resolution = (nu.max(1), nv.max(1));
            self
        }

        /// Sets the paint and its opacity ([`BLUE`](crate::math::consts::BLUE) and
        /// opaque by default). Something that is not opaque is seen through, its own
        /// far side too.
        ///
        /// An opaque one that fades, as in a [`FadeOut`](struct@crate::anim::FadeOut), does it
        /// as a whole: its far side is not seen.
        ///
        /// Of a [`Paint::PerPoint`](crate::item::Paint::PerPoint), each vertex has a color, in the order of the
        /// points of the item: all those with the first `v`, by `u`, and so on.
        #[track_caller]
        pub fn fill(mut self, paint: impl $crate::item::IntoPaint, opacity: f32) -> Self {
            (self.fill.paint, self.fill.opacity) =
                ($crate::item::IntoPaint::into_paint(paint), opacity);
            self
        }

        /// Sets how much it shines where it gives back a light as a mirror would: from `0`, as
        /// paper, which is the default, to `1`, as something polished.
        pub fn shine(mut self, shine: f32) -> Self {
            self.fill.shine = shine;
            self
        }

        /// Paints the cells in turn with these two colors, as a chessboard: one color for
        /// each cell of the [`resolution`](Self::resolution). The light is as smooth as with a
        /// single color. The opacity stays that of [`fill`](Self::fill), whose paint does
        /// nothing.
        ///
        /// Two of them with the same resolution turn into each other cell by cell.
        pub fn checkerboard(mut self, colors: [Color; 2]) -> Self {
            self.checkerboard = Some(colors);
            self
        }
    };
}
pub(super) use mesh_setters;

macro_rules! into_vitem {
    ($($t:ty),+) => {
        into_vitem!($($t),+; |b| b.build());
    };
    // those that a file can keep
    (saved: $($t:ty),+) => {
        into_vitem!($($t),+; |b| crate::item::geometry::remembered!(b));
    };
    ($($t:ty),+; |$b:ident| $made:expr) => {$(
        impl From<$t> for VItem {
            fn from($b: $t) -> VItem {
                $made
            }
        }

        impl super::IntoItem for $t {
            type Item = VItem;
            fn into_item(self) -> VItem {
                self.into()
            }
        }
    )+};
}
pub(super) use into_vitem;

/// How a file writes the builders that keep all they need to be drawn again.
#[cfg(feature = "files")]
macro_rules! object {
    ($($name:ident),+) => {$(
        impl crate::file::Object for $name {
            const NAME: &'static str = stringify!($name);
            type Item = VItem;
            fn draw(&self) -> VItem {
                self.clone().build()
            }
        }
    )+};
}
#[cfg(feature = "files")]
pub(super) use object;

/// A surface `(u, v) ↦ f(u, v)` in space, made of triangles and lit by the
/// [`Light`](crate::scene::Light) of the scene.
///
/// It is an item like any other: it moves, bends with
/// [`apply_fn`](VItem::apply_fn), goes with some axes
/// ([`attach`](crate::item::ItemExt::attach)) and turns into another surface of the
/// same resolution point by point. [`Create`](struct@crate::anim::Create) uncovers it row by
/// row, from the first `v` to the last.
///
/// Other figures can cross it. An opaque surface hides what is behind each of its points, and
/// through one that is not opaque it is seen: see [`fill`](Self::fill) and
/// [`Frame`](crate::timeline::Frame).
///
/// Two opaque surfaces that touch may show through each other near there, by up to about
/// half a cell.
///
/// Both of its sides are lit. Where `f` is NaN or infinite there is a hole. If some of
/// its edges are in the same place, as those of a tube, they are joined there without
/// a seam.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let saddle = Surface(|x, y| Vec3::new(x, y, x * x - y * y))
///     .u_range(-1.0..=1.0)
///     .v_range(-1.0..=1.0)
///     .resolution(20, 20)
///     .fill(GREEN, 1.0)
///     .build();
/// assert_eq!(saddle.points.len(), 21 * 21);
/// assert_eq!(saddle.center(), ORIGIN);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone)]
pub struct Surface {
    func: Arc<dyn Fn(f32, f32) -> Vec3 + Send + Sync>,
    u: (f32, f32),
    v: (f32, f32),
    pub(super) resolution: (usize, usize),
    pub(super) fill: Fill,
    pub(super) checkerboard: Option<[Color; 2]>,
    /// How many rows before the first and after the last are out of an image that paints it.
    pub(super) out_of_image: (usize, usize),
}

impl Surface {
    /// Creates a surface from `f`, over `u` and `v` in `[0, 1]` and of 32 by 32 cells.
    pub fn new(f: impl Fn(f32, f32) -> Vec3 + Send + Sync + 'static) -> Self {
        Self {
            func: Arc::new(f),
            u: (0.0, 1.0),
            v: (0.0, 1.0),
            resolution: RESOLUTION,
            fill: Fill::of_mesh(),
            checkerboard: None,
            out_of_image: (0, 0),
        }
    }

    /// Sets from where to where `u` goes.
    pub fn u_range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(from, to) = range.into();
        self.u = (from, to);
        self
    }

    /// Sets from where to where `v` goes.
    pub fn v_range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(from, to) = range.into();
        self.v = (from, to);
        self
    }

    mesh_setters!();

    /// Builds the item.
    ///
    /// # Panics
    ///
    /// If it has more vertices than a `u32` can count.
    pub fn build(self) -> VItem {
        let (nu, nv) = self.resolution;
        let count = nu.saturating_add(1).saturating_mul(nv.saturating_add(1));
        // each color of a chessboard has all the vertices, in the same places
        let sheets = if self.checkerboard.is_some() { 2 } else { 1 };
        assert!(
            u32::try_from(count.saturating_mul(sheets)).is_ok(),
            "fernim: a surface of {nu} by {nv} cells has too many vertices"
        );
        let mut points = self.places();
        let row = nu + 1;
        let mut triangles = Vec::with_capacity(2 * nu * nv);
        for j in 0..nv {
            for i in 0..nu {
                let a = j * row + i + (i + j) % sheets * count;
                let [a, b, c, d] = [a, a + 1, a + 1 + row, a + row].map(|i| i as u32);
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        let mut joined = joined(&points, nu, nv);
        let closes = has_no_edges(&joined, nu, nv);
        let mut fill = self.fill;
        if let Some([first, second]) = self.checkerboard {
            joined = both_sheets(&joined, count);
            points.extend_from_within(..);
            let colors = (0..2 * count).map(|i| if i < count { first } else { second });
            fill.paint = Paint::per_point(colors);
        }
        let (before, after) = self.out_of_image;
        let low = before.min(nv);
        let places = Places::Grid {
            columns: row,
            rows: nv + 1,
            ends: (low, nv.saturating_sub(after).max(low)),
        };
        let topology = MeshTopology::joined_at(points.len(), triangles, joined);
        let topology = topology.with_places(places);
        let topology = if closes { topology.closed() } else { topology };
        VItem {
            fill,
            ..VItem::mesh(points, topology)
        }
    }

    /// The corners of the cells, by rows from the first `v`.
    fn places(&self) -> Vec<Vec3> {
        let (nu, nv) = self.resolution;
        let row = |j| {
            let v = sample(self.v, j, nv);
            (0..=nu).map(move |i| (self.func)(sample(self.u, i, nu), v))
        };
        (0..=nv).flat_map(row).collect()
    }

    /// Its sides as lines, without anything between them: one along `u` for each row of cells and
    /// one along `v` for each column, with the ends. They have the color of the fill, and are
    /// 2 pixels wide.
    ///
    /// Where the surface is not finite the lines are cut. Two of them with the same
    /// [`resolution`](Self::resolution) turn into each other line by line.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let net = Surface(|u, v| Vec3::new(u, v, u * v)).resolution(8, 4).wireframe();
    /// assert_eq!(net.subpath_ranges().len(), 5 + 9);
    /// ```
    pub fn wireframe(self) -> VItem {
        let (nu, nv) = self.resolution;
        let points = self.places();
        let at = |i: usize, j: usize| points[j * (nu + 1) + i];
        let along: Vec<Vec<Vec3>> = (0..=nv)
            .map(|j| (0..=nu).map(|i| at(i, j)).collect())
            .collect();
        let across = (0..=nu).map(|i| (0..=nv).map(|j| at(i, j)).collect::<Vec<_>>());
        let mut out = VItem::empty();
        for line in along.into_iter().chain(across) {
            for piece in line.split(|p| !p.is_finite()).filter(|p| p.len() > 1) {
                out.start_new_path(piece[0]);
                out.add_points_as_corners(&piece[1..]).finish_path();
            }
        }
        let mut paint = self.fill.paint;
        paint.scale_alpha(self.fill.opacity);
        out.stroke(paint, 2.0);
        out
    }

    /// The corners of its cells as [`Dots`](struct@super::Dots), with the paint of the fill and a
    /// radius of 3 pixels. With an image, each one has the color of its place.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let cloud = Surface(|u, v| Vec3::new(u, v, u * v)).resolution(8, 4).dots();
    /// assert_eq!(cloud.points.len(), 9 * 5);
    /// ```
    pub fn dots(self) -> VItem {
        let opacity = self.fill.opacity;
        let paint = self.fill.paint.clone();
        let sheet = Self {
            checkerboard: None,
            ..self
        }
        .build();
        let paint = match (&paint, &sheet.kind) {
            (Paint::Image(picture), Kind::Mesh(topology)) => {
                let color = |i| picture.color_at(topology.image_place(i).unwrap_or_default());
                Paint::per_point((0..sheet.points.len()).map(color))
            }
            _ => paint,
        };
        let dots = super::Dots::new(sheet.points).radius(3.0);
        dots.fill(paint, opacity).build()
    }
}

/// For the two sheets of `count` vertices of a chessboard, those that are in the same place:
/// each vertex with that of the other one, and all those of each list of `joined`.
fn both_sheets(joined: &[Vec<u32>], count: usize) -> Vec<Vec<u32>> {
    let other = count as u32;
    let mut is_alone = vec![true; count];
    let mut out: Vec<Vec<u32>> = Vec::with_capacity(count);
    for group in joined {
        for i in group {
            is_alone[*i as usize] = false;
        }
        out.push(group.iter().flat_map(|i| [*i, *i + other]).collect());
    }
    let alone = (0..other).filter(|i| is_alone[*i as usize]);
    out.extend(alone.map(|i| vec![i, i + other]));
    out
}

/// The value `i` of `n + 1` spread evenly over a range, whose ends are exact.
fn sample((from, to): (f32, f32), i: usize, n: usize) -> f32 {
    if i == n {
        return to;
    }
    let t = i as f64 / n as f64;
    (f64::from(from) + (f64::from(to) - f64::from(from)) * t) as f32
}

/// Whether each side of a cell on the edge of a surface is also that of another one, or a point,
/// as at the pole of a sphere.
fn has_no_edges(joined: &[Vec<u32>], nu: usize, nv: usize) -> bool {
    let mut places: HashMap<usize, usize> = HashMap::new();
    for (place, group) in joined.iter().enumerate() {
        places.extend(group.iter().map(|i| (*i as usize, place)));
    }
    let row = nu + 1;
    let across = (0..nu).flat_map(|i| [i, nv * row + i].map(|a| (a, a + 1)));
    let along = (0..nv).flat_map(|j| [j * row, j * row + nu].map(|a| (a, a + row)));
    let mut sides: HashMap<(usize, usize), usize> = HashMap::new();
    for (a, b) in across.chain(along) {
        let (Some(a), Some(b)) = (places.get(&a), places.get(&b)) else {
            return false;
        };
        if a != b {
            *sides.entry((*a.min(b), *a.max(b))).or_default() += 1;
        }
    }
    sides.values().all(|count| *count == 2)
}

/// The vertices on the edges of a surface that are in the same place, by places.
fn joined(points: &[Vec3], nu: usize, nv: usize) -> Vec<Vec<u32>> {
    let row = nu + 1;
    let across = (0..=nu).flat_map(|i| [i, nv * row + i]);
    let along = (1..nv).flat_map(|j| [j * row, j * row + nu]);
    let edge = across.chain(along).filter(|i| points[*i].is_finite());
    // Sorted by how far they go in some direction, those in the same place are next
    // to each other. It is one that nobody would choose for an edge.
    let far = |p: Vec3| p.dot(Vec3::new(0.754_877_7, 0.569_840_3, 0.324_717_9));
    let mut edge: Vec<(f32, usize)> = edge.map(|i| (far(points[i]), i)).collect();
    edge.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    // A coordinate may be much smaller than the numbers it comes from, as a sine than its
    // angle, or than another one that is subtracted. So what counts is the size of the
    // surface along each axis, but not that of a point which is very far for the one at
    // hand, and nothing counts as smaller than the middle one of the three sizes. If the
    // surface is very long along two axes, that is too much for all its points, and those
    // of its edges that are only near each other may be joined.
    let sizes = points.iter().filter(|p| p.is_finite());
    let sizes = sizes.fold(Vec3::ZERO, |m, p| m.max(p.abs()));
    let least = sizes.x.min(sizes.y).max(sizes.x.max(sizes.y).min(sizes.z));
    let sizes = sizes.max(Vec3::splat(least));
    let reach = |p: Vec3| ROUNDING * p.abs().max_element().max(least);
    let same = |p: Vec3, q: Vec3| {
        let most = (ROUNDING * sizes).min(Vec3::splat(reach(p).max(reach(q))));
        (p - q).abs().cmple(most).all()
    };

    let mut groups = Vec::new();
    let mut taken = vec![false; edge.len()];
    for k in 0..edge.len() {
        if taken[k] {
            continue;
        }
        let (start, first) = edge[k];
        let mut group = vec![first as u32];
        for (l, (at, i)) in edge.iter().enumerate().skip(k + 1) {
            // those in the same place are not so far in any direction
            if at - start > 2.0 * reach(points[first]) {
                break;
            }
            if !taken[l] && same(points[*i], points[first]) {
                taken[l] = true;
                group.push(*i as u32);
            }
        }
        groups.push(group);
    }
    // each side of a sharp edge has its own light, also where the surface closes
    let sides = between_sharp_edges(points, nu, nv);
    let of_each_side = |group: Vec<u32>| {
        let mut parts: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
        for i in group {
            parts.entry(sides[i as usize / row]).or_default().push(i);
        }
        parts.into_values()
    };
    let groups = groups.into_iter().flat_map(of_each_side);
    groups.filter(|group| group.len() > 1).collect()
}

/// For each row of vertices, how many sharp edges there are before it: two rows that are all in
/// the same places are one, as that of the top of a cylinder.
fn between_sharp_edges(points: &[Vec3], nu: usize, nv: usize) -> Vec<usize> {
    let rows: Vec<&[Vec3]> = points.chunks(nu + 1).take(nv + 1).collect();
    let mut sides = vec![0; rows.len()];
    for j in 1..rows.len() {
        // one that is a point, as the pole of a sphere, is not an edge
        let is_sharp = rows[j] == rows[j - 1] && rows[j].iter().any(|p| *p != rows[j][0]);
        sides[j] = sides[j - 1] + usize::from(is_sharp);
    }
    // it goes on from the last row to the first one
    if rows.first() == rows.last() {
        let last = sides[nv];
        for side in sides.iter_mut().filter(|side| **side == last) {
            *side = 0;
        }
    }
    sides
}

/// A sphere centered at the origin.
///
/// It is the [`Surface`](struct@Surface) where `u` goes around [`OUT`](crate::math::consts::OUT)
/// from [`RIGHT`](crate::math::consts::RIGHT), and `v` from the pole at
/// [`IN`](crate::math::consts::IN) to the one at `OUT`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let ball = sc.add(Sphere(1.5).fill(RED, 1.0));
/// let cam = sc.camera();
/// sc.play((Create(ball), cam.anim().orbit(30.0 * DEGREES, 70.0 * DEGREES)));
/// assert!((sc.get(ball).width() - 3.0).abs() < 1e-4);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Sphere {
    /// Radius of the sphere.
    pub radius: f32,
    resolution: (usize, usize),
    fill: Fill,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    checkerboard: Option<[Color; 2]>,
}

impl Sphere {
    /// Creates a sphere of 64 by 32 cells with the given radius.
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            resolution: (64, 32),
            fill: Fill::of_mesh(),
            checkerboard: None,
        }
    }

    mesh_setters!();

    /// Builds the item.
    ///
    /// # Panics
    ///
    /// If it has more vertices than a `u32` can count.
    pub fn build(self) -> VItem {
        self.surface().build()
    }

    /// The same as a [`Surface`](struct@Surface), which can also be drawn as
    /// [lines](Surface::wireframe) or as [dots](Surface::dots).
    pub fn surface(self) -> Surface {
        let r = self.radius;
        let (nu, nv) = self.resolution;
        let at = move |u: f32, v: f32| {
            let across = v.sin();
            Vec3::new(u.cos() * across, u.sin() * across, -v.cos()) * r
        };
        let mut surface = Surface::new(at)
            .u_range(0.0..=TAU)
            .v_range(0.0..=PI)
            .resolution(nu, nv);
        surface.fill = self.fill;
        surface.checkerboard = self.checkerboard;
        surface
    }
}

into_vitem!(Surface);
into_vitem!(saved: Sphere);

#[cfg(feature = "files")]
object!(Sphere);

crate::short::short! {
    Surface (f: impl Fn(f32, f32) -> Vec3 + Send + Sync + 'static) -> Surface;
    Sphere (radius: f32) -> Sphere;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Kind;

    fn groups(surface: Surface) -> Vec<Vec<u32>> {
        let Kind::Mesh(topology) = surface.resolution(8, 6).build().kind else {
            panic!("it is a mesh");
        };
        let mut groups = topology.joined().to_vec();
        groups.iter_mut().for_each(|g| g.sort_unstable());
        groups.sort();
        groups
    }

    fn turn(u: f32) -> Vec3 {
        Vec3::new((TAU * u).cos(), (TAU * u).sin(), 0.0)
    }

    #[test]
    fn edges_in_the_same_place_are_joined() {
        assert!(groups(Surface::new(|u, v| Vec3::new(u, v, 0.0))).is_empty());
        for far in [0.0, 500.0] {
            let tube = groups(Surface::new(move |u, v| turn(u) + Vec3::Z * v + far));
            let seam: Vec<_> = (0..7).map(|j| vec![9 * j, 9 * j + 8]).collect();
            assert_eq!(tube, seam);
        }
        // with half a turn
        let strip = |u: f32, v: f32| {
            let (sin, cos) = (PI * u).sin_cos();
            turn(u) * (1.0 + (v - 0.5) * cos) + Vec3::Z * (v - 0.5) * sin
        };
        let strip = groups(Surface::new(strip));
        let seam: Vec<_> = (0..7).map(|j| vec![9 * j, 9 * (6 - j) + 8]).collect();
        let mut seam: Vec<Vec<u32>> = seam;
        seam.iter_mut().for_each(|g| g.sort_unstable());
        seam.sort();
        assert_eq!(strip, seam);
        // the four corners of a torus are one place
        let torus = |u: f32, v: f32| turn(u) * (2.0 + turn(v).x) + Vec3::Z * turn(v).y;
        let torus = groups(Surface::new(torus));
        assert_eq!((torus.len(), &torus[0]), (13, &vec![0, 8, 54, 62]));
    }

    /// Far from the origin the rounding is large for so small a radius.
    #[test]
    fn a_thin_tube_far_from_the_origin_joins_only_its_seam() {
        let tube = |u: f32, v: f32| turn(u) * 0.01 + Vec3::Z * v + 5.0;
        let seam: Vec<_> = (0..7).map(|j| vec![9 * j, 9 * j + 8]).collect();
        assert_eq!(groups(Surface::new(tube)), seam);
    }

    /// Where some points are very far, those that are not in the same place are not joined.
    #[test]
    fn a_point_that_is_far_joins_nothing() {
        let spike = |u: f32, v: f32| Vec3::new(u, v, 1.0 / u);
        assert!(groups(Surface::new(spike).u_range(1e-6..=1.0)).is_empty());
        // all of the first edge is at the same `x` and `y`
        let wall = |u: f32, v: f32| Vec3::new(u, 0.0, 1.0 / (v + 1e-6));
        assert!(groups(Surface::new(wall)).is_empty());
        // and what is in the same place is, near the origin too
        for scale in [1e-4, 1.0, 5.0, 100.0] {
            let tube = move |u, v| (turn(u) - turn(0.0) + Vec3::Z * v) * scale;
            assert_eq!(groups(Surface::new(tube)).len(), 7, "{scale}");
        }
        let trumpet = |u, v: f32| turn(u) * (v + 0.1) + Vec3::Z / (v + 1e-6);
        assert_eq!(groups(Surface::new(trumpet)).len(), 7);
    }

    #[test]
    fn a_ring_that_is_a_bit_open_is_not_joined() {
        let ring = |u: f32, v: f32| turn(u) * v;
        let ring = Surface::new(ring).u_range(0.0..=1.0 - 1e-3 / TAU);
        assert!(groups(ring.v_range(0.1..=1.0)).is_empty());
    }

    /// The error of a sine is that of its angle, which is larger if it goes far.
    #[test]
    fn a_seam_with_waves_is_joined() {
        for (radius, height) in [(2.0, 0.3), (1.0, 1.0), (1.0, 2.0)] {
            for i in 0..100 {
                let phase = i as f32 * TAU / 100.0;
                let wave = move |u: f32, v: f32| {
                    turn(u) * radius * v + Vec3::Z * (height * v * (7.0 * TAU * u + phase).sin())
                };
                let surface = Surface::new(wave).v_range(0.1..=1.0);
                assert_eq!(groups(surface).len(), 7, "{height}, {phase}");
            }
        }
    }

    #[test]
    fn the_poles_of_a_sphere_are_joined() {
        let ball = Sphere::new(3.0).resolution(8, 6).build();
        let Kind::Mesh(topology) = ball.kind else {
            panic!("it is a mesh");
        };
        let sizes = topology.joined().iter().map(Vec::len);
        let mut sizes: Vec<usize> = sizes.collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [2, 2, 2, 2, 2, 9, 9]);
    }
}
