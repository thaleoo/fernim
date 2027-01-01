//! [`struct@Dna`] and [`struct@Wind`].

use crate::base_color;
use crate::genes::{bases, pair};
use fernim_core::anim::Animation;
use fernim_core::item::{Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::rate::{Rate, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::Vec3;
use std::f32::consts::TAU;

/// How many pairs there are in a turn.
const TURN: f32 = 10.5;

/// How many pieces a strand has between two pairs.
const PIECES: usize = 6;

/// How far a strand is from the middle, and one pair from the next one, with a height of 2.
const NEXT: f32 = 0.42;

/// The double helix of some DNA, seen from the side.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_bio::{Dna, Wind};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dna = Dna("ATGGCTTGGCACTAA").on(&mut sc);
/// sc.play(FadeIn(dna));
/// sc.play(Wind(dna, 1.0).turns(2.0).rate(linear)); // it turns
/// sc.play(Wind(dna, 0.0)); // it unwinds into a ladder
/// ```
///
/// A is green, T red, G yellow and C blue. It is as wide as it needs: `scale_to_width` makes it fit.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Dna {
    bases: Vec<char>,
    /// From a ladder, 0, to a helix, 1.
    wound: f32,
    /// How much it has turned, in turns.
    turned: f32,
    /// Its marks are its middle, and one unit to the right and up.
    root: VItem,
}

impl Dna {
    /// The helix whose upper strand, at the left, starts with these bases.
    ///
    /// # Panics
    ///
    /// If there is none, or something that is not a base.
    #[track_caller]
    pub fn new(bases_of: &str) -> Self {
        let bases = bases(bases_of);
        assert!(!bases.is_empty(), "fernim: some DNA has one base or more");
        let strands = 2 * (bases.len() - 1) * PIECES;
        let pieces = || VItem::group(vec![VItem::empty(); strands]);
        let pairs = bases
            .iter()
            .map(|_| VItem::group(vec![VItem::empty(); 2]))
            .collect();
        // what is behind, the pairs, and what is in front
        let mut root = VItem::group(vec![pieces(), VItem::group(pairs), pieces()]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let mut dna = Self {
            bases,
            wound: 1.0,
            turned: 0.0,
            root,
        };
        dna.draw();
        dna
    }

    /// Starts as a ladder, before it is wound.
    pub fn ladder(mut self) -> Self {
        self.wound = 0.0;
        self.draw();
        self
    }

    /// The bases of its upper strand.
    pub fn bases(&self) -> String {
        self.bases.iter().collect()
    }

    /// Draws all of it as it is now.
    fn draw(&mut self) {
        let Some(&[middle, right, up]) = self.root.marks.first_chunk() else {
            return; // it has turned into something else
        };
        let (right, up) = (right - middle, up - middle);
        let size = right.length();
        let last = (self.bases.len() - 1) as f32;
        let angle = |i: f32| TAU * ((i - last / 2.0) / TURN * self.wound + self.turned);
        // a point of the first strand, 1, or of the second one, -1, with how much in front it is
        let at = |i: f32, side: f32| {
            let (sin, cos) = angle(i).sin_cos();
            let p = middle + right * ((i - last / 2.0) * NEXT) + up * (cos * side);
            (p, -sin * side)
        };
        let [behind, pairs, front] = &mut self.root.children[..] else {
            return;
        };
        let line = |v: &mut VItem, p: Vec3, q: Vec3, color: Color, width: f32| {
            let mut new = VItem::empty();
            new.start_new_path(p).add_line_to(q).finish_path();
            (v.points, v.subpath_starts) = (new.points, new.subpath_starts);
            v.stroke = Stroke::new(color, width * size);
        };
        // what is farther is darker
        let shade = |color: Color, deep: f32| {
            let light = 0.72 + 0.28 * deep;
            Color(color.0 * light, color.1 * light, color.2 * light, color.3)
        };
        let count = (self.bases.len() - 1) * PIECES;
        for (s, side) in [1.0, -1.0].into_iter().enumerate() {
            let color = [Color(0.85, 0.87, 0.92, 1.0), Color(0.62, 0.68, 0.80, 1.0)][s];
            for k in 0..count {
                let [a, b] = [k, k + 1].map(|k| at(k as f32 / PIECES as f32, side));
                let deep = (a.1 + b.1) / 2.0;
                let i = s * count + k;
                let is_front = deep >= 0.0;
                let hidden = if is_front {
                    &mut behind.children[i]
                } else {
                    &mut front.children[i]
                };
                hidden.points.clear();
                let seen = if is_front {
                    &mut front.children[i]
                } else {
                    &mut behind.children[i]
                };
                // a bit longer, so that no gap is seen between two pieces
                let more = (b.0 - a.0) * 0.12;
                line(seen, a.0 - more, b.0 + more, shade(color, deep), 13.0);
            }
        }
        for (i, base) in self.bases.iter().enumerate() {
            let [p, q] = [1.0, -1.0].map(|side| at(i as f32, side));
            let middle = p.0.midpoint(q.0);
            let halves = &mut pairs.children[i].children;
            for (v, (end, base)) in halves.iter_mut().zip([(p, *base), (q, pair(*base))]) {
                line(v, middle, end.0, shade(base_color(base), end.1), 9.0);
            }
        }
    }
}

/// Winds or unwinds some [`Dna`](struct@Dna), and turns it if it is asked to (3 s).
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Wind {
    target: Target<Dna>,
    wound: f32,
    turns: f32,
    duration: f32,
    rate: Rate,
}

impl Wind {
    /// Takes `dna` to a ladder, `0.0`, or to a helix, `1.0`, or to what is between them.
    ///
    /// # Panics
    ///
    /// If `wound` is not finite.
    #[track_caller]
    pub fn new(dna: impl IntoTarget<Item = Dna>, wound: f32) -> Self {
        assert!(
            wound.is_finite(),
            "fernim: DNA is wound from 0 to 1, not {wound}"
        );
        Self {
            target: dna.into_target(),
            wound,
            turns: 0.0,
            duration: 3.0,
            rate: Rate::new(smooth),
        }
    }

    /// Sets how many times it turns on itself meanwhile (default `0.0`).
    pub fn turns(mut self, turns: f32) -> Self {
        self.turns = turns;
        self
    }

    /// Sets how long it takes, in seconds (default `3.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets how it speeds up and slows down (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }
}

impl Animation for Wind {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let (wound, turns) = (self.wound, self.turns);
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut out = start.clone();
            out.wound += (wound - start.wound) * a;
            out.turned += turns * a;
            out.draw();
            out
        });
    }
}

/// [`Dna::new`] without `::new`: the helix whose upper strand starts with these bases.
#[allow(non_snake_case)]
#[track_caller]
pub fn Dna(bases: &str) -> Dna {
    Dna::new(bases)
}

/// [`Wind::new`] without `::new`: takes `dna` to a ladder, `0.0`, or to a helix, `1.0`.
#[allow(non_snake_case)]
#[track_caller]
pub fn Wind(dna: impl IntoTarget<Item = Dna>, wound: f32) -> Wind {
    Wind::new(dna, wound)
}
