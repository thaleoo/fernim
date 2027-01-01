//! [`PhaseFlow`].

use super::{Animation, timing_methods};
use crate::coords::{CoordMap, FieldFn, SystemRef, frame_map};
use crate::item::{Kind, VItem, Visual, for_family_mut};
use crate::math::rate::{Rate, linear};
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use glam::{DVec3, Vec3};
use std::cell::{Cell, RefCell};

/// Lets a vector field take an item with it: each of its points goes with the vector of the place
/// where it is.
///
/// With `axes.phase_flow(item, f)` the field is in the coordinates of some
/// [`Axes`](struct@crate::coords::Axes) or [`Axes3D`](struct@crate::coords::Axes3D), with
/// the same `f` as in their [`vector_field`](crate::timeline::Handle::vector_field).
/// `PhaseFlow(item, f)` is in those of the scene.
///
/// Each second of the animation is one of the field, unless there is a [`speed`](Self::speed), and
/// it goes evenly: its rate is `linear`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// // the angle of a pendulum, and how fast it changes
/// let pendulum = |angle: f32, speed: f32| (speed, -angle.sin());
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// sc.add(axes.vector_field(pendulum));
/// let some = sc.add(Circle(0.5).fill(YELLOW, 0.5).move_to((1.0, 0.0)));
/// sc.play(axes.phase_flow(some, pendulum).duration(4.0));
/// ```
///
/// A shape bends, so its long curves are divided first, as in
/// [`Homotopy`](struct@super::Homotopy), and it stays as the field leaves it. With
/// [`whole`](Self::whole) it only moves. Each point of some [`Dots`](struct@crate::item::Dots) goes
/// on its own and keeps its color, so that is the way to follow thousands of places. A
/// [`GlowDot`](struct@crate::item::GlowDot) goes where its center does and keeps its size.
///
/// The way of each point is found when it is played, by the method of Runge and Kutta, in steps of
/// a hundredth of a second of the field at most. A point that gets to where the field is not
/// finite, or out of what a number can hold, is lost.
#[must_use = "it does nothing until it is played"]
pub struct PhaseFlow<T: Visual> {
    target: Target<T>,
    field: FieldFn,
    on: Option<SystemRef>,
    whole: bool,
    speed: f32,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> PhaseFlow<T> {
    /// Lets the field `(vx, vy) = f(x, y)`, in the coordinates of the scene, take `item` with it
    /// (1 s, `linear`).
    pub fn new(
        item: impl IntoTarget<Item = T>,
        f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static,
    ) -> Self {
        Self::on(item.into_target(), FieldFn::flat(f), None)
    }

    pub(crate) fn on(target: Target<T>, field: FieldFn, on: Option<SystemRef>) -> Self {
        Self {
            target,
            field,
            on,
            whole: false,
            speed: 1.0,
            duration: 1.0,
            rate: Rate::new(linear),
        }
    }

    /// Moves the item without bending it, as the field takes its center. In a group without points
    /// of its own, each member goes on its own.
    pub fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    /// Sets how many seconds of the field go by in each one of the animation (default `1.0`). With
    /// a negative one it goes back.
    ///
    /// # Panics
    ///
    /// If it is not finite.
    #[track_caller]
    pub fn speed(mut self, speed: f32) -> Self {
        assert!(
            speed.is_finite(),
            "fernim: the speed of a flow must be finite, got {speed}"
        );
        self.speed = speed;
        self
    }

    timing_methods!("linear");
}

/// The longest step, in the time of the field, and the most instants that are kept.
const STEP: f64 = 0.01;
const MOST_KEPT: usize = 1200;
/// Between how many instants and points all the ways are divided at most.
const MOST_IN_ALL: usize = 6_000_000;

/// The ways of some points through a field, at even instants.
struct Ways {
    kept: usize,
    lasts: f64,
    /// Where each one is and how fast it goes, in the scene, one point after another.
    all: Vec<(Vec3, Vec3)>,
}

impl Ways {
    fn new(from: &[Vec3], field: &FieldFn, map: &CoordMap, lasts: f64) -> Self {
        let map = &map.of_places();
        let most = (MOST_IN_ALL / from.len().max(1)).clamp(24, MOST_KEPT);
        // often enough for the way between two of them to be a smooth curve
        let kept = ((lasts.abs() / 0.02).ceil() as usize).clamp(1, most);
        let part = lasts / kept as f64;
        let inside = (part.abs() / STEP).ceil().max(1.0) as usize;
        let is_flat = map.is_flat();
        let mut all = Vec::with_capacity(from.len() * (kept + 1));
        for &p in from {
            // what is out of the plane of a flat field stays as far from it
            let start = map.p2c64(p.as_dvec3()).unwrap_or(DVec3::NAN);
            let mut c = start;
            for i in 0..=kept {
                let v = field.velocity(c);
                let v = if is_flat { v.with_z(0.0) } else { v };
                let at = if i == 0 { p } else { map.c2p64(c).as_vec3() };
                all.push((at, map.velocity(c, v).as_vec3()));
                for _ in 0..inside {
                    c = field.step(c, part / inside as f64);
                }
            }
        }
        Self { kept, lasts, all }
    }

    /// Where the point `i` is at the part `a` of the way.
    fn at(&self, i: usize, a: f32) -> Vec3 {
        let x = f64::from(a.clamp(0.0, 1.0)) * self.kept as f64;
        let k = (x as usize).min(self.kept - 1);
        let t = (x - k as f64) as f32;
        let row = i * (self.kept + 1) + k;
        let ((p, v), (q, w)) = (self.all[row], self.all[row + 1]);
        if t == 0.0 {
            return p;
        }
        if t == 1.0 {
            return q;
        }
        // the cubic with these places and speeds at its ends
        let h = (self.lasts / self.kept as f64) as f32;
        let (t2, t3) = (t * t, t * t * t);
        p * (2.0 * t3 - 3.0 * t2 + 1.0)
            + v * h * (t3 - 2.0 * t2 + t)
            + q * (3.0 * t2 - 2.0 * t3)
            + w * h * (t3 - t2)
    }
}

/// The members of `v` that go on their own when it is moved without bending.
fn members(v: &VItem) -> Vec<Vec3> {
    if v.points.is_empty() && !v.children.is_empty() {
        v.children.iter().map(VItem::center).collect()
    } else {
        vec![v.center()]
    }
}

impl<T: Visual> Animation for PhaseFlow<T> {
    crate::anim::takes_rate!();

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        Err(crate::file::NotSaved::new(
            "the field of `PhaseFlow` is a closure",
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
        let map = self.on.map_or_else(frame_map, |on| rec.map_for(h, on));
        let lasts = f64::from(self.duration) * f64::from(self.speed);
        let (field, duration, rate) = (self.field, self.duration, self.rate);
        let mut start = rec.edit_state(h);
        if self.whole {
            let from = members(start.root());
            let ways = Ways::new(&from, &field, &map, lasts);
            rec.animate(h, 0.0, duration, rate, move |a: f32| {
                let mut out = start.clone();
                let by = |i: usize| ways.at(i, a) - from[i];
                let root = out.root_mut();
                if root.points.is_empty() && !root.children.is_empty() {
                    for (i, v) in root.children.iter_mut().enumerate() {
                        v.root_mut().shift(by(i));
                    }
                } else {
                    root.shift(by(0));
                }
                out
            });
            return;
        }
        start.root_mut().split_long_curves(0.03, 256, Vec3::length);
        for_family_mut(start.root_mut(), &mut |v| {
            if let Kind::Dots { .. } = v.kind {
                v.fill.paint = v.fill.paint.at_points(&v.points);
            }
        });
        // `apply_fn` always goes through them in the same order
        let from = RefCell::new(Vec::new());
        start.clone().root_mut().map_points(&|p| {
            from.borrow_mut().push(p);
            p
        });
        let ways = Ways::new(&from.into_inner(), &field, &map, lasts);
        rec.animate(h, 0.0, duration, rate, move |a: f32| {
            let mut out = start.clone();
            let next = Cell::new(0);
            out.root_mut().map_points(&|_| {
                let i = next.get();
                next.set(i + 1);
                ways.at(i, a)
            });
            keep_glows(start.root(), out.root_mut());
            out
        });
    }
}

/// Leaves the lights of `now` as large as they were at the `start`: where their center goes says
/// where they are, and not what is around it, which the field may take far away.
fn keep_glows(start: &VItem, now: &mut VItem) {
    if let (Kind::Glow { .. }, [center, ..]) = (&start.kind, &now.points[..]) {
        let by = *center - start.points[0];
        now.points = start.points.iter().map(|p| *p + by).collect();
    }
    for (start, now) in start.children.iter().zip(&mut now.children) {
        keep_glows(start, now);
    }
}

/// [`PhaseFlow::new`] without `::new`: the field `f` takes `item` with it.
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played"]
pub fn PhaseFlow<T: Visual>(
    item: impl IntoTarget<Item = T>,
    f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static,
) -> PhaseFlow<T> {
    PhaseFlow::new(item, f)
}
