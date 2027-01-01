//! [`struct@Plant`].

use fernim_core::item::{Kept, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_macros::Visual;
use glam::{Vec2, Vec3};

/// More sides than these are not drawn.
const MOST: usize = 200_000;

/// What grows from a text whose letters are replaced again and again: an L-system.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_bio::Plant;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let fern = Plant("X")
///     .rule('X', "F+[[X]-X]-F[-FX]+X")
///     .rule('F', "FF")
///     .angle(25.0)
///     .steps(5)
///     .on(&mut sc);
/// sc.play(Create(fern).duration(4.0));
/// ```
///
/// Then the text is drawn, letter by letter: a capital goes forward, but for `X`, `Y` and `Z`, which do
/// nothing; `+` turns to the left and `-` to the right; `[` keeps where it is, and `]` goes back there.
///
/// It is as high as 6 units, or as wide as 11. Its children are the lines, one for each depth of branches,
/// the thickest first.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Plant {
    start: String,
    rules: Vec<(char, String)>,
    angle: f32,
    steps: usize,
    colors: (Color, Color),
    width: f32,
    root: VItem,
}

impl Plant {
    /// What starts as this text, without rules.
    pub fn new(start: &str) -> Self {
        let mut plant = Self {
            start: start.into(),
            rules: Vec::new(),
            angle: 25.0,
            steps: 0,
            colors: (Color(0.55, 0.40, 0.26, 1.0), Color(0.42, 0.75, 0.36, 1.0)),
            width: 5.0,
            root: VItem::empty(),
        };
        plant.draw();
        plant
    }

    /// Replaces a letter with a text in each step.
    #[track_caller]
    pub fn rule(mut self, letter: char, text: &str) -> Self {
        self.rules.retain(|r| r.0 != letter);
        self.rules.push((letter, text.into()));
        self.draw();
        self
    }

    /// Sets how much it turns, in degrees (default `25.0`).
    pub fn angle(mut self, degrees: f32) -> Self {
        self.angle = degrees;
        self.draw();
        self
    }

    /// Sets how many times the letters are replaced (default `0`).
    ///
    /// # Panics
    ///
    /// If it grows to more than 200 000 letters.
    #[track_caller]
    pub fn steps(mut self, steps: usize) -> Self {
        self.steps = steps;
        self.draw();
        self
    }

    /// Sets the color of the trunk and that of the last branches (default brown and green).
    pub fn colors(mut self, trunk: Color, ends: Color) -> Self {
        self.colors = (trunk, ends);
        self.draw();
        self
    }

    /// Sets how wide the trunk is (default `5.0`). Each branch is thinner.
    pub fn trunk_width(mut self, width: f32) -> Self {
        self.width = width;
        self.draw();
        self
    }

    /// The text after all the steps.
    #[track_caller]
    pub fn text(&self) -> String {
        let mut text = self.start.clone();
        for _ in 0..self.steps {
            let mut next = String::with_capacity(text.len() * 3);
            for c in text.chars() {
                match self.rules.iter().find(|r| r.0 == c) {
                    Some((_, to)) => next.push_str(to),
                    None => next.push(c),
                }
                assert!(
                    next.len() <= MOST,
                    "fernim: a plant with {} steps grows to more than {MOST} letters",
                    self.steps
                );
            }
            text = next;
        }
        text
    }

    #[track_caller]
    fn draw(&mut self) {
        let mut at = (Vec2::ZERO, std::f32::consts::FRAC_PI_2);
        let mut kept = Vec::new();
        // the points of the lines, by how many branches deep they are
        let mut lines: Vec<Vec<Vec<Vec2>>> = vec![vec![vec![Vec2::ZERO]]];
        for c in self.text().chars() {
            let depth = kept.len();
            match c {
                'A'..='W' => {
                    at.0 += Vec2::from_angle(at.1);
                    if let Some(line) = lines[depth].last_mut() {
                        line.push(at.0);
                    }
                }
                '+' => at.1 += self.angle.to_radians(),
                '-' => at.1 -= self.angle.to_radians(),
                '[' => {
                    kept.push(at);
                    if lines.len() == kept.len() {
                        lines.push(Vec::new());
                    }
                    lines[depth + 1].push(vec![at.0]);
                }
                ']' => {
                    if let Some(back) = kept.pop() {
                        at = back;
                        lines[depth - 1].push(vec![at.0]);
                    }
                }
                _ => {}
            }
        }
        let all = || lines.iter().flatten().filter(|l| l.len() > 1).flatten();
        let least = all().copied().reduce(Vec2::min).unwrap_or_default();
        let most = all().copied().reduce(Vec2::max).unwrap_or_default();
        let size = most - least;
        let scale = (6.0 / size.y.max(1e-6))
            .min(11.0 / size.x.max(1e-6))
            .min(6.0);
        let middle = least.midpoint(most);
        let place = |p: Vec2| -> Vec3 { ((p - middle) * scale).extend(0.0) };
        let deepest = (lines.len() - 1).max(1) as f32;
        let (trunk, ends) = self.colors;
        let part = |(depth, lines): (usize, &Vec<Vec<Vec2>>)| {
            let mut v = VItem::empty();
            for line in lines.iter().filter(|l| l.len() > 1) {
                v.start_new_path(place(line[0]));
                for p in &line[1..] {
                    v.add_line_to(place(*p));
                }
                v.finish_path();
            }
            let t = depth as f32 / deepest;
            let mix = |a: f32, b: f32| a + (b - a) * t;
            let color = Color(
                mix(trunk.0, ends.0),
                mix(trunk.1, ends.1),
                mix(trunk.2, ends.2),
                mix(trunk.3, ends.3),
            );
            v.stroke = Stroke::new(color, self.width * 0.72_f32.powi(depth as i32).max(0.2));
            v
        };
        let root = VItem::group(lines.iter().enumerate().map(part).collect());
        self.root = Kept::redrawn(&self.root, root);
    }
}

/// [`Plant::new`] without `::new`: what starts as this text, without rules.
#[allow(non_snake_case)]
pub fn Plant(start: &str) -> Plant {
    Plant::new(start)
}
