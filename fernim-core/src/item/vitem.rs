//! [`VItem`]: a drawable item made of points, usually those of curves, with stroke, fill and children.

use super::bend::divide_bent;
use super::ext::{Done, Step};
use super::fading::Fading;
use super::interpolate::respread;
use super::kind::{Kind, MeshTopology, Pixels};
use super::light::LampShape;
use super::matrix::IntoMatrix;
use super::placement::Placement;
use super::point::{HasEdges, Point};
use super::rod::Rod;
use super::style::{Cap, Fill, FillRule, IntoPaint, Join, Stroke};
use super::{Visual, for_family_mut};
use crate::math::bezier::subdivide_bezier_n;
use crate::math::consts::{BLACK, OUT, TRANSPARENT};
use crate::scene::{Camera, FrameRect};
use glam::{Mat3, Quat, Vec3};
use std::ops::Range;
use std::sync::Arc;

/// A drawable item: points, what they are ([`Kind`]), a style and children.
///
/// In all the shapes the points are those of cubic Bézier curves, 4 per curve,
/// and `subpath_starts` holds the index where each subpath begins in `points`.
/// Children are full items with their own style; geometric operations
/// (`shift`, `scale`, ...) apply to the whole family.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let mut v = VItem::empty();
/// v.start_new_path(ORIGIN);
/// v.add_line_to(RIGHT);
/// assert_eq!(v.points.len(), 4);
/// v.add_line_to(UP); // it starts where the other curve ends
/// assert_eq!(v.points.len(), 8);
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct VItem {
    /// What [`points`](VItem#structfield.points) are: curves, unless told otherwise.
    pub kind: Kind,
    /// The points of the item. Those of curves are Bézier control points, 4 per curve.
    pub points: Vec<Vec3>,
    /// Index in `points` where each subpath starts.
    pub subpath_starts: Vec<usize>,
    /// How the outline is drawn.
    pub stroke: Stroke,
    /// How the inside is drawn.
    pub fill: Fill,
    /// An outline behind the item, so that a text can be read over a graph.
    /// Only [curves](Kind::Curves) have one: with other points it is not drawn.
    ///
    /// It is as wide as its stroke and centered on the outline of the item, so
    /// half of it shows around a filled figure. The backdrops of a whole family
    /// are drawn before any of its members: that of a letter does not cover the
    /// letter before.
    ///
    /// Fades and [`match_style`](VItem::match_style) include it, and it appears
    /// with the fill in [`Create`](struct@crate::anim::Create) and
    /// [`Write`](struct@crate::anim::Write).
    ///
    /// ```
    /// use fernim_core::item::RenderList;
    /// use fernim_core::prelude::*;
    ///
    /// let sq = Square(1.0).fill(WHITE, 1.0).backdrop(BLACK, 8.0).build();
    /// let mut out = RenderList::default();
    /// sq.render(&mut out);
    /// assert_eq!(out.items()[0].stroke, Stroke::new(BLACK, 8.0));
    /// assert_eq!(out.items()[1].fill, sq.fill);
    /// ```
    pub backdrop: Option<Stroke>,
    /// Drawing order; higher values are drawn on top, whatever their distance to
    /// the camera.
    ///
    /// Among items with the same value, the nearest to the camera is on top: also
    /// with the default one, `shift(OUT)` takes an item in front of those added
    /// later. On the same plane, the last that was added is on top. What is
    /// [fixed](Placement::Screen) on the screen is over the rest with its value.
    pub z_index: i32,
    /// Reference points that move with the item and are never drawn.
    ///
    /// Every transformation moves them, so they tell where an item is even when
    /// it is half drawn or has no stroke. The bounding box, `Create`, `Write`
    /// and styles leave them alone. Interpolation blends them if both sides
    /// have the same number, and keeps the first side's otherwise.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut v = VItem::from(Square(1.0));
    /// v.marks = vec![ORIGIN];
    /// assert_eq!(v.shift(UP).marks, [UP]);
    /// ```
    pub marks: Vec<Vec3>,
    /// Whether it is in the scene or on the screen. Without one it is that of its
    /// parent, and of an item without a parent it is [`Placement::World`].
    ///
    /// [`fixed`](super::ItemExt::fixed) and [`facing`](super::ItemExt::facing)
    /// set it. If it is set to [`Placement::Facing`] by hand, the item faces the
    /// camera from the center that it has in each moment.
    pub placement: Option<Placement>,
    /// The point of the scene from which it faces the camera, if its placement is
    /// [`Placement::Facing`]. Without it, it is the center of the family.
    #[doc(hidden)]
    pub pivot: Option<Vec3>,
    /// How much there is of it, while an animation brings it in or takes it out. It is `None`
    /// when all of it is there, however translucent it is.
    ///
    /// [`fade`](VItem::fade) sets it.
    pub fading: Option<Fading>,
    /// Child items.
    pub children: Vec<VItem>,
    /// Whether it holds what was drawn by the points of its parent, which has
    /// none while it turns into another [`Kind`]. The first two children of
    /// such a parent are like this. Paths to parts do not count them.
    ///
    /// It says nothing about how the item looks, so `==` leaves it out.
    pub(crate) stand_in: bool,
    /// How much of it goes with the right side of the frame, or with the left one if it is
    /// negative: see [`VItem::to_edge`]. Its points are where they are in a video of 16:9, and
    /// in one that is wider by `2 * d` they are `pull * d` to the right. It is `0` once it is in
    /// a scene, which moves it there.
    ///
    /// `==` leaves it out: two items that are in the same place are the same.
    pub(crate) pull: f32,
    /// What was done to it since it was drawn. As with `made`, it is not part of how it looks.
    pub(crate) done: Option<Arc<Done>>,
    /// What it was made with, for a file. It is not part of how it looks, so `==` leaves it out.
    #[cfg(feature = "files")]
    pub(crate) made: Option<Arc<crate::file::Made>>,
}

impl PartialEq for VItem {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            kind,
            points,
            subpath_starts,
            stroke,
            fill,
            backdrop,
            z_index,
            marks,
            placement,
            pivot,
            fading,
            children,
            stand_in: _,
            pull: _,
            done: _,
            #[cfg(feature = "files")]
                made: _,
        } = self;
        *kind == other.kind
            && *points == other.points
            && *subpath_starts == other.subpath_starts
            && *stroke == other.stroke
            && *fill == other.fill
            && *backdrop == other.backdrop
            && *z_index == other.z_index
            && *marks == other.marks
            && *placement == other.placement
            && *pivot == other.pivot
            && *fading == other.fading
            && *children == other.children
    }
}

impl Default for VItem {
    /// A pointless item with a white stroke of width 4 and a transparent fill.
    fn default() -> Self {
        Self {
            kind: Kind::Curves,
            points: Vec::new(),
            subpath_starts: vec![0],
            stroke: Stroke::default(),
            fill: Fill::default(),
            backdrop: None,
            z_index: 0,
            marks: Vec::new(),
            placement: None,
            pivot: None,
            fading: None,
            children: Vec::new(),
            stand_in: false,
            pull: 0.0,
            done: None,
            #[cfg(feature = "files")]
            made: None,
        }
    }
}

// Construction and family

impl VItem {
    /// Creates an item with no points and default style.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// assert!(VItem::empty().bounding_box().is_none());
    /// ```
    pub fn empty() -> Self {
        Self::default()
    }

    /// Creates an item with no points whose children are `children`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let g = VItem::group(vec![Circle(1.0).build(), Square(1.0).build()]);
    /// assert_eq!(g.children.len(), 2);
    /// ```
    pub fn group(children: Vec<VItem>) -> Self {
        Self {
            children,
            ..Self::default()
        }
    }

    /// Creates a triangle mesh with its vertices at `points`, blue and opaque. If
    /// they are not as many as those of `topology` it draws nothing. Several items can
    /// share a topology in an [`Arc`].
    ///
    /// See [`MeshTopology`] for an example, and [`Surface`](struct@super::Surface) for the
    /// mesh of a function.
    pub fn mesh(points: Vec<Vec3>, topology: impl Into<Arc<MeshTopology>>) -> Self {
        Self {
            kind: Kind::Mesh(topology.into()),
            points,
            stroke: Stroke::new(TRANSPARENT, 0.0),
            fill: Fill::of_mesh(),
            ..Self::default()
        }
    }

    /// Creates a rectangle, centered on the screen and fixed there, in which the scene is
    /// seen by `camera`: a [`Kind::View`]. It is black behind the scene and has no stroke.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.add(Circle(0.1).move_to(RIGHT));
    /// // two units of the scene, around the circle, in the upper left corner
    /// let mut near = Camera::default();
    /// (near.focus, near.height) = (RIGHT, 2.0);
    /// let view = VItem::view(near, 4.0, 3.0).stroke(WHITE, 2.0);
    /// sc.add(view.shift(LEFT * 4.5 + UP * 2.0));
    /// ```
    pub fn view(camera: Camera, width: f32, height: f32) -> Self {
        let corner = |x: f32, y: f32| Vec3::new(x * width, y * height, 0.0);
        Self {
            kind: Kind::View { camera },
            points: vec![
                corner(-0.5, 0.5),
                corner(0.5, 0.5),
                corner(0.5, -0.5),
                corner(-0.5, -0.5),
            ],
            stroke: Stroke::new(TRANSPARENT, 0.0),
            fill: Fill::new(BLACK, 1.0),
            placement: Some(Placement::Screen),
            ..Self::default()
        }
    }

    /// Appends a child.
    pub fn add(&mut self, child: VItem) -> &mut Self {
        self.children.push(child);
        self
    }

    /// This item followed by all its descendants (depth-first).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let g = vgroup![Circle(1.0), Square(1.0)];
    /// assert_eq!(g.family().len(), 3);
    /// ```
    pub fn family(&self) -> Vec<&VItem> {
        let mut out = vec![self];
        for c in &self.children {
            out.extend(c.family());
        }
        out
    }

    /// Gives the pixels `now` to the first image of the family that `is_it`.
    #[doc(hidden)]
    pub fn swap_image(&mut self, is_it: &dyn Fn(&Arc<Pixels>) -> bool, now: &Arc<Pixels>) -> bool {
        if self.kind.image().is_some_and(is_it) {
            self.kind = Kind::Image(now.clone());
            return true;
        }
        self.children.iter_mut().any(|c| c.swap_image(is_it, now))
    }

    /// The points if they are those of [curves](Kind::Curves), 4 per curve, and
    /// none if they are something else.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let sq = Square(1.0).build();
    /// assert_eq!(sq.curves().chunks_exact(4).count(), 4);
    /// ```
    pub fn curves(&self) -> &[Vec3] {
        if self.kind.is_curves() {
            &self.points
        } else {
            &[]
        }
    }

    /// Whether it only carries children: it has no points, and none of them is
    /// there in place of its points.
    #[doc(hidden)]
    pub fn is_group(&self) -> bool {
        self.points.is_empty() && self.stand_ins() == 0
    }

    /// The children that paths to parts count: all but those that stand for
    /// the points of this item while it turns into another kind.
    #[doc(hidden)]
    pub fn own_children(&self) -> &[VItem] {
        &self.children[self.stand_ins()..]
    }

    /// Mutable version of [`own_children`](Self::own_children).
    #[doc(hidden)]
    pub fn own_children_mut(&mut self) -> &mut [VItem] {
        let first = self.stand_ins();
        &mut self.children[first..]
    }

    /// How many of the first children are there in place of the points.
    pub(crate) fn stand_ins(&self) -> usize {
        self.children.iter().take_while(|c| c.stand_in).count()
    }

    /// Whether the stroke is visible. Only that of [curves](Kind::Curves) and of a
    /// [view](Kind::View) may be.
    pub fn has_stroke(&self) -> bool {
        self.kind.has_outline() && self.stroke.width > 0.0 && self.stroke.paint.is_visible()
    }

    /// Whether the fill is visible: the item has points, and both the alpha of
    /// the fill's paint and its opacity are greater than `0`. Of a list of
    /// colors, [curves](Kind::Curves) are filled with the first one, and other
    /// points take one each. An [image](Kind::Image) and a [view](Kind::View) do not look
    /// at the paint.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let sq = VItem::from(Square(1.0).fill(RED, 0.5));
    /// assert!(sq.has_fill());
    /// let mut clear = sq.clone();
    /// clear.fill.paint = TRANSPARENT.into();
    /// assert!(!clear.has_fill()); // opacity 0.5, but the color's alpha is 0
    /// ```
    pub fn has_fill(&self) -> bool {
        let paint_is_visible = || match self.kind {
            Kind::Curves => self.fill.paint.of_region().is_visible(),
            Kind::Glow { .. } => self.fill.paint.of_region().is_visible(),
            Kind::Mesh(_) | Kind::Dots { .. } | Kind::Light(_) => self.fill.paint.is_visible(),
            Kind::Image(_) | Kind::View { .. } | Kind::Offscreen(_) => true,
        };
        !self.points.is_empty() && self.fill.opacity > 0.0 && paint_is_visible()
    }
}

/// Where `v` points at, if it is a spot light.
pub(crate) fn aim_of(v: &mut VItem) -> Option<&mut Vec3> {
    let is_spot =
        matches!(&v.kind, Kind::Light(lamp) if matches!(lamp.shape, LampShape::Spot { .. }));
    v.points.get_mut(1).filter(|_| is_spot)
}

// Bounding box (computed on the fly, includes children)

impl VItem {
    /// `(min, max)` corners of the box enclosing all points of the family,
    /// or `None` if there are no points. Points that are not finite do not count,
    /// unless they are those of curves. Neither do [dots](Kind::Dots) with a radius that
    /// makes no sense.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let (min, max) = Square(2.0).build().bounding_box().unwrap();
    /// assert!((max - min - Vec3::new(2.0, 2.0, 0.0)).length() < 1e-5);
    /// ```
    pub fn bounding_box(&self) -> Option<(Vec3, Vec3)> {
        let mut acc: Option<(Vec3, Vec3)> = None;
        for item in self.family().into_iter().filter(|v| v.kind.has_size()) {
            let all = item.kind.is_curves();
            let places = item.kind.places(&item.points);
            for &p in places.iter().filter(|p| all || p.is_finite()) {
                acc = Some(match acc {
                    None => (p, p),
                    Some((lo, hi)) => (lo.min(p), hi.max(p)),
                });
            }
        }
        acc
    }

    /// Center of the bounding box (origin if the item has no points).
    pub fn center(&self) -> Vec3 {
        self.bounding_box()
            .map_or(Vec3::ZERO, |(lo, hi)| (lo + hi) * 0.5)
    }

    /// Extent along X.
    pub fn width(&self) -> f32 {
        self.bounding_box().map_or(0.0, |(lo, hi)| hi.x - lo.x)
    }

    /// Extent along Y.
    pub fn height(&self) -> f32 {
        self.bounding_box().map_or(0.0, |(lo, hi)| hi.y - lo.y)
    }

    /// Extent along axis `dim` (0 = X, 1 = Y, otherwise Z).
    pub fn length_over_dim(&self, dim: usize) -> f32 {
        self.bounding_box().map_or(0.0, |(lo, hi)| match dim {
            0 => hi.x - lo.x,
            1 => hi.y - lo.y,
            _ => hi.z - lo.z,
        })
    }

    /// Point of the bounding box in `direction`: per axis, the max side if the
    /// component is positive, the min side if negative and the center if zero.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let s = Square(2.0).build();
    /// assert!((s.edge(UR) - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-5);
    /// ```
    pub fn edge(&self, direction: Vec3) -> Vec3 {
        let Some((lo, hi)) = self.bounding_box() else {
            return Vec3::ZERO;
        };
        let center = (lo + hi) * 0.5;
        let half = (hi - lo) * 0.5;
        center + half * direction.clamp(Vec3::NEG_ONE, Vec3::ONE)
    }

    /// Top edge point.
    pub fn top(&self) -> Vec3 {
        self.edge(Vec3::Y)
    }

    /// Bottom edge point.
    pub fn bottom(&self) -> Vec3 {
        self.edge(Vec3::NEG_Y)
    }

    /// Right edge point.
    pub fn right(&self) -> Vec3 {
        self.edge(Vec3::X)
    }

    /// Left edge point.
    pub fn left(&self) -> Vec3 {
        self.edge(Vec3::NEG_X)
    }
}

// Transformations (propagate to children)

impl VItem {
    /// Applies `f` to every point and mark of the family, to the ends of its
    /// gradients and to the point from which it faces the camera.
    ///
    /// The long curves that `f` bends are divided first, into pieces of 0.25 units at most and no
    /// more than 64, so that a line can bend too.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut line = Line(LEFT * 3.0, RIGHT * 3.0).build();
    /// line.apply_fn(&|p| p + UP * p.x.sin());
    /// assert!((line.point_from_proportion(0.75).y - 1.5_f32.sin()).abs() < 0.02);
    /// ```
    pub fn apply_fn(&mut self, f: &impl Fn(Vec3) -> Vec3) -> &mut Self {
        divide_bent(self, f);
        self.map_points(f)
    }

    /// [`apply_fn`](Self::apply_fn) without dividing any curve, for an `f` that bends none.
    #[doc(hidden)]
    pub fn map_points(&mut self, f: &impl Fn(Vec3) -> Vec3) -> &mut Self {
        self.apply_own_fn(f);
        for c in &mut self.children {
            c.map_points(f);
        }
        self
    }

    /// Puts a flat drawing where another one was: the point `(x, y)` goes to the plane with this
    /// origin and these two axes, and it has that `z_index` and the
    /// [`center_pull`](Self::center_pull) of the other. The item remembers it, as what a
    /// method of [`ItemExt`](super::ItemExt) does.
    #[doc(hidden)]
    pub fn put_on_plane(&mut self, plane: [Vec3; 3], pull: f32, z_index: i32) {
        Step::OnPlane(plane).on(self);
        if pull != 0.0 {
            Step::Pull(pull).on(self);
        }
        if z_index != 0 {
            Step::ZIndex(z_index).on(self);
        }
    }

    /// The [`pull`](VItem#structfield.pull) of its center.
    #[doc(hidden)]
    pub fn center_pull(&self) -> f32 {
        self.edge_pull(Vec3::ZERO)
    }

    /// [`map_points`](Self::map_points) for this item only.
    pub(crate) fn apply_own_fn(&mut self, f: &impl Fn(Vec3) -> Vec3) {
        for p in self.points.iter_mut().chain(&mut self.marks) {
            *p = f(*p);
        }
        self.move_references(f);
    }

    /// Applies `f` to the ends of the gradients of this item only, and to the point
    /// from which it faces the camera.
    pub(crate) fn move_references(&mut self, f: &impl Fn(Vec3) -> Vec3) {
        let backdrop = self.backdrop.as_mut().map(|b| &mut b.paint);
        let paints = [&mut self.stroke.paint, &mut self.fill.paint];
        for paint in paints.into_iter().chain(backdrop) {
            paint.move_ends(f);
        }
        self.pivot = self.pivot.map(f);
    }

    /// Transforms every point and mark of the family by `mat` (as a point, `w = 1`):
    /// a matrix, or its rows. See [`IntoMatrix`].
    pub fn apply_matrix(&mut self, mat: impl IntoMatrix) -> &mut Self {
        let mat = mat.into_matrix();
        self.map_points(&|p| (mat * p.extend(1.0)).truncate())
    }

    /// Divides the curves of the family that are longer than `max_len` into pieces that
    /// are not, or into `max_parts` if they are not enough. It looks the same, with its
    /// colors where they were.
    ///
    /// The length is that of the control polygon, and `length` that of each side. A curve
    /// that is not finite is left whole, and so is an item whose path is not finished.
    pub(crate) fn split_long_curves(
        &mut self,
        max_len: f32,
        max_parts: usize,
        length: impl Fn(Vec3) -> f32,
    ) {
        for_family_mut(self, &mut |v| {
            v.split_own_curves(max_len, max_parts, &length);
        });
    }

    /// [`split_long_curves`](Self::split_long_curves) for this item only.
    pub(crate) fn split_own_curves(
        &mut self,
        max_len: f32,
        max_parts: usize,
        length: &impl Fn(Vec3) -> f32,
    ) {
        let curves = self.curves();
        let whole = |n: &usize| n.is_multiple_of(4);
        if !whole(&curves.len()) || !self.subpath_starts.iter().all(whole) {
            return;
        }
        let parts = |c: &[Vec3]| {
            let sides = [0, 1, 2].map(|i| length(c[i] - c[i + 1]));
            // the rounding of a piece does not divide it again
            let most = max_len * 1.001;
            let length: f32 = sides.iter().sum();
            if length <= most || !length.is_finite() {
                return 1;
            }
            // no side of a piece is longer than the longest one over the number of pieces
            let longest = sides.into_iter().fold(0.0, f32::max);
            ((3.0 * longest / most).ceil() as usize).clamp(1, max_parts)
        };
        let parts: Vec<usize> = curves.chunks_exact(4).map(parts).collect();
        let total = parts.iter().sum();
        if total == parts.len() {
            return;
        }
        let mut points = Vec::with_capacity(4 * total);
        // where each curve starts now, and where each piece was
        let (mut starts, mut from) = (Vec::with_capacity(parts.len()), Vec::with_capacity(total));
        for (i, (c, &n)) in curves.chunks_exact(4).zip(&parts).enumerate() {
            starts.push(points.len());
            points.extend(subdivide_bezier_n(&[c[0], c[1], c[2], c[3]], n));
            let at = |k: usize| i as f32 + k as f32 / n as f32;
            from.extend((0..n).map(|k| (at(k), at(k + 1))));
        }
        for start in &mut self.subpath_starts {
            *start = starts.get(*start / 4).copied().unwrap_or(points.len());
        }
        self.points = points;
        respread(self, parts.len(), &from);
    }

    /// Translates by `v`.
    pub fn shift(&mut self, v: Vec3) -> &mut Self {
        self.map_points(&|p| p + v)
    }

    /// Makes it `factor` times as large around its center.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut s = Square(2.0).shift(RIGHT);
    /// s.root_mut().scale(2.0);
    /// assert_eq!((s.width(), s.center()), (4.0, RIGHT));
    /// ```
    pub fn scale(&mut self, factor: f32) -> &mut Self {
        self.scale_about(factor, self.center())
    }

    /// Makes it `factor` times as large around `about`.
    pub fn scale_about(&mut self, factor: f32, about: impl Into<Point>) -> &mut Self {
        let about = about.into().0;
        self.map_points(&|p| about + (p - about) * factor)
    }

    /// Turns it `angle` radians around its center, counterclockwise.
    pub fn rotate(&mut self, angle: f32) -> &mut Self {
        self.rotate_about(angle, self.center())
    }

    /// Turns it `angle` radians around `about`, counterclockwise.
    pub fn rotate_about(&mut self, angle: f32, about: impl Into<Point>) -> &mut Self {
        self.rotate_axis(angle, OUT, about)
    }

    /// Turns it `angle` radians around the line through `about` along `axis`, which does not
    /// need to be a unit vector.
    pub fn rotate_axis(&mut self, angle: f32, axis: Vec3, about: impl Into<Point>) -> &mut Self {
        let about = about.into().0;
        let m = Mat3::from_quat(Quat::from_axis_angle(axis.normalize(), angle));
        self.map_points(&|p| about + m * (p - about))
    }

    /// Moves the bounding-box center to `target`.
    pub fn move_to(&mut self, target: impl Into<Point>) -> &mut Self {
        let c = self.center();
        let pull = self.edge_pull(Vec3::ZERO);
        self.shift(target.into().0 - c).pulled(-pull)
    }

    /// Scales proportionally (about the center) so the width becomes `width`.
    /// Does nothing if the current width is zero.
    pub fn fit_width(&mut self, width: f32) -> &mut Self {
        let w = self.width();
        if w > 1e-6 {
            let c = self.center();
            self.scale_about(width / w, c);
        }
        self
    }

    /// Scales proportionally (about the center) so the height becomes `height`.
    /// Does nothing if the current height is zero.
    pub fn fit_height(&mut self, height: f32) -> &mut Self {
        let h = self.height();
        if h > 1e-6 {
            let c = self.center();
            self.scale_about(height / h, c);
        }
        self
    }

    /// Stretches it by `factor` along an axis (0 = X, 1 = Y, otherwise Z), and leaves its center
    /// where it is.
    pub fn stretch(&mut self, factor: f32, dim: usize) -> &mut Self {
        let about = self.center();
        self.map_points(&|mut p| {
            let i = dim.min(2);
            p[i] = about[i] + (p[i] - about[i]) * factor;
            p
        })
    }
}

// Positioning

impl VItem {
    /// Moves the item so its `direction` edge sits `buff` away from the frame edge.
    ///
    /// The frame is that of the video, whatever its proportion. The item does not know it until
    /// it is in a scene: before that, its sides are those of a 16:9 video, and what
    /// [`next_to`](Self::next_to) and the like place by it goes with it when they are added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig { width: 1080, height: 1920, ..Default::default() });
    /// let square = sc.add(Square(1.0).to_edge(RIGHT, 0.5));
    /// assert!((sc.get(square).right().x - (sc.frame().right().x - 0.5)).abs() < 1e-5);
    /// ```
    pub fn to_edge(&mut self, direction: Vec3, buff: f32) -> &mut Self {
        self.to_edge_of(FrameRect::FROM_CONSTS, direction, buff);
        if direction.x.abs() > 1e-6 {
            self.pulled(direction.x.signum());
        }
        self
    }

    /// Moves the item so its `direction` edge sits `buff` away from that of `frame`, which
    /// [`Scene::frame`](crate::scene::Scene::frame) gives.
    pub fn to_edge_of(&mut self, frame: FrameRect, direction: Vec3, buff: f32) -> &mut Self {
        let (edge, center) = (self.edge(direction), self.center());
        let mut target = center;
        if direction.x.abs() > 1e-6 {
            let frame_x = frame.width() / 2.0 - buff;
            target.x = direction.x.signum() * frame_x - (edge.x - center.x);
            self.pulled(-self.edge_pull(direction));
        }
        if direction.y.abs() > 1e-6 {
            let frame_y = frame.height() / 2.0 - buff;
            target.y = direction.y.signum() * frame_y - (edge.y - center.y);
        }
        self.shift(target - center)
    }

    /// Whether some of the family has a [`pull`](VItem#structfield.pull).
    pub(crate) fn is_pulled(&self) -> bool {
        self.pull != 0.0 || self.children.iter().any(Self::is_pulled)
    }

    /// The [`pull`](VItem#structfield.pull) of [`edge`](Self::edge) in `direction`.
    pub(crate) fn edge_pull(&self, direction: Vec3) -> f32 {
        if !self.is_pulled() {
            return 0.0;
        }
        // of what is at each side
        let (mut left, mut right) = ((f32::INFINITY, 0.0), (f32::NEG_INFINITY, 0.0));
        for v in self.family().into_iter().filter(|v| v.kind.has_size()) {
            let places = v.kind.places(&v.points);
            for x in places.iter().filter(|p| p.is_finite()).map(|p| p.x) {
                if x < left.0 {
                    left = (x, v.pull);
                }
                if x > right.0 {
                    right = (x, v.pull);
                }
            }
        }
        let (center, half) = ((left.1 + right.1) * 0.5, (right.1 - left.1) * 0.5);
        center + half * direction.x.clamp(-1.0, 1.0)
    }

    /// Takes what has a [`pull`](VItem#structfield.pull) to its place in this frame.
    pub(crate) fn placed_in(&mut self, frame: FrameRect) -> &mut Self {
        let by = (frame.width() - FrameRect::FROM_CONSTS.width()) / 2.0;
        for_family_mut(self, &mut |v| {
            let by = std::mem::take(&mut v.pull) * by;
            if by != 0.0 {
                v.apply_own_fn(&|p| p + Vec3::X * by);
            }
        });
        self
    }

    /// Adds `by` to the [`pull`](VItem#structfield.pull) of the family.
    pub(crate) fn pulled(&mut self, by: f32) -> &mut Self {
        if by != 0.0 {
            for_family_mut(self, &mut |v| v.pull += by);
        }
        self
    }

    /// Places the item next to `target`, an item or a point, in `direction`, leaving a gap of
    /// `buff`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = Square(2.0).build();
    /// let b = sc.add(Square(2.0));
    /// sc.set(b, |b| {
    ///     b.next_to(&a, RIGHT, 0.5);
    /// });
    /// assert!((sc.get(b).left().x - 1.5).abs() < 1e-4);
    /// sc.set(b, |b| {
    ///     b.next_to((0.0, 3.0), DOWN, 0.5);
    /// });
    /// assert!((sc.get(b).top().y - 2.5).abs() < 1e-4);
    /// ```
    pub fn next_to(&mut self, target: impl HasEdges, direction: Vec3, buff: f32) -> &mut Self {
        let (edge, pull) = target.edge_and_pull(direction);
        let offset = edge - self.edge(-direction) + direction * buff;
        let pull = pull - self.edge_pull(-direction);
        self.shift(offset).pulled(pull)
    }

    /// Aligns the `direction` edge with the same edge of `target`, an item, or with a point. Only
    /// along the axes (X, Y) present in `direction`.
    pub fn align_to(&mut self, target: impl HasEdges, direction: Vec3) -> &mut Self {
        let (to, pull) = target.edge_and_pull(direction);
        let edge = self.edge(direction);
        let mut delta = Vec3::ZERO;
        if direction.x.abs() > 1e-6 {
            delta.x = to.x - edge.x;
            self.pulled(pull - self.edge_pull(direction));
        }
        if direction.y.abs() > 1e-6 {
            delta.y = to.y - edge.y;
        }
        self.shift(delta)
    }

    /// Rotates, scales and moves the item so its first point lands on `start`
    /// and its last point on `end`. A [`Line3D`](struct@super::Line3D) and an
    /// [`Arrow3D`](struct@super::Arrow3D) are not scaled: they get longer or shorter, as thick
    /// as they were. Does nothing to other points that are not those of curves, or to a curve
    /// that has no extent.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut l = Line(LEFT, RIGHT).build();
    /// l.put_start_and_end_on(ORIGIN, UP * 4.0);
    /// assert!((*l.points.last().unwrap() - UP * 4.0).length() < 1e-4);
    /// ```
    pub fn put_start_and_end_on(
        &mut self,
        start: impl Into<Point>,
        end: impl Into<Point>,
    ) -> &mut Self {
        let (start, end) = (start.into().0, end.into().0);
        for_family_mut(self, &mut |v| v.pull = 0.0);
        if let Some(rod) = Rod::of(self) {
            rod.between(start, end).put(self);
            return self;
        }
        let (Some(&cur_start), Some(&cur_end)) = (self.curves().first(), self.curves().last())
        else {
            return self;
        };
        let cur = cur_end - cur_start;
        let target = end - start;
        if cur.length() < 1e-6 {
            return self;
        }
        let cross = cur.cross(target);
        let axis = if cross.length() > 1e-6 {
            cross.normalize()
        } else {
            // half a turn, around what is across the item: in the plane, if it is there
            let along = cur.normalize();
            let across = OUT.reject_from_normalized(along).try_normalize();
            across.unwrap_or_else(|| along.any_orthonormal_vector())
        };
        let lengths = cur.length() * target.length();
        let angle = if lengths == 0.0 {
            0.0
        } else {
            (cur.dot(target) / lengths).clamp(-1.0, 1.0).acos()
        };
        self.scale_about(target.length() / cur.length(), cur_start);
        self.rotate_axis(angle, axis, cur_start);
        let moved_start = self.points[0];
        self.shift(start - moved_start)
    }
}

// Style

impl VItem {
    /// Sets stroke paint and width on the whole family.
    #[track_caller]
    pub fn stroke(&mut self, paint: impl IntoPaint, width: f32) -> &mut Self {
        let paint = paint.into_paint();
        for_family_mut(self, &mut |v| {
            v.stroke.paint = paint.clone();
            v.stroke.width = width;
        });
        self
    }

    /// Sets the shape of the ends of the stroke on the whole family.
    pub fn cap(&mut self, cap: Cap) -> &mut Self {
        for_family_mut(self, &mut |v| v.stroke.cap = cap);
        self
    }

    /// Sets the shape of the corners of the stroke on the whole family.
    pub fn join(&mut self, join: Join) -> &mut Self {
        for_family_mut(self, &mut |v| v.stroke.join = join);
        self
    }

    /// Puts an outline of this paint and width behind the whole family: see
    /// [the field](VItem#structfield.backdrop).
    #[track_caller]
    pub fn backdrop(&mut self, paint: impl IntoPaint, width: f32) -> &mut Self {
        let backdrop = Stroke::new(paint, width);
        for_family_mut(self, &mut |v| v.backdrop = Some(backdrop.clone()));
        self
    }

    /// Sets the fill rule on this item only; children keep their own.
    pub fn fill_rule(&mut self, r: FillRule) -> &mut Self {
        self.fill.rule = r;
        self
    }

    /// Sets fill paint and opacity on the whole family.
    #[track_caller]
    pub fn fill(&mut self, paint: impl IntoPaint, opacity: f32) -> &mut Self {
        let paint = paint.into_paint();
        for_family_mut(self, &mut |v| {
            v.fill.paint = paint.clone();
            v.fill.opacity = opacity;
        });
        self
    }

    /// Sets how much the surfaces of the family [shine](Fill#structfield.shine), from `0` to `1`.
    pub fn shine(&mut self, shine: f32) -> &mut Self {
        for_family_mut(self, &mut |v| v.fill.shine = shine);
        self
    }

    /// Sets how much light the [lights](Kind::Light) of the family give.
    pub fn intensity(&mut self, intensity: f32) -> &mut Self {
        for_family_mut(self, &mut |v| {
            if let Kind::Light(lamp) = &mut v.kind {
                lamp.intensity = intensity;
            }
        });
        self
    }

    /// Sets how far the light of the [lights](Kind::Light) of the family gets.
    pub fn reach(&mut self, reach: f32) -> &mut Self {
        for_family_mut(self, &mut |v| {
            if let Kind::Light(lamp) = &mut v.kind {
                lamp.reach = reach;
            }
        });
        self
    }

    /// Makes the [spot lights](struct@super::SpotLight) of the family point at `target`, from
    /// where they are.
    pub fn aim_at(&mut self, target: impl Into<super::Point>) -> &mut Self {
        let target = target.into().0;
        for_family_mut(self, &mut |v| {
            if let Some(aim) = aim_of(v) {
                *aim = target;
            }
        });
        self
    }

    /// Sets the paint of the strokes and of the fills of the family, and leaves the width of the
    /// ones and the opacity of the others.
    #[track_caller]
    pub fn color(&mut self, paint: impl IntoPaint) -> &mut Self {
        let paint = paint.into_paint();
        self.stroke_color(paint.clone()).fill_color(paint)
    }

    /// Sets the paint of the strokes of the family, and leaves their width.
    #[track_caller]
    pub fn stroke_color(&mut self, paint: impl IntoPaint) -> &mut Self {
        let paint = paint.into_paint();
        for_family_mut(self, &mut |v| v.stroke.paint = paint.clone());
        self
    }

    /// Sets the width of the strokes of the family, and leaves their paint.
    pub fn stroke_width(&mut self, width: f32) -> &mut Self {
        for_family_mut(self, &mut |v| v.stroke.width = width);
        self
    }

    /// Sets the paint of the fills of the family, and leaves their opacity.
    #[track_caller]
    pub fn fill_color(&mut self, paint: impl IntoPaint) -> &mut Self {
        let paint = paint.into_paint();
        for_family_mut(self, &mut |v| v.fill.paint = paint.clone());
        self
    }

    /// Sets the opacity of the fills of the family, and leaves their paint. One that has none yet
    /// takes that of the stroke.
    pub fn fill_opacity(&mut self, opacity: f32) -> &mut Self {
        for_family_mut(self, &mut |v| {
            v.paint_fill();
            v.fill.opacity = opacity;
        });
        self
    }

    /// Gives the fill of this item alone the paint of its stroke, if it has none.
    pub(crate) fn paint_fill(&mut self) {
        if self.fill.paint.max_alpha() == 0.0 {
            self.fill.paint = self.stroke.paint.clone();
        }
    }

    /// Sets the opacity of the whole family: of its strokes, of its backdrops and of the fills that
    /// there are. The colors of a gradient keep their proportion.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut c = Circle(1.0).fill(RED, 0.8).build();
    /// c.root_mut().opacity(0.5);
    /// assert_eq!((c.fill.opacity, c.stroke.paint.color().3), (0.5, 0.5));
    /// ```
    pub fn opacity(&mut self, opacity: f32) -> &mut Self {
        for_family_mut(self, &mut |v| {
            v.stroke.paint = v.stroke.paint.with_opacity(opacity);
            if v.fill.opacity > 0.0 {
                v.fill.opacity = opacity;
            }
            if let Some(backdrop) = &mut v.backdrop {
                backdrop.paint = backdrop.paint.with_opacity(opacity);
            }
            v.fading = None;
        });
        self
    }

    /// Draws the whole family over what has a lower `z`, and under what has a higher one: see
    /// [`z_index`](Self#structfield.z_index).
    pub fn z_index(&mut self, z: i32) -> &mut Self {
        for_family_mut(self, &mut |v| v.z_index = z);
        self
    }

    /// Multiplies by `k` the opacity of the whole family: of its strokes, fills and
    /// backdrops. `k` is kept between `0`, which leaves nothing to see, and `1`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut g = vgroup![Square(1.0).fill(RED, 0.8)];
    /// g.scale_opacity(0.5);
    /// assert_eq!(g.children[0].fill.opacity, 0.4);
    /// assert_eq!(g.children[0].stroke.paint.color(), Color(1.0, 1.0, 1.0, 0.5));
    /// ```
    pub fn scale_opacity(&mut self, k: f32) -> &mut Self {
        let k = k.clamp(0.0, 1.0);
        for_family_mut(self, &mut |v| v.scale_own_opacity(k));
        self
    }

    /// Like [`scale_opacity`](Self::scale_opacity), for this item without its children.
    /// `k` is taken as it is.
    pub(crate) fn scale_own_opacity(&mut self, k: f32) {
        self.stroke.paint.scale_alpha(k);
        self.fill.opacity *= k;
        self.scale_backdrop_opacity(k);
    }

    /// Multiplies by `k` the opacity of the backdrop of this item alone.
    pub(crate) fn scale_backdrop_opacity(&mut self, k: f32) {
        if let Some(b) = &mut self.backdrop {
            b.paint.scale_alpha(k);
        }
    }

    /// Copies the stroke, fill and backdrop of `other` onto this item, but not
    /// the fill rule (points are untouched).
    pub fn match_style(&mut self, other: &impl Visual) -> &mut Self {
        let other = other.root();
        self.stroke = other.stroke.clone();
        self.fill.paint = other.fill.paint.clone();
        self.fill.opacity = other.fill.opacity;
        self.backdrop = other.backdrop.clone();
        self
    }
}

// Paths
//
// Layout: [a0, h1, h2, a1, a1, h1', h2', a2, ...]; the end of each curve is repeated as
// the start of the next one only when there is a next one, so a subpath always has 4
// points per curve. Only one with no curve yet has a single point.
// None of this touches points that are not curves.

impl VItem {
    fn last_point(&self) -> Vec3 {
        self.curves().last().copied().unwrap_or(Vec3::ZERO)
    }

    /// How many points the last subpath has.
    fn last_len(&self) -> usize {
        let start = self.subpath_starts.last().copied().unwrap_or(0);
        self.points.len().saturating_sub(start)
    }

    /// Starts a new subpath at `point`. The one before it ends there: it needs no
    /// [`finish_path`](Self::finish_path).
    pub fn start_new_path(&mut self, point: Vec3) -> &mut Self {
        if !self.kind.is_curves() {
            return self;
        }
        self.finish_path();
        let idx = self.points.len();
        if idx > 0 && self.subpath_starts.last() != Some(&idx) {
            self.subpath_starts.push(idx);
        }
        self.points.push(point);
        self
    }

    /// Appends a cubic Bézier from the current point with handles `c1`, `c2` ending at `end`.
    pub fn add_cubic_bezier_curve_to(&mut self, c1: Vec3, c2: Vec3, end: Vec3) -> &mut Self {
        if self.kind.is_curves() {
            if self.last_len().is_multiple_of(4) {
                self.points.push(self.last_point());
            }
            self.points.extend_from_slice(&[c1, c2, end]);
        }
        self
    }

    /// Appends a straight segment from the current point to `end`.
    pub fn add_line_to(&mut self, end: Vec3) -> &mut Self {
        let start = self.last_point();
        self.add_cubic_bezier_curve_to(start.lerp(end, 1.0 / 3.0), start.lerp(end, 2.0 / 3.0), end)
    }

    /// Closes the subpath with a line back to `subpath_start`, if it does not end there.
    pub fn close_path(&mut self, subpath_start: Vec3) -> &mut Self {
        if (self.last_point() - subpath_start).length() > 1e-6 {
            self.add_line_to(subpath_start);
        }
        self.finish_path()
    }

    /// Ends a subpath: a point that is not of any curve, as that of a path with only its
    /// start, is taken away. Otherwise it changes nothing.
    pub fn finish_path(&mut self) -> &mut Self {
        if self.kind.is_curves() && self.last_len() % 4 == 1 {
            self.points.pop();
        }
        self
    }

    /// Appends straight segments through `points`, starting from the current point.
    pub fn add_points_as_corners(&mut self, points: &[Vec3]) -> &mut Self {
        for &p in points {
            self.add_line_to(p);
        }
        self
    }

    /// Recomputes the handles so that the curves of each subpath join smoothly (Catmull-Rom
    /// style): the tangent at an anchor goes from the one before it to the one after it.
    /// Expects a finished path (4 points per curve).
    pub fn make_smooth(&mut self) -> &mut Self {
        for range in self.subpath_ranges() {
            let path = &mut self.points[range];
            let mut anchors: Vec<Vec3> = path.iter().copied().step_by(4).collect();
            anchors.extend(path.last());
            let last = anchors.len() - 1;
            for (i, curve) in path.chunks_exact_mut(4).enumerate() {
                let (before, after) = (anchors[i.saturating_sub(1)], anchors[(i + 2).min(last)]);
                curve[1] = curve[0] + (anchors[i + 1] - before) / 6.0;
                curve[2] = curve[3] - (after - anchors[i]) / 6.0;
            }
        }
        self
    }

    /// Index ranges of `points` covered by each non-empty subpath.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let ring = Annulus(1.0, 2.0).build();
    /// assert_eq!(ring.subpath_ranges().len(), 2);
    /// ```
    pub fn subpath_ranges(&self) -> Vec<Range<usize>> {
        if !self.kind.is_curves() {
            return Vec::new();
        }
        let n = self.points.len();
        self.subpath_starts
            .iter()
            .enumerate()
            .filter_map(|(i, &start)| {
                let end = self.subpath_starts.get(i + 1).copied().unwrap_or(n);
                (start < end).then_some(start..end)
            })
            .collect()
    }

    /// Point at proportion `t` in `[0, 1]` along the curves, each curve taking an
    /// equal share. Returns the origin if the item has no complete curve.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let l = Line(LEFT, RIGHT).build();
    /// assert!(l.point_from_proportion(0.5).length() < 1e-5);
    /// ```
    pub fn point_from_proportion(&self, t: f32) -> Vec3 {
        let n_curves = self.curves().len() / 4;
        if n_curves == 0 {
            return Vec3::ZERO;
        }
        let scaled = t.clamp(0.0, 1.0) * n_curves as f32;
        let idx = (scaled.floor() as usize).min(n_curves - 1);
        let u = scaled - idx as f32;
        let b = idx * 4;
        let (p0, p1, p2, p3) = (
            self.points[b],
            self.points[b + 1],
            self.points[b + 2],
            self.points[b + 3],
        );
        let m = 1.0 - u;
        p0 * (m * m * m) + p1 * (3.0 * m * m * u) + p2 * (3.0 * m * u * u) + p3 * (u * u * u)
    }
}
