//! Going from one point to another along an arc of a circle.

use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// The instant `t` of a movement along an arc, the same for every point that moves.
///
/// The arc turns around `OUT`, counterclockwise if the angle is positive, and the depth
/// goes in a straight line. With angle `0` all of it does.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArcStep {
    /// `0` is the start and `1` the end. It can be out of them, on the same circle.
    pub(crate) t: f32,
    /// What turns and scales the way from one end to the other into the way that has
    /// been made, as a complex number. Nothing if it is straight.
    turn: Option<Vec2>,
}

impl ArcStep {
    /// The instant `t` of an arc of `angle` radians, which [`check_arc`] accepts.
    pub(crate) fn new(angle: f32, t: f32) -> Self {
        let turn = (angle != 0.0).then(|| {
            // in `f64`, half of the smallest angle is not zero
            let (half, t) = (f64::from(angle) / 2.0, f64::from(t));
            // the chord of the part that has been made, over the whole one
            let scale = (t * half).sin() / half.sin();
            let (sin, cos) = ((t - 1.0) * half).sin_cos();
            Vec2::new((scale * cos) as f32, (scale * sin) as f32)
        });
        Self { t, turn }
    }

    /// Where what goes from `a` to `b` is. On an arc it is exactly one of them at the
    /// ends, although the other is not finite.
    pub(crate) fn between(&self, a: Vec3, b: Vec3) -> Vec3 {
        match (self.turn, self.t) {
            (None, t) => a.lerp(b, t),
            (_, 0.0) => a,
            (_, 1.0) => b,
            _ => a + self.part_of(b - a),
        }
    }

    /// How much of the movement `way` has been made.
    pub(crate) fn part_of(&self, way: Vec3) -> Vec3 {
        match self.turn {
            None => way * self.t,
            Some(turn) => way.truncate().rotate(turn).extend(way.z * self.t),
        }
    }
}

/// Panics if there is no arc of `angle` radians between two points.
///
/// # Panics
///
/// If `angle` is not finite or is a full turn or more, in either direction.
#[track_caller]
pub fn check_arc(angle: f32) {
    assert!(
        angle.abs() < TAU,
        "fernim: the angle of an arc must be finite and less than a full turn, got {angle}"
    );
}
