//! Traces: lines along which a point has gone.
//!
//! The point is only known when the recording ends, once the simulations have run. Then it
//! is sampled in order, once per step and more often where it bends, into one [`Path`], and
//! each frame draws the piece of it that is wanted, up to where the point is at that instant.

use super::{Scene, UpdateCx};
use crate::item::{Kind, Placement, VItem};
use crate::math::bezier::line_bezier;
use crate::math::rate::Rate;
use crate::timeline::track::{Patch, PatchFn, PatchKind, Track};
use crate::timeline::{Evaluator, Handle, Moment, Timeline};
use glam::Vec3;
use std::sync::Arc;

/// Points nearer than this count as the same.
const NEAR: f32 = 1e-4;
/// How far the way of a point can be from the straight line that is drawn between two of its
/// places. In 4K, with the frame as high as it is by default, it is less than a tenth of a pixel.
const FLAT: f32 = 3e-4;
/// How many times the time between two steps can be halved to find where the point goes.
const HALVES: u32 = 6;

/// What a trace follows, at some instant.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    /// Where it is, if it is somewhere.
    pub(crate) point: Option<Vec3>,
    /// The placement that the trace takes, if it does not have its own. It does not face the
    /// camera: the point of something that does is in the scene.
    pub(crate) placement: Option<Placement>,
}

pub(crate) type SpotFn = dyn Fn(&mut UpdateCx) -> Spot + Send + Sync;

/// Lets something be read at an instant that is not after that of the samples that are being
/// taken, nor before the ones that were taken last.
pub(super) type SeeFn<'a> = dyn Fn(f32, &mut dyn FnMut(&mut Evaluator)) + 'a;

/// A place where the point was from one instant to another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stay {
    from: f32,
    until: f32,
    at: Vec3,
}

/// Where a point has been, in order. Between two places it goes straight.
#[derive(Default)]
struct Path(Vec<Stay>);

fn is_near(a: Vec3, b: Vec3) -> bool {
    a.distance_squared(b) < NEAR * NEAR
}

/// Whether a point that was going along `before` and then goes `way` may have left the straight
/// line on it. Without a `before` it is not known.
fn may_bend(before: Option<Vec3>, way: Vec3) -> bool {
    let Some(before) = before else { return true };
    // an arc is off its chord by an eighth of its length times how much it turns
    let turned = before.normalize_or_zero().cross(way).length();
    before.dot(way) <= 0.0 || turned > 2.0 * FLAT
}

/// The places to go through between two that are known, for the line to follow the way of the
/// point `at` each instant. There are none if it goes straight.
fn between(
    at: &mut dyn FnMut(f32) -> Option<Vec3>,
    [from, to]: [(f32, Vec3); 2],
    halves: u32,
) -> Vec<(f32, Vec3)> {
    let t = from.0 + (to.0 - from.0) / 2.0;
    if halves == 0 || t <= from.0 || t >= to.0 {
        return Vec::new();
    }
    let Some(p) = at(t) else { return Vec::new() };
    let way = to.1 - from.1;
    let x = (p - from.1).dot(way) / way.length_squared();
    let is_flat = p.distance(from.1 + way * x.clamp(0.0, 1.0)) < FLAT;
    // half way it may just be crossing the line
    if is_flat && halves < HALVES {
        return Vec::new();
    }
    let mut all = between(at, [from, (t, p)], halves - 1);
    let rest = between(at, [(t, p), to], halves - 1);
    if !is_flat || !all.is_empty() || !rest.is_empty() {
        all.push((t, p));
    }
    all.extend(rest);
    all
}

impl Path {
    /// Adds that the point is `at` some place at `t`, later than what there is.
    fn add(&mut self, t: f32, at: Vec3) {
        match self.0.last_mut() {
            Some(last) if is_near(last.at, at) => last.until = t,
            _ => self.0.push(Stay {
                from: t,
                until: t,
                at,
            }),
        }
    }

    /// The way until an instant, as Bézier curves. The point is `now` there, or where it was the
    /// last time if that is not known. With `last`, only that of so many seconds.
    fn curves(&self, at: Moment, now: Option<Vec3>, last: Option<f32>) -> Vec<Vec3> {
        let t = at.t;
        let known = &self.0[..self.0.partition_point(|s| at.has_reached(s.from))];
        let (tail, rest) = match last {
            Some(last) => cut(known, t - last, now.map(|p| (t, p))),
            None => (None, known),
        };
        let Some(end) = now.or(rest.last().map(|s| s.at)).or(tail) else {
            return Vec::new();
        };
        // those from which it has not gone away are where it ends
        let left = rest.iter().rposition(|s| !is_near(s.at, end));
        let rest = &rest[..left.map_or(0, |i| i + 1)];
        let next = rest.first().map_or(end, |s| s.at);
        let tail = tail.filter(|p| !is_near(*p, next));

        let corners = tail.into_iter().chain(rest.iter().map(|s| s.at));
        let mut points = Vec::with_capacity(4 * (rest.len() + 1));
        let mut from = None;
        for to in corners.chain([end]) {
            if let Some(from) = from.replace(to) {
                points.extend(line_bezier(from, to));
            }
        }
        points
    }
}

/// Where the point of `known` was at `t`, if it was somewhere, and what comes after that.
/// `now` is the instant at which `known` ends, and where the point is then.
fn cut(known: &[Stay], t: f32, now: Option<(f32, Vec3)>) -> (Option<Vec3>, &[Stay]) {
    let (before, rest) = known.split_at(known.partition_point(|s| s.from <= t));
    let next = rest.first().map(|s| (s.from, s.at)).or(now);
    let tail = before.last().map(|s| match next {
        Some((end, to)) if t > s.until => {
            let x = (t - s.until) / (end - s.until);
            s.at.lerp(to, x.min(1.0))
        }
        _ => s.at,
    });
    (tail, rest)
}

/// The updater of a trace, which replaces its points and nothing else but the placement.
fn draw(spot: Arc<SpotFn>, path: Path, last: Option<f32>) -> PatchFn<VItem> {
    Box::new(move |line: &mut VItem, cx: &mut UpdateCx<'_>| {
        let Spot { point, placement } = spot(cx);
        let point = point.filter(|p| p.is_finite());
        line.kind = Kind::Curves;
        line.points = path.curves(cx.moment(), point, last);
        line.subpath_starts = vec![0];
        if placement.is_some() {
            line.place(placement);
        }
    })
}

/// A trace of the scene, until its path is known.
pub(super) struct TraceEntry {
    line: Handle<VItem>,
    /// The updater in the track of `line`.
    patch: usize,
    from: f32,
    spot: Arc<SpotFn>,
    last: Option<f32>,
    path: Path,
    /// The sample before, if the point was somewhere, and the last piece of the way to it.
    before: Option<(f32, Vec3, Option<Vec3>)>,
}

impl TraceEntry {
    /// Where the point is at the instant of `ev`.
    fn point(&self, ev: &mut Evaluator) -> Option<Vec3> {
        let t = ev.time();
        let spot = (self.spot)(&mut UpdateCx::new(t, t - self.from, 0.0, ev));
        spot.point.filter(|p| p.is_finite())
    }

    /// Samples the point at the instant of `ev`, if the trace is there by then, and between
    /// the sample before and this one if it does not go straight.
    pub(super) fn sample(&mut self, ev: &mut Evaluator, see: &SeeFn) {
        let t = ev.time();
        if t < self.from {
            return;
        }
        let Some(at) = self.point(ev) else {
            self.before = None;
            return;
        };
        let mut way = None;
        if let Some((from, start, before)) = self.before
            && !is_near(start, at)
        {
            way = Some(at - start);
            if may_bend(before, at - start) {
                let mut look = |t: f32| {
                    let mut point = None;
                    see(t, &mut |ev| point = self.point(ev));
                    point
                };
                for (t, p) in between(&mut look, [(from, start), (t, at)], HALVES) {
                    self.path.add(t, p);
                    way = Some(at - p);
                }
            }
        }
        self.before = Some((t, at, way));
        self.path.add(t, at);
    }

    /// Leaves the path in the timeline.
    pub(super) fn finish(self, timeline: &mut Timeline) {
        let mut path = self.path;
        path.0.shrink_to_fit();
        let track: &mut Track<VItem> = timeline.typed_track_mut(self.line);
        track.set_patch(self.patch, draw(self.spot, path, self.last));
    }

    /// How many places are kept.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.path.0.len()
    }
}

impl Scene {
    /// Makes `line` the trace of `spot` from the cursor on.
    pub(crate) fn trace(&mut self, line: Handle<VItem>, spot: Arc<SpotFn>, last: Option<f32>) {
        let from = self.time();
        // while recording there is no path
        let patch = self.timeline.typed_track_mut(line).push_patch(Patch {
            from,
            until: None,
            rate: Rate::default(),
            kind: PatchKind::Updater(line.id),
            apply: draw(spot.clone(), Path::default(), last),
        });
        self.traces.push(TraceEntry {
            line,
            patch,
            from,
            spot,
            last,
            path: Path::default(),
            before: None,
        });
        self.refresh_baked();
    }

    /// The instants at which something is read when the recording ends, in order: those of
    /// the traces and those of the looks. `steps` are those of the simulations that do not start
    /// at a step of the scene.
    pub(super) fn sample_times(
        &self,
        changes: impl Iterator<Item = f32>,
        steps: impl Iterator<Item = f32>,
    ) -> Vec<f32> {
        let mut times = self.trace_times(changes, steps);
        times.extend(self.looks.iter().map(|l| l.at()));
        times.sort_by(f32::total_cmp);
        times.dedup();
        times
    }

    /// The instants at which the traces are sampled: every step of the
    /// simulations, counted from the start of the scene so that the frames are among them,
    /// and just before and at every change, where there may be a corner or a jump. These are
    /// those of the tracks and `more`, for what is not in them. Also at `others`, so that no step
    /// of a simulation is between two of them: what it did before its last one is not known. None
    /// without traces.
    fn trace_times(
        &self,
        more: impl Iterator<Item = f32>,
        others: impl Iterator<Item = f32>,
    ) -> Vec<f32> {
        let Some(first) = self.traces.iter().map(|s| s.from).reduce(f32::min) else {
            return Vec::new();
        };
        let end = self.time();
        let rate = f64::from(self.config.fps) * f64::from(self.substeps);
        let steps = (f64::from(first) * rate) as u64..=(f64::from(end) * rate) as u64;
        let mut times: Vec<f32> = steps.map(|k| (k as f64 / rate) as f32).collect();
        times.extend(others);
        let mut add = |t: f32| times.extend([t.next_down(), t]);
        self.timeline.for_changes(&mut add);
        more.for_each(add);
        times.retain(|t| (first..=end).contains(t));
        times
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Dot, IntoItem};
    use crate::math::consts::*;
    use crate::scene::SceneConfig;

    /// How many places are kept of something that turns for `duration`.
    fn kept(duration: f32, substeps: u32) -> usize {
        let mut sc = Scene::new(SceneConfig::default());
        sc.substeps(substeps);
        let dot = sc.add(Dot::new(RIGHT).into_item());
        sc.always(dot, |d, cx| {
            d.rotate_about(cx.t(), ORIGIN);
        });
        sc.add(dot.trace());
        sc.wait(duration);
        sc.run_simulations();
        assert_eq!(sc.traces.len(), 1);
        sc.traces[0].len()
    }

    #[test]
    fn memory_grows_with_the_duration() {
        let (short, long) = (kept(10.0, 1), kept(60.0, 1));
        assert_eq!((short, long), (601, 3601));
        assert!(long * size_of::<Stay>() < 100_000);
        assert_eq!(kept(10.0, 4), 2401);
    }

    /// What does not move the point adds nothing, however much there is of it.
    #[test]
    fn changes_of_other_items_add_nothing() {
        let mut sc = Scene::new(SceneConfig::default());
        let dot = sc.add(Dot::new(RIGHT));
        let other = sc.add(Dot::new(LEFT));
        sc.add(dot.trace());
        for _ in 0..50 {
            sc.play(other.anim().shift(UP).duration(0.03));
        }
        sc.run_simulations();
        assert_eq!(sc.traces[0].len(), 1);
        assert_eq!(sc.traces[0].path.0[0].until, sc.time());
    }
}
