//! Triangle meshes as a camera sees them.
//!
//! An opaque mesh writes depth, so its triangles may go in any order and hide each
//! other and what is behind them, wherever they cross. One that is seen through cannot:
//! its triangles are sorted, from the farthest to the nearest, and it is drawn among the
//! flat items. So is one that is not in the scene but on the screen, or that faces the
//! camera, as all of it has the same depth.
//!
//! One that would be opaque but is [fading](fernim_core::item::Fading) also writes depth, so
//! that only its near side is seen: see [`fades_whole`].
//!
//! The light on a vertex depends on where the others are at that moment, however they
//! came to be there, so the normals are found here.

use crate::draw_list::{Command, DrawList};
use crate::project::Lens;
use crate::shade::{GradientStop, Region, finite_paint, region};
use crate::view::View;
use fernim_core::item::{Kind, MeshTopology, Paint, Picture, Placement, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::TRANSPARENT;
use glam::DVec3;

/// How far behind its place an opaque mesh is drawn, at least: in frame units as they are
/// seen there, and in units of the scene up to the focus of the camera. A curve on a
/// surface is seen although the triangles are not exactly where the surface is.
///
/// A [thin](MeshTopology::is_thin) one stays in its place, like the strokes: nothing lies on it,
/// and one that goes through it, as an axis through an arrow, would be seen over it.
pub(crate) const BACK: f64 = 0.01;
/// The width of the strokes that can lie on a mesh without going into it, however steep
/// it is seen, at 1080 px of output height. The surface at one side of a stroke may be
/// nearer than its middle: a mesh is moved back as much as it changes in half of this.
///
/// In a small output it is still 1 px and its margin, which is more of the frame: near a
/// silhouette more of what is behind is seen than in a large one.
pub(crate) const LYING: f32 = 4.0;

/// A triangle is of something round if the unit normals of its vertices differ less than
/// the first, and it goes from one side of an edge to the other if two of them differ more
/// than the second.
const ROUND: [f64; 2] = [0.5, 1.0];
/// The sine of the angle from which a triangle is seen too steep for its place to matter.
const GRAZING: f64 = 0.1;

/// Vertices in the same place share their normal if what they add up to is at least this
/// fraction of all that they add. If it is less, some are the other way around, as those
/// at the seam of a Möbius strip.
const AGREE: f64 = 0.25;

/// Vertices are in the same place if they are nearer than this fraction of the size of the mesh.
const JOINED: f64 = 1e-4;

/// A vertex of a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MeshVertex {
    /// Where it is for the GPU, not divided by `w`.
    pub clip: [f32; 4],
    /// sRGB, not premultiplied. With a gradient, only the alpha matters and multiplies
    /// that of its stops.
    pub color: [f32; 4],
    /// In the axes of the camera, or zero if it is not known.
    pub normal: [f32; 3],
    /// See [`Vertex`](crate::tess::Vertex), like the next one.
    pub t: f32,
    pub stops: [u32; 2],
    /// Where it is for the lights, in the space of the camera.
    pub at: [f32; 3],
    /// How much it shines.
    pub shine: f32,
    /// Where the lights on it are.
    pub lit: u32,
    /// Where it is in the images that paint it, from the upper left corner. If there are, the
    /// first of the stops is what each one does, and those of the rest come after.
    pub place: [f32; 2],
}

impl MeshVertex {
    /// Size in bytes of one vertex as written by `DrawList::write_mesh_bytes`: position
    /// 16, color 16, normal 12, t 4, stops 8, place 12, shine 4, lights 4, place in the images
    /// 8.
    pub const STRIDE: usize = 84;

    /// What the GPU gets, in the order of its fields.
    pub fn words(&self) -> [u32; Self::STRIDE / 4] {
        let f = f32::to_bits;
        let Self {
            clip: [x, y, z, w],
            color: [r, g, b, a],
            normal: [nx, ny, nz],
            t,
            stops: [first, count],
            at: [ax, ay, az],
            shine,
            lit,
            place: [u, v],
        } = *self;
        [
            f(x),
            f(y),
            f(z),
            f(w),
            f(r),
            f(g),
            f(b),
            f(a),
            f(nx),
            f(ny),
            f(nz),
            f(t),
            first,
            count,
            f(ax),
            f(ay),
            f(az),
            f(shine),
            lit,
            f(u),
            f(v),
        ]
    }
}

/// The topology of `item` if it is a mesh.
pub(crate) fn topology(item: &VItem) -> Option<&MeshTopology> {
    match &item.kind {
        Kind::Mesh(topology) => Some(topology),
        _ => None,
    }
}

/// Whether `item`, a mesh, can be drawn: it has as many points as its topology says and
/// a fill with finite numbers.
pub(crate) fn draws(item: &VItem, topology: &MeshTopology) -> bool {
    item.points.len() == topology.vertices()
        && !topology.triangles().is_empty()
        && item.has_fill()
        && item.fill.opacity.is_finite()
        && finite_paint(&item.fill.paint)
}

/// The colors of the vertices of a mesh with this paint, and that of the rest, if each
/// has its own.
fn of_each(paint: &Paint) -> Option<(&[Color], Color)> {
    match paint {
        Paint::PerPoint(colors) => Some((colors, *colors.last()?)),
        _ => None,
    }
}

/// What each of the images of `picture` does, if all of it has this opacity: how much of the
/// whole it is, times its own.
fn parts_of(picture: &Picture, opacity: f32) -> GradientStop {
    let mut alphas = picture.layers().iter().map(|l| {
        let alpha = l.part * l.alpha.clamp(0.0, 1.0) * opacity;
        alpha.clamp(0.0, 1.0)
    });
    let mut next = || alphas.next().unwrap_or(0.0);
    let color = [next(), next(), 0.0, 0.0];
    GradientStop { color, at: 0.0 }
}

/// Whether `item` is a mesh in the scene of which nothing is seen through.
pub(crate) fn is_opaque(item: &VItem) -> bool {
    is_in_scene(item) && hides_with(item, 1.0)
}

/// Whether each point of `item` is in its own place of the scene, and has its own depth.
pub(crate) fn is_in_scene(item: &VItem) -> bool {
    matches!(item.placement, None | Some(Placement::World))
}

/// Whether `item` is a mesh that comes in or goes away, and nothing is seen through it when
/// all of it is there. It is drawn as it is then, but with its opacity.
pub(crate) fn fades_whole(item: &VItem) -> bool {
    let fading = item.fading;
    fading.is_some_and(|fading| hides_with(item, fading.amount()))
}

/// Whether nothing would be seen through `item`, a mesh, if this opacity was a whole one.
fn hides_with(item: &VItem, whole: f32) -> bool {
    let Some(topology) = topology(item) else {
        return false;
    };
    let is_solid = |c: &Color| c.3 >= 1.0;
    item.fill.opacity >= whole
        && match &item.fill.paint {
            Paint::Image(picture) if topology.has_image_places() => picture.is_opaque(),
            Paint::PerPoint(colors) => colors.iter().take(topology.vertices()).all(is_solid),
            Paint::Linear { stops, .. } => stops.iter().all(|(_, c)| is_solid(c)),
            paint => is_solid(&paint.color()),
        }
}

/// The normal of each vertex, of any length: the sum of those of the triangles around it,
/// each as long as twice its area. Zero if there is none.
///
/// It is that of the side from which the triangles go counterclockwise.
fn normals(points: &[DVec3], topology: &MeshTopology) -> Vec<DVec3> {
    let mut normals = vec![DVec3::ZERO; points.len()];
    for triangle in topology.all_triangles() {
        let [a, b, c] = triangle.map(|i| points[i as usize]);
        let normal = (b - a).cross(c - a);
        if normal.is_finite() {
            for i in triangle {
                normals[*i as usize] += normal;
            }
        }
    }
    for place in topology.joined() {
        let own: Vec<DVec3> = place.iter().map(|i| normals[*i as usize]).collect();
        let sum: DVec3 = own.iter().sum();
        let agree = sum.length() >= AGREE * own.iter().map(|n| n.length()).sum::<f64>();
        for (i, n) in place.iter().zip(&own) {
            let side = |m: &DVec3| if n.dot(*m) < 0.0 { -*m } else { *m };
            normals[*i as usize] = if agree {
                sum
            } else {
                own.iter().map(side).sum()
            };
        }
    }
    normals
}

/// Which way the outside is, if these points go around some inside and the camera is out of it:
/// `1` if it is where the normals of the triangles go, and `-1` if it is the other side.
fn outside(points: &[DVec3], topology: &MeshTopology, lens: &Lens) -> Option<f64> {
    let first = *points.first().filter(|_| topology.closes())?;
    let mut size = 0.0_f64;
    let mut inside = 0.0;
    for triangle in topology.triangles() {
        let [a, b, c] = triangle.map(|i| points[i as usize] - first);
        size = size.max(a.abs().max_element());
        inside += a.dot(b.cross(c));
    }
    // a ball that is unrolled is open
    let is_joined = |place: &Vec<u32>| {
        let mut all = place.iter().map(|i| points[*i as usize]);
        let first = all.next().unwrap_or_default();
        all.all(|p| p.distance(first) <= JOINED * size)
    };
    let is_right = inside.is_finite() && inside != 0.0 && topology.joined().iter().all(is_joined);
    // without perspective, the camera is out of everything
    let camera = DVec3::Z / lens.perspective();
    let (lo, hi) = (points.iter()).fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let is_out = camera.cmplt(lo).any() || camera.cmpgt(hi).any();
    (is_right && is_out).then(|| inside.signum())
}

/// How far the triangles around each vertex may be from the round surface that they stand
/// for: on the side its normal points to, and on the other one.
///
/// Between two points at a distance `d`, a curve goes away from the straight line by an
/// eighth of `d` times what its normal turns, and a surface from a triangle, in its middle,
/// by a sixth at most. As what turns more than [`ROUND`] says is not round, no result is
/// more than a twelfth of the longest side of a triangle.
///
/// The normals must be unit vectors, or zero.
fn gaps(points: &[DVec3], normals: &[DVec3], topology: &MeshTopology) -> Vec<[f64; 2]> {
    let mut gaps = vec![[0.0_f64; 2]; points.len()];
    let [round, corner] = ROUND;
    for triangle in topology.all_triangles() {
        let corners = triangle.map(|i| i as usize);
        let mut most = [0.0_f64; 2];
        let mut trust = 1.0_f64;
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (i, j) = (corners[i], corners[j]);
            let turn = normals[j] - normals[i];
            trust = trust.min((corner - turn.length()) / (corner - round));
            let gap = (points[i] - points[j]).dot(turn) / 6.0;
            // `max` leaves out what is not a number
            if gap.is_finite() {
                most = [most[0].max(gap), most[1].max(-gap)];
            }
        }
        let most = most.map(|gap| gap * trust.max(0.0));
        for i in corners {
            gaps[i] = [gaps[i][0].max(most[0]), gaps[i][1].max(most[1])];
        }
    }
    gaps
}

/// How far back a vertex of an opaque mesh goes, for [`Lens::clip`].
fn back(q: DVec3, normal: DVec3, [front, behind]: [f64; 2], lens: &Lens) -> f64 {
    let (toward, distance) = lens.toward(q);
    let sine = normal.dot(toward);
    // the triangles matter only where they are nearer to the camera than the surface
    let gap = if sine > 0.0 { front } else { behind };
    let sine = sine.abs();
    // how far that is along the line of sight, and nothing if the triangle is on it, so
    // that nothing jumps when its other side is seen
    let along = if sine > GRAZING {
        gap / sine
    } else {
        gap * sine / (GRAZING * GRAZING)
    };
    (along / distance).max(BACK * lens.closeness(q))
}

/// Whether all these places, as the GPU has them, are out of what `lens` sees, at the same
/// side of it. Those that are not finite do not count.
pub(crate) fn out_of_view<'a>(
    clips: impl Iterator<Item = &'a [f32; 4]> + Clone,
    lens: &Lens,
    view: &View,
) -> bool {
    let [lo, hi] = lens.limits(view);
    let is_out = |side: usize, [x, y, z, w]: [f32; 4]| match side {
        0 => x > hi[0] * w,
        1 => x < lo[0] * w,
        2 => y > hi[1] * w,
        3 => y < lo[1] * w,
        4 => z > w,
        _ => z < 0.0,
    };
    (0..6).any(|side| {
        clips
            .clone()
            .all(|clip| !clip[0].is_finite() || is_out(side, *clip))
    })
}

impl DrawList {
    /// Appends `item`, a mesh that can be drawn, as seen through `lens`.
    ///
    /// Those of its triangles with a vertex that is not finite, or that an `f32` cannot
    /// take to the frame, are not drawn.
    pub(crate) fn append_mesh(
        &mut self,
        item: &VItem,
        topology: &MeshTopology,
        lens: &Lens,
        view: &View,
    ) {
        let fades = fades_whole(item);
        let opaque = is_opaque(item) || fades;
        let lens = &if fades { lens.with_relief() } else { *lens };
        let points: Vec<DVec3> = item.points.iter().map(|p| lens.place(*p)).collect();
        let opacity = item.fill.opacity.clamp(0.0, 1.0);
        let stops_before = self.stops.len();
        let nothing = Paint::Solid(TRANSPARENT);
        let picture = match &item.fill.paint {
            Paint::Image(picture) if topology.has_image_places() => Some(picture),
            _ => None,
        };
        // what there is besides the images
        let (paint, part) = match picture {
            Some(picture) => picture.color().unwrap_or((&nothing, 0.0)),
            None => (&item.fill.paint, 1.0),
        };
        if let Some(picture) = picture {
            self.stops.push(parts_of(picture, opacity));
        }
        let first_stop = self.stops.len() as u32;
        let opacity = opacity * part.clamp(0.0, 1.0);
        let region = region(paint, lens.gradient(paint), opacity, &mut self.stops);
        let of_each = of_each(paint);
        let color = |c: Color| {
            let [r, g, b, a] = c.to_array().map(|v| v.clamp(0.0, 1.0));
            [r, g, b, a * opacity]
        };
        let shine = item.fill.shine;
        let shine = if shine > 0.0 { shine.min(1.0) } else { 0.0 };
        let normals = normals(&points, topology).into_iter();
        let normals: Vec<DVec3> = normals.map(|n| n.normalize_or_zero()).collect();
        let lets_lie = (opaque || lens.crossing) && !topology.is_thin();
        let gaps = lets_lie.then(|| gaps(&points, &normals, topology));
        let vertex = |(i, (q, normal)): (usize, (&DVec3, &DVec3))| {
            let gap = gaps.as_ref().map(|gaps| gaps[i]);
            let back = gap.map_or(0.0, |gap| back(*q, *normal, gap, lens));
            let clip = lens.clip(*q, back, view);
            let normal = normal.as_vec3().to_array();
            let (color, t, stops) = match (of_each, &region) {
                (Some((own, last)), _) => (color(*own.get(i).unwrap_or(&last)), 0.0, [0; 2]),
                (_, Region::Solid(c)) => (color(*c), 0.0, [0; 2]),
                (_, Region::Linear(ramp)) => {
                    ([0.0, 0.0, 0.0, opacity], ramp.t(*q), ramp.gradient.stops)
                }
            };
            let seen = clip.iter().all(|v| v.is_finite()) && t.is_finite();
            let (stops, place) = match picture {
                Some(_) => {
                    let (x, y) = topology.image_place(i).unwrap_or_default();
                    ([first_stop - 1, stops[1]], [x, y])
                }
                None => (stops, [0.0; 2]),
            };
            MeshVertex {
                clip: if seen { clip } else { [f32::NAN; 4] },
                color,
                normal,
                t,
                stops,
                at: lens.lit_place(*q).as_vec3().to_array(),
                shine,
                lit: lens.lit[0],
                place,
            }
        };
        let vertices = points.iter().zip(&normals).enumerate().map(vertex);
        let mut vertices: Vec<MeshVertex> = vertices.collect();
        let is_seen = |v: &MeshVertex| v.clip[0].is_finite();
        let whole = |t: &&[u32; 3]| t.iter().all(|i| is_seen(&vertices[*i as usize]));
        let mut triangles: Vec<[u32; 3]> =
            topology.triangles().iter().filter(whole).copied().collect();
        // What is behind the edges of a solid is almost as near as what is seen, and would win in
        // some pixels. Through what is not opaque, it is seen.
        if opaque && let Some(outside) = outside(&points, topology, lens) {
            triangles.retain(|t| {
                let [a, b, c] = t.map(|i| points[i as usize]);
                let normal = (b - a).cross(c - a) * outside;
                normal.dot(lens.toward(a).0) >= 0.0
            });
        }
        if triangles.is_empty() || out_of_view(vertices.iter().map(|v| &v.clip), lens, view) {
            self.stops.truncate(stops_before);
            return;
        }
        for v in vertices.iter_mut().filter(|v| !is_seen(v)) {
            // no triangle has it
            v.clip = [0.0; 4];
        }
        if !opaque {
            let farness = |t: [u32; 3]| {
                let [a, b, c] = t.map(|i| points[i as usize]);
                (lens.farness((a + b + c) / 3.0), t)
            };
            let mut sorted: Vec<(f64, [u32; 3])> = triangles.into_iter().map(farness).collect();
            sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
            triangles = sorted.into_iter().map(|(_, t)| t).collect();
        }
        let first = self.mesh_vertices.len() as u32;
        let start = self.indices.len();
        self.mesh_vertices.extend(vertices);
        self.indices
            .extend(triangles.iter().flatten().map(|i| first + i));
        self.writes_depth |= opaque;
        // nothing lies on one that is not in the scene
        let thin = topology.is_thin() || fades && !is_in_scene(item);
        let images = picture.map(|picture| {
            let of = |i: usize| picture.layers().get(i).or(picture.layers().first());
            [0, 1].map(|i| of(i).map_or(0, |layer| self.image_of(&layer.pixels)))
        });
        self.draw_from(start, |range| Command::Mesh {
            range,
            opaque,
            thin,
            images,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::item::Fading;
    use fernim_core::prelude::*;

    fn list(phi: f32, f: impl Fn(&mut Scene)) -> DrawList {
        let mut sc = Scene::new(SceneConfig::default());
        f(&mut sc);
        let cam = sc.camera();
        sc.set(cam, |c| (c.theta, c.phi, c.fov) = (0.3, phi, 0.6));
        let view = View {
            width: 1920,
            height: 1080,
        };
        DrawList::build(&sc.finish().frame_at(0.0).unwrap(), &view)
    }

    #[test]
    fn only_what_is_opaque_writes_depth() {
        let drawn = |v: VItem| {
            let list = list(0.0, |sc| {
                sc.add(Square::new(1.0).fill(RED, 1.0));
                sc.add(v.clone());
                // on the same plane as the first
                sc.add(Square::new(1.0).fill(RED, 1.0));
            });
            let meshes = list.commands.iter().map(|c| match c {
                Command::NewLayer => 'n',
                Command::Flat(_) => 'f',
                Command::Mesh { opaque: true, .. } => 'o',
                Command::Mesh { opaque: false, .. } => 't',
                Command::Depth { .. } => 'd',
                Command::Image { .. } | Command::Dots(_) => '?',
                Command::Clip(_) | Command::Effect(_) | Command::Crossing(_) => '?',
            });
            (meshes.collect::<String>(), list.writes_depth)
        };
        let ball = |paint: Paint, opacity: f32| {
            let mut v = Sphere::new(1.0).fill(paint, opacity).build();
            v.root_mut().shift(OUT * 3.0);
            v
        };
        let seen_through = [
            ball(RED.into(), 0.99),
            ball(Color::new(1.0, 0.0, 0.0, 0.5).into(), 1.0),
            ball(Paint::gradient(LEFT, RIGHT, [RED, TRANSPARENT]), 1.0),
            ball(Paint::per_point([RED, TRANSPARENT]), 1.0),
            ball(RED.into(), 1.0).fixed(),
            ball(RED.into(), 1.0).facing(),
        ];
        for v in seen_through {
            assert_eq!(drawn(v), ("ft".into(), false));
        }
        let many = (0..5000).map(|i| if i < 65 * 33 { RED } else { TRANSPARENT });
        let opaque = [
            ball(RED.into(), 1.0),
            ball(RED.into(), 1.5),
            ball(Paint::gradient(LEFT, RIGHT, [RED, BLUE]), 1.0),
            ball(Paint::per_point(many), 1.0),
        ];
        for v in opaque {
            assert_eq!(drawn(v), ("of".into(), true));
        }
        // out of the view, on each side of it and behind the camera
        for to in [LEFT, RIGHT, UP, DOWN, OUT] {
            let mut v = ball(RED.into(), 1.0);
            v.root_mut().shift(to * 40.0);
            assert_eq!(drawn(v), ("f".into(), false), "{to}");
        }
    }

    /// All the solids that fade together are in the depth before any is drawn, and only while
    /// what fades with them is.
    #[test]
    fn solids_that_fade_are_drawn_as_one() {
        let ball = |x: f32, fading: Option<Fading>| {
            let mut v = Sphere::new(1.0).fill(RED, 1.0).build();
            v.root_mut().shift(RIGHT * x);
            fading.map(|by| v.fade(by));
            v
        };
        let flat = |z: f32, fading: Option<Fading>| {
            let mut v = Square::new(1.0).fill(RED, 1.0).stroke(RED, 0.0).build();
            v.root_mut().shift(OUT * z);
            fading.map(|by| v.fade(by));
            v
        };
        let drawn = |items: &[VItem]| {
            let list = list(0.0, |sc| {
                for v in items {
                    sc.add(v.clone());
                }
            });
            let name = |c: &Command| match c {
                Command::NewLayer => 'n',
                Command::Flat(_) => 'f',
                Command::Depth { .. } => 'd',
                Command::Mesh { opaque: true, .. } => 'o',
                Command::Crossing(_) => 'x',
                _ => '?',
            };
            assert!(list.writes_depth);
            list.commands.iter().map(name).collect::<String>()
        };
        let [some, less] = [Some(Fading::In(0.5)), Some(Fading::In(0.4))];
        let left = Some(Fading::Out(0.5));
        assert_eq!(drawn(&[ball(0.0, some)]), "do");
        assert_eq!(drawn(&[ball(0.0, some), ball(1.0, some)]), "ddoo");
        // each one on its own, and what comes in is not with what goes away
        for other in [less, left] {
            assert_eq!(drawn(&[ball(0.0, some), ball(3.0, other)]), "dondo");
            // unless they cross
            assert_eq!(drawn(&[ball(0.0, some), ball(1.0, other)]), "x");
        }
        // the opaque ones are still there, but not what has faded, for what comes after
        let stays = [ball(3.0, None), ball(0.0, some), flat(2.0, None)];
        assert_eq!(drawn(&stays), "odondf");
        assert_eq!(drawn(&[stays[1].clone(), flat(-2.0, None)]), "fdo");
        // what fades with a solid goes after it, and what is on the screen is over all of it
        assert_eq!(drawn(&[flat(-2.0, some), ball(0.0, some)]), "dof");
        let title = flat(0.0, None).fixed();
        assert_eq!(drawn(&[ball(0.0, some), title]), "dof");
        // nothing changes if what fades is not seen
        assert_eq!(
            drawn(&[ball(3.0, None), ball(90.0, some), flat(2.0, None)]),
            "of"
        );
    }

    #[test]
    fn normals_go_across_a_seam() {
        let normals = |v: &VItem| {
            let points: Vec<DVec3> = v.points.iter().map(|p| p.as_dvec3()).collect();
            normals(&points, topology(v).expect("it is a mesh"))
        };
        let ball = Sphere::new(2.0).resolution(24, 12).build();
        for (n, p) in normals(&ball).iter().zip(&ball.points) {
            assert!(n.normalize().dot(p.as_dvec3() / 2.0) > 0.995, "{n} at {p}");
        }
        // with half a turn, the other end of the seam has the opposite one
        let strip = Surface::new(|u, v| {
            let (sin, cos) = (PI * u).sin_cos();
            let out = Vec3::new((TAU * u).cos(), (TAU * u).sin(), 0.0);
            out * (2.0 + v * cos) + OUT * v * sin
        });
        let strip = strip.v_range(-0.5..=0.5).resolution(60, 4).build();
        let all = normals(&strip);
        for j in 0..5 {
            let row = &all[61 * j..61 * (j + 1)];
            assert!(row[0].normalize().dot(row[1].normalize()) > 0.98);
            assert!(row[60].normalize().dot(row[59].normalize()) > 0.98);
        }
    }

    /// Nothing that a mesh may hide a part of goes from one depth to another at once.
    #[test]
    fn depth_does_not_jump_when_the_camera_turns() {
        let mut saddle = Circle::new(1.5).fill(RED, 1.0).stroke(RED, 0.0).build();
        saddle.apply_fn(&|p| p + OUT * 0.1 * (p.x * p.x - p.y * p.y));
        let figures: [VItem; 5] = [
            Circle::new(1.5).stroke(RED, 6.0).build(),
            Circle::new(0.05).stroke(RED, 30.0).build(),
            Square::new(0.3).stroke(RED, 60.0).build(),
            Line::new(LEFT, UP).stroke(RED, 60.0).build(),
            saddle,
        ];
        for (n, figure) in figures.into_iter().enumerate() {
            let scene = |sc: &mut Scene| {
                sc.add(figure.clone());
                sc.add(Sphere::new(0.5));
                let bowl = |u: f32, v: f32| Vec3::new(u, v, 0.3 * (u * u + v * v));
                let bowl = Surface::new(bowl).u_range(-2.0..=2.0).v_range(-2.0..=2.0);
                sc.add(bowl.resolution(8, 8));
            };
            let mut last: Option<DrawList> = None;
            let mut worst = (0.0_f32, 0.0);
            let mut worst_of_meshes = (0.0_f32, 0.0);
            let mut compared = 0;
            for i in 0..600 {
                let phi = 60.0 + i as f32 * 0.1;
                let now = list(phi * DEGREES, scene);
                if let Some(last) = &last {
                    assert_eq!(last.mesh_vertices.len(), now.mesh_vertices.len());
                    for (a, b) in last.mesh_vertices.iter().zip(&now.mesh_vertices) {
                        let [a, b] = [a, b].map(|v| v.clip[2] / v.clip[3]);
                        let jump = (a - b).abs();
                        if jump > worst_of_meshes.0 {
                            worst_of_meshes = (jump, phi);
                        }
                    }
                }
                if let Some(last) = last.filter(|l| l.vertices.len() == now.vertices.len()) {
                    compared += 1;
                    for (a, b) in last.vertices.iter().zip(&now.vertices) {
                        let jump = (a.pos[2] - b.pos[2]).abs();
                        if jump > worst.0 {
                            worst = (jump, phi);
                        }
                    }
                }
                last = Some(now);
            }
            // of 599: the others have more vertices, or fewer, than the one before
            assert!(compared > 500, "{n}: {compared}");
            // some 0.2 units
            assert!(worst.0 < 1.5e-4, "{n}: {} at {}", worst.0, worst.1);
            let (jump, phi) = worst_of_meshes;
            assert!(jump < 2e-5, "{n}: the meshes, {jump} at {phi}");
        }
    }
}
