//! [`struct@Spring`]: a coil between two points.

use fernim_core::item::{IntoItem, IntoPaint, Point, Stroke, VItem};
use fernim_core::math::consts::WHITE;
use fernim_core::math::line_bezier;
use glam::Vec3;

/// A spring seen from the side, between two points.
///
/// It is drawn for how long it is, so one that is stretched is drawn again at each instant:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_dynamics::Spring;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let weight = sc.add(Square(1.0).shift(RIGHT * 2.0));
/// sc.add(Redraw(move |cx| Spring(LEFT * 4.0, cx.get(weight).left())));
/// sc.play(weight.anim().shift(RIGHT));
/// ```
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Spring {
    ends: [Vec3; 2],
    coils: usize,
    width: f32,
    straight: f32,
    stroke: Stroke,
}

impl Spring {
    /// The spring from `start` to `end`, with 10 coils of 0.4 units, white and 3 wide.
    pub fn new(start: impl Into<Point>, end: impl Into<Point>) -> Self {
        Self {
            ends: [start.into().0, end.into().0],
            coils: 10,
            width: 0.4,
            straight: 0.3,
            stroke: Stroke::new(WHITE, 3.0),
        }
    }

    /// Sets how many coils it has (default `10`).
    pub fn coils(mut self, n: usize) -> Self {
        self.coils = n;
        self
    }

    /// Sets how wide it is (default `0.4`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets how long the straight part at each end is (default `0.3`). If there is no room for
    /// them, they are a quarter of the spring.
    pub fn straight(mut self, length: f32) -> Self {
        self.straight = length;
        self
    }

    /// Sets the stroke, whose width is in pixels of a height of 1080 (default white, `3.0`).
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Stroke::new(paint, width);
        self
    }

    /// The drawing.
    pub fn build(self) -> VItem {
        let [a, b] = self.ends;
        let length = a.distance(b);
        let along = (b - a).normalize_or(Vec3::X);
        // across it, in the plane of the scene unless it goes out of it
        let across = Vec3::Z.cross(along).try_normalize().unwrap_or(Vec3::X);
        let straight = self.straight.clamp(0.0, length / 4.0);
        let mut corners = vec![a, a + along * straight];
        let half = (length - 2.0 * straight) / (2 * self.coils).max(1) as f32;
        for i in 0..2 * self.coils {
            let side = if i % 2 == 0 { 0.5 } else { -0.5 };
            let middle = a + along * (straight + half * (i as f32 + 0.5));
            corners.push(middle + across * self.width * side);
        }
        corners.extend([b - along * straight, b]);
        let mut v = VItem::empty();
        for ends in corners.windows(2) {
            v.points.extend(line_bezier(ends[0], ends[1]));
        }
        v.stroke = self.stroke;
        v
    }
}

impl IntoItem for Spring {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

impl From<Spring> for VItem {
    fn from(spring: Spring) -> VItem {
        spring.build()
    }
}

/// [`Spring::new`] without `::new`: the spring from `start` to `end`.
#[allow(non_snake_case)]
pub fn Spring(start: impl Into<Point>, end: impl Into<Point>) -> Spring {
    Spring::new(start, end)
}
