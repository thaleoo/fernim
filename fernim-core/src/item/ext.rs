//! [`ItemExt`]: what an item is given while it is described.

use super::{IntoItem, IntoPaint, Paint, Placement, Point, VItem, Visual};
use crate::coords::{Anchor, CoordSystem, SystemRef};
#[cfg(feature = "files")]
use crate::scene::Live;
use crate::scene::{FrameRect, Linked, Near, Side};
use crate::timeline::Handle;
use glam::Vec3;
use std::sync::Arc;

/// Placing an item, giving it its style and linking it before it is added to a scene, one step
/// after another.
///
/// Every item with a root [`VItem`] and every geometry builder has these methods. They
/// do what those of [`VItem`] do, but take the item and give it back. A builder becomes
/// a [`VItem`], so what only the builder has, as the `radius` of a dot, goes first, and any other
/// item keeps its type. What needs the scene to become an item does not have them: an item is placed
/// before it is linked, as in `label.shift(UP).pin(axes)`.
///
/// They have the names of those of [`VItem`], which change it in place and take a `&mut`:
/// in `|v| v.shift(UP)`, what [`Scene::set`](crate::scene::Scene::set) or an updater gives
/// is one. A [`VItem`] of your own, in a variable or in `v.children[0]`, goes to these, so to
/// change it in place there is `v.children[0].root_mut().shift(UP)`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.play(Create(Square(2.0).fill(RED, 1.0).rotate(PI / 4.0).shift(LEFT)));
/// sc.play(FadeIn(Rectangle(4.0, 1.0).to_edge(UP, 0.5).fixed()));
/// ```
pub trait ItemExt: IntoItem + Sized
where
    Self::Item: Visual,
{
    /// The item with its center at `place`: a point, or whatever [`next_to`](Self::next_to) takes,
    /// for its center.
    ///
    /// On something that is in a scene it gives a [`Beside`](crate::scene::Beside), which is
    /// placed when it is added, so it goes last.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let square = sc.add(Square(2.0).move_to((3.0, 1.0)));
    /// let dot = sc.add(Dot(ORIGIN).move_to(square));
    /// let corner = sc.add(Dot(ORIGIN).move_to(square.edge(UR)));
    /// assert_eq!(sc.get(dot).center(), Vec3::new(3.0, 1.0, 0.0));
    /// assert_eq!(sc.get(corner).center(), Vec3::new(4.0, 2.0, 0.0));
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn move_to<N: Near>(self, place: N) -> N::Out<Self> {
        place.put(self, Side::Center)
    }

    /// The item moved by `v`: see [`VItem::shift`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn shift(self, v: Vec3) -> Self::Item {
        edited(self, Step::Shift(v))
    }

    /// The item `factor` times as large, around its center: see [`VItem::scale`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn scale(self, factor: f32) -> Self::Item {
        edited(self, Step::Scale(factor))
    }

    /// The item `factor` times as large, around `about`: see
    /// [`VItem::scale_about`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn scale_about(self, factor: f32, about: impl Into<Point>) -> Self::Item {
        edited(self, Step::ScaleAbout(factor, about.into().0))
    }

    /// The item stretched by `factor` along an axis (0 = X, 1 = Y, otherwise Z), around its center: see
    /// [`VItem::stretch`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn stretch(self, factor: f32, dim: usize) -> Self::Item {
        edited(self, Step::Stretch(factor, dim))
    }

    /// The item scaled in proportion until it is `width` wide: see
    /// [`VItem::fit_width`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn fit_width(self, width: f32) -> Self::Item {
        edited(self, Step::FitWidth(width))
    }

    /// The item scaled in proportion until it is `height` high: see
    /// [`VItem::fit_height`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn fit_height(self, height: f32) -> Self::Item {
        edited(self, Step::FitHeight(height))
    }

    /// The item turned by `angle` radians around its center, counterclockwise: see
    /// [`VItem::rotate`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn rotate(self, angle: f32) -> Self::Item {
        edited(self, Step::Rotate(angle))
    }

    /// The item turned by `angle` radians around `about`: see
    /// [`VItem::rotate_about`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn rotate_about(self, angle: f32, about: impl Into<Point>) -> Self::Item {
        edited(self, Step::RotateAbout(angle, about.into().0))
    }

    /// The item turned by `angle` radians around the line through `about` along `axis`: see
    /// [`VItem::rotate_axis`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn rotate_axis(self, angle: f32, axis: Vec3, about: impl Into<Point>) -> Self::Item {
        edited(self, Step::RotateAxis(angle, axis, about.into().0))
    }

    /// The item at the edge or the corner of the frame in `direction`, `buff` away from
    /// it: see [`VItem::to_edge`].
    ///
    /// The frame is that of the video, whatever its proportion, and the item goes to its edge
    /// when it is added to the scene. What was placed next to it before goes with it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig { width: 1080, height: 1920, ..Default::default() });
    /// let bar = Rectangle(1.0, 0.5).to_edge(UL, 0.5);
    /// let dot = Dot(ORIGIN).next_to(&bar, RIGHT, 0.2);
    /// let (bar, dot) = (sc.add(bar), sc.add(dot));
    /// assert!((sc.get(bar).edge(UL) - Vec3::new(-1.75, 3.5, 0.0)).length() < 1e-5);
    /// assert!((sc.get(dot).left().x - sc.get(bar).right().x - 0.2).abs() < 1e-5);
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn to_edge(self, direction: Vec3, buff: f32) -> Self::Item {
        edited(self, Step::ToEdge(direction, buff))
    }

    /// The item at the edge or the corner of `frame` in `direction`, `buff` away from it: see
    /// [`VItem::to_edge_of`]. For the frame of the video itself there is
    /// [`to_edge`](Self::to_edge).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let sc = Scene::new(SceneConfig { width: 1080, height: 1920, ..Default::default() });
    /// let square = Square(1.0).to_edge_of(sc.frame(), LEFT, 0.5);
    /// assert!((square.left().x + 1.75).abs() < 1e-5);
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn to_edge_of(self, frame: FrameRect, direction: Vec3, buff: f32) -> Self::Item {
        edited(self, Step::ToEdgeOf(frame, direction, buff))
    }

    /// The item next to `near`, on its side towards `direction` and `buff` away from
    /// it: see [`VItem::next_to`].
    ///
    /// Next to a point, `(x, y)` or a `Vec3`, or to a `&` of an item or a builder, it is
    /// placed now. Next to a handle or a [`Target`], or to coordinates such as
    /// `axes.at(2.0, 1.0)`, it is placed when it is added to the scene, where they are then.
    /// That gives a [`Beside`], which goes last: `.fixed()` and the like go before. An
    /// animation adds it when its `play` begins, so to go where something ends up, use a
    /// separate `play`.
    ///
    /// The camera does not count: next to an item of the scene, a
    /// [fixed](super::ItemExt::fixed) one goes to the same coordinates of the frame.
    ///
    /// It is placed once and does not follow anything. For that there are
    /// [`ItemExt::pin`] and [`Scene::always`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let square = Square(2.0);
    /// let dot = Dot(ORIGIN).radius(0.1).next_to(&square, RIGHT, 0.5);
    /// assert!((dot.center() - RIGHT * 1.6).length() < 1e-5);
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let square = sc.add(square);
    /// sc.play(square.anim().move_to((3.0, 0.0)));
    /// let dot = sc.add(Dot(ORIGIN).radius(0.1).next_to(square, RIGHT, 0.5));
    /// assert!((sc.get(dot).center() - RIGHT * 4.6).length() < 1e-5);
    /// ```
    ///
    /// [`Target`]: crate::scene::Target
    /// [`Beside`]: crate::scene::Beside
    /// [`ItemExt::pin`]: crate::item::ItemExt::pin
    /// [`Scene::always`]: crate::scene::Scene::always
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn next_to<P: Near>(self, near: P, direction: Vec3, buff: f32) -> P::Out<Self> {
        near.put(self, Side::Next(direction, buff))
    }

    /// The item moved so that its edge in `direction` is at the height of that of `near`, or as far to
    /// the side: with `LEFT`, both begin at the same x. See [`VItem::align_to`].
    ///
    /// It takes what [`next_to`](Self::next_to) takes, and gives the same.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let title = Rectangle(4.0, 1.0).move_to((1.0, 3.0));
    /// let text = Rectangle(2.0, 1.0).align_to(&title, LEFT);
    /// assert!((text.left() - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-5);
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn align_to<P: Near>(self, near: P, direction: Vec3) -> P::Out<Self> {
        near.put(self, Side::Aligned(direction))
    }

    /// The item with its children in a line along `direction`, `buff` apart: see
    /// [`VItem::arrange`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let row = vgroup![Square(1.0), Circle(0.5)].arrange(RIGHT, 0.5);
    /// assert!((row.width() - 2.5).abs() < 1e-5);
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn arrange(self, direction: Vec3, buff: f32) -> Self::Item {
        edited(self, Step::Arrange(direction, buff))
    }

    /// The item with its children in a grid of `columns` columns, in rows and `buff` apart:
    /// see [`VItem::arrange_in_grid`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let grid = VItem::group(vec![Dot(ORIGIN).into(); 100]).arrange_in_grid(10, 0.2);
    /// assert_eq!(grid.children.len(), 100);
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn arrange_in_grid(self, columns: usize, buff: f32) -> Self::Item {
        edited(self, Step::ArrangeInGrid(columns, buff))
    }

    /// The item with this paint, in its stroke and its fill: see
    /// [`VItem::color`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    #[track_caller]
    fn color(self, paint: impl IntoPaint) -> Self::Item {
        edited(self, Step::Color(paint.into_paint()))
    }

    /// The item with a stroke of this paint and width: see
    /// [`VItem::stroke`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    #[track_caller]
    fn stroke(self, paint: impl IntoPaint, width: f32) -> Self::Item {
        edited(self, Step::Stroke(paint.into_paint(), width))
    }

    /// The item with this paint in its stroke: see
    /// [`VItem::stroke_color`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    #[track_caller]
    fn stroke_color(self, paint: impl IntoPaint) -> Self::Item {
        edited(self, Step::StrokeColor(paint.into_paint()))
    }

    /// The item with a stroke of this width: see
    /// [`VItem::stroke_width`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn stroke_width(self, width: f32) -> Self::Item {
        edited(self, Step::StrokeWidth(width))
    }

    /// The item with a fill of this paint and opacity: see
    /// [`VItem::fill`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    #[track_caller]
    fn fill(self, paint: impl IntoPaint, opacity: f32) -> Self::Item {
        edited(self, Step::Fill(paint.into_paint(), opacity))
    }

    /// The item with this paint in its fill: see
    /// [`VItem::fill_color`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    #[track_caller]
    fn fill_color(self, paint: impl IntoPaint) -> Self::Item {
        edited(self, Step::FillColor(paint.into_paint()))
    }

    /// The item with a fill of this opacity: see
    /// [`VItem::fill_opacity`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn fill_opacity(self, opacity: f32) -> Self::Item {
        edited(self, Step::FillOpacity(opacity))
    }

    /// The item with this opacity, of its stroke and of its fill if it has one: see
    /// [`VItem::opacity`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let ball = Sphere(1.0).color(BLUE).shift(UP).opacity(0.5);
    /// assert_eq!(ball.fill.opacity, 0.5);
    /// ```
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn opacity(self, opacity: f32) -> Self::Item {
        edited(self, Step::Opacity(opacity))
    }

    /// The item over what has a lower `z` and under what has a higher one: see
    /// [`VItem::z_index`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    fn z_index(self, z: i32) -> Self::Item {
        edited(self, Step::ZIndex(z))
    }

    /// The item with an outline of this paint and width behind it: see
    /// [`VItem::backdrop`].
    #[must_use = "it gives the item back; to change one in place there is `root_mut()`"]
    #[track_caller]
    fn backdrop(self, paint: impl IntoPaint, width: f32) -> Self::Item {
        edited(self, Step::Backdrop(paint.into_paint(), width))
    }

    /// Fixes the item on the screen: see [`Placement::Screen`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.add(Rectangle(4.0, 1.0).to_edge(UP, 0.5).fixed());
    /// sc.play(sc.camera().anim().zoom(3.0)); // the rectangle stays where it is
    /// ```
    fn fixed(self) -> Self::Item {
        let mut item = self.into_item();
        item.root_mut().place(Some(Placement::Screen));
        item
    }

    /// Makes the item face the camera from the place where its center is now: see
    /// [`Placement::Facing`].
    ///
    /// That place moves with the whole item. It does not when only a part of it
    /// moves or is drawn, so a label is still while it is written.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let label = sc.add(Square(0.3).facing().pin(axes.at(2.0, 1.0)));
    /// sc.play(sc.camera().anim().orbit(0.5, 1.0)); // it is always seen as a square
    /// ```
    fn facing(self) -> Self::Item {
        let mut item = self.into_item();
        item.root_mut().place(Some(Placement::Facing));
        item
    }

    /// The item, attached to `to` when it is added. It does not move until the
    /// system does; see [`Scene::attach`](crate::scene::Scene::attach).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let line = sc.add(Line(ORIGIN, UR).attach(axes));
    /// let dot = sc.add_hidden(Dot(ORIGIN).pin(axes.at(1.0, 1.0)));
    /// sc.play(axes.anim().x_range(0.0..=2.0, 1.0));
    /// // (1, 1) is now in the middle of the box
    /// assert!((sc.get(dot).center() - UP).length() < 1e-4);
    /// assert!((*sc.get(line).points.last().unwrap() - UP).length() < 1e-4);
    /// ```
    fn attach<S: CoordSystem>(self, to: Handle<S>) -> Linked<Self> {
        Linked::to(self, SystemRef::new(to), None)
    }

    /// The item, with its center at the coordinates `at` when it is added, and
    /// pinned there; see [`Scene::pin`](crate::scene::Scene::pin). With the handle of a system,
    /// it is pinned where it is.
    fn pin(self, at: impl Into<Anchor>) -> Linked<Self> {
        let at = at.into();
        Linked::to(self, at.system, Some(at.coords))
    }

    /// Makes `what` be what `formula` gives, at every instant.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let r = sc.add(ValueTracker(1.0));
    /// sc.name(r, "r");
    /// let circle = Circle(1.0).color(BLUE).live("radius", "2 r").on(&mut sc);
    /// sc.play(Create(circle));
    /// sc.play(r.anim().value(1.5));
    /// assert!((sc.get(circle).width() - 6.0).abs() < 1e-3);
    /// ```
    ///
    /// `what` is one of these:
    ///
    /// - A parameter of what draws the item, with the name that it has in a
    ///   [file](crate::file): `radius` of a `Circle`, `end` of a `Line`, and those of an
    ///   [`Object`](crate::file::Object) of your own. With a point it can go inside:
    ///   `stroke.width`.
    /// - A step of [`anim`](crate::timeline::Handle::anim), which is done to the item as it is
    ///   drawn: `move_to`, `rotate`, `opacity`, `value`. If it takes several values, they
    ///   go with commas: `.live("next_to", "dot.top, UP, 0.2")`.
    ///
    /// There can be several, which go in order after the parameters.
    ///
    /// As with a [`Redraw`](struct@crate::scene::Redraw), an animation of the item takes it as it
    /// is when that begins, and the formulas go on when it ends. For an item that is in the scene
    /// already there is [`Scene::live`](crate::scene::Scene::live).
    ///
    /// # Formulas
    ///
    /// They have the numbers, the signs and the functions of an
    /// [`Expr`](crate::math::expr::Expr), and:
    ///
    /// - The name that [`Scene::name`](crate::scene::Scene::name) gave to an item before: the value
    ///   of a [`ValueTracker`](struct@super::ValueTracker) or of a number, or the center of what is
    ///   drawn. `camera` is the camera.
    /// - What an item has, after a point: `dot.x`, `y` and `z`; `box.width` and `height`; its
    ///   `center`, `top`, `bottom`, `left` and `right`; and the `start` and the `end` of a line.
    /// - `axes(x, x^2)`: where those coordinates are now. It has no space before the parenthesis.
    /// - `t`: the seconds since it was added.
    /// - Points: `(1, 2)`, `(1, 2, 3)`, `UP`, `ORIGIN`. They are added, and multiplied by numbers:
    ///   `dot + 0.5 UP`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let x = sc.add(ValueTracker(0.0));
    /// sc.name(axes, "axes");
    /// sc.name(x, "x");
    /// let dot = sc.add(Dot(ORIGIN).live("move_to", "axes(x, x^2)"));
    /// sc.name(dot, "dot");
    /// let line = sc.add(DashedLine(ORIGIN, UP).live("start", "axes(x, 0)").live("end", "dot"));
    /// sc.play(x.anim().value(1.5));
    /// let want = sc.get(axes).c2p(1.5, 2.25);
    /// assert!((sc.get(dot).center() - want).length() < 1e-4);
    /// assert!((sc.get(line).height() - want.y).abs() < 1e-3);
    /// ```
    ///
    /// Unlike a closure, a formula can be in a file: see [`SceneFile::of`].
    ///
    /// # Panics
    ///
    /// If `formula` cannot be read, or there are two for the same thing. When it is added, if a
    /// name is not that of an item, or what the formula gives is of no use there. While the scene
    /// is seen, if it gives no number, as `1 / x` when `x` is 0.
    ///
    /// [`SceneFile::of`]: crate::file::SceneFile::of
    #[cfg(feature = "files")]
    #[track_caller]
    fn live(self, what: &str, formula: &str) -> Live<Self::Item> {
        Live::of(self.into_item()).live(what, formula)
    }
}

impl<I: IntoItem> ItemExt for I where I::Item: Visual {}

/// The item after `step`.
pub(crate) fn edited<I: IntoItem<Item: Visual>>(item: I, step: Step) -> I::Item {
    let mut item = item.into_item();
    step.on(item.root_mut());
    item
}

/// What a method of [`ItemExt`] does.
///
/// The item remembers it, so that a file can say how it was made: see [`crate::file`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub(crate) enum Step {
    MoveTo(#[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3),
    Shift(#[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3),
    Scale(f32),
    ScaleAbout(
        f32,
        #[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3,
    ),
    Stretch(f32, usize),
    FitWidth(f32),
    FitHeight(f32),
    Rotate(f32),
    RotateAbout(
        f32,
        #[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3,
    ),
    RotateAxis(
        f32,
        #[cfg_attr(feature = "files", serde(with = "crate::file::direction"))] Vec3,
        #[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3,
    ),
    ToEdge(
        #[cfg_attr(feature = "files", serde(with = "crate::file::direction"))] Vec3,
        f32,
    ),
    ToEdgeOf(
        FrameRect,
        #[cfg_attr(feature = "files", serde(with = "crate::file::direction"))] Vec3,
        f32,
    ),
    NextTo(
        #[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3,
        #[cfg_attr(feature = "files", serde(with = "crate::file::direction"))] Vec3,
        f32,
    ),
    Arrange(
        #[cfg_attr(feature = "files", serde(with = "crate::file::direction"))] Vec3,
        f32,
    ),
    ArrangeInGrid(usize, f32),
    AlignTo(
        #[cfg_attr(feature = "files", serde(with = "crate::file::point"))] Vec3,
        #[cfg_attr(feature = "files", serde(with = "crate::file::direction"))] Vec3,
    ),
    Color(Paint),
    Stroke(Paint, f32),
    StrokeColor(Paint),
    StrokeWidth(f32),
    Fill(Paint, f32),
    FillColor(Paint),
    FillOpacity(f32),
    Opacity(f32),
    ZIndex(i32),
    Backdrop(Paint, f32),
    /// Next to something that is at the edge of the frame: see [`VItem::to_edge`].
    Pull(f32),
    /// Into a scene with this frame: see [`Item::place_in`](super::Item::place_in).
    PlaceIn(FrameRect),
    Fixed,
    Facing,
    /// What is flat, on the plane with this origin and these two axes: see
    /// [`VItem::put_on_plane`].
    OnPlane([Vec3; 3]),
    /// Where the origin and the ends of the unit vectors go: see [`Kept`](super::Kept).
    InSpace([Vec3; 4]),
}

impl Step {
    pub(crate) fn apply(self, v: &mut VItem) {
        match self {
            Self::MoveTo(p) => v.move_to(p),
            Self::Shift(by) => v.shift(by),
            Self::Scale(k) => v.scale(k),
            Self::ScaleAbout(k, p) => v.scale_about(k, p),
            Self::Stretch(k, dim) => v.stretch(k, dim),
            Self::FitWidth(width) => v.fit_width(width),
            Self::FitHeight(height) => v.fit_height(height),
            Self::Rotate(angle) => v.rotate(angle),
            Self::RotateAbout(angle, p) => v.rotate_about(angle, p),
            Self::RotateAxis(angle, axis, p) => v.rotate_axis(angle, axis, p),
            Self::ToEdge(direction, buff) => v.to_edge(direction, buff),
            Self::ToEdgeOf(frame, direction, buff) => v.to_edge_of(frame, direction, buff),
            Self::NextTo(p, direction, buff) => v.next_to(p, direction, buff),
            Self::Arrange(direction, buff) => v.arrange(direction, buff),
            Self::ArrangeInGrid(columns, buff) => v.arrange_in_grid(columns, buff),
            Self::AlignTo(p, direction) => v.align_to(p, direction),
            Self::Color(paint) => v.color(paint),
            Self::Stroke(paint, width) => v.stroke(paint, width),
            Self::StrokeColor(paint) => v.stroke_color(paint),
            Self::StrokeWidth(width) => v.stroke_width(width),
            Self::Fill(paint, opacity) => v.fill(paint, opacity),
            Self::FillColor(paint) => v.fill_color(paint),
            Self::FillOpacity(opacity) => v.fill_opacity(opacity),
            Self::Opacity(opacity) => v.opacity(opacity),
            Self::ZIndex(z) => v.z_index(z),
            Self::Backdrop(paint, width) => v.backdrop(paint, width),
            Self::Pull(by) => v.pulled(by),
            Self::PlaceIn(frame) => v.placed_in(frame),
            Self::Fixed => v.set_placement(Some(Placement::Screen)),
            Self::Facing => v.set_placement(Some(Placement::Facing)),
            Self::OnPlane([origin, x, y]) => v.map_points(&|p| origin + x * p.x + y * p.y),
            Self::InSpace([origin, x, y, z]) => v.map_points(&|p| {
                origin + (x - origin) * p.x + (y - origin) * p.y + (z - origin) * p.z
            }),
        };
    }

    /// Does it to `root`, which remembers it.
    pub(crate) fn on(self, root: &mut VItem) {
        let mut done = root.done.take().unwrap_or_else(|| Arc::new(Done::of(root)));
        let list = Arc::make_mut(&mut done);
        list.check(root);
        self.clone().apply(root);
        list.push(self, root);
        root.done = Some(done);
    }
}

/// How many steps an item remembers. One that an updater moves in each frame would have more
/// and more, so then they are forgotten. What drew it stays: if the item is again as it was
/// drawn, that is still how it is made.
const MOST_STEPS: usize = 1000;

/// What was done to an item since it was drawn, one step after another.
#[derive(Clone, Debug)]
pub(crate) struct Done {
    steps: Vec<Step>,
    /// Its marks as it was drawn, and after the last step: what moves it otherwise changes them.
    marks: [Vec<Vec3>; 2],
    /// Whether these steps, and nothing else, have moved it.
    is_all: bool,
}

impl Done {
    fn of(root: &VItem) -> Self {
        Self {
            steps: Vec::new(),
            marks: [root.marks.clone(), root.marks.clone()],
            is_all: true,
        }
    }

    fn check(&mut self, root: &VItem) {
        self.is_all &= self.marks[1] == root.marks;
    }

    fn push(&mut self, step: Step, root: &VItem) {
        self.steps.push(step);
        self.marks[1].clone_from(&root.marks);
        if self.steps.len() > MOST_STEPS {
            self.steps.clear();
            self.is_all = false;
        }
    }

    #[cfg(feature = "files")]
    pub(crate) fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The steps that have taken `root` where it is, if it had these marks when it was drawn and
    /// nothing else has moved it.
    pub(crate) fn all_of(root: &VItem, drawn: impl Fn(&[Vec3]) -> bool) -> Option<Vec<Step>> {
        let done = root.done.as_ref()?;
        let is_all = done.is_all && done.marks[1] == root.marks;
        let is_all = is_all && drawn(&done.marks[0]);
        is_all.then(|| done.steps.clone())
    }
}
