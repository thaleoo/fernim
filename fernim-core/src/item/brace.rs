//! [`struct@Brace`]: a brace along a side of something, and the label that goes at its tip.

use super::geometry::{fill_setter, stroke_setter};
use super::style::{color_setters, outline_setters};
use super::{Fill, Interpolate, IntoItem, Item, Placed, RenderList, Stroke, VItem, Visual};
use crate::math::bezier::line_bezier;
use crate::math::consts::WHITE;
use crate::scene::{Addable, Follow, FrameRect, InScene, Outline, Scene, Surround};
use crate::timeline::Handle;
use glam::Vec3;

/// Gap between the item and the brace.
const BUFF: f32 = 0.2;
/// Gap between the tip and a label.
const LABEL_GAP: f32 = 0.15;
/// From the ends of a brace to its tip.
const HEIGHT: f32 = 0.3;
/// Of the parts between the curls.
const THICKNESS: f32 = 0.055;
/// Of the ends.
const THIN: f32 = 0.018;
/// How long each of the four curls is, if the sharpness is 1.
const CURL: f32 = 0.6;

/// A brace along a side of something.
///
/// `Brace(near, DOWN)` is under `near`, as wide as it is, with its tip towards `DOWN`. It takes
/// anything that is a [`Surround`]: a handle, a part of an item, a `&` of an item, some
/// coordinates, or several of them. [`label`](Handle::label) puts something at its tip.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let bar = sc.add(Rectangle(4.0, 1.0));
/// let brace = Brace(bar, DOWN).color(YELLOW).on(&mut sc);
/// let label = brace.label(Square(0.3)); // or `Tex("x + 1")`
/// sc.play((GrowFromCenter(brace), FadeIn(label)));
/// ```
///
/// It also takes two points, which may be coordinates, to go from one to the other:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let step = Brace([axes.at(1.0, 0.0), axes.at(3.0, 0.0)], DOWN).on(&mut sc);
/// sc.play(GrowFromCenter(step));
/// assert!((sc.get(step).root().width() - 2.0).abs() < 1e-3);
/// ```
///
/// `direction` can be any other than the four sides: for the slanted side of a triangle, the one
/// that is perpendicular to it. If the item is on a plane that is not the XY one, the brace is
/// on it too, and goes towards `direction` as far as it can there.
///
/// # When it is placed
///
/// Once, as a [`SurroundingRectangle`](struct@super::SurroundingRectangle#where-it-is): it does not
/// follow the item. For one that does there is [`Redraw`](struct@crate::scene::Redraw), and its
/// label can be pulled by the [`tip`](Handle::tip):
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let bar = sc.add(Rectangle(4.0, 1.0));
/// let brace = sc.add(Redraw(move |cx| Brace(&cx.get(bar), DOWN)));
/// let label = Square(0.3).build();
/// sc.add(Redraw(move |cx| cx.get(brace).label(label.clone())));
/// sc.play(bar.anim().scale(1.5));
/// ```
#[derive(Clone, Debug)]
pub struct Brace<P = Outline> {
    around: P,
    direction: Vec3,
    buff: f32,
    sharpness: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Brace {
    /// A white brace on the side of `near` towards `direction`, 0.2 away from it.
    ///
    /// # Panics
    ///
    /// If `direction` is zero or not finite.
    #[allow(clippy::new_ret_no_self)]
    #[track_caller]
    pub fn new<S: Surround>(near: S, direction: Vec3) -> Brace<S::Kept> {
        assert!(
            direction.is_finite() && direction != Vec3::ZERO,
            "fernim: the direction of a brace must be finite and not zero, got {direction}"
        );
        Brace {
            around: near.keep(),
            // first by its largest coordinate: the length of a finite vector may overflow
            direction: (direction / direction.abs().max_element()).normalize(),
            buff: BUFF,
            sharpness: 2.0,
            stroke: Stroke::new(WHITE, 0.0),
            backdrop: None,
            fill: Fill::new(WHITE, 1.0),
        }
    }
}

impl<P> Brace<P> {
    /// Sets the gap between the item and the brace (default `0.2`).
    ///
    /// # Panics
    ///
    /// If `b` is not finite.
    #[track_caller]
    pub fn buff(mut self, b: f32) -> Self {
        assert!(
            b.is_finite(),
            "fernim: the buff of a brace must be finite, got {b}"
        );
        self.buff = b;
        self
    }

    /// Sets how sharp its curls are (default `2.0`): with twice as much they are half as long.
    ///
    /// # Panics
    ///
    /// If `s` is not positive and finite.
    #[track_caller]
    pub fn sharpness(mut self, s: f32) -> Self {
        assert!(
            s.is_finite() && s > 0.0,
            "fernim: the sharpness of a brace must be positive and finite, got {s}"
        );
        self.sharpness = s;
        self
    }
    stroke_setter!();
    fill_setter!();

    /// The same along something else.
    fn along(self, outline: Outline) -> Brace {
        let Self {
            around: _,
            direction,
            buff,
            sharpness,
            stroke,
            backdrop,
            fill,
        } = self;
        Brace {
            around: outline,
            direction,
            buff,
            sharpness,
            stroke,
            backdrop,
            fill,
        }
    }
}

impl Brace {
    /// Builds the item. Along nothing, it has no points.
    pub fn build(self) -> BraceItem {
        let around = self.around.around();
        let around = around.and_then(|around| around.toward(self.direction));
        let mut root = around.map_or_else(VItem::empty, |around| {
            let mut v = outline(around.half.x, CURL / self.sharpness);
            // the foot, under the tip, and the tip: they tell where it points to
            v.marks = vec![Vec3::ZERO, Vec3::Y * HEIGHT];
            v.shift(Vec3::Y * (around.half.y + self.buff));
            around.place_own(v, self.around.z_index())
        });
        (root.stroke, root.fill, root.backdrop) = (self.stroke, self.fill, self.backdrop);
        BraceItem {
            root,
            direction: self.direction,
        }
    }

    /// `item` past the tip, as [`BraceItem::label`] puts it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let square = Square(2.0);
    /// let brace = Brace(&square, RIGHT);
    /// let label = brace.label(Dot(ORIGIN));
    /// let all = vgroup![square, brace, label].shift(LEFT);
    /// assert!(all.children[2].center().x > 0.0);
    /// ```
    pub fn label<I: IntoItem<Item: Visual>>(&self, item: I) -> I::Item {
        self.clone().build().label(item)
    }
}

/// A brace `2 * half` wide with its ends on the x axis and its tip above the origin. It has the
/// same curves whatever its size, so that any two can turn into each other.
fn outline(half: f32, curl: f32) -> VItem {
    let curl = curl.min(half / 2.0);
    let middle = HEIGHT / 2.0;
    let (low, high) = (middle - THICKNESS / 2.0, middle + THICKNESS / 2.0);
    let thin = THIN.min(half / 4.0);
    let at = |x: f32, y: f32| Vec3::new(x, y, 0.0);
    // From an end to the tip, and back along the side of the item. The curls leave each end
    // straight up and get level, and then the other way round.
    let bend = 0.6;
    let up = |x0: f32, x1: f32, y0: f32, y1: f32| {
        [
            at(x0, y0),
            at(x0, y0 + (y1 - y0) * bend),
            at(x1 - (x1 - x0) * bend, y1),
            at(x1, y1),
        ]
    };
    let level = |x0: f32, x1: f32, y0: f32, y1: f32| {
        let mut c = up(x1, x0, y1, y0);
        c.reverse();
        c
    };
    let right = [
        up(half, half - curl, 0.0, high),
        line_bezier(at(half - curl, high), at(curl, high)),
        level(curl, thin / 2.0, high, HEIGHT),
        // the end of the tip, half of it
        line_bezier(at(thin / 2.0, HEIGHT), at(0.0, HEIGHT)),
        // back
        level(curl, 0.0, low, HEIGHT - 2.0 * THICKNESS),
        line_bezier(at(half - curl, low), at(curl, low)),
        up(half - thin, half - curl, 0.0, low),
        line_bezier(at(half, 0.0), at(half - thin, 0.0)),
    ];
    let mirrored = |c: [Vec3; 4]| c.map(|p| at(-p.x, p.y));
    let reversed = |mut c: [Vec3; 4]| {
        c.reverse();
        c
    };
    let [a, b, c, d, e, f, g, h] = right;
    let mut v = VItem::empty();
    // up the right half, down the left one, and back along the inner side
    let outer = [a, b, c, d].into_iter();
    let outer = outer.chain([d, c, b, a].map(|c| reversed(mirrored(c))));
    let inner = [mirrored(h), mirrored(g), mirrored(f), mirrored(e)].into_iter();
    let inner = inner.chain([e, f, g, h].map(reversed));
    v.points = outer.chain(inner).flatten().collect();
    v
}

/// A drawn [`Brace`](struct@Brace), which knows where its tip is.
#[derive(Clone, Debug)]
pub struct BraceItem {
    root: VItem,
    /// Where it was told to point to, for when it does not know it.
    direction: Vec3,
}

impl BraceItem {
    /// Its foot and its tip, if it is still a brace.
    fn ends(&self) -> Option<[Vec3; 2]> {
        let ends = <[Vec3; 2]>::try_from(self.root.marks.as_slice()).ok();
        ends.filter(|ends| ends.iter().all(|p| p.is_finite()))
    }

    /// The point of its tip, wherever it has been moved. If it has turned into something else,
    /// the edge of that.
    pub fn tip(&self) -> Vec3 {
        let edge = || self.root.edge(self.direction);
        self.ends().map_or_else(edge, |[_, tip]| tip)
    }

    /// Where it points to, away from the item: a vector of length 1.
    pub fn direction(&self) -> Vec3 {
        let way = self
            .ends()
            .and_then(|[foot, tip]| (tip - foot).try_normalize());
        way.unwrap_or(self.direction)
    }

    /// `item` past the tip, centered with it and 0.15 away. If the brace is fixed on the screen
    /// or faces the camera, so does the item, unless it has a placement of its own.
    ///
    /// For another gap there is `item.next_to(brace.tip(), DOWN, 0.5)`.
    pub fn label<I: IntoItem<Item: Visual>>(&self, item: I) -> I::Item {
        let mut item = item.into_item();
        let (way, root) = (self.direction(), item.root_mut());
        if let Some((lo, hi)) = root.bounding_box() {
            // half of what the box takes in that direction, so that no corner of it is nearer
            let reach = ((hi - lo) / 2.0).dot(way.abs());
            root.move_to(self.tip() + way * (LABEL_GAP + reach));
        }
        if root.placement.is_none() {
            (root.placement, root.pivot) = (self.root.placement, self.root.pivot);
        }
        item
    }
}

impl Item for BraceItem {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    crate::anim::fields::saved_visual!();
}

/// How a [`BraceItem`] is written: where it is, and not what it goes around.
#[cfg(feature = "files")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BraceData {
    #[serde(with = "crate::file::direction")]
    direction: Vec3,
    drawing: VItem,
}

#[cfg(feature = "files")]
impl crate::file::Object for BraceData {
    const NAME: &'static str = "BraceItem";
    type Item = BraceItem;
    fn draw(&self) -> BraceItem {
        BraceItem {
            root: self.drawing.clone(),
            direction: self.direction,
        }
    }
}

impl Visual for BraceItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        let mut drawing = self.root.clone();
        (drawing.made, drawing.done) = (None, None); // what was done to it is in its points
        let data = BraceData {
            direction: self.direction,
            drawing,
        };
        crate::file::describe_as(&data, &data.drawing)
    }

    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl Interpolate for BraceItem {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let near = if t < 1.0 { self } else { other };
        Self {
            root: self.root.interpolate(&other.root, t),
            direction: near.direction,
        }
    }
}

impl From<BraceItem> for VItem {
    fn from(b: BraceItem) -> VItem {
        b.root
    }
}

impl From<Brace> for VItem {
    fn from(b: Brace) -> VItem {
        b.build().root
    }
}

impl IntoItem for Brace {
    type Item = BraceItem;
    fn into_item(self) -> BraceItem {
        self.build()
    }
}

impl<P: InScene> Addable for Brace<P> {
    type Item = BraceItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<BraceItem> {
        let outline = self.around.find(scene);
        self.along(outline).add_to(scene, visible)
    }
}

/// An item that will go past the tip of a brace when it is added; see [`Handle::label`].
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct BraceLabel<I> {
    brace: Handle<BraceItem>,
    item: I,
}

impl<I: IntoItem<Item: Visual>> Addable for BraceLabel<I> {
    type Item = I::Item;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<I::Item> {
        let brace = scene.look_now(|cx| cx.get(self.brace));
        brace.label(self.item).add_to(scene, visible)
    }
}

impl Handle<BraceItem> {
    /// `item` past the tip of the brace, as [`BraceItem::label`] puts it: a formula, a
    /// text or any other. It is an item of its own, placed when it is added, where the
    /// brace is then.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let brace = Brace(&Square(2.0), DOWN).on(&mut sc);
    /// let label = brace.label(Circle(0.2)).on(&mut sc);
    /// sc.play((GrowFromCenter(brace), FadeIn(label)));
    /// sc.play(label.anim().color(YELLOW));
    /// ```
    pub fn label<I: IntoItem<Item: Visual>>(self, item: I) -> BraceLabel<I> {
        BraceLabel { brace: self, item }
    }

    /// The point of its tip, wherever it goes, for what follows it or goes
    /// [next to](super::ItemExt::next_to) it.
    pub fn tip(self) -> Follow {
        Follow::tip(self, None, move |cx| {
            let brace = cx.last_seen(self);
            cx.in_scene(brace.tip(), Placed::of(brace.root(), Placed::World))
        })
    }
}

/// Short for [`Brace::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
#[track_caller]
pub fn Brace<S: Surround>(near: S, direction: Vec3) -> Brace<S::Kept> {
    Brace::new(near, direction)
}
