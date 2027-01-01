//! [`struct@Balls`] and [`struct@Bounce`].

use crate::path;
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, WHITE};
use fernim_core::math::random::Random;
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::{DVec2, Vec3};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

/// The children of the root.
const BALLS: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ball {
    at: DVec2,
    speed: DVec2,
    radius: f64,
    mass: f64,
}

/// Balls in a box, which bounce without losing energy.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_physics::{Balls, Bounce};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // from the middle of the box, with their speed and their radius
/// let balls = Balls(8.0, 4.0)
///     .ball((-2.0, 0.0), (3.0, 0.0), 0.3)
///     .ball((1.0, 0.0), (0.0, 0.0), 0.3)
///     .on(&mut sc);
/// // they are as heavy, so the first one gives all of its speed to the other one
/// let hits = sc.get(balls).hits(1.0);
/// assert!((hits[0] - 0.8).abs() < 1e-5);
/// sc.play(Bounce(balls).duration(1.0));
/// assert!(sc.get(balls).speed(0).length() < 1e-6);
/// ```
///
/// Each ball is as heavy as its area, unless [`mass`](Self::mass) says otherwise. It can be moved,
/// turned and scaled as any item.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Balls {
    size: DVec2,
    gravity: f64,
    balls: Vec<Ball>,
    color: Color,
    /// Its marks are its middle, and one unit to the right and up. Its children are the box, and the
    /// balls.
    root: VItem,
}

impl Balls {
    /// An empty box, with its middle at the origin.
    ///
    /// # Panics
    ///
    /// If the sides are not positive and finite.
    #[track_caller]
    pub fn new(width: f32, height: f32) -> Self {
        assert!(
            width.is_finite() && height.is_finite() && width.min(height) > 0.0,
            "fernim: a box has positive sides, not {width} by {height}"
        );
        let (x, y) = (width / 2.0, height / 2.0);
        let corners = [(x, y), (-x, y), (-x, -y), (x, -y), (x, y)];
        let walls = path(
            &corners.map(|(x, y)| Vec3::new(x, y, 0.0)),
            Stroke::new(WHITE, 4.0),
        );
        let mut root = VItem::group(vec![walls, VItem::group(Vec::new())]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        Self {
            size: DVec2::new(width.into(), height.into()),
            gravity: 0.0,
            balls: Vec::new(),
            color: BLUE,
            root,
        }
    }

    /// Sets the color of the balls that are added from now on (default blue).
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Makes them fall, in units per second squared (default `0.0`).
    pub fn gravity(mut self, gravity: f64) -> Self {
        self.gravity = gravity;
        self
    }

    /// Adds a ball, with where it is from the middle of the box, its speed in units per second, and its
    /// radius.
    ///
    /// # Panics
    ///
    /// If it is not inside of the box, or if it is over another one.
    #[track_caller]
    pub fn ball(mut self, at: (f32, f32), speed: (f32, f32), radius: f32) -> Self {
        let place = DVec2::new(at.0.into(), at.1.into());
        let speed = DVec2::new(speed.0.into(), speed.1.into());
        let radius = f64::from(radius);
        assert!(
            radius > 0.0 && speed.is_finite(),
            "fernim: a ball has a positive radius and a finite speed"
        );
        assert!(
            self.has_room(place, radius),
            "fernim: there is no room for a ball of radius {radius} at {at:?}"
        );
        self.push(place, speed, radius);
        self
    }

    /// Adds as many as `count` at random, with this radius and this speed, each one in its direction.
    ///
    /// # Panics
    ///
    /// If they do not fit.
    #[track_caller]
    pub fn many(mut self, count: usize, radius: f32, speed: f32, random: &mut Random) -> Self {
        let radius = f64::from(radius);
        assert!(radius > 0.0, "fernim: a ball has a positive radius");
        let room = (self.size / 2.0 - radius).as_vec2();
        for i in 0..count {
            let mut place = None;
            for _ in 0..10_000 {
                let p = random.point((-room).extend(0.0), room.extend(0.0));
                let p = p.truncate().as_dvec2();
                if self.has_room(p, radius) {
                    place = Some(p);
                    break;
                }
            }
            let Some(place) = place else {
                panic!("fernim: only {i} balls of radius {radius} fit in the box, not {count}");
            };
            let angle = random.uniform(0.0..=std::f32::consts::TAU);
            let speed = DVec2::from_angle(angle.into()) * f64::from(speed);
            self.push(place, speed, radius);
        }
        self
    }

    /// Sets the mass of the last ball that was added.
    ///
    /// # Panics
    ///
    /// If there are no balls, or it is not positive and finite.
    #[track_caller]
    pub fn mass(mut self, mass: f64) -> Self {
        assert!(
            mass.is_finite() && mass > 0.0,
            "fernim: a mass is positive, not {mass}"
        );
        let Some(last) = self.balls.last_mut() else {
            panic!("fernim: there is no ball to give this mass to");
        };
        last.mass = mass;
        self
    }

    fn has_room(&self, at: DVec2, radius: f64) -> bool {
        let inside = self.size / 2.0 - radius;
        at.is_finite()
            && at.x.abs() <= inside.x + 1e-9
            && at.y.abs() <= inside.y + 1e-9
            && self
                .balls
                .iter()
                .all(|b| b.at.distance(at) >= b.radius + radius - 1e-9)
    }

    fn push(&mut self, at: DVec2, speed: DVec2, radius: f64) {
        self.balls.push(Ball {
            at,
            speed,
            radius,
            mass: radius * radius,
        });
        let paint = self.color.into_paint();
        let ball = Circle::new(radius as f32)
            .fill(paint.clone(), 1.0)
            .stroke(paint, 0.0);
        let mut ball = ball.build();
        let Some(&[middle, right, up]) = self.root.marks.first_chunk() else {
            return;
        };
        ball.map_points(&|p| middle + (right - middle) * p.x + (up - middle) * p.y);
        ball.shift((right - middle) * at.x as f32 + (up - middle) * at.y as f32);
        ball.z_index(self.root.z_index);
        self.root.children[BALLS].children.push(ball);
    }

    /// How many balls there are.
    pub fn len(&self) -> usize {
        self.balls.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.balls.is_empty()
    }

    /// The speed of a ball now, in units per second.
    ///
    /// # Panics
    ///
    /// If there is no such ball.
    #[track_caller]
    pub fn speed(&self, ball: usize) -> glam::Vec2 {
        self.balls[ball].speed.as_vec2()
    }

    /// The energy of all of them: that of their speed, and that of their height from the middle.
    pub fn energy(&self) -> f64 {
        let one = |b: &Ball| b.mass * (b.speed.length_squared() / 2.0 + self.gravity * b.at.y);
        self.balls.iter().map(one).sum()
    }

    /// When two balls hit each other in the next `seconds`, from now, for a sound. Those with the walls
    /// are in [`wall_hits`](Self::wall_hits).
    pub fn hits(&self, seconds: f32) -> Vec<f32> {
        let run = Run::new(self, seconds.into());
        run.hits
            .iter()
            .filter(|h| h.1)
            .map(|h| h.0 as f32)
            .collect()
    }

    /// When a ball hits a wall in the next `seconds`, from now.
    pub fn wall_hits(&self, seconds: f32) -> Vec<f32> {
        let run = Run::new(self, seconds.into());
        run.hits
            .iter()
            .filter(|h| !h.1)
            .map(|h| h.0 as f32)
            .collect()
    }
}

/// A time with a total order.
#[derive(Clone, Copy, PartialEq)]
struct Time(f64);

impl Eq for Time {}

impl PartialOrd for Time {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Time {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// What a ball will hit: another one, or a wall across an axis.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Hit {
    Ball(usize),
    Wall(usize),
}

/// Each ball from each hit to the next one, and the hits, with whether they are of two balls.
struct Run {
    /// When each part starts, and how the ball is then.
    ways: Vec<Vec<(f64, Ball)>>,
    hits: Vec<(f64, bool)>,
    gravity: f64,
}

/// How high something jumps that lies on the floor.
const JUMP: f64 = 1e-4;

/// More hits than these are not followed: a ball between two that push it.
const MOST: usize = 2_000_000;

impl Run {
    fn new(balls: &Balls, seconds: f64) -> Self {
        let n = balls.balls.len();
        let floor = (balls.size.y / 2.0) * -balls.gravity.signum();
        let start = |b: &Ball| {
            let mut b = *b;
            let is_on_it = (b.at.y - floor).abs() < b.radius + 1e-6;
            if balls.gravity != 0.0 && is_on_it && b.speed.y.abs() < 1e-6 {
                // what lies on the floor jumps too little to be seen
                b.speed.y = balls.gravity.signum() * (2.0 * balls.gravity.abs() * JUMP).sqrt();
            }
            vec![(0.0, b)]
        };
        let ways = balls.balls.iter().map(start).collect();
        let mut run = Self {
            ways,
            hits: Vec::new(),
            gravity: balls.gravity,
        };
        let size = balls.size / 2.0;
        // what comes next, with how many hits each one had when it was found
        let mut queue = BinaryHeap::new();
        let mut had = vec![0_usize; n];
        for i in 0..n {
            run.look(i, 0.0, size, &had, i + 1, &mut queue);
        }
        while let Some(Reverse((Time(time), i, hit, seen))) = queue.pop() {
            if time > seconds || run.hits.len() >= MOST {
                break;
            }
            let is_old = match hit {
                Hit::Ball(j) => seen != (had[i], had[j]),
                Hit::Wall(_) => seen.0 != had[i],
            };
            if is_old {
                continue;
            }
            let mut a = run.at(i, time);
            let is_heard = match hit {
                Hit::Ball(_) => true,
                Hit::Wall(axis) => a.speed[axis].powi(2) > 2.0 * balls.gravity.abs() * JUMP * 1.5,
            };
            match hit {
                Hit::Ball(j) => {
                    let mut b = run.at(j, time);
                    let along = (b.at - a.at).normalize_or_zero();
                    let push = 2.0 * (a.speed - b.speed).dot(along) / (1.0 / a.mass + 1.0 / b.mass);
                    a.speed -= along * push / a.mass;
                    b.speed += along * push / b.mass;
                    run.ways[j].push((time, b));
                    had[j] += 1;
                }
                Hit::Wall(0) => a.speed.x = -a.speed.x,
                Hit::Wall(_) => a.speed.y = -a.speed.y,
            }
            run.ways[i].push((time, a));
            had[i] += 1;
            if is_heard {
                run.hits.push((time, matches!(hit, Hit::Ball(_))));
            }
            run.look(i, time, size, &had, 0, &mut queue);
            if let Hit::Ball(j) = hit {
                run.look(j, time, size, &had, 0, &mut queue);
            }
        }
        run
    }

    /// Finds what a ball will hit, among the balls from `first` on.
    #[allow(clippy::type_complexity)] // only here
    fn look(
        &self,
        i: usize,
        now: f64,
        size: DVec2,
        had: &[usize],
        first: usize,
        queue: &mut BinaryHeap<Reverse<(Time, usize, Hit, (usize, usize))>>,
    ) {
        let a = self.at(i, now);
        for axis in 0..2 {
            let (at, speed, room) = (a.at[axis], a.speed[axis], size[axis] - a.radius);
            let pull = if axis == 1 { -self.gravity } else { 0.0 };
            if let Some(after) = wall(at, speed, pull, room) {
                queue.push(Reverse((
                    Time(now + after),
                    i,
                    Hit::Wall(axis),
                    (had[i], 0),
                )));
            }
        }
        for j in (first..self.ways.len()).filter(|j| *j != i) {
            let b = self.at(j, now);
            // both fall as fast, so one goes straight as seen from the other
            let (d, v) = (b.at - a.at, b.speed - a.speed);
            let near = d.dot(v);
            if near >= 0.0 {
                continue;
            }
            let reach = a.radius + b.radius;
            let (fast, far) = (v.length_squared(), d.length_squared() - reach * reach);
            let inside = near * near - fast * far;
            if inside <= 0.0 {
                continue;
            }
            let after = (far / (-near + inside.sqrt())).max(0.0);
            queue.push(Reverse((
                Time(now + after),
                i,
                Hit::Ball(j),
                (had[i], had[j]),
            )));
        }
    }

    /// How a ball is at some time.
    fn at(&self, ball: usize, time: f64) -> Ball {
        let way = &self.ways[ball];
        let i = way.partition_point(|w| w.0 <= time).max(1) - 1;
        let (start, mut ball) = way[i];
        let t = time - start;
        let pull = DVec2::new(0.0, -self.gravity);
        ball.at += ball.speed * t + pull * (t * t / 2.0);
        ball.speed += pull * t;
        ball
    }
}

/// When something that goes at this speed, and changes it so, gets as far as `room` on a side.
fn wall(at: f64, speed: f64, pull: f64, room: f64) -> Option<f64> {
    let to = |side: f64| -> Option<f64> {
        // where it is out of the room and goes away
        let (far, away) = (side * room - at, speed * side);
        if pull == 0.0 {
            return (away > 0.0).then(|| (far / speed).max(0.0));
        }
        // at + speed t + pull t^2 / 2 = side * room
        let inside = speed * speed + 2.0 * pull * far;
        if inside < 0.0 {
            return None;
        }
        let root = inside.sqrt();
        let times = [(-speed - root) / pull, (-speed + root) / pull];
        // when it gets there it goes towards the wall
        let good = |t: &f64| *t > -1e-9 && (speed + pull * t) * side > 0.0;
        times
            .into_iter()
            .filter(good)
            .map(|t| t.max(0.0))
            .min_by(f64::total_cmp)
    };
    [to(1.0), to(-1.0)]
        .into_iter()
        .flatten()
        .min_by(f64::total_cmp)
}

/// Lets some [`Balls`](struct@Balls) go, from how they are (5 s).
///
/// One second of theirs is one of the scene, unless [`times`](Self::times) says otherwise. The hits
/// are found exactly, not in small steps, so no ball goes through another one.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Bounce {
    target: Target<Balls>,
    duration: f32,
    times: f64,
}

impl Bounce {
    /// Lets `balls` go.
    pub fn new(balls: impl IntoTarget<Item = Balls>) -> Self {
        Self {
            target: balls.into_target(),
            duration: 5.0,
            times: 1.0,
        }
    }

    /// Sets how long it lasts, in seconds (default `5.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets how many of their seconds there are in one of the scene (default `1.0`).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn times(mut self, times: f64) -> Self {
        assert!(
            times.is_finite() && times > 0.0,
            "fernim: time goes on, and not {times} times as fast"
        );
        self.times = times;
        self
    }
}

impl Animation for Bounce {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let seconds = f64::from(self.duration) * self.times;
        let run = Arc::new(Run::new(&start, seconds));
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let Some(&[middle, right, up]) = out.root.marks.first_chunk() else {
                return out; // it has turned into something else
            };
            for (i, ball) in out.balls.iter_mut().enumerate() {
                let now = run.at(i, f64::from(a) * seconds);
                let by = (now.at - ball.at).as_vec2();
                let drawing = out.root.children.get_mut(BALLS);
                if let Some(v) = drawing.and_then(|d| d.children.get_mut(i)) {
                    v.shift((right - middle) * by.x + (up - middle) * by.y);
                }
                *ball = now;
            }
            out
        });
    }
}

/// [`Balls::new`] without `::new`: an empty box, with its middle at the origin.
#[allow(non_snake_case)]
#[track_caller]
pub fn Balls(width: f32, height: f32) -> Balls {
    Balls::new(width, height)
}

/// [`Bounce::new`] without `::new`: lets `balls` go.
#[allow(non_snake_case)]
pub fn Bounce(balls: impl IntoTarget<Item = Balls>) -> Bounce {
    Bounce::new(balls)
}
