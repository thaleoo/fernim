//! Changes of shape, point by point: [`Homotopy`] and [`ApplyWave`].

use super::builder::split_to_bend;
use super::fields::written;
use super::several::takes_several;
use super::{Animation, timing_methods};
use crate::item::bend::map_points_of;
use crate::item::{Placement, VItem, Visual, for_family_mut};
use crate::math::rate::{Rate, linear};
use crate::scene::{FRAME_HEIGHT, IntoTarget, Recorder, Scene, Target};
use glam::Vec3;
use std::f32::consts::PI;

type MoveFn = dyn Fn(Vec3, f32) -> Vec3 + Send + Sync;

/// Takes every point `p` of an item to `f(p, t)`, as `t` goes from 0 to 1. Shows the item if
/// it was hidden.
///
/// It stays at `f(p, 1)`, or where the rate ends. `t` comes with the rate applied, and may go
/// out of `[0, 1]` if the rate does. Unless `f(p, 0)` is `p`, the item jumps when it starts.
///
/// Unlike [`apply_fn`](super::AnimBuilder::apply_fn), which goes straight to the end, it says
/// where the points are at each moment:
///
/// ```
/// use fernim_core::prelude::*;
///
/// // a line that rolls up into a circle
/// let roll = |p: Vec3, t: f32| {
///     let k = t.max(1e-3); // its curvature
///     Vec3::new((k * p.x).sin() / k, (1.0 - (k * p.x).cos()) / k, 0.0)
/// };
/// let mut sc = Scene::new(SceneConfig::default());
/// let line = sc.add(Line(LEFT * PI, RIGHT * PI));
/// sc.play(Homotopy(line, roll).duration(2.0));
/// assert!((sc.get(line).points[0] - UP * 2.0).length() < 1e-4);
/// assert!((sc.get(line).width() - 2.0).abs() < 1e-2);
/// ```
///
/// Long curves are divided first, into pieces of 0.25 units at most and no more than 64, so
/// that a line can bend, and they stay so. A point where `f` is not finite is lost while it
/// is so.
///
/// # What `p` is
///
/// The same as for `apply_fn`: the points as they are when the animation starts.
///
/// - Of an item in the scene, or a part of one such as `formula.select("x")`, points of the
///   scene. They do not count from the center of the item.
/// - Of one [fixed](crate::item::Placement::Screen) on the screen, places in the frame.
/// - Of one that [faces](crate::item::Placement::Facing) the camera, points as if it were in
///   the scene, around the one from which it faces the camera, which moves as the rest.
/// - Of one linked to some axes, points of the scene and not coordinates. If the axes move in
///   the same `play`, `p` is where the point was before, and they take `f(p, t)` with them. To
///   work with coordinates, take the [`CoordMap`](crate::coords::CoordMap) of the axes into
///   `f`. The curve of a function is no longer sampled, unless `f` only shifts it: see
///   [`Graph`](crate::coords::Graph).
///
/// The ends of gradients and the marks of the item move too, but the coordinates of some axes stay,
/// as in [`apply_fn`](super::AnimBuilder::apply_fn). Of an image, only the corners.
#[must_use = "it does nothing until it is played"]
pub struct Homotopy<T: Visual> {
    target: Target<T>,
    f: Box<MoveFn>,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> Homotopy<T> {
    /// Moves the points of `h` as `f` says (1 s, `smooth`).
    pub fn new(
        h: impl IntoTarget<Item = T>,
        f: impl Fn(Vec3, f32) -> Vec3 + Send + Sync + 'static,
    ) -> Self {
        Self {
            target: h.into_target(),
            f: Box::new(f),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

impl<T: Visual> Animation for Homotopy<T> {
    crate::anim::takes_rate!();

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        Err(crate::file::NotSaved::new(
            "the function of `Homotopy` is a closure",
        ))
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let mut start = rec.edit_state(h);
        split_to_bend(start.root_mut());
        let f = self.f;
        rec.animate(h, 0.0, self.duration, self.rate, move |t: f32| {
            let mut out = start.clone();
            map_points_of(&mut out, &|p| f(p, t));
            out
        });
    }
}

/// Into how many pieces the width of a wave is divided at least, so that what it goes
/// through bends smoothly: a wave 0.2 high is not a fifth of a pixel off.
const WAVE_PIECES: f32 = 18.0;

/// The most pieces of a curve that a wave goes through. They are enough for one as long as
/// the item and a wave of a fourteenth of it.
const WAVE_PARTS: usize = 256;

/// Sends a wave through an item, which ends exactly as it was. Shows the item if it was
/// hidden.
///
/// Each point goes away in some [`direction`](Self::direction) and comes back, those on one
/// side first. A group is crossed by one wave, and not each of its members by its own.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let row = sc.add(vgroup![Dot(LEFT), Dot(ORIGIN), Dot(RIGHT)]);
/// let before = sc.get(row).clone();
/// sc.play(ApplyWave(row).amplitude(0.5));
/// assert_eq!(sc.get(row), &before);
/// // halfway through, the crest is at the middle
/// let half = sc.finish().eval_item(row, 1.0).unwrap();
/// assert!((half.children[1].center() - UP * 0.5).length() < 1e-3);
/// ```
///
/// It is made for rates that go from 0 to 1. With any other the item is as it was at the end
/// too, even if it has to jump.
///
/// What has no width where the wave goes, as a vertical line, moves as a whole. So does what
/// is narrower there than a ten-thousandth of its largest side. The wave of what faces the
/// camera is as high whatever the zoom. That of some axes does not move their coordinates,
/// nor what is linked to them.
///
/// If the item is linked to some axes that change earlier in the same `play`, the direction
/// and the height are measured before that change, as in `anim().shift(..)`.
#[must_use = "it does nothing until it is played"]
pub struct ApplyWave<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    direction: Vec3,
    amplitude: f32,
    width: f32,
}

impl<T: Visual> ApplyWave<T> {
    /// Sends a wave through `h`, upwards and from left to right (2 s, `linear`, 0.2 units
    /// high and half as wide as `h`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 2.0,
            rate: Rate::new(linear),
            direction: Vec3::Y,
            amplitude: 0.2,
            width: 0.5,
        }
    }

    timing_methods!("linear", "2.0");

    /// Sets where the points go (default `UP`). Its length does not matter.
    ///
    /// The wave travels towards the right of it: with `UP`, from left to right, with
    /// `RIGHT`, from top to bottom, and with `DOWN`, from right to left. With `OUT` or `IN`
    /// it goes from left to right.
    ///
    /// # Panics
    ///
    /// If `d` is zero or not finite.
    #[track_caller]
    pub fn direction(mut self, d: Vec3) -> Self {
        let Some(d) = d.try_normalize() else {
            panic!("fernim: the direction of a wave must be finite and not zero, got {d}");
        };
        self.direction = d;
        self
    }

    /// Sets how far the points go, in units (default `0.2`). A negative one is the other way.
    ///
    /// # Panics
    ///
    /// If `a` is not finite.
    #[track_caller]
    pub fn amplitude(mut self, a: f32) -> Self {
        assert!(
            a.is_finite(),
            "fernim: the amplitude of a wave must be finite, got {a}"
        );
        self.amplitude = a;
        self
    }

    /// Sets how wide the wave is, as a fraction of the item (default `0.5`). With more than
    /// `1.0` there is a moment when all of the item moves.
    ///
    /// # Panics
    ///
    /// If `w` is not finite and positive.
    #[track_caller]
    pub fn width(mut self, w: f32) -> Self {
        assert!(
            w.is_finite() && w > 0.0,
            "fernim: the width of a wave must be finite and positive, got {w}"
        );
        self.width = w;
        self
    }
}

#[cfg(feature = "files")]
impl<T: Visual> crate::file::Fielded for ApplyWave<T> {
    const NAME: &'static str = "ApplyWave";
    fn write(&self, to: &mut crate::file::Fields) -> Result<(), crate::file::NotSaved> {
        use crate::file::Direction;
        to.put("item", &self.target)?;
        to.put_unless("duration", &self.duration, &2.0)?;
        to.put_unless("rate", &self.rate, &Rate::new(linear))?;
        to.put_unless("direction", &Direction(self.direction), &Direction(Vec3::Y))?;
        to.put_unless("amplitude", &self.amplitude, &0.2)?;
        to.put_unless("width", &self.width, &0.5)
    }
    fn read(from: &mut crate::file::Fields) -> Result<Self, String> {
        let mut out = Self::new(from.take::<Target<T>>("item")?)
            .duration(from.or("duration", 2.0)?)
            .rate(from.or("rate", Rate::new(linear))?)
            .amplitude(from.or("amplitude", 0.2)?)
            .width(from.or("width", 0.5)?);
        if let Some(crate::file::Direction(direction)) = from.get("direction")? {
            out = out.direction(direction);
        }
        Ok(out)
    }
}

impl<T: Visual> Animation for ApplyWave<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        let mut from = rec.start_state(h);
        let wave = Wave::new(from.root(), self.direction, self.amplitude, self.width);
        // of the scene or of the frame, where the item is
        let in_scene = rec.placements(h).contains(&Placement::World);
        let height = if in_scene {
            rec.camera().height
        } else {
            FRAME_HEIGHT
        };
        wave.split(from.root_mut(), height / 1080.0);
        let pivot = from.root().faced_from();
        // it ends at 1, where there is no wave, whatever the rate does
        let rate = self.rate;
        let rate = Rate::new(move |t| if t >= 1.0 { 1.0 } else { rate.apply(t) });
        rec.animate(h, 0.0, self.duration, rate, move |t: f32| {
            if t <= 0.0 || t >= 1.0 {
                return s.clone();
            }
            let mut out = from.clone();
            let root = out.root_mut();
            for_family_mut(root, &mut |v| wave.raise(v, t));
            root.pivot = pivot;
            out
        });
    }
}

/// What is narrower than this fraction of its largest side is flat: the width
/// that a line keeps after it is turned is only rounding.
const FLAT: f32 = 1e-4;

/// The rounding of a coordinate that has been moved many times, as a fraction of it. Ten
/// units from the origin it is a hundredth of a pixel.
const ROUNDING: f32 = 64.0 * f32::EPSILON;

/// How wide something with this box may be and still be flat.
pub(crate) fn flat_within(min: Vec3, max: Vec3) -> f32 {
    let largest = (max - min).max_element();
    let farthest = min.abs().max(max.abs()).max_element();
    FLAT * largest + ROUNDING * farthest
}

/// A wave that goes through some item.
struct Wave {
    /// How far the points go, and where to.
    way: Vec3,
    /// Where it travels, a unit vector.
    along: Vec3,
    /// Where the item starts in that direction, and its size, which is zero if it is flat.
    start: f32,
    size: f32,
    /// As a fraction of the size.
    width: f32,
}

impl Wave {
    /// `direction` is a unit vector.
    fn new(v: &VItem, direction: Vec3, amplitude: f32, width: f32) -> Self {
        let right = Vec3::new(direction.y, -direction.x, 0.0);
        let along = right.try_normalize().unwrap_or(Vec3::X);
        let family = v.family();
        let drawn = family.iter().filter(|v| v.kind.has_size());
        let points = drawn
            .flat_map(|v| v.kind.places(&v.points))
            .filter(|p| p.is_finite());
        let nothing = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        // the box of the item, and its ends where the wave goes
        let ((min, max), (lo, hi)) = points.fold(
            (nothing, (f32::INFINITY, f32::NEG_INFINITY)),
            |(b, e), p| {
                let x = p.dot(along);
                ((b.0.min(*p), b.1.max(*p)), (e.0.min(x), e.1.max(x)))
            },
        );
        // false too if there are no points
        let is_wide = hi - lo > flat_within(min, max);
        Self {
            way: direction * amplitude,
            along,
            start: lo,
            size: if is_wide { hi - lo } else { 0.0 },
            width,
        }
    }

    /// Divides the curves of `v` that it would bend too much. What is across it is moved
    /// and not bent. `pixel` is the size of one, in units of the item.
    ///
    /// The inside of a corner is painted twice if its sides are shorter than half of the
    /// width of the stroke. That is seen if it is translucent, so there no piece is so short.
    fn split(&self, v: &mut VItem, pixel: f32) {
        let most = self.size * self.width / WAVE_PIECES;
        if most <= 0.0 {
            return;
        }
        for_family_mut(v, &mut |v| {
            let strokes = std::iter::once(&v.stroke).chain(&v.backdrop);
            let clear = strokes.filter(|s| s.paint.is_translucent());
            let widest = clear.map(|s| s.width).fold(0.0, f32::max);
            // a piece may be half as long as this
            let most = most.max(widest * pixel);
            v.split_own_curves(most, WAVE_PARTS, &|side| side.dot(self.along).abs());
        });
    }

    /// Where it has the point `p` at `t`.
    fn at(&self, p: Vec3, t: f32) -> Vec3 {
        // what has no size is all at the middle
        let u = if self.size > 0.0 {
            // the ends of a gradient may be out of the item
            ((p.dot(self.along) - self.start) / self.size).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let s = (t * (1.0 + self.width) - u) / self.width;
        if s > 0.0 && s < 1.0 {
            p + self.way * (PI * s).sin().powi(2)
        } else {
            p
        }
    }

    /// Moves `v`, without its children and its marks.
    fn raise(&self, v: &mut VItem, t: f32) {
        for p in &mut v.points {
            *p = self.at(*p, t);
        }
        v.move_references(&|p| self.at(p, t));
    }
}

crate::short::short! {
    Homotopy [T: Visual] (
        h: impl IntoTarget<Item = T>,
        f: impl Fn(Vec3, f32) -> Vec3 + Send + Sync + 'static
    ) -> Homotopy<T>;
}
takes_several!(ApplyWave);
