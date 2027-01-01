//! [`struct@Phasors`] and [`struct@Roll`].

use crate::harmonics::Harmonics;
use crate::{set_path, stroked};
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, WHITE, YELLOW};
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::{DVec2, Vec3};
use std::f64::consts::TAU;

/// Where the circles are, where the wave starts and ends, and how high is a wave of 1.
const CENTER: f64 = -3.8;
const START: f64 = -0.6;
const END: f64 = 6.4;
const HIGH: f64 = 1.5;

/// Circles that turn on each other, whose height draws a wave.
///
/// Each one is a wave of some [`Harmonics`]: as large as it is high, and as fast as its frequency. Those that
/// are not there are left out. [`Roll`](struct@Roll) turns them.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_waves::{Harmonics, Phasors, Roll, square};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let circles = Phasors(&Harmonics::of(square, 1.0, 7), 7).on(&mut sc);
/// sc.play(FadeIn(circles));
/// sc.play(Roll(circles).turns(2.0).duration(6.0));
/// ```
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Phasors {
    /// The mean, and the frequency, the height and the angle at the start of each one.
    mean: f64,
    waves: Vec<(f64, f64, f64)>,
    turned: f64,
    /// Its marks are its middle, and one unit to the right and up.
    root: VItem,
}

impl Phasors {
    /// The first `count` waves of some harmonics.
    pub fn new(harmonics: &Harmonics, count: usize) -> Self {
        let wave = |k: usize| {
            let part = harmonics.part(k);
            // a cos + b sin = r sin(angle + start)
            (k as f64, part.length(), part.x.atan2(part.y))
        };
        let all = (1..=count.min(harmonics.len())).map(wave);
        let all: Vec<_> = all.collect();
        let most = all.iter().map(|w| w.1).fold(0.0, f64::max);
        let waves: Vec<_> = all.into_iter().filter(|w| w.1 > 1e-3 * most).collect();
        let circle = |_| stroked(Stroke::new(Color(BLUE.0, BLUE.1, BLUE.2, 0.6), 2.5));
        let circles = VItem::group(waves.iter().map(circle).collect());
        let dot = Circle::new(0.07)
            .fill(YELLOW.into_paint(), 1.0)
            .stroke(YELLOW, 0.0);
        let mut root = VItem::group(vec![
            circles,
            stroked(Stroke::new(WHITE, 3.5)),
            stroked(Stroke::new(Color(1.0, 1.0, 1.0, 0.4), 2.0)),
            stroked(Stroke::new(YELLOW, 4.5)),
            dot.build(),
        ]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let mut phasors = Self {
            mean: harmonics.mean().into(),
            waves,
            turned: 0.0,
            root,
        };
        phasors.draw();
        phasors
    }

    /// The height of the wave now: what the function is worth, nearly.
    pub fn value(&self) -> f32 {
        self.at(self.turned)
            .last()
            .map_or(0.0, |p| (p.y / HIGH) as f32)
    }

    /// The middles of the circles and the tip of the last one, when the first one has turned so much.
    fn at(&self, turned: f64) -> Vec<DVec2> {
        let mut p = DVec2::new(CENTER, self.mean * HIGH);
        let mut out = vec![p];
        for (frequency, height, start) in &self.waves {
            p += DVec2::from_angle(TAU * turned * frequency + start) * *height * HIGH;
            out.push(p);
        }
        out
    }

    fn draw(&mut self) {
        let Some(&[zero, right, up]) = self.root.marks.first_chunk() else {
            return; // it has turned into something else
        };
        let place = move |p: DVec2| zero + (right - zero) * p.x as f32 + (up - zero) * p.y as f32;
        let points = self.at(self.turned);
        let tip = points[points.len() - 1];
        // one turn is 2.2 units long, and there is nothing before it started
        const LONG: f64 = 2.2;
        const FINE: f64 = 0.02;
        let count = (((END - START) / FINE) as usize).min((self.turned * LONG / FINE) as usize);
        let wave: Vec<Vec3> = (0..=count)
            .map(|i| {
                let x = i as f64 * FINE;
                let p = self.at(self.turned - x / LONG);
                place(DVec2::new(START + x, p[p.len() - 1].y))
            })
            .collect();
        let waves = self.waves.clone();
        let [circles, arms, link, line, dot] = &mut self.root.children[..] else {
            return;
        };
        for ((v, middle), (_, height, _)) in circles.children.iter_mut().zip(&points).zip(&waves) {
            let mut circle = Circle::new(1.0).build();
            let radius = height * HIGH;
            circle.map_points(&|p| place(*middle + p.truncate().as_dvec2() * radius));
            (v.points, v.subpath_starts) = (circle.points, circle.subpath_starts);
        }
        set_path(arms, points.iter().map(|p| place(*p)));
        set_path(link, [place(tip), place(DVec2::new(START, tip.y))]);
        set_path(line, wave);
        let by = place(tip) - dot.center();
        dot.shift(by);
    }
}

/// Turns some [`Phasors`](struct@Phasors), and draws their wave (6 s).
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Roll {
    target: Target<Phasors>,
    turns: f32,
    duration: f32,
    rate: Rate,
}

impl Roll {
    /// Turns `phasors` once, from how they are.
    pub fn new(phasors: impl IntoTarget<Item = Phasors>) -> Self {
        Self {
            target: phasors.into_target(),
            turns: 1.0,
            duration: 6.0,
            rate: Rate::new(linear),
        }
    }

    /// Sets how many times the slowest one turns, which is how many periods are drawn (default `1.0`).
    pub fn turns(mut self, turns: f32) -> Self {
        self.turns = turns;
        self
    }

    /// Sets how long it takes, in seconds (default `6.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets how it speeds up and slows down (default `linear`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }
}

impl Animation for Roll {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let turns = f64::from(self.turns);
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut out = start.clone();
            out.turned += turns * f64::from(a);
            out.draw();
            out
        });
    }
}

/// [`Phasors::new`] without `::new`: the first `count` waves of some harmonics.
#[allow(non_snake_case)]
pub fn Phasors(harmonics: &Harmonics, count: usize) -> Phasors {
    Phasors::new(harmonics, count)
}

/// [`Roll::new`] without `::new`: turns `phasors` once.
#[allow(non_snake_case)]
pub fn Roll(phasors: impl IntoTarget<Item = Phasors>) -> Roll {
    Roll::new(phasors)
}
