//! [`Placement`]: whether an item is in the scene or on the screen.

use super::ext::Step;
use super::{Kind, VItem};
use crate::math::arc::{ArcStep, check_arc};
use crate::math::bezier::subdivide_bezier_n;
use crate::scene::Camera;
use glam::{Vec2, Vec3};

/// Where an item is, for the [`Camera`] that looks at the scene.
///
/// The children of an item have its placement unless they have one of their own
/// ([`VItem::placement`]). With the default camera all of them look the same.
///
/// A [`Transform`](struct@crate::anim::Transform) between items of different placement
/// starts with the item where it is seen in that moment. After that it is in the
/// placement of the one it turns into. So an item of the scene that turns into one that
/// faces the camera is not seen if its center is behind the camera, even if a part of it
/// was, until the point from which it faces the camera is in front of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Placement {
    /// In the scene, seen through the camera.
    #[default]
    World,
    /// On the screen: `x` and `y` are a place in the frame, 8 units high and with
    /// the origin at its middle, wherever the camera is. `z` does nothing.
    ///
    /// It is drawn over everything in the scene that has the same
    /// [`z_index`](VItem#structfield.z_index), in the order in which it was added.
    ///
    /// Positions, such as that of `move_to` or [`VItem::to_edge`], are places in the
    /// frame too. If it is linked to a coordinate system
    /// ([`Scene::pin`](crate::scene::Scene::pin)), it goes where the system is in
    /// the scene and does not follow what the camera does to it. And linking an item to
    /// a system that is fixed on the screen does not fix the item: fix it too.
    Screen,
    /// Upright and always of the same size, as a label, at the place of the scene
    /// where its center is.
    ///
    /// What is `v` away from the center is seen `v` away from it in the frame,
    /// whatever the zoom and the distance. All of it is as near to the camera as
    /// the center, so what is in front of the center hides it. If the center is
    /// behind the camera it is not drawn.
    Facing,
}

impl VItem {
    /// Sets the placement and, if it faces the camera, that it does it from where its
    /// center is now.
    #[doc(hidden)]
    pub fn place(&mut self, placement: Option<Placement>) {
        match placement {
            Some(Placement::Screen) => Step::Fixed.on(self),
            Some(Placement::Facing) => Step::Facing.on(self),
            None | Some(Placement::World) => {
                self.set_placement(placement);
            }
        }
    }

    pub(super) fn set_placement(&mut self, placement: Option<Placement>) -> &mut Self {
        self.placement = placement;
        self.pivot = (placement == Some(Placement::Facing)).then(|| center(self));
        self
    }

    /// The point from which it faces the camera, if that is its own placement.
    pub(crate) fn faced_from(&self) -> Option<Vec3> {
        match Placed::of(self, Placed::World) {
            Placed::Facing(pivot) => Some(pivot),
            Placed::World | Placed::Screen => None,
        }
    }

    /// Sets the placement that is between those of `a` and `b`, as
    /// [`Interpolate`](super::Interpolate) does.
    #[doc(hidden)]
    pub fn place_between(&mut self, a: &VItem, b: &VItem, t: f32) {
        self.place_between_arc(a, b, t, 0.0);
    }

    /// Like [`place_between`](Self::place_between), as
    /// [`interpolate_arc`](Self::interpolate_arc) does.
    ///
    /// # Panics
    ///
    /// If `angle` is not finite or is a full turn or more, in either direction.
    #[doc(hidden)]
    #[track_caller]
    pub fn place_between_arc(&mut self, a: &VItem, b: &VItem, t: f32, angle: f32) {
        check_arc(angle);
        self.placement = if t == 0.0 { a.placement } else { b.placement };
        self.pivot = pivot_between(a, b, ArcStep::new(angle, t));
    }
}

/// The pivot between those of `a` and `b`. An item without one faces the camera from
/// its center.
pub(super) fn pivot_between(a: &VItem, b: &VItem, step: ArcStep) -> Option<Vec3> {
    if step.t == 0.0 {
        return a.pivot;
    }
    if step.t == 1.0 || b.placement != Some(Placement::Facing) || (a.pivot, b.pivot) == (None, None)
    {
        return b.pivot;
    }
    let from = |v: &VItem| v.pivot.unwrap_or_else(|| center(v));
    Some(step.between(from(a), from(b)))
}

/// The center of the points of the family that are finite.
fn center(v: &VItem) -> Vec3 {
    known_center(v).unwrap_or(Vec3::ZERO)
}

/// Like [`center`], but `None` if there are no such points.
pub(crate) fn known_center(v: &VItem) -> Option<Vec3> {
    let (lo, hi) = v.bounding_box()?;
    let whole = (lo + hi) * 0.5;
    if whole.is_finite() {
        return Some(whole);
    }
    let family = v.family();
    let points = family.iter().flat_map(|v| &v.points);
    let bounds = points
        .filter(|p| p.is_finite())
        .map(|p| (*p, *p))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
    bounds.map(|(lo, hi)| lo * 0.5 + hi * 0.5)
}

/// The placement of an item, with what it inherits.
#[derive(Clone, Copy, Debug, PartialEq)]
#[doc(hidden)]
pub enum Placed {
    World,
    Screen,
    /// From this point.
    Facing(Vec3),
}

impl Placed {
    /// That of `v`, inside of something that is `above`.
    #[doc(hidden)]
    pub fn of(v: &VItem, above: Self) -> Self {
        match v.placement {
            None => above,
            Some(Placement::World) => Self::World,
            Some(Placement::Screen) => Self::Screen,
            Some(Placement::Facing) => Self::Facing(v.pivot.unwrap_or_else(|| center(v))),
        }
    }

    /// The same, without the point.
    pub(crate) fn placement(self) -> Placement {
        match self {
            Self::World => Placement::World,
            Self::Screen => Placement::Screen,
            Self::Facing(_) => Placement::Facing,
        }
    }

    /// Gives it to `v` as its own.
    #[doc(hidden)]
    pub fn set_on(self, v: &mut VItem) {
        (v.placement, v.pivot) = match self {
            Self::World => (Some(Placement::World), None),
            Self::Screen => (Some(Placement::Screen), None),
            Self::Facing(pivot) => (Some(Placement::Facing), Some(pivot)),
        };
    }

    /// The point from which `v`, placed like this, starts to face the camera.
    fn pivot(self, v: &VItem, cam: &Camera) -> Vec3 {
        match self {
            Self::World => center(v),
            Self::Screen => cam.unproject(center(v).truncate()),
            Self::Facing(pivot) => pivot,
        }
    }

    /// Where the point `p` is seen in the frame.
    pub(crate) fn see(self, p: Vec3, cam: &Camera) -> Option<Vec2> {
        match self {
            Self::World => Some(cam.project(p)?.truncate()),
            Self::Screen => Some(p.truncate()),
            Self::Facing(c) => Some(cam.project(c)?.truncate() + (p - c).truncate()),
        }
    }

    /// The point of the scene that is seen where `p` is, as far as what this faces the
    /// camera from. That is `p` itself in the scene, and also if it is what this faces the
    /// camera from. Then it does not depend on `cam`.
    pub(crate) fn in_scene(self, p: Vec3, cam: impl FnOnce() -> Camera) -> Option<Vec3> {
        match self {
            Self::World => Some(p),
            // the center of an item is not exactly the same number
            Self::Facing(c) if p.distance(c) < 1e-4 => Some(p),
            Self::Screen | Self::Facing(_) => {
                let cam = cam();
                Self::World.unsee(self.see(p, &cam)?, 0.0, self, &cam)
            }
        }
    }

    /// How much nearer to the camera the point `p` is than what decides how far a flat
    /// item would be when it is placed like `to`, in frame units.
    fn relief(self, p: Vec3, to: Self, cam: &Camera) -> f32 {
        match (self, to) {
            (Self::World, Self::Facing(c)) => cam.nearer(p, c),
            (Self::World, _) => cam.nearer(p, cam.focus),
            (Self::Screen, _) => p.z,
            (Self::Facing(c), _) => p.z - c.z,
        }
    }

    /// The point that is seen at `at` when it is placed like this. In the scene it is
    /// `near` nearer than what `like` faces the camera from, or than the focus.
    fn unsee(self, at: Vec2, near: f32, like: Self, cam: &Camera) -> Option<Vec3> {
        match (self, like) {
            (Self::Screen, _) => Some(at.extend(near)),
            (Self::Facing(c), _) => {
                let from = cam.project(c)?.truncate();
                Some(c + (at - from).extend(near))
            }
            (Self::World, Self::Facing(c)) => cam.unproject_nearer(at, c, near),
            (Self::World, _) => cam.unproject_nearer(at, cam.focus, near),
        }
    }
}

/// `v`, which is inside of something that is `above`, as it has to be to look the
/// same through `cam` when it is where `like` is, with the placements of `like` and
/// its children, inside of something that is `to`.
///
/// Children that `like` does not have keep their placement if they have their own.
/// What the camera does not see keeps its points. Curves and images are left flat,
/// facing the camera. A mesh keeps its relief, that its light depends on, and dots too,
/// that tells which are in front. A view is not moved: it is only seen on the screen.
///
/// Returns whether something gets another placement, with a camera for which that
/// matters. It may be that nothing was moved for it.
pub(crate) fn place_like(
    v: &mut VItem,
    above: Placed,
    like: Option<&VItem>,
    to: Placed,
    cam: &Camera,
) -> bool {
    let from = Placed::of(v, above);
    let now = match like.map_or(v.placement, |like| like.placement) {
        None => to,
        Some(Placement::World) => Placed::World,
        Some(Placement::Screen) => Placed::Screen,
        Some(Placement::Facing) => Placed::Facing(from.pivot(v, cam)),
    };
    if let Some(like) = like {
        (v.placement, v.pivot) = (None, None);
        if like.placement.is_some() {
            now.set_on(v);
        }
    }
    // the default one sees everything where it is
    let mut differs = now != from && *cam != Camera::default();
    if differs && !matches!(v.kind, Kind::View { .. } | Kind::Offscreen(_)) {
        if from == Placed::World {
            divide(v, cam);
        }
        let flat = match v.kind {
            Kind::Curves | Kind::Image(_) | Kind::View { .. } | Kind::Offscreen(_) => true,
            Kind::Mesh(_) | Kind::Dots { .. } | Kind::Glow { .. } | Kind::Light(_) => false,
        };
        let place = |p: Vec3| {
            if !flat && !p.is_finite() {
                return Some(p); // a hole
            }
            let near = if flat { 0.0 } else { from.relief(p, now, cam) };
            let q = now.unsee(from.see(p, cam)?, near, from, cam)?;
            q.is_finite().then_some(q)
        };
        let points: Option<Vec<Vec3>> = v.points.iter().map(|p| place(*p)).collect();
        if let Some(points) = points {
            v.points = points;
            let pivot = v.pivot;
            v.move_references(&|p| place(p).unwrap_or(p));
            v.pivot = pivot;
            for p in &mut v.marks {
                *p = place(*p).unwrap_or(*p);
            }
        }
    }
    let likes = like.map_or(&[][..], |like| &like.children);
    for (i, child) in v.children.iter_mut().enumerate() {
        differs |= place_like(child, from, likes.get(i), now, cam);
    }
    differs
}

/// How far, in frame units, the image of a curve may be from the curve that has
/// the images of its points: a small part of a pixel.
const TOLERANCE: f32 = 1e-3;
/// Into how many pieces each curve is divided at most.
const MAX_PIECES: f32 = 64.0;

/// Divides the curves of `v`, all into as many pieces, so that the points can be
/// taken to the frame one by one. With perspective, the image of a curve is not the
/// curve of the images: the more its distance changes, the less.
fn divide(v: &mut VItem, cam: &Camera) {
    let curves = v.curves();
    if cam.fov == 0.0 || !curves.len().is_multiple_of(4) {
        return;
    }
    let error = |c: &[Vec3]| -> Option<f32> {
        let mut at = [Vec2::ZERO; 4];
        for (at, p) in at.iter_mut().zip(c) {
            *at = cam.project(*p)?.truncate();
        }
        let away = at.map(|p| p.distance(at[0]));
        let size = away.into_iter().fold(0.0, f32::max);
        let chord = at[3] - at[0];
        let bend = [at[1], at[2]].map(|p| (p - at[0]).perp_dot(chord).abs());
        if bend[0].max(bend[1]) <= 1e-5 * size * chord.length() && chord != Vec2::ZERO {
            return Some(0.0); // a line is one at any distance
        }
        let far = [0, 1, 2, 3].map(|i| cam.distance(c[i]));
        let (lo, hi) = far
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(*d), hi.max(*d)));
        // about as much as it can be
        Some((hi - lo) / lo * size / 8.0)
    };
    let errors: Option<Vec<f32>> = curves.chunks_exact(4).map(error).collect();
    // what is not seen is not taken anywhere
    let Some(errors) = errors else { return };
    // it goes down with the square of the number of pieces
    let most = errors.into_iter().fold(0.0, f32::max);
    let pieces = (most / TOLERANCE).sqrt().ceil().clamp(1.0, MAX_PIECES) as usize;
    if pieces == 1 {
        return;
    }
    let divided = |c: &[Vec3]| subdivide_bezier_n(&[c[0], c[1], c[2], c[3]], pieces);
    v.points = v.points.chunks_exact(4).flat_map(divided).collect();
    for start in &mut v.subpath_starts {
        *start *= pieces;
    }
}
