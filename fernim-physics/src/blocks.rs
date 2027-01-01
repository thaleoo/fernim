//! [`struct@Blocks`] and [`struct@Collide`].

use crate::path;
use fernim_core::anim::Animation;
use fernim_core::item::{IntoPaint, Rectangle, Stroke, VItem};
use fernim_core::math::consts::{BLUE, TEAL, WHITE};
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::Vec3;
use std::sync::Arc;

/// The children of the root: the floor with the wall, and the two blocks.
const SMALL: usize = 1;

/// How far the wall is from the middle.
const WALL: f32 = -6.0;

/// Two blocks without friction, one that is at rest next to a wall and a heavier one that comes to it.
///
/// If the second one weighs 1, 100, 10 000 or 1 000 000 times as much as the first one, there are 3, 31,
/// 314 or 3141 hits in all, with those of the wall: the digits of π.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_physics::{Blocks, Collide};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let blocks = Blocks(100.0).on(&mut sc);
/// sc.play(FadeIn(blocks));
/// sc.play(Collide(blocks).duration(10.0));
/// assert_eq!(sc.get(blocks).hits(), 31);
/// ```
///
/// A counter of the hits is a `Redraw` that reads [`hits`](Self::hits).
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Blocks {
    ratio: f64,
    /// How far from the wall is the left side of each one, without the width of the first one for the
    /// second one, so that they hit when both are the same.
    at: [f64; 2],
    speeds: [f64; 2],
    sides: [f32; 2],
    hits: usize,
    root: VItem,
}

impl Blocks {
    /// One that weighs 1, and another one that weighs `ratio` and comes at 1.5 units per second.
    ///
    /// # Panics
    ///
    /// If `ratio` is not from 0.01 to 10¹⁰.
    #[track_caller]
    pub fn new(ratio: f64) -> Self {
        assert!(
            (0.01..=1e10).contains(&ratio),
            "fernim: the second block weighs from 0.01 to 1e10 times as much, not {ratio}"
        );
        let sides = [0.8, (0.8 * ratio.powf(0.12) as f32).clamp(0.5, 3.0)];
        let mut blocks = Self {
            ratio,
            at: [2.0, 5.0],
            speeds: [0.0, -1.5],
            sides,
            hits: 0,
            root: VItem::empty(),
        };
        let corners = [(WALL, 2.6), (WALL, 0.0), (7.0, 0.0)];
        let floor = path(
            &corners.map(|(x, y)| Vec3::new(x, y, 0.0)),
            Stroke::new(WHITE, 4.0),
        );
        let mut parts = vec![floor];
        for (i, color) in [TEAL, BLUE].into_iter().enumerate() {
            let side = sides[i];
            let block = Rectangle::new(side, side)
                .fill(color.into_paint(), 1.0)
                .stroke(WHITE, 2.0);
            let mut block = block.build();
            block.shift(Vec3::new(blocks.x(i, blocks.at[i]), side / 2.0, 0.0));
            parts.push(block);
        }
        blocks.root = VItem::group(parts);
        blocks.root.marks = vec![Vec3::ZERO, Vec3::X];
        blocks.root.shift(Vec3::Y * -1.5);
        blocks
    }

    /// Sets how fast the second one comes, in units per second (default `1.5`).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn speed(mut self, speed: f64) -> Self {
        assert!(
            speed.is_finite() && speed > 0.0,
            "fernim: a block comes at a positive speed"
        );
        self.speeds = [0.0, -speed];
        self
    }

    /// Where the middle of a block is, from what is kept.
    fn x(&self, block: usize, at: f64) -> f32 {
        let before = if block == 1 { self.sides[0] } else { 0.0 };
        WALL + at as f32 + before + self.sides[block] / 2.0
    }

    /// How many hits there have been, with those of the wall.
    pub fn hits(&self) -> usize {
        self.hits
    }

    /// The speed of each one, positive to the right.
    pub fn speeds(&self) -> [f64; 2] {
        self.speeds
    }

    /// When the hits of the next `seconds` are, from now, for a sound.
    pub fn hit_times(&self, seconds: f32) -> Vec<f32> {
        let (ways, _) = self.run(seconds.into());
        ways[1..].iter().map(|w| w.0 as f32).collect()
    }

    /// When each part starts, with where they are and their speeds, for these seconds. And whether there
    /// are no more hits after them.
    fn run(&self, seconds: f64) -> (Vec<Way>, bool) {
        let mut ways = vec![(0.0, self.at, self.speeds)];
        loop {
            let (start, [a, b], [u, v]) = ways[ways.len() - 1];
            // the first one with the wall, or with the second one
            let wall = if u < 0.0 { a / -u } else { f64::INFINITY };
            let other = if u > v {
                (b - a) / (u - v)
            } else {
                f64::INFINITY
            };
            let after = wall.min(other).max(0.0);
            if after.is_infinite() {
                return (ways, true);
            }
            if start + after > seconds {
                return (ways, false);
            }
            let b = b + v * after;
            let (a, speeds) = if wall < other {
                (0.0, [-u, v])
            } else {
                let all = 1.0 + self.ratio;
                let first = ((1.0 - self.ratio) * u + 2.0 * self.ratio * v) / all;
                (b, [first, ((self.ratio - 1.0) * v + 2.0 * u) / all])
            };
            ways.push((start + after, [a, b], speeds));
        }
    }
}

/// When a part without hits starts, with where the blocks are and their speeds.
type Way = (f64, [f64; 2], [f64; 2]);

/// Lets two [`Blocks`](struct@Blocks) slide, from how they are (8 s). One second of theirs is one of
/// the scene.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Collide {
    target: Target<Blocks>,
    duration: f32,
}

impl Collide {
    /// Lets `blocks` slide.
    pub fn new(blocks: impl IntoTarget<Item = Blocks>) -> Self {
        Self {
            target: blocks.into_target(),
            duration: 8.0,
        }
    }

    /// Sets how long it lasts, in seconds (default `8.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

impl Animation for Collide {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let seconds = f64::from(self.duration);
        let ways = Arc::new(start.run(seconds).0);
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let time = f64::from(a) * seconds;
            let i = ways.partition_point(|w| w.0 <= time).max(1) - 1;
            let (from, at, speeds) = ways[i];
            out.at = [0, 1].map(|k| at[k] + speeds[k] * (time - from));
            out.speeds = speeds;
            out.hits = start.hits + i;
            let Some(&[zero, right]) = out.root.marks.first_chunk() else {
                return out; // it has turned into something else
            };
            for k in 0..2 {
                let by = out.x(k, out.at[k]) - start.x(k, start.at[k]);
                if let Some(v) = out.root.children.get_mut(SMALL + k) {
                    v.shift((right - zero) * by);
                }
            }
            out
        });
    }
}

/// [`Blocks::new`] without `::new`: the second one weighs `ratio` times as much as the first one.
#[allow(non_snake_case)]
#[track_caller]
pub fn Blocks(ratio: f64) -> Blocks {
    Blocks::new(ratio)
}

/// [`Collide::new`] without `::new`: lets `blocks` move and collide.
#[allow(non_snake_case)]
pub fn Collide(blocks: impl IntoTarget<Item = Blocks>) -> Collide {
    Collide::new(blocks)
}
