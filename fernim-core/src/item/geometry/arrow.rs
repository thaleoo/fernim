//! Arrows with a curved shaft, or with a tip at each end.

use super::*;

impl Arrow {
    /// Bends the shaft into an arc that makes this much of a turn, counterclockwise from the
    /// start to the end if it is positive. It is on the plane of the screen.
    ///
    /// # Panics
    ///
    /// Unless `|angle| < TAU`.
    #[track_caller]
    pub fn curve(mut self, angle: f32) -> Self {
        assert!(
            angle.abs() < TAU,
            "fernim: the angle of an arrow must satisfy |angle| < TAU, got {angle}"
        );
        self.angle = angle;
        self
    }

    /// Gives it a tip at its start too.
    pub fn double(mut self) -> Self {
        self.double = true;
        self
    }

    /// The one that has a curve or two tips.
    pub(super) fn bent(self) -> VItem {
        let chord = self.end - self.start;
        let long = chord.length();
        if !(long > 0.0 && long.is_finite()) {
            return VItem::empty();
        }
        // the tips are smaller if there is no place for them
        let tips = if self.double { 2.0 } else { 1.0 };
        let fits = (long / tips / self.tip_length).min(1.0);
        let (tip_length, tip_width) = (self.tip_length * fits, self.tip_width * fits);

        let (shaft, bases) = if self.angle.abs() < 1e-4 {
            let way = chord / long * tip_length;
            let start = if self.double {
                self.start + way
            } else {
                self.start
            };
            let end = self.end - way;
            (line_bezier(start, end).to_vec(), [start, end])
        } else {
            let half = self.angle / 2.0;
            let radius = long / (2.0 * half.sin().abs());
            let left = Vec3::new(-chord.y, chord.x, 0.0);
            let center = (self.start + self.end) / 2.0 + left / (2.0 * half.tan());
            let from = self.start - center;
            let first = from.y.atan2(from.x);
            // what a tip takes of the turn
            let tip = 2.0 * (tip_length / (2.0 * radius)).min(1.0).asin();
            let tip = tip.min(self.angle.abs() / tips) * self.angle.signum();
            let start = if self.double { first + tip } else { first };
            let arc = arc_points(radius, start, first + self.angle - tip);
            let arc: Vec<Vec3> = arc
                .into_iter()
                .map(|p| p + center.with_z(self.start.z))
                .collect();
            let bases = [arc[0], arc[arc.len() - 1]];
            (arc, bases)
        };

        let mut parent = VItem::empty();
        parent.stroke.paint = self.stroke.paint.clone();
        parent.fill.paint = self.paint.clone();
        let backdrop = self.backdrop.clone();
        parent.add(styled(shaft, self.stroke, Fill::default(), backdrop));
        let ends = [(self.end, bases[1]), (self.start, bases[0])];
        for (end, base) in ends.into_iter().take(tips as usize) {
            let way = (end - base).normalize_or_zero();
            let side = Vec3::new(-way.y, way.x, 0.0) * (tip_width / 2.0);
            let mut tip = Polygon::new([end, base + side, base - side])
                .stroke(self.paint.clone(), 2.0)
                .fill(self.paint.clone(), 1.0)
                .build();
            tip.backdrop.clone_from(&self.backdrop);
            parent.add(tip);
        }
        parent
    }
}

/// An [`Arrow`](struct@Arrow) with a tip at each end: its children are the shaft, the tip at
/// `end` and the one at `start`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let arrow = DoubleArrow(LEFT, RIGHT).color(YELLOW).build();
/// assert_eq!(arrow.children.len(), 3);
/// ```
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn DoubleArrow(start: impl Into<Point>, end: impl Into<Point>) -> Arrow {
    Arrow::new(start, end).double()
}

/// An [`Arrow`](struct@Arrow) that makes this much of a turn from `start` to `end`,
/// counterclockwise if `angle` is positive.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let below = CurvedArrow(LEFT, RIGHT, PI / 2.0).build();
/// assert!(below.bottom().y < -0.4);
/// let above = CurvedArrow(LEFT, RIGHT, -PI / 2.0).build();
/// assert!(above.top().y > 0.4);
/// ```
///
/// # Panics
///
/// Unless `|angle| < TAU`.
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
#[track_caller]
pub fn CurvedArrow(start: impl Into<Point>, end: impl Into<Point>, angle: f32) -> Arrow {
    Arrow::new(start, end).curve(angle)
}

/// A [`CurvedArrow`] with a tip at each end.
///
/// # Panics
///
/// Unless `|angle| < TAU`.
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
#[track_caller]
pub fn CurvedDoubleArrow(start: impl Into<Point>, end: impl Into<Point>, angle: f32) -> Arrow {
    CurvedArrow(start, end, angle).double()
}
