//! What goes on by itself: a value that changes at some speed through later `play`s and `wait`s.
//!
//! The value and its speed are not in the item, but in a hidden item of their own, its
//! companion, and a patch on the item reads them at each instant. So a change of speed only
//! conflicts with another one, and the item can be animated meanwhile. Once it has stopped, the
//! value goes back to the item.

use std::any::Any;

use super::{Recorder, Scene, Slot, State};
use crate::anim::{Animation, Eval};
use crate::item::Item;
use crate::math::rate::{Rate, linear};
use crate::scene::update::ItemSource;
use crate::timeline::track::{AnyTrack, Patch, PatchKind, Track};
use crate::timeline::{Evaluator, Handle, ItemId, SceneId};

/// An item with a value that can go on by itself. With this, [`Run::new`] and
/// [`RunUntil::new`] work for it.
#[doc(hidden)]
pub trait Runs: Item {
    /// How messages call it.
    const WORDS: Words;
    /// Whether a file can have its [`Run`]: what it is has to be there too.
    #[cfg(feature = "files")]
    const IN_FILES: bool = true;
    /// The value.
    fn read(&self) -> f64;
    /// Changes the value at once, and what depends on it. It must not undo what a
    /// `Transform` has done to the item.
    fn put(&mut self, value: f64);
    /// How long [`RunUntil`] takes to go `far` from rest, in seconds, if nobody says it.
    fn from_rest(far: f64) -> f64;
    /// From where [`until`](Run::until) and [`RunUntil`] count.
    fn zero(&self, _scene: &Scene) -> f64 {
        0.0
    }
}

/// How messages call what goes on by itself: `run`, `runs` and `value`.
#[derive(Clone, Copy)]
#[doc(hidden)]
pub struct Words {
    pub run: &'static str,
    pub runs: &'static str,
    pub value: &'static str,
    /// What stops it.
    pub stop: &'static str,
    /// What gives it its speed.
    pub all: &'static str,
}

/// A [`Runs`] without its type.
#[derive(Clone, Copy)]
struct RunOps {
    words: Words,
    #[cfg(feature = "files")]
    in_files: bool,
    read: fn(&dyn Any) -> f64,
    put: fn(&mut dyn Any, f64),
    from_rest: fn(f64) -> f64,
    zero: fn(&dyn Any, &Scene) -> f64,
    /// Makes the item follow its companion from an instant on, and gives the index of the patch.
    follow: fn(&mut dyn AnyTrack, f32, Handle<Going>) -> usize,
}

const WRONG_TYPE: &str = "fernim: handle does not match its item type";

impl RunOps {
    fn of<T: Runs>() -> Self {
        Self {
            words: T::WORDS,
            #[cfg(feature = "files")]
            in_files: T::IN_FILES,
            read: |item| item.downcast_ref::<T>().expect(WRONG_TYPE).read(),
            put: |item, value| item.downcast_mut::<T>().expect(WRONG_TYPE).put(value),
            from_rest: T::from_rest,
            zero: |item, scene| item.downcast_ref::<T>().expect(WRONG_TYPE).zero(scene),
            follow: |track, from, companion| {
                let track = track.as_any_mut().downcast_mut::<Track<T>>();
                track.expect(WRONG_TYPE).push_patch(Patch {
                    from,
                    until: None,
                    rate: Rate::default(),
                    kind: PatchKind::Run,
                    apply: Box::new(move |item, cx| {
                        let value = cx.get(companion).at(cx.t());
                        item.put(value);
                    }),
                })
            },
        }
    }
}

/// The state of a companion: at `since` the value is `value`, and it goes at `speed` per
/// second.
///
/// While the speed changes, the three are those of each instant.
#[derive(Clone, Copy)]
struct Going {
    value: f64,
    speed: f64,
    since: f64,
}

impl Item for Going {}

impl Going {
    fn at(&self, t: f32) -> f64 {
        self.value + self.speed * (f64::from(t) - self.since)
    }
}

/// An item with a companion.
pub(super) struct RunEntry {
    item: ItemId,
    ops: RunOps,
    companion: Handle<Going>,
    /// The patch with which the item follows it, and since when, if it does now.
    patch: Option<(usize, f32)>,
}

/// An animation of this `play` that gives the item its value, such as `value`.
pub(super) struct Driven {
    item: ItemId,
    to: f32,
    what: &'static str,
}

/// How long a change of speed lasts at most on the way to a value, in seconds.
const RAMP: f64 = 1.0;

/// How the speed goes during a [`Run`] or a [`RunUntil`]: from `start` to `cruise` in `first`
/// seconds, and to `end` in the `last` ones. Both changes are a smoothstep.
struct Pace {
    start: f64,
    cruise: f64,
    end: f64,
    first: f64,
    last: f64,
    seconds: f64,
}

impl Pace {
    /// From one speed to another, all the time.
    fn change(start: f64, end: f64, seconds: f64) -> Self {
        Self {
            start,
            cruise: end,
            end,
            first: seconds,
            last: 0.0,
            seconds,
        }
    }

    /// To go `far` in `seconds`. Neither speed may go to the other side.
    fn over(far: f64, start: f64, end: f64, seconds: f64) -> Self {
        let pace = |cruise, first, last| Self {
            start,
            cruise,
            end,
            first,
            last,
            seconds,
        };
        // going on as now and changing only at the end may be all that it needs
        let last = 2.0 * (start * seconds - far) / (start - end);
        if (last - RAMP.min(seconds)).abs() < 1e-3 {
            return pace(start, 0.0, last.min(seconds));
        }
        let ramp = RAMP.min(seconds / 2.0);
        let ramps = |ramp: f64| ramp * (start + end) / 2.0;
        let cruise = (far - ramps(ramp)) / (seconds - ramp);
        if cruise * far < 0.0 {
            // the changes alone would go too far, so they are faster, and it stops in between
            let ramp = 2.0 * far / (start + end);
            return pace(0.0, ramp, ramp);
        }
        pace(cruise, ramp, ramp)
    }

    /// How far it has gone at `s` seconds, and its speed.
    fn at(&self, s: f64) -> (f64, f64) {
        if s < self.first {
            return ramp(self.start, self.cruise, self.first, s);
        }
        let (far, _) = ramp(self.start, self.cruise, self.first, self.first);
        let brake = self.seconds - self.last;
        if s <= brake {
            return (far + self.cruise * (s - self.first), self.cruise);
        }
        let far = far + self.cruise * (brake - self.first);
        let (more, speed) = ramp(self.cruise, self.end, self.last, s - brake);
        (far + more, speed)
    }
}

/// How far something goes in `s` seconds while its speed changes from one to the other in
/// `seconds`, and its speed then.
fn ramp(from: f64, to: f64, seconds: f64, s: f64) -> (f64, f64) {
    if seconds <= 0.0 {
        return (0.0, to);
    }
    let u = (s / seconds).clamp(0.0, 1.0);
    let by = to - from;
    let far = seconds * (from * u + by * u.powi(3) * (1.0 - u / 2.0));
    (far, from + by * u * u * (3.0 - 2.0 * u))
}

/// What [`Run`] and [`RunUntil`] have in common.
struct Order {
    item: ItemId,
    scene: SceneId,
    ops: RunOps,
    /// The speed at the end.
    speed: f64,
    until: Option<f64>,
    /// Whether it keeps its speed as long as it can, to stop at the end.
    stops: bool,
    told: Option<f32>,
    /// What it lasts if it is not told.
    natural: f32,
}

impl Order {
    fn new<T: Runs>(h: Handle<T>, speed: f32, until: Option<f32>, stops: bool) -> Self {
        Self {
            item: h.id,
            scene: h.scene,
            ops: RunOps::of::<T>(),
            speed: speed.into(),
            until: until.map(f64::from),
            stops,
            told: None,
            natural: 1.0,
        }
    }

    fn duration(&self) -> f32 {
        self.told.unwrap_or(self.natural)
    }

    fn handle(&self) -> Handle<()> {
        Handle::new(self.item, self.scene)
    }

    /// How long it takes from `now`, whose value is counted from the [zero](Runs::zero). What is
    /// wrong is left for [`record`](Self::record), which knows what the steps before have done.
    fn seconds(&self, now: Going) -> f32 {
        let Some(until) = self.until else {
            return 1.0;
        };
        let far = until - now.value;
        let seconds = if self.stops {
            let left = far / now.speed;
            if now.speed == 0.0 || left <= 0.0 {
                (self.ops.from_rest)(far.abs())
            } else if left < RAMP / 2.0 {
                2.0 * left
            } else {
                left + RAMP / 2.0
            }
        } else {
            let both = [now.speed + self.speed, self.speed].map(|sum| 2.0 * far / sum);
            let is_time = |s: &f64| s.is_finite() && *s >= 0.0;
            both.into_iter().find(is_time).unwrap_or(1.0)
        };
        let seconds = seconds as f32;
        if seconds.is_finite() { seconds } else { 1.0 }
    }

    fn prepare(&mut self, scene: &Scene) {
        scene.timeline.check_handle(self.handle());
        let mut now = scene.going(self.item, self.ops, scene.time());
        let starts_again = scene.starting_again.contains(&self.item);
        now.value -= if starts_again {
            now.value
        } else {
            self.zero(scene)
        };
        self.natural = self.seconds(now);
    }

    fn zero(&self, scene: &Scene) -> f64 {
        (self.ops.zero)(scene.root_state(self.item), scene)
    }

    /// Panics if it cannot get where it has to from `now`.
    #[track_caller]
    fn check(&self, now: Going, name: &str) {
        let Words { run, .. } = self.ops.words;
        let speed = self.speed as f32;
        assert!(
            speed.is_finite(),
            "fernim: {name} cannot {run} at {speed} per second"
        );
        let Some(until) = self.until else {
            return;
        };
        let (far, until) = (until - now.value, until as f32);
        assert!(
            until.is_finite(),
            "fernim: {name} cannot {run} until {until}, which is not finite"
        );
        let is_wrong = |speed: &f64| speed * far < 0.0 || far == 0.0 && *speed != 0.0;
        if let Some(speed) = [now.speed, self.speed].into_iter().find(is_wrong) {
            let (at, speed) = (now.value as f32, speed as f32);
            panic!(
                "fernim: {name} cannot {run} until {until}: it is at {at}, and it goes at {speed} \
                 per second. Ask for something ahead of it, or stop it before with `{run}(0.0)`"
            );
        }
        let has_time = self.stops || self.told.is_some();
        assert!(
            has_time || far == 0.0 || now.speed + self.speed != 0.0,
            "fernim: {name} cannot {run} until {until} without a speed: give one to `{run}`, or \
             use `{run}_until`"
        );
    }

    fn record(self, rec: &mut Recorder) {
        rec.scene.timeline.check_handle(self.handle());
        let companion = rec.companion(&self);
        let (from, to) = rec.claim(companion, 0.0, self.duration());
        let (from, to) = (from as f32, to as f32);
        let name = rec.scene.item_name(self.handle());
        let is_simulated = rec.scene.is_simulated(self.item, from);
        assert!(
            !is_simulated,
            "fernim: {name} cannot {} while it is simulated; call stop_simulation first",
            self.ops.words.run
        );
        if let Some(what) = rec.also_driven(&self, from) {
            panic!("{}", by_itself(&name, self.ops.words, what));
        }
        let mut now = rec.scene.going(self.item, self.ops, from);
        let zero = self.zero(rec.scene);
        now.value -= zero;
        self.check(now, &name);

        let seconds = f64::from(to) - f64::from(from);
        let pace = match self.until {
            Some(until) => Pace::over(until - now.value, now.speed, self.speed, seconds),
            None => Pace::change(now.speed, self.speed, seconds),
        };
        let gone = || now.value + pace.at(seconds).0;
        let end = Going {
            value: zero + self.until.unwrap_or_else(gone),
            speed: self.speed,
            since: to.into(),
        };
        let going = move |a: f32| {
            if a >= 1.0 {
                return end;
            }
            let s = f64::from(a) * seconds;
            let (far, speed) = pace.at(s);
            Going {
                value: zero + now.value + far,
                speed,
                since: now.since + s,
            }
        };
        let going: Box<dyn Eval<Going>> = Box::new(going);
        (rec.scene).animate_at(companion, (from, to), Rate::new(linear), going, Slot::Last);
        rec.scene.follow_companion(self.item, from);
    }
}

/// How messages call an animation whose steps have no name for them.
pub(super) const ANOTHER: &str = "another animation";

/// Whether two values are the same but for the rounding of an animation that leaves it as it is.
fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(1.0)
}

fn by_itself(name: &str, words: Words, what: &str) -> String {
    let Words { runs, stop, .. } = words;
    format!(
        "fernim: {name} {runs} by itself, and {what} cannot change it: stop it before with {stop}"
    )
}

/// Makes something go on by itself: [`Handle::run`] and `spin`, of the
/// [camera](Handle::spin) and of what is drawn by vectors, give it.
///
/// It lasts while the speed changes, 1 s by default, and goes on at that speed after it.
#[must_use = "it does nothing until it is played"]
pub struct Run(Order);

impl Run {
    #[doc(hidden)]
    pub fn new<T: Runs>(h: Handle<T>, speed: f32) -> Self {
        Self(Order::new(h, speed, None, false))
    }

    /// Sets how long the change of speed lasts, in seconds (default `1.0`). Meanwhile the mean
    /// speed is halfway between both.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.0.told = Some(seconds);
        self
    }

    /// Changes the speed so that it has it just when it gets to `value`, and then goes on.
    ///
    /// It takes as long as the distance at the mean of both speeds, unless there is a
    /// [`duration`](Self::duration).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(0.0));
    /// sc.play(x.run(3.0));
    /// // from 1.5 to 5.5, at 2 units per second in the mean
    /// sc.play(x.run(1.0).until(5.5));
    /// assert_eq!((sc.value(x), sc.time()), (5.5, 3.0));
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if it is not finite, if it is behind or it is already there, or if both speeds
    /// are `0` and there is no duration.
    pub fn until(mut self, value: f32) -> Self {
        self.0.until = Some(value.into());
        self
    }
}

/// Takes something to a value, and stops it there: [`Handle::run_until`] and
/// [`Handle::spin_until`] give it.
#[must_use = "it does nothing until it is played"]
pub struct RunUntil(Order);

impl RunUntil {
    #[doc(hidden)]
    pub fn new<T: Runs>(h: Handle<T>, value: f32) -> Self {
        Self(Order::new(h, 0.0, Some(value), true))
    }

    /// Sets how long it takes, in seconds: it goes faster or slower to be there just then. If
    /// there is too much time, it stops on the way for a while.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.0.told = Some(seconds);
        self
    }
}

#[cfg(feature = "files")]
impl Order {
    /// `value` is what it goes to, for [`RunUntil`].
    fn write(&self, name: &str) -> crate::file::Written {
        if !self.ops.in_files {
            return Err(crate::file::NotSaved::new(
                "what goes on by itself was made from a closure",
            ));
        }
        let mut fields = crate::file::Fields::default();
        fields.put("item", &self.handle())?;
        let until = self.until.map(|until| until as f32);
        if self.stops {
            fields.put("value", &until)?;
        } else {
            fields.put("speed", &(self.speed as f32))?;
            fields.put_unless("until", &until, &None)?;
        }
        fields.put_unless("duration", &self.told, &None)?;
        Ok(fields.named(name))
    }

    pub(crate) fn read<T: Runs>(
        h: Handle<T>,
        stops: bool,
        from: &mut crate::file::Fields,
    ) -> Result<Self, String> {
        let (speed, until) = if stops {
            (0.0, Some(from.take("value")?))
        } else {
            (from.take("speed")?, from.get("until")?)
        };
        let mut order = Self::new(h, speed, until, stops);
        order.told = from.get("duration")?;
        Ok(order)
    }
}

/// The animation `Run` or `RunUntil` that a file has for `h`.
#[cfg(feature = "files")]
#[doc(hidden)]
pub fn read_run<T: Runs>(
    h: Handle<T>,
    name: &str,
    from: &mut crate::file::Fields,
) -> Result<Option<Box<dyn Animation>>, String> {
    from.0.shift_remove("item");
    Ok(match name {
        "Run" => Some(Run(Order::read(h, false, from)?).boxed()),
        "RunUntil" => Some(RunUntil(Order::read(h, true, from)?).boxed()),
        _ => None,
    })
}

macro_rules! order_animation {
    ($($name:ident),*) => {$(
        impl Animation for $name {
            fn duration(&self) -> f32 {
                self.0.duration()
            }

            fn prepare(&mut self, scene: &mut Scene) {
                self.0.prepare(scene);
            }

            fn record(self: Box<Self>, rec: &mut Recorder) {
                self.0.record(rec);
            }

            #[cfg(feature = "files")]
            fn written(&self) -> crate::file::Written {
                self.0.write(stringify!($name))
            }
        }
    )*};
}
order_animation!(Run, RunUntil);

impl Recorder<'_> {
    /// The companion of the item of `order`, which is added if it has none.
    fn companion(&mut self, order: &Order) -> Handle<Going> {
        let (item, ops) = (order.item, order.ops);
        if let Some(entry) = self.scene.running.iter().find(|r| r.item == item) {
            return entry.companion;
        }
        let going = self.scene.going(item, ops, self.start());
        let companion = self.add_hidden(going);
        let name = self.scene.item_name(order.handle());
        let name = format!("the {} of {name}", ops.words.value);
        self.scene.name(companion, &name);
        self.scene.running.push(RunEntry {
            item,
            ops,
            companion,
            patch: None,
        });
        companion
    }

    /// Notes that an animation of `h` that lasts `seconds` gives it its value, with a step
    /// called `what`. If it was going by itself but has stopped by now, it does not follow its
    /// companion any more.
    ///
    /// Panics if it goes on by itself.
    pub(crate) fn drive<T>(&mut self, h: Handle<T>, seconds: f32, what: &'static str) {
        let (from, to) = (self.instant(0.0), self.instant(seconds));
        self.scene.take_over(h.id, from, what);
        self.driven.push(Driven {
            item: h.id,
            to,
            what,
        });
    }

    /// If the turn of `h` goes on by itself, makes it go as the steps of this animation say, which
    /// lasts `seconds`: `turn` is where they take it at each part of the way. If they `stop` it, it
    /// goes from where it is to the end of that, by the shortest way. If not, what they change is
    /// on top, and it goes on after it.
    ///
    /// Gives whether it does. Then the turn of the state of `h` has to stay as it is.
    pub(crate) fn turn_meanwhile<T>(
        &mut self,
        h: Handle<T>,
        seconds: f32,
        rate: &Rate,
        stops: bool,
        turn: impl Fn(f32) -> f64 + Send + Sync + 'static,
    ) -> bool {
        let mut running = self.scene.running.iter();
        let entry = running.find(|r| r.item == h.id && r.patch.is_some());
        let Some((companion, ops)) = entry.map(|r| (r.companion, r.ops)) else {
            return false;
        };
        let (from, to) = self.claim(companion, 0.0, seconds);
        let (from, to) = (from as f32, to as f32);
        let now = self.scene.going(h.id, ops, from);
        let rate = self.paced_rate(0.0, seconds, rate.clone());
        let seconds = f64::from(to) - f64::from(from);
        let (first, last) = (turn(0.0), turn(1.0));
        let gone = now.speed * seconds;
        // the one of the same angles that is nearest to where it would be halfway
        let near = last + (now.value + gone / 2.0 - last).round();
        let (value, speed) = if stops {
            (near, 0.0)
        } else {
            (now.value + gone + last - first, now.speed)
        };
        let end = Going {
            value,
            speed,
            since: to.into(),
        };
        let going = move |a: f32| {
            if a >= 1.0 {
                return end;
            }
            let s = f64::from(a) * seconds;
            let by_itself = now.value + now.speed * s;
            let part = rate.apply(a);
            let value = if stops {
                by_itself + (near - by_itself) * f64::from(part)
            } else {
                by_itself + turn(part) - first
            };
            Going {
                value,
                speed: now.speed,
                since: now.since + s,
            }
        };
        let going: Box<dyn Eval<Going>> = Box::new(going);
        (self.scene).animate_at(companion, (from, to), Rate::new(linear), going, Slot::Last);
        true
    }

    /// `h`, with the state `end`, as it is `offset` seconds after the start of this animation if
    /// it goes on by itself.
    pub(crate) fn gone_on<T: Runs>(&self, h: Handle<T>, mut end: T, offset: f32) -> T {
        let mut running = self.scene.running.iter();
        if running.any(|r| r.item == h.id && r.patch.is_some()) {
            let t = self.instant(offset);
            end.put(self.scene.going(h.id, RunOps::of::<T>(), t).value);
        }
        end
    }

    /// What gives the item of `order` its value after `from`, if another animation of this
    /// `play` that is already recorded does.
    fn also_driven(&self, order: &Order, from: f32) -> Option<&'static str> {
        let mut driven = self.driven.iter();
        if let Some(driven) = driven.find(|d| d.item == order.item && d.to > from) {
            return Some(driven.what);
        }
        // Another change of it, such as `to`, is seen in its state. If it goes on by itself
        // already, that was an error before.
        let mut running = self.scene.running.iter();
        if running.any(|r| r.item == order.item && r.patch.is_some()) {
            return None;
        }
        let track = self.scene.timeline.track(order.item)?;
        let read = order.ops.read;
        let is_changed = |now: State| {
            let end = read(self.scene.root_state(order.item));
            !is_same(read(now.as_ref()), end)
        };
        let is_animated = self.is_animated_after(order.item, from.into());
        let changes = is_animated && track.latent_any(from.into()).is_some_and(is_changed);
        changes.then_some(ANOTHER)
    }

    /// Gives the current state of `h` the value that it has `offset` seconds after the start of
    /// this animation, if it goes on by itself: for one that takes its shape from there. Changes
    /// of speed that are recorded later do not count.
    pub(crate) fn catch_up<T>(&mut self, h: Handle<T>, offset: f32) {
        let (root, _) = self.scene.timeline.resolve(h.id);
        let t = self.instant(offset);
        let follows = |r: &RunEntry| r.item == root && r.patch.is_some_and(|(_, from)| from <= t);
        if let Some(i) = self.scene.running.iter().position(follows) {
            let state = self.scene.with_value(i, t);
            self.scene.set_root(root, state, None);
        }
    }
}

impl Recorder<'_> {
    /// Makes the value of `h` be `value` when this animation starts, and go on from there at `speed`
    /// per second, without a change of speed in between. With `lasts`, it stops after so many
    /// seconds, at what the function gives for the value that it has got to.
    ///
    /// # Panics
    ///
    /// If it is simulated, or another animation changes its value at once.
    #[doc(hidden)]
    #[track_caller]
    pub fn set_going<T: Runs>(
        &mut self,
        h: Handle<T>,
        value: f64,
        speed: f64,
        lasts: Option<(f32, &dyn Fn(f64) -> f64)>,
    ) {
        self.scene.timeline.check_handle(h);
        let order = Order::new(h, speed as f32, None, false);
        let companion = self.companion(&order);
        let (from, to) = self.claim(companion, 0.0, lasts.map_or(0.0, |(seconds, _)| seconds));
        let (from, to) = (from as f32, to as f32);
        let words = order.ops.words;
        assert!(
            !self.scene.is_simulated(h.id, from),
            "fernim: {} cannot {} while it is simulated; call stop_simulation first",
            self.scene.item_name(h),
            words.run
        );
        if let Some(what) = self.also_driven(&order, from) {
            panic!("{}", by_itself(&self.scene.item_name(h), words, what));
        }
        let now = Going {
            value,
            speed,
            since: from.into(),
        };
        let end = lasts.map_or(now, |(_, stop)| Going {
            value: stop(now.at(to)),
            speed: 0.0,
            since: to.into(),
        });
        let going = move |a: f32| if a >= 1.0 { end } else { now };
        let going: Box<dyn Eval<Going>> = Box::new(going);
        let rate = Rate::new(linear);
        (self.scene).animate_at(companion, (from, to), rate, going, Slot::Last);
        self.scene.follow_companion(h.id, from);
    }

    /// The value of `h` when `offset` seconds of this animation have passed, if nothing else
    /// changes it.
    #[doc(hidden)]
    pub fn going_at<T: Runs>(&self, h: Handle<T>, offset: f32) -> f64 {
        self.scene.going_at(h, self.instant(offset))
    }

    /// `h` as it is seen when this animation starts, with its updaters.
    #[doc(hidden)]
    pub fn seen<T: Item>(&self, h: Handle<T>) -> T {
        let mut ev = Evaluator::frame(&self.scene.timeline, self.start());
        let seen = ev.read(h.id).and_then(|s| s.downcast_ref::<T>());
        seen.unwrap_or(self.state(h)).clone()
    }
}

impl Scene {
    /// The value of `h` at `time`, after all that is recorded.
    #[doc(hidden)]
    pub fn going_at<T: Runs>(&self, h: Handle<T>, time: f32) -> f64 {
        self.going(h.id, RunOps::of::<T>(), time).value
    }

    /// Notes that an animation of the next `play` makes the value of `h` count from zero again.
    #[doc(hidden)]
    pub fn will_start_again<T>(&mut self, h: Handle<T>) {
        self.timeline.check_handle(h);
        self.starting_again.push(h.id);
    }

    /// The value of `item` at `t`, after all that is recorded, and its speed.
    fn going(&self, item: ItemId, ops: RunOps, t: f32) -> Going {
        let mut running = self.running.iter();
        let entry = running.find(|r| r.item == item && r.patch.is_some());
        let (value, speed) = match entry {
            Some(entry) => {
                let going = self.state(entry.companion);
                (going.at(t), going.speed)
            }
            None => ((ops.read)(self.root_state(item)), 0.0),
        };
        Going {
            value,
            speed,
            since: t.into(),
        }
    }

    /// Makes `item` follow its companion from `from` on, if it did not.
    fn follow_companion(&mut self, item: ItemId, from: f32) {
        let mut running = self.running.iter_mut();
        let entry = running.find(|r| r.item == item && r.patch.is_none());
        if let Some(entry) = entry
            && let Some(track) = self.timeline.track_mut(item)
        {
            let patch = (entry.ops.follow)(track, from, entry.companion);
            entry.patch = Some((patch, from));
        }
    }

    /// Makes the item of the entry `i` stop following its companion at `t`.
    fn leave_companion(&mut self, i: usize, t: f32) {
        let entry = &mut self.running[i];
        if let Some((patch, _)) = entry.patch.take()
            && let Some(track) = self.timeline.track_mut(entry.item)
        {
            track.close_patch(patch, t);
        }
    }

    /// Leaves the value of `root` to what changes it from `from` on, called `what`: if it has
    /// stopped by then, it does not follow its companion any more. Its state has to have its
    /// value already.
    ///
    /// Panics if it goes on by itself.
    fn take_over(&mut self, root: ItemId, from: f32, what: &str) {
        let mut running = self.running.iter();
        let found = running.position(|r| r.item == root && r.patch.is_some());
        let Some(i) = found else {
            return;
        };
        let entry = &self.running[i];
        let going = *self.state(entry.companion);
        assert!(
            going.speed == 0.0 && going.since <= f64::from(from),
            "{}",
            by_itself(&self.timeline.name_of(root), entry.ops.words, what)
        );
        self.leave_companion(i, from);
    }

    /// Like [`take_over`](Self::take_over), if the state of `root` has another value than
    /// `before`, the one that it had.
    pub(super) fn take_over_if_changed(
        &mut self,
        root: ItemId,
        before: &State,
        from: f32,
        what: &str,
    ) {
        let mut running = self.running.iter();
        let entry = running.find(|r| r.item == root && r.patch.is_some());
        let Some(read) = entry.map(|r| r.ops.read) else {
            return;
        };
        if !is_same(read(before.as_ref()), read(self.root_state(root))) {
            self.take_over(root, from, what);
        }
    }

    /// The current state of the item of the entry `i`, with the value of its companion at `t`.
    fn with_value(&self, i: usize, t: f32) -> State {
        let entry = &self.running[i];
        let track = |id| self.timeline.track(id).expect("fernim: missing track");
        let going = track(entry.companion.id).latent_any(t.into());
        let going = going.and_then(|s| (s as Box<dyn Any>).downcast::<Going>().ok());
        let going = going.expect("fernim: a companion without state");
        let mut state = track(entry.item).clone_state(self.root_state(entry.item));
        (entry.ops.put)(state.as_mut(), going.at(t));
        state
    }

    /// Gives the items that go on by themselves the value that they have at the cursor, so that
    /// what is recorded next starts from there. Those that have stopped do not follow their
    /// companions any more. No frame changes.
    ///
    /// Nothing is done if an animation is adding an item, as in
    /// [`renew_links`](Self::renew_links).
    pub(super) fn hand_back(&mut self) {
        if self.in_animation {
            return;
        }
        self.find_focus();
        let t = self.time();
        for i in 0..self.running.len() {
            let RunEntry {
                item, companion, ..
            } = self.running[i];
            if self.running[i].patch.is_none() {
                continue;
            }
            let state = self.with_value(i, t);
            // with its links and updaters it is as it was
            let baked = self.entries[item.0 as usize].baked.take();
            if self.state(companion).speed == 0.0 {
                self.record_root_state(item, t, state);
                self.leave_companion(i, t);
            } else {
                self.set_root(item, state, None);
            }
            self.entries[item.0 as usize].baked = baked;
            self.refresh_groups(Some(item));
        }
    }

    /// Panics if `item` goes on by itself, before it is simulated.
    #[track_caller]
    pub(super) fn check_still(&self, item: ItemId) {
        let mut running = self.running.iter();
        if let Some(entry) = running.find(|r| r.item == item && r.patch.is_some()) {
            let Words { runs, stop, .. } = entry.ops.words;
            panic!(
                "fernim: {} cannot be simulated while it {runs} by itself; stop it before with {stop}",
                self.timeline.name_of(item)
            );
        }
    }

    /// If `id` is a companion, what to say when two animations change it at once.
    pub(super) fn why_not_both(&self, id: ItemId) -> Option<String> {
        let mut running = self.running.iter();
        let entry = running.find(|r| r.companion.id == id)?;
        let all = entry.ops.words.all;
        Some(format!(
            ": there can only be one {all} at a time; play one after the other"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ValueTracker;
    use crate::scene::SceneConfig;

    /// Without anything that goes on by itself there is no companion and no patch.
    #[test]
    fn the_same_track_without_it() {
        let mut sc = Scene::new(SceneConfig::default());
        let x = sc.add(ValueTracker(0.0));
        let cam = sc.camera();
        let known = sc.entries.len();
        sc.play((x.anim().value(1.0), cam.anim().zoom(2.0)));
        sc.set(x, |x| x.value = 3.0);
        sc.wait(1.0);
        assert!(sc.running.is_empty());
        assert_eq!(sc.entries.len(), known);
        for id in [x.id, cam.id] {
            let track = sc.timeline.track(id).unwrap();
            assert!(!track.has_live_patches_at(sc.time()));
        }
    }

    /// Once it has stopped, nothing is left on the item, and the next time it has the same
    /// companion.
    #[test]
    fn one_companion_for_each_item() {
        let mut sc = Scene::new(SceneConfig::default());
        let x = sc.add(ValueTracker(0.0));
        let known = sc.entries.len();
        for _ in 0..3 {
            sc.play(x.run(1.0));
            sc.play(x.run(0.0));
            let live = |sc: &Scene| {
                let track = sc.timeline.track(x.id).unwrap();
                track.has_live_patches_at(sc.time())
            };
            assert!(live(&sc));
            sc.set(sc.camera(), |_| {});
            assert!(!live(&sc));
        }
        assert_eq!(sc.entries.len(), known + 1);
        assert_eq!(sc.value(x), 3.0);
    }

    /// It always gets there, with the speed that it has to have, and never goes back.
    #[test]
    fn a_pace_gets_there() {
        for far in [0.01, 0.4, 3.0, 50.0] {
            for start in [0.0, 0.3, 4.0] {
                for end in [0.0, 1.0] {
                    for seconds in [0.02, 0.9, 1.0, 1.3, 2.0, 30.0] {
                        let pace = Pace::over(far, start, end, seconds);
                        let (gone, speed) = pace.at(seconds);
                        assert!((gone - far).abs() < 1e-9 * far.max(1.0) + 2e-3 * pace.first);
                        assert!((speed - end).abs() < 1e-9);
                        let mut before = pace.at(0.0);
                        assert_eq!(before, (0.0, start));
                        for k in 1..=1000 {
                            let now = pace.at(seconds * f64::from(k) / 1000.0);
                            assert!(now.0 >= before.0 - 1e-12 && now.1 >= -1e-12);
                            before = now;
                        }
                    }
                }
            }
        }
    }
}
