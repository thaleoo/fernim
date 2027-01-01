//! [`struct@Polyhedron`] and the regular ones.

use super::kind::Places;
use super::point::{Point, points};
use super::surface::into_vitem;
#[cfg(feature = "files")]
use super::surface::object;
use super::{Fill, IntoPaint, MeshTopology, VItem};
use glam::Vec3;
use std::collections::HashMap;

/// A solid with flat faces, given by its vertices and by which of them each face has.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let base = [(1.0, 1.0, 0.0), (-1.0, 1.0, 0.0), (-1.0, -1.0, 0.0), (1.0, -1.0, 0.0)];
/// let vertices = base.into_iter().chain([(0.0, 0.0, 1.5)]);
/// let faces = [vec![0, 1, 2, 3], vec![0, 1, 4], vec![1, 2, 4], vec![2, 3, 4], vec![3, 0, 4]];
/// let pyramid = Polyhedron(vertices, faces).fill(YELLOW, 1.0).build();
/// assert!((pyramid.length_over_dim(2) - 1.5).abs() < 1e-5);
/// ```
///
/// The vertices of a face go around it, in either direction. Each one has to be flat and convex.
///
/// [`Tetrahedron`], [`Octahedron`], [`Dodecahedron`] and [`Icosahedron`] make the regular ones,
/// and [`Cube`](struct@super::Cube) is the other.
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "PolyhedronData", into = "PolyhedronData")
)]
pub struct Polyhedron {
    vertices: Vec<Vec3>,
    faces: Vec<Vec<usize>>,
    fill: Fill,
}

#[cfg(feature = "files")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PolyhedronData {
    #[serde(with = "crate::file::points")]
    vertices: Vec<Vec3>,
    faces: Vec<Vec<usize>>,
    fill: Fill,
}

#[cfg(feature = "files")]
impl From<Polyhedron> for PolyhedronData {
    fn from(p: Polyhedron) -> Self {
        let Polyhedron {
            vertices,
            faces,
            fill,
        } = p;
        Self {
            vertices,
            faces,
            fill,
        }
    }
}

#[cfg(feature = "files")]
impl TryFrom<PolyhedronData> for Polyhedron {
    type Error = String;
    fn try_from(d: PolyhedronData) -> Result<Self, String> {
        check(&d.vertices, &d.faces)?;
        Ok(Self {
            vertices: d.vertices,
            faces: d.faces,
            fill: d.fill,
        })
    }
}

#[track_caller]
fn check(vertices: &[Vec3], faces: &[Vec<usize>]) -> Result<(), String> {
    for (i, face) in faces.iter().enumerate() {
        if face.len() < 3 {
            return Err(format!("face {i} needs at least 3 vertices"));
        }
        if let Some(v) = face.iter().find(|v| **v >= vertices.len()) {
            let n = vertices.len();
            return Err(format!("face {i} has the vertex {v}, and there are {n}"));
        }
    }
    Ok(())
}

impl Polyhedron {
    /// Creates one with these vertices, and with these of them in each face, counted from 0.
    ///
    /// # Panics
    ///
    /// If a face has fewer than 3 vertices, or one that does not exist.
    #[track_caller]
    pub fn new(
        vertices: impl IntoIterator<Item: Into<Point>>,
        faces: impl IntoIterator<Item: IntoIterator<Item = usize>>,
    ) -> Self {
        let vertices = points(vertices);
        let faces: Vec<Vec<usize>> = faces.into_iter().map(|f| f.into_iter().collect()).collect();
        if let Err(why) = check(&vertices, &faces) {
            panic!("fernim: in a polyhedron, {why}");
        }
        Self {
            vertices,
            faces,
            fill: Fill::of_mesh(),
        }
    }

    /// The regular one whose vertices are these, on a sphere, with a face towards each of
    /// `normals` and with `edge` between two neighbors.
    fn regular(vertices: Vec<Vec3>, normals: &[Vec3], edge: f32) -> Self {
        let face = |&out: &Vec3| {
            let out = out.normalize();
            let far = vertices.iter().map(|v| v.dot(out)).fold(f32::MIN, f32::max);
            let near = |i: &usize| vertices[*i].dot(out) > far - 1e-3;
            let mut face: Vec<usize> = (0..vertices.len()).filter(near).collect();
            let right = out.any_orthonormal_vector();
            let up = out.cross(right);
            let angle = |i: usize| vertices[i].dot(up).atan2(vertices[i].dot(right));
            face.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
            face
        };
        let faces: Vec<_> = normals.iter().map(face).collect();
        let long = vertices[faces[0][0]].distance(vertices[faces[0][1]]);
        let vertices: Vec<Vec3> = vertices.iter().map(|v| *v * (edge / long)).collect();
        Self::new(vertices, faces)
    }

    /// Its vertices.
    pub fn vertices(&self) -> &[Vec3] {
        &self.vertices
    }

    /// Which vertices each face has.
    pub fn faces(&self) -> &[Vec<usize>] {
        &self.faces
    }

    /// The ends of each edge, once, for drawing them:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let solid = Icosahedron(2.0);
    /// let edges = solid.edges().into_iter().map(|(a, b)| Line3D(a, b).build());
    /// let edges = VItem::group(edges.collect());
    /// assert_eq!(edges.children.len(), 30);
    /// ```
    pub fn edges(&self) -> Vec<(Vec3, Vec3)> {
        let mut edges: Vec<(usize, usize)> = self
            .faces
            .iter()
            .flat_map(|face| sides(face))
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        let at = |(a, b): (usize, usize)| (self.vertices[a], self.vertices[b]);
        edges.into_iter().map(at).collect()
    }

    /// Sets the paint and its opacity ([`BLUE`](crate::math::consts::BLUE) and opaque by
    /// default). See [`Surface::fill`](super::Surface::fill).
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        (self.fill.paint, self.fill.opacity) = (paint.into_paint(), opacity);
        self
    }

    /// Sets how much it shines. See [`Surface::shine`](super::Surface::shine).
    pub fn shine(mut self, shine: f32) -> Self {
        self.fill.shine = shine;
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        let (faces, closes) = outwards(&self.vertices, self.faces);
        let (mut points, mut triangles, mut places) = (Vec::new(), Vec::new(), Vec::new());
        // each face has its own corners, for its edges to be sharp
        for face in faces {
            let first = points.len() as u32;
            let corners: Vec<Vec3> = face.iter().map(|&i| self.vertices[i]).collect();
            triangles.extend((2..face.len() as u32).map(|i| [first, first + i - 1, first + i]));
            places.extend(image_places(&corners));
            points.extend(corners);
        }
        let topology = MeshTopology::joined_at(points.len(), triangles, Vec::new());
        let topology = if closes { topology.closed() } else { topology };
        let topology = topology.with_places(Places::Each(places.into()));
        VItem {
            fill: self.fill,
            ..VItem::mesh(points, topology)
        }
    }
}

/// The sides of a face, from a vertex to the next one.
fn sides(face: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    (0..face.len()).map(|i| (face[i], face[(i + 1) % face.len()]))
}

/// The direction in which the vertices of a face go around, as long as twice its area.
fn normal(corners: &[Vec3]) -> Vec3 {
    let sides = (1..corners.len() - 1).map(|i| {
        let (a, b) = (corners[i] - corners[0], corners[i + 1] - corners[0]);
        a.cross(b)
    });
    sides.sum()
}

/// `faces` with their vertices in the direction that makes them look outwards, and whether they
/// go around some inside. If they do not, because a side is of one face or of more than two,
/// they are left as they are.
fn outwards(vertices: &[Vec3], mut faces: Vec<Vec<usize>>) -> (Vec<Vec<usize>>, bool) {
    let mut by_side: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, face) in faces.iter().enumerate() {
        for (a, b) in sides(face) {
            by_side.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    if faces.is_empty() || by_side.values().any(|of| of.len() != 2 || of[0] == of[1]) {
        return (faces, false);
    }
    let mut seen = vec![false; faces.len()];
    for start in 0..faces.len() {
        if seen[start] {
            continue;
        }
        // from a face to its neighbors, which go along the side that they share the other way
        seen[start] = true;
        let (mut piece, mut next) = (vec![start], 0);
        while let Some(&i) = piece.get(next) {
            next += 1;
            let own: Vec<_> = sides(&faces[i]).collect();
            for (a, b) in own {
                let of = &by_side[&(a.min(b), a.max(b))];
                let other = if of[0] == i { of[1] } else { of[0] };
                if !seen[other] {
                    seen[other] = true;
                    if sides(&faces[other]).any(|side| side == (a, b)) {
                        faces[other].reverse();
                    }
                    piece.push(other);
                }
            }
        }
        let volume = |i: &usize| {
            let corners: Vec<Vec3> = faces[*i].iter().map(|&v| vertices[v]).collect();
            corners[0].dot(normal(&corners))
        };
        if piece.iter().map(volume).sum::<f32>() < 0.0 {
            for i in piece {
                faces[i].reverse();
            }
        }
    }
    (faces, true)
}

/// Where the corners of a face are in an image that covers it, which stands on the faces of the
/// sides.
fn image_places(corners: &[Vec3]) -> Vec<(f32, f32)> {
    let out = normal(corners).normalize_or(Vec3::Z);
    let up = if out.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
    let right = up.cross(out).normalize_or(Vec3::X);
    let up = out.cross(right);
    let along = |axis: Vec3| {
        let at: Vec<f32> = corners.iter().map(|c| c.dot(axis)).collect();
        let lo = at.iter().copied().fold(f32::MAX, f32::min);
        let long = at.iter().copied().fold(f32::MIN, f32::max) - lo;
        let part = move |x: f32| if long > 0.0 { (x - lo) / long } else { 0.0 };
        at.into_iter().map(part).collect::<Vec<_>>()
    };
    let (x, y) = (along(right), along(up));
    x.into_iter().zip(y).map(|(x, y)| (x, 1.0 - y)).collect()
}

into_vitem!(saved: Polyhedron);

#[cfg(feature = "files")]
object!(Polyhedron);

/// Short for [`Polyhedron::new`].
#[allow(non_snake_case)]
#[track_caller]
pub fn Polyhedron(
    vertices: impl IntoIterator<Item: Into<Point>>,
    faces: impl IntoIterator<Item: IntoIterator<Item = usize>>,
) -> Polyhedron {
    Polyhedron::new(vertices, faces)
}

/// The golden ratio.
// that of `std` needs Rust 1.94
const PHI: f32 = 1.618_034;

/// `(0, ±a, ±b)`, `(±b, 0, ±a)` and `(±a, ±b, 0)`.
fn around(a: f32, b: f32) -> Vec<Vec3> {
    let signs = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let each = signs.into_iter().flat_map(|(s, t)| {
        let (a, b) = (a * s, b * t);
        [
            Vec3::new(0.0, a, b),
            Vec3::new(b, 0.0, a),
            Vec3::new(a, b, 0.0),
        ]
    });
    each.collect()
}

/// The corners of a cube of side 2.
fn cube() -> Vec<Vec3> {
    let sign = |i: usize, bit: usize| if i >> bit & 1 == 0 { 1.0 } else { -1.0 };
    (0..8)
        .map(|i| Vec3::new(sign(i, 0), sign(i, 1), sign(i, 2)))
        .collect()
}

/// Those of a dodecahedron, which are towards the faces of [`icosahedron`].
fn dodecahedron() -> Vec<Vec3> {
    let mut all = cube();
    all.extend(around(PHI, 1.0 / PHI));
    all
}

/// Those of an icosahedron, which are towards the faces of [`dodecahedron`].
fn icosahedron() -> Vec<Vec3> {
    around(1.0, PHI)
}

/// The regular solid with 4 triangles, centered at the origin and with edges this long.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let solid = Tetrahedron(2.0).fill(RED, 1.0);
/// let (a, b) = solid.edges()[0];
/// assert!((a.distance(b) - 2.0).abs() < 1e-5);
/// ```
#[allow(non_snake_case)]
pub fn Tetrahedron(edge: f32) -> Polyhedron {
    let even = |v: &Vec3| v.x * v.y * v.z > 0.0;
    let (vertices, normals) = cube().into_iter().partition::<Vec<_>, _>(even);
    Polyhedron::regular(vertices, &normals, edge)
}

/// The regular solid with 8 triangles, centered at the origin and with edges this long.
///
/// ```
/// use fernim_core::prelude::*;
///
/// assert_eq!(Octahedron(1.0).faces().len(), 8);
/// ```
#[allow(non_snake_case)]
pub fn Octahedron(edge: f32) -> Polyhedron {
    let vertices = [Vec3::X, Vec3::Y, Vec3::Z].into_iter();
    let vertices = vertices.flat_map(|v| [v, -v]).collect();
    Polyhedron::regular(vertices, &cube(), edge)
}

/// The regular solid with 12 pentagons, centered at the origin and with edges this long.
///
/// ```
/// use fernim_core::prelude::*;
///
/// assert!(Dodecahedron(1.0).faces().iter().all(|face| face.len() == 5));
/// ```
#[allow(non_snake_case)]
pub fn Dodecahedron(edge: f32) -> Polyhedron {
    Polyhedron::regular(dodecahedron(), &icosahedron(), edge)
}

/// The regular solid with 20 triangles, centered at the origin and with edges this long.
///
/// ```
/// use fernim_core::prelude::*;
///
/// assert_eq!(Icosahedron(1.0).vertices().len(), 12);
/// ```
#[allow(non_snake_case)]
pub fn Icosahedron(edge: f32) -> Polyhedron {
    Polyhedron::regular(icosahedron(), &dodecahedron(), edge)
}
