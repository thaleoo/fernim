//! [`struct@Angle`]: the arc, or the corner, of the angle between two lines.

use super::*;
use crate::item::{IntoItem, Visual};
use crate::math::consts::OUT;

/// Between the arc and a label.
const LABEL_GAP: f32 = 0.12;

/// The arc of the angle `a`-`vertex`-`b`, 0.5 from its vertex.
///
/// It is the angle that is less than half a turn, whatever the order of `a` and `b`, and
/// [`reflex`](Self::reflex) is the other one. [`RightAngle`] draws a corner instead of an arc.
/// The points can be anywhere in space, and the arc is on their plane.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let [a, b, c] = [DL * 2.0, DR * 2.0, UR * 2.0];
/// let angle = Angle(b, a, c).radius(0.8).color(YELLOW);
/// assert!((angle.value() - 45.0 * DEGREES).abs() < 1e-5);
/// let name = angle.label(Circle(0.1)).on(&mut sc); // or `Tex("alpha")`
/// let angle = angle.on(&mut sc);
/// sc.play((Create(angle), FadeIn(name)));
/// ```
///
/// With a [fill](Self::fill) it is the whole sector, up to the vertex.
///
/// It is drawn once. For one that follows what makes the angle there is
/// [`Redraw`](struct@crate::scene::Redraw):
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(RIGHT * 2.0));
/// sc.add(Redraw(move |cx| Angle(RIGHT, ORIGIN, cx.get(dot).center())));
/// sc.play(dot.anim().move_to(UP * 2.0));
/// ```
#[derive(Clone, Debug)]
pub struct Angle {
    /// A point of the first side.
    pub a: Vec3,
    /// Where both sides meet.
    pub vertex: Vec3,
    /// A point of the other side.
    pub b: Vec3,
    pub(super) radius: f32,
    pub(super) reflex: bool,
    pub(super) corner: bool,
    pub(super) stroke: Stroke,
    pub(super) backdrop: Option<Stroke>,
    pub(super) fill: Fill,
}

impl Angle {
    /// The white arc of the angle `a`-`vertex`-`b`. If a side has no length, nothing is drawn.
    pub fn new(a: impl Into<Point>, vertex: impl Into<Point>, b: impl Into<Point>) -> Self {
        Self {
            a: a.into().0,
            vertex: vertex.into().0,
            b: b.into().0,
            radius: 0.5,
            reflex: false,
            corner: false,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }

    /// Sets how far from the vertex it is (default `0.5`, and `0.3` for a [`RightAngle`]).
    ///
    /// # Panics
    ///
    /// If `r` is not positive and finite.
    #[track_caller]
    pub fn radius(mut self, r: f32) -> Self {
        assert!(
            r.is_finite() && r > 0.0,
            "fernim: the radius of an angle must be positive and finite, got {r}"
        );
        self.radius = r;
        self
    }

    /// Goes around the other way, by the angle that is more than half a turn.
    pub fn reflex(mut self) -> Self {
        self.reflex = true;
        self
    }
    stroke_setter!();
    fill_setter!();

    /// How large it is, in radians, from `0` to a whole turn.
    pub fn value(&self) -> f32 {
        self.sides().map_or(0.0, |(.., sweep)| sweep.abs())
    }

    /// The direction of the first side, the one across it, and how much there is from one side to
    /// the other: less than nothing if it goes away from the second direction.
    fn sides(&self) -> Option<(Vec3, Vec3, f32)> {
        let first = (self.a - self.vertex).try_normalize()?;
        let last = (self.b - self.vertex).try_normalize()?;
        let across = last - first * last.dot(first);
        // half a turn, or none: any direction is across, and the arc goes to the left
        let flat = || OUT.cross(first).try_normalize().unwrap_or(Vec3::Y);
        let across = across.try_normalize().filter(|_| across.length() > 1e-5);
        let across = across.unwrap_or_else(flat);
        let angle = first.cross(last).length().atan2(first.dot(last));
        let sweep = if self.reflex { angle - TAU } else { angle };
        Some((first, across, sweep))
    }

    /// Its arc or its corner, from one side to the other.
    fn line(&self) -> Vec<Vec3> {
        let Some((first, across, sweep)) = self.sides() else {
            return Vec::new();
        };
        let at = |x: f32, y: f32| self.vertex + (first * x + across * y) * self.radius;
        if self.corner {
            let (y, x) = sweep.sin_cos();
            let corner = [at(1.0, 0.0), at(1.0 + x, y), at(x, y)];
            let sides = corner.windows(2).flat_map(|s| line_bezier(s[0], s[1]));
            return sides.collect();
        }
        let points = arc_points(1.0, 0.0, sweep);
        points.into_iter().map(|p| at(p.x, p.y)).collect()
    }

    /// Builds the item. With a fill, the line is its only child.
    pub fn build(self) -> VItem {
        let points = self.line();
        if self.fill.opacity <= 0.0 || points.is_empty() {
            return styled(points, self.stroke, self.fill, self.backdrop);
        }
        let ends = [points[0], points[points.len() - 1]];
        let mut all = line_bezier(self.vertex, ends[0]).to_vec();
        all.extend_from_slice(&points);
        all.extend(line_bezier(ends[1], self.vertex));
        let paint = self.fill.paint.clone();
        let none = Stroke::new(self.stroke.paint.clone(), 0.0);
        let mut v = styled(all, none, self.fill, None);
        let line = styled(points, self.stroke, Fill::new(paint, 0.0), self.backdrop);
        v.children.push(line);
        v
    }

    /// `item` past the middle of the arc, 0.12 away from it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let angle = Angle(RIGHT, ORIGIN, UP);
    /// let label = angle.label(Dot(ORIGIN));
    /// assert!(label.center().x > 0.0 && (label.center().x - label.center().y).abs() < 1e-5);
    /// ```
    pub fn label<I: IntoItem<Item: Visual>>(&self, item: I) -> I::Item {
        let mut item = item.into_item();
        let (Some((first, across, sweep)), root) = (self.sides(), item.root_mut()) else {
            return item;
        };
        if let Some((lo, hi)) = root.bounding_box() {
            let (y, x) = (sweep / 2.0).sin_cos();
            let way = first * x + across * y;
            // the corner is farther than an arc
            let far = if self.corner {
                self.radius * 2.0 * x.abs()
            } else {
                self.radius
            };
            let reach = support((hi - lo) / 2.0, way);
            root.move_to(self.vertex + way * (far + LABEL_GAP + reach));
        }
        item
    }
}

/// How far from the center of a box its ellipse gets in the direction `way`.
fn support(half: Vec3, way: Vec3) -> f32 {
    (half * way).length()
}

into_vitem!(Angle);

/// Short for [`Angle::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Angle(a: impl Into<Point>, vertex: impl Into<Point>, b: impl Into<Point>) -> Angle {
    Angle::new(a, vertex, b)
}

/// The corner that marks the angle `a`-`vertex`-`b` as a right one: an [`Angle`](struct@Angle)
/// with two straight sides, 0.3 from its vertex.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let corner = RightAngle(RIGHT * 3.0, ORIGIN, UP * 2.0).color(YELLOW).build();
/// assert!((corner.width() - 0.3).abs() < 1e-5);
/// ```
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn RightAngle(a: impl Into<Point>, vertex: impl Into<Point>, b: impl Into<Point>) -> Angle {
    Angle {
        corner: true,
        ..Angle::new(a, vertex, b).radius(0.3)
    }
}
