//! [`struct@Star`]: a star with any number of points.

use super::*;

/// A star of `n` points centered at the origin, one of them up.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let star = Star(5, 2.0).fill(YELLOW, 1.0).build();
/// assert_eq!(star.points.len(), 10 * 4);
/// assert!((star.top().y - 2.0).abs() < 1e-5);
/// ```
///
/// With 5 points or more, its sides are in line with each other two by two, as those of a star
/// that is drawn without lifting the pencil. [`inner_radius`](Self::inner_radius) says how deep
/// it goes in between.
#[derive(Clone, Debug)]
pub struct Star {
    /// How many points it has, at least 2.
    pub n: usize,
    /// From the center to each point.
    pub outer_radius: f32,
    /// From the center to each corner between two points.
    pub inner_radius: f32,
    /// Angle of the first point, in radians.
    pub start_angle: f32,
    pub(super) stroke: Stroke,
    pub(super) backdrop: Option<Stroke>,
    pub(super) fill: Fill,
}

impl Star {
    /// Creates one with `n` points at a distance `radius` from the center.
    ///
    /// # Panics
    ///
    /// If `n < 2`.
    #[track_caller]
    pub fn new(n: usize, radius: f32) -> Self {
        assert!(n >= 2, "fernim: Star needs at least 2 points");
        let half = PI / n as f32;
        // where the lines from a point to those after the next ones cross
        let deep = if n >= 5 {
            (2.0 * half).cos() / half.cos()
        } else {
            0.4
        };
        Self {
            n,
            outer_radius: radius,
            inner_radius: radius * deep,
            start_angle: FRAC_PI_2,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }

    /// Sets how far from the center the corners between the points are.
    pub fn inner_radius(mut self, r: f32) -> Self {
        self.inner_radius = r;
        self
    }

    /// Sets the angle of the first point.
    pub fn start_angle(mut self, a: f32) -> Self {
        self.start_angle = a;
        self
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let corners = (0..2 * self.n).map(|i| {
            let angle = self.start_angle + i as f32 * PI / self.n as f32;
            let radius = if i % 2 == 0 {
                self.outer_radius
            } else {
                self.inner_radius
            };
            Vec3::new(angle.cos() * radius, angle.sin() * radius, 0.0)
        });
        Polygon {
            stroke: self.stroke,
            backdrop: self.backdrop,
            fill: self.fill,
            ..Polygon::new(corners)
        }
        .build()
    }
}

into_vitem!(Star);
crate::short::short! {
    Star (n: usize, radius: f32) -> Star;
}
