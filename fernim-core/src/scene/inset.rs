//! [`Inset`](struct@Inset): a part of the scene seen from near, in a rectangle on the screen.

use super::{Addable, Camera, Follow, FrameRect, Recorder, Scene};
use crate::anim::fields::{fields, written};
use crate::anim::{AnimBuilder, Animation, step, timing_methods};
use crate::item::{
    Interpolate, IntoColor, IntoPaint, Item, Kind, Line, Placement, Point, Rectangle, RenderList,
    Stroke, VItem, Visual, for_family_mut,
};
use crate::math::color::Color;
use crate::math::consts::{ORIGIN, RIGHT, WHITE};
use crate::math::rate::Rate;
use crate::scene::FRAME_HEIGHT;
use crate::scene::camera::{blend, blend_height, blend_point};
use crate::timeline::Handle;
use glam::{Vec2, Vec3};

/// The scene seen again by another camera, from near, inside of a rectangle on the screen.
///
/// It is as wide and as high as it is told, in units of the frame, and it looks at a point
/// that may move: anything that a [`Follow`](struct@Follow) is made from, such as the handle
/// of an item. The rectangle stays where it is, whatever the camera of the scene does.
///
/// [`open`](Handle::open) shows it: it comes out of what it looks at and grows to its place,
/// and [`close`](Handle::close) is the way back. With the rate
/// [`there_and_back`](crate::math::rate::there_and_back), `open` leaves it over what it looks at,
/// and does not hide it. [`FadeIn`](struct@crate::anim::FadeIn) and
/// [`FadeOut`](struct@crate::anim::FadeOut) show and hide it in its place, and so do
/// [`Scene::add`] and [`Scene::remove`]. With [`framed`](Self::framed) there is also a small
/// rectangle around what it looks at, and two lines from there to it.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::scene::Inset;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let tip = sc.add(Dot(RIGHT * 2.0).radius(0.02));
/// let lens = Inset(4.2, 3.0).framed().to_edge(DR, 0.4).look_at(tip, 0.6).on(&mut sc);
/// sc.play(lens.open());
/// sc.play(tip.anim().rotate_about(TAU, ORIGIN).duration(4.0));
/// sc.play(lens.close());
/// ```
///
/// # What is seen in it
///
/// All the scene, from the direction of its camera, but nothing that is
/// [fixed](crate::item::Placement::Screen) on the screen, and so no other inset. Strokes are
/// as wide as outside.
///
/// Its camera is as far from the point as that of the scene is from its own focus. So when it
/// starts to [open](Handle::open) there is the same image inside as around it: anywhere if
/// there is no perspective, and if there is, exactly only if the point is the focus of the
/// camera of the scene.
///
/// What it looks at cannot depend on the inset itself, nor on its frame or its lines: that is an
/// [`EvalError::Cycle`](crate::timeline::EvalError::Cycle).
///
/// # Where it is drawn
///
/// Over the scene, and over what is fixed on the screen and was added before. What is fixed and
/// added later goes over it, and so does all that has a higher
/// [`z_index`](VItem#structfield.z_index). It can be raised too, before its frame and its lines
/// are made, which take the one that it has:
///
/// ```
/// # use fernim_core::prelude::*;
/// # use fernim_core::scene::Inset;
/// # let mut sc = Scene::new(SceneConfig::default());
/// # let lens = sc.add(Inset(4.2, 3.0).look_at(ORIGIN, 0.6));
/// sc.set(lens, |lens| lens.root_mut().z_index = 1);
/// ```
///
/// # Panics
///
/// Adding it panics without [`look_at`](Self::look_at), and if what it looks at is of another
/// scene.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Inset {
    sides: Vec2,
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    center: Vec3,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Vec::is_empty", with = "edges")
    )]
    edges: Vec<(Vec3, f32)>,
    #[cfg_attr(feature = "files", serde(rename = "look_at"))]
    look: Option<(Follow, f32)>,
    border: Stroke,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    background: Option<Color>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "crate::file::is_default")
    )]
    framed: bool,
}

/// The edges of an [`Inset`](struct@Inset) as they are in a file: `[["UR", 0.5]]`.
#[cfg(feature = "files")]
mod edges {
    use crate::file::Direction;
    use glam::Vec3;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(edges: &[(Vec3, f32)], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(edges.iter().map(|(d, buff)| (Direction(*d), buff)))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Vec<(Vec3, f32)>, D::Error> {
        let edges = Vec::<(Direction, f32)>::deserialize(d)?;
        Ok(edges.into_iter().map(|(d, buff)| (d.0, buff)).collect())
    }
}

#[cfg(feature = "files")]
impl crate::file::SceneObject for Inset {
    const NAME: &'static str = "Inset";
}

impl Inset {
    /// Creates one with these sides, in the middle of the screen, with a white border and the
    /// background of the scene.
    ///
    /// # Panics
    ///
    /// If one of them is not finite and positive.
    #[track_caller]
    pub fn new(width: f32, height: f32) -> Self {
        check_sides(Vec2::new(width, height));
        Self {
            sides: Vec2::new(width, height),
            center: ORIGIN,
            edges: Vec::new(),
            look: None,
            border: Stroke::new(WHITE, 2.0),
            background: None,
            framed: false,
        }
    }

    /// Puts it at the edge or the corner of the frame in `direction`, `buff` away from it,
    /// whatever the proportion of the video is.
    pub fn to_edge(mut self, direction: Vec3, buff: f32) -> Self {
        self.edges.push((direction, buff));
        self
    }

    /// Puts its center at this place of the frame.
    pub fn move_to(mut self, center: impl Into<Point>) -> Self {
        self.center = center.into().0;
        self.edges.clear();
        self
    }

    /// Looks at `point`, which it keeps in its middle, and shows `height` units of the scene
    /// from top to bottom.
    ///
    /// # Panics
    ///
    /// If `height` is not finite and positive.
    #[track_caller]
    pub fn look_at(mut self, point: impl Into<Follow>, height: f32) -> Self {
        check_height(height);
        self.look = Some((point.into(), height));
        self
    }

    /// Draws a small rectangle around what it looks at, and the two lines from its corners to
    /// those of the inset. They come and go with it, also with [`FadeIn`](struct@crate::anim::FadeIn).
    ///
    /// The rectangle has the paint and the width of the [border](Self::border), and the lines
    /// are fainter. [`frame`](Handle::frame) and [`lines`](Handle::lines) give them as items of
    /// their own, with any other style.
    ///
    /// The rectangle stays on the screen: near an edge of it the inset looks a bit to one side of
    /// the point, which is not in its middle then, but always in it. If the point goes out of the
    /// screen the rectangle goes after it, and is cut.
    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }

    /// Sets the paint and the width of its border. A gradient is placed as if the inset were in
    /// the middle of the screen, and goes with it.
    #[track_caller]
    pub fn border(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.border = Stroke::new(paint, width);
        self
    }

    /// Sets what is behind the scene in it. It is always opaque: the alpha does not count.
    #[track_caller]
    pub fn background(mut self, color: impl IntoColor) -> Self {
        self.background = Some(color.into_color());
        self
    }
}

#[track_caller]
fn check_sides(sides: Vec2) {
    assert!(
        sides.is_finite() && sides.min_element() > 0.0,
        "fernim: the sides of an inset must be finite and positive, got {} and {}",
        sides.x,
        sides.y
    );
}

#[track_caller]
fn check_height(height: f32) {
    assert!(
        height.is_finite() && height > 0.0,
        "fernim: the height that an inset shows must be finite and positive, got {height}"
    );
}

fn opaque(color: Color) -> Color {
    Color(color.0, color.1, color.2, 1.0)
}

impl Addable for Inset {
    type Item = InsetView;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<InsetView> {
        #[cfg(feature = "files")]
        let saved = self.clone();
        let h = scene.quietly(|scene| {
            let Some((point, height)) = self.look else {
                panic!("fernim: an inset has to look at something: use `look_at`");
            };
            // those of a file are not known to be right
            check_sides(self.sides);
            check_height(height);
            let mut root = VItem::view(Camera::default(), self.sides.x, self.sides.y);
            // before it is placed, so that a gradient goes with it
            root.stroke = self.border;
            root.move_to(self.center);
            for (direction, buff) in self.edges {
                root.to_edge_of(scene.frame(), direction, buff);
            }
            let background = self.background.map(opaque);
            let look = move |view: &mut InsetView, cx: &mut super::UpdateCx| {
                let behind = background.unwrap_or_else(|| opaque(cx.background()));
                // it may be turning into something else
                if matches!(view.root.kind, Kind::View { .. }) {
                    view.root.fill.paint = behind.into();
                }
                view.look(cx.camera(), cx.at(&point));
            };
            let mut view = InsetView {
                root,
                height,
                proportion: self.sides.x / self.sides.y,
                open: 1.0,
                screen: self.framed.then(|| {
                    let frame = scene.frame();
                    Vec2::new(frame.width(), frame.height())
                }),
                camera: Camera::default(),
                point: ORIGIN,
            };
            // an animation may read it as it is recorded, without its updater
            scene.look_now(|cx| look(&mut view, cx));
            let h = scene.add_item(view, visible);
            scene.always(h, look);
            h
        });
        #[cfg(feature = "files")]
        scene.said_object(h, visible, "Inset", &saved);
        h
    }
}

/// An [`Inset`](struct@Inset) in a scene.
///
/// Its [root](Visual::root) is the rectangle in its place, so animating it as any other item
/// changes that place, also while it is closed. [`height`](AnimBuilder::height) changes how much
/// of the scene is seen in it.
///
/// [`Transform`](struct@crate::anim::Transform) from an inset to another only takes the rectangle
/// there. What is seen in it does not change: for that there is `height`. While something else
/// turns into an inset, as in
/// [`ReplacementTransform(square, lens)`](struct@crate::anim::ReplacementTransform), what is seen
/// in it is what there was when the inset was added, and it is that of now only at the end.
///
/// The fill color of its root is that of [`Inset::background`], and changing it does nothing.
///
/// It follows its point with an updater: [`Scene::clear_updaters`] leaves it looking at where the
/// point is then.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct InsetView {
    /// The rectangle in its place, with the camera of what is seen in it.
    #[cfg_attr(feature = "files", serde(with = "saved_root"))]
    root: VItem,
    /// How many units of the scene are seen from top to bottom.
    height: f32,
    /// Its width over its height when it has no size.
    proportion: f32,
    /// From `0`, where it is over what it looks at, to `1`, in its place.
    open: f32,
    /// The sides of the screen, if it is framed.
    screen: Option<Vec2>,
    /// The camera of the scene and the point it looks at, as they are now.
    camera: Camera,
    point: Vec3,
}

/// The rectangle of an [`InsetView`] as it is in a file.
#[cfg(feature = "files")]
mod saved_root {
    use super::Camera;
    use crate::file::Shape;
    use crate::item::{Kind, VItem};
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Root {
        shape: Shape,
        /// Without it, it has turned into something else.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        camera: Option<Camera>,
    }

    pub(super) fn serialize<S: Serializer>(v: &VItem, s: S) -> Result<S::Ok, S::Error> {
        let camera = match &v.kind {
            Kind::View { camera } => Some(*camera),
            Kind::Curves => None,
            _ => return Err(ser::Error::custom("it has turned into something else")),
        };
        let shape = Shape::of_curves(v).map_err(ser::Error::custom)?;
        Root { shape, camera }.serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<VItem, D::Error> {
        let Root { shape, camera } = Root::deserialize(d)?;
        let mut v = shape.draw().map_err(de::Error::custom)?;
        if let Some(camera) = camera {
            v.kind = Kind::View { camera };
        }
        Ok(v)
    }
}

impl InsetView {
    /// Looks at `point` from where `camera`, that of the scene, does.
    fn look(&mut self, camera: Camera, point: Vec3) {
        (self.camera, self.point) = (camera, point);
        if let Some(near) = self.on_screen() {
            self.point = near;
        }
        let own = camera.closer(self.point, self.height);
        for_family_mut(&mut self.root, &mut |v| {
            if let Kind::View { camera } = &mut v.kind {
                *camera = own;
            }
        });
    }

    /// The part of the screen where what it looks at is seen, as wide for its height as its
    /// place. `None` if that is nowhere.
    fn source(&self) -> Option<Rect> {
        let center = self.camera.project(self.point)?.truncate();
        let unit = FRAME_HEIGHT / self.camera.height / self.camera.distance(self.point);
        let height = self.height * unit;
        let place = Rect::around(&self.root.points).map(|place| place.size);
        let place = place.filter(|size| size.min_element() > 0.0);
        let proportion = place.map_or(self.proportion, |size| size.x / size.y);
        let size = Vec2::new(height * proportion, height);
        size.is_finite().then_some(Rect { center, size })
    }

    /// Where a framed inset looks instead of its point, so that its frame does not go out of the
    /// screen: next to it, and as far from the camera. `None` if it looks at the point.
    fn on_screen(&self) -> Option<Vec3> {
        let (screen, Rect { center, size }) = (self.screen?, self.source()?);
        let room = ((screen - size) / 2.0 - MARGIN).max(Vec2::ZERO);
        // the point has to be seen in the inset
        let most = size * (0.5 - INSIDE);
        let by = (center.clamp(-room, room) - center).clamp(-most, most);
        if by == Vec2::ZERO {
            return None;
        }
        (self.camera).unproject_nearer(center + by, self.point, 0.0)
    }

    /// The frame and the lines of a framed inset that is at `now`.
    fn guides(&self, now: Rect) -> Vec<VItem> {
        let is_framed = self.screen.is_some() && matches!(self.root.kind, Kind::View { .. });
        let Some(from) = self.source().filter(|_| is_framed) else {
            return Vec::new();
        };
        // the gradient of the border goes around it as around the inset
        let mut border = self.root.clone();
        if let Some(place) = Rect::around(&border.points) {
            border.map_points(&place.onto(from));
        }
        let mut frame = Rectangle::new(1.0, 1.0).build();
        frame.map_points(&Rect::UNIT.onto(from));
        frame.stroke = border.stroke;
        let mut guides = vec![frame];
        for [a, b] in from.tangents(&now).into_iter().flatten() {
            let mut line = Line::new(a.extend(0.0), b.extend(0.0)).build();
            line.stroke = self.root.stroke.clone();
            line.stroke.paint.scale_alpha(LINES);
            guides.push(line);
        }
        for v in &mut guides {
            v.z_index = self.root.z_index;
            v.place(Some(Placement::Screen));
        }
        guides
    }

    /// Whether it is in its place: open, or something else than an inset by now.
    fn is_in_place(&self) -> bool {
        self.open == 1.0 || !matches!(self.root.kind, Kind::View { .. })
    }

    /// Where it is now, on the way from [`source`](Self::source) to its `place`. If what it
    /// looks at is nowhere, it comes out of the middle of its place.
    fn now(&self, place: Rect) -> Rect {
        if self.is_in_place() {
            return place;
        }
        let nothing = Rect {
            center: place.center,
            size: Vec2::ZERO,
        };
        let from = self.source().unwrap_or(nothing);
        Rect {
            center: from.center.lerp(place.center, self.open),
            // a rate may go beyond the start
            size: from.size.lerp(place.size, self.open).max(Vec2::ZERO),
        }
    }
}

impl Item for InsetView {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        let mut root = self.root.clone();
        let mut guides = Vec::new();
        if let Some(place) = Rect::around(&root.points) {
            let now = self.now(place);
            if !self.is_in_place() {
                root.map_points(&place.onto(now));
            }
            guides = self.guides(now);
        }
        out.push(&root);
        guides.iter().for_each(|v| out.push(v));
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        crate::file::describe_bare("InsetView", self)
    }

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        use crate::file::{args as arg, no_step};
        Ok(match name {
            "height" => b.height(arg(name, args)?),
            _ => return Err(no_step(name)),
        })
    }
}

impl Visual for InsetView {
    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl Interpolate for InsetView {
    /// Interpolates its place, its style and, in a logarithmic scale, the height that is seen.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            root: self.root.interpolate(&other.root, t),
            height: blend_height(self.height, other.height, t),
            proportion: blend(self.proportion, other.proportion, t),
            open: blend(self.open, other.open, t),
            screen: if t == 1.0 { other.screen } else { self.screen },
            camera: self.camera.interpolate(&other.camera, t),
            point: blend_point(self.point, other.point, t),
        }
    }
}

/// A rectangle of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    center: Vec2,
    size: Vec2,
}

/// The corners of a rectangle, as parts of its sides from its center. The first one is the
/// upper left one, as in a view.
const CORNERS: [Vec2; 4] = [
    Vec2::new(-0.5, 0.5),
    Vec2::new(0.5, 0.5),
    Vec2::new(0.5, -0.5),
    Vec2::new(-0.5, -0.5),
];

/// How far from the edges of the screen the frame of a framed inset stays, how far from those of
/// the inset its point does, as a part of its sides, and how opaque its lines are.
const MARGIN: f32 = 0.1;
const INSIDE: f32 = 0.1;
const LINES: f32 = 0.4;

/// A corner that is out of a rectangle by less than this is on its edge.
const EDGE: f32 = 1e-4;

impl Rect {
    /// One unit wide and high, around the origin.
    const UNIT: Self = Self {
        center: Vec2::ZERO,
        size: Vec2::ONE,
    };

    /// The one around `points`, or `None` without points.
    fn around(points: &[Vec3]) -> Option<Self> {
        let first = points.first()?.truncate();
        let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| {
            (lo.min(p.truncate()), hi.max(p.truncate()))
        });
        Some(Self {
            center: lo.midpoint(hi),
            size: hi - lo,
        })
    }

    /// The point at these parts of its sides from its center.
    fn at(&self, parts: Vec2) -> Vec2 {
        self.center + parts * self.size
    }

    /// What takes each point of it to the same one of `other`. If it has no width or no
    /// height, that stays at the middle of `other`.
    fn onto(&self, other: Self) -> impl Fn(Vec3) -> Vec3 + use<> {
        let part = |from: f32, to: f32| if from > 0.0 { to / from } else { 0.0 };
        let scale = Vec2::new(
            part(self.size.x, other.size.x),
            part(self.size.y, other.size.y),
        );
        let from = self.center;
        move |p| (other.center + (p.truncate() - from) * scale).extend(p.z)
    }

    /// Whether all of `other` is in it, or on its edge.
    fn contains(&self, other: &Self) -> bool {
        let out = (other.center - self.center).abs() + (other.size - self.size) / 2.0;
        out.max_element() <= EDGE
    }

    /// The two lines that touch both rectangles and have them at the same side, from a corner of
    /// this one to the same corner of `other`. `None` if one contains the other. Just before
    /// that, both are on a side of the larger one.
    ///
    /// Both have the same proportions. If not, as when the inset has no width, they are the
    /// nearest to that.
    fn tangents(&self, other: &Self) -> Option<[[Vec2; 2]; 2]> {
        if self.contains(other) || other.contains(self) {
            return None;
        }
        // For each corner, how far to the left of the line between both rectangles the other
        // corners are: the least and the most. It has them all at one side if it touches them.
        let size = self.size + other.size;
        let sides = [0, 1, 2, 3].map(|i| {
            let along = (other.at(CORNERS[i]) - self.at(CORNERS[i])).normalize_or_zero();
            let left = |n| along.perp_dot((CORNERS[(i + n) % 4] - CORNERS[i]) * size);
            let [a, b, c] = [1, 2, 3].map(left);
            (a.min(b).min(c), a.max(b).max(c))
        });
        let (mut left, mut right) = (0, 0);
        for i in 1..4 {
            if sides[i].0 > sides[left].0 {
                left = i;
            }
            if sides[i].1 < sides[right].1 {
                right = i;
            }
        }
        Some([left, right].map(|i| [self.at(CORNERS[i]), other.at(CORNERS[i])]))
    }
}

/// Showing an [`Inset`](struct@Inset) from what it looks at, or taking it back there: see
/// [`Handle::open`] and [`Handle::close`].
#[must_use = "it does nothing until it is played"]
pub struct InsetMotion {
    inset: Handle<InsetView>,
    opens: bool,
    duration: f32,
    rate: Rate,
}

impl InsetMotion {
    timing_methods!("smooth");
}

fields!(InsetMotion { "item": inset, "opens": opens }
    "duration": duration = 1.0, "rate": rate = Rate::default());

impl Animation for InsetMotion {
    crate::anim::takes_rate!();

    fn duration(&self) -> f32 {
        self.duration
    }

    written!();

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (h, duration) = (self.inset, self.duration);
        let view = rec.state(h).clone();
        let at = |open: f32| InsetView {
            open,
            ..view.clone()
        };
        let whole = at(1.0);
        if self.opens {
            rec.animate(h, 0.0, duration, self.rate, move |a: f32| InsetView {
                open: a,
                ..whole.clone()
            });
            return;
        }
        rec.animate(h, 0.0, duration, self.rate, move |a: f32| InsetView {
            open: view.open * (1.0 - a),
            ..view.clone()
        });
        rec.hide(h, duration);
        rec.set_state(h, duration, whole);
    }
}

/// What goes with an [`Inset`](struct@Inset), fixed on the screen: a frame around what it looks
/// at, or the lines from there to it. [`Handle::frame`] and [`Handle::lines`] give them.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct InsetGuide {
    inset: Handle<InsetView>,
    #[cfg_attr(feature = "files", serde(rename = "lines"))]
    has_lines: bool,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    stroke: Option<Stroke>,
}

#[cfg(feature = "files")]
impl crate::file::SceneObject for InsetGuide {
    const NAME: &'static str = "InsetGuide";
}

impl InsetGuide {
    /// Sets its paint and its width, which are those of the border of the inset by default. The
    /// ends of a gradient are points of the screen, and do not move.
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Some(Stroke::new(paint, width));
        self
    }
}

impl Addable for InsetGuide {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        #[cfg(feature = "files")]
        let saved = self.clone();
        let h = scene.quietly(|scene| {
            let inset = self.inset;
            let border = &scene.state(inset).root;
            let z_index = border.z_index;
            let is_border = self.stroke.is_none();
            let stroke = self.stroke.unwrap_or_else(|| {
                let mut border = border.clone();
                if let Some(place) = Rect::around(&border.points)
                    && !self.has_lines
                {
                    border.map_points(&place.onto(Rect::UNIT));
                }
                border.stroke
            });
            // It is recorded as if its rectangles, or the way between them, were one unit, so that
            // an animation may draw a part of it. The updater takes that to where it is.
            let mut guide = if self.has_lines {
                let line = || Line::new(ORIGIN, RIGHT).build();
                VItem::group(vec![line(), line()])
            } else {
                Rectangle::new(1.0, 1.0).build()
            };
            for_family_mut(&mut guide, &mut |v| {
                (v.stroke, v.z_index) = (stroke.clone(), z_index);
            });
            guide.place(Some(Placement::Screen));
            let h = scene.add_item(guide, visible);
            if self.has_lines {
                scene.always(h, move |lines, cx| {
                    let view = cx.get(inset);
                    let place = Rect::around(&view.root.points);
                    let ends = (view.source().zip(place))
                        .filter(|_| cx.is_shown(inset))
                        .and_then(|(from, place)| from.tangents(&view.now(place)));
                    for (i, line) in lines.children.iter_mut().enumerate() {
                        match ends.as_ref().and_then(|ends| ends.get(i)) {
                            Some([a, b]) => {
                                for p in &mut line.points {
                                    *p = a.lerp(*b, p.x.clamp(0.0, 1.0)).extend(0.0);
                                }
                            }
                            None => empty(line),
                        }
                    }
                });
            } else {
                scene.always(h, move |frame, cx| {
                    let Some(source) = cx.get(inset).source() else {
                        return empty(frame);
                    };
                    let said = (!is_border).then(|| frame.stroke.paint.clone());
                    frame.map_points(&Rect::UNIT.onto(source));
                    // a gradient that is not that of the border is where it was said
                    if let Some(paint) = said {
                        frame.stroke.paint = paint;
                    }
                });
            }
            h
        });
        #[cfg(feature = "files")]
        scene.said_object(h, visible, "InsetGuide", &saved);
        h
    }
}

/// Leaves `v` without points.
fn empty(v: &mut VItem) {
    (v.points, v.subpath_starts) = (Vec::new(), vec![0]);
}

impl Handle<InsetView> {
    /// Shows the inset: it starts over what it looks at, as large as that is seen, and grows to
    /// its place (1 s, `smooth`).
    ///
    /// The point and the camera of the scene may move meanwhile. If the point is behind the
    /// camera, the inset comes out of the middle of its place, so it jumps if the point goes
    /// there while it opens. An inset that is already open starts again from its point.
    pub fn open(self) -> InsetMotion {
        self.motion(true)
    }

    /// Takes the inset back to over what it looks at, and hides it (1 s, `smooth`). It can be
    /// shown again with [`open`](Self::open) or as any other item. One that is hidden is first
    /// shown in its place.
    pub fn close(self) -> InsetMotion {
        self.motion(false)
    }

    fn motion(self, opens: bool) -> InsetMotion {
        InsetMotion {
            inset: self,
            opens,
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    /// A small rectangle around what the inset looks at, where the inset starts to
    /// [`open`](Self::open). It is there whether the inset is shown or not, unless the point is
    /// behind the camera.
    ///
    /// It goes with the point on its own. Its style can be animated, and
    /// [`Create`](struct@crate::anim::Create) draws it, but moving it does nothing that makes
    /// sense.
    pub fn frame(self) -> InsetGuide {
        self.guide(false)
    }

    /// The two lines between the [`frame`](Self::frame) and the inset, each from a corner of the
    /// frame to the same corner of the inset, that go around both: a group of two items.
    ///
    /// There are none while the inset is hidden, nor while one of the two rectangles is inside of
    /// the other. As they stop being so, the lines come out of the border of the larger one.
    ///
    /// The frame is as wide for its height as the inset, also if that is stretched.
    pub fn lines(self) -> InsetGuide {
        self.guide(true)
    }

    fn guide(self, has_lines: bool) -> InsetGuide {
        InsetGuide {
            inset: self,
            has_lines,
            stroke: None,
        }
    }
}

impl AnimBuilder<InsetView> {
    /// Changes to `height` the units of the scene that are seen in the inset from top to
    /// bottom. The zoom is even, as that of the [camera](AnimBuilder::zoom).
    ///
    /// # Panics
    ///
    /// If `height` is not finite and positive.
    #[track_caller]
    pub fn height(self, height: f32) -> Self {
        check_height(height);
        step!(self, height(height), {
            self.op(move |_, a, view| view.height = blend_height(view.height, height, a))
        })
    }
}

crate::short::short! {
    Inset (width: f32, height: f32) -> Inset;
}
