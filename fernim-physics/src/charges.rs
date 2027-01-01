//! [`struct@Charges`].

use crate::path;
use fernim_core::item::{Circle, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, RED, WHITE};
use fernim_macros::Visual;
use glam::{DVec2, Vec3};
use std::f64::consts::TAU;

/// The radius of the drawing of a charge, and where the lines start.
const RADIUS: f64 = 0.25;

/// The step of the lines.
const STEP: f64 = 0.02;

/// Electric charges, with their field.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_physics::Charges;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // where each one is, and how much it has: red if it is positive, and blue if it is negative
/// let charges = Charges([((-2.0, 0.0), 1.0), ((2.0, 0.0), -1.0)]);
/// let lines = charges.lines(16).on(&mut sc);
/// let field = VectorField(charges.field()).on(&mut sc);
/// let charges = charges.on(&mut sc);
/// sc.play(FadeIn(charges));
/// sc.play(Create(lines));
/// sc.play(FadeIn(field));
/// ```
///
/// Its field gets weaker with the square of the distance. What it gives as numbers is from where the
/// charges are now, also after they are moved.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Charges {
    amounts: Vec<f64>,
    /// Its marks are the middles of the charges.
    root: VItem,
}

impl Charges {
    /// Charges with where they are and how much each one has.
    ///
    /// # Panics
    ///
    /// If a number is not finite, or two charges are at the same place.
    #[track_caller]
    pub fn new(charges: impl IntoIterator<Item = ((f32, f32), f32)>) -> Self {
        let mut marks: Vec<Vec3> = Vec::new();
        let (mut amounts, mut drawings) = (Vec::new(), Vec::new());
        for ((x, y), amount) in charges {
            let at = Vec3::new(x, y, 0.0);
            assert!(
                at.is_finite() && amount.is_finite(),
                "fernim: a charge has a place and an amount, not {amount} at ({x}, {y})"
            );
            assert!(
                !marks.contains(&at),
                "fernim: there are two charges at ({x}, {y})"
            );
            drawings.push(charge(at, amount));
            marks.push(at);
            amounts.push(amount.into());
        }
        let mut root = VItem::group(drawings);
        root.marks = marks;
        Self { amounts, root }
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.amounts.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.amounts.is_empty()
    }

    fn all(&self) -> Vec<(DVec2, f64)> {
        let places = self.root.marks.iter().map(|p| p.truncate().as_dvec2());
        places.zip(self.amounts.iter().copied()).collect()
    }

    /// The field at each point, for a `VectorField`, `StreamLines` or those of the axes. It is a charge of
    /// 1 at a distance of 1 that makes one of 1.
    pub fn field(&self) -> impl Fn(f32, f32) -> (f32, f32) + Clone + Send + Sync + 'static + use<> {
        let all = self.all();
        move |x, y| {
            let there = field(&all, DVec2::new(x.into(), y.into())).as_vec2();
            (there.x, there.y)
        }
    }

    /// The potential at each point.
    pub fn potential(&self) -> impl Fn(f32, f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let all = self.all();
        move |x, y| {
            let p = DVec2::new(x.into(), y.into());
            let parts = all
                .iter()
                .map(|(at, amount)| amount / at.distance(p).max(1e-6));
            parts.sum::<f64>() as f32
        }
    }

    /// The lines of the field, from the positive charges to the negative ones or to where nothing is
    /// seen: `count` for the charge that has most, and fewer for the others.
    pub fn lines(&self, count: usize) -> VItem {
        let all = self.all();
        let most = all.iter().map(|c| c.1.abs()).fold(0.0, f64::max);
        if most == 0.0 {
            return VItem::group(Vec::new());
        }
        // from those of the sign that has more, as each line gets to one of the others or to nowhere
        let sign = if all.iter().map(|c| c.1).sum::<f64>() < 0.0 {
            -1.0
        } else {
            1.0
        };
        let mut lines = Vec::new();
        for (at, amount) in all.iter().filter(|c| c.1 * sign > 0.0) {
            let number = (count as f64 * amount.abs() / most).round() as usize;
            // half a step from the line to the others, so that none goes straight at one of them
            let pull = field(&all, *at + DVec2::splat(1e-3)) - amount * unit(DVec2::splat(1e-3));
            let first = if pull.length() > 1e-9 {
                pull.to_angle()
            } else {
                0.0
            };
            for i in 0..number {
                let angle = first + TAU * (i as f64 + 0.5) / number as f64;
                let start = *at + DVec2::from_angle(angle) * RADIUS;
                let mut points = follow(&all, start, sign);
                if sign < 0.0 {
                    points.reverse();
                }
                lines.push(arrow(&points));
            }
        }
        let mut all = VItem::group(lines);
        all.z_index(-1);
        all
    }

    /// The line of the points with the same potential as this one.
    pub fn level_through(&self, x: f32, y: f32) -> VItem {
        let all = self.all();
        let start = DVec2::new(x.into(), y.into());
        let across = |p: DVec2| field(&all, p).perp().normalize_or_zero();
        let mut points = vec![start];
        let mut p = start;
        let mut far = false;
        for _ in 0..20_000 {
            p = step(p, across);
            // it is closed, once it has been away
            far |= p.distance(start) > 3.0 * STEP;
            if far && p.distance(start) < STEP {
                points.push(start);
                break;
            }
            points.push(p);
            if across(p) == DVec2::ZERO {
                break;
            }
        }
        let mut level = curve(&points, Stroke::new(WHITE, 2.0));
        level.z_index(-1);
        level
    }
}

/// The field of a charge of 1.
fn unit(from: DVec2) -> DVec2 {
    from / from.length().max(1e-6).powi(3)
}

fn field(all: &[(DVec2, f64)], p: DVec2) -> DVec2 {
    all.iter().map(|(at, amount)| *amount * unit(p - *at)).sum()
}

/// A step along something of length one.
fn step(p: DVec2, along: impl Fn(DVec2) -> DVec2) -> DVec2 {
    let a = along(p);
    let b = along(p + a * STEP / 2.0);
    let c = along(p + b * STEP / 2.0);
    let e = along(p + c * STEP);
    p + (a + 2.0 * b + 2.0 * c + e) * STEP / 6.0
}

/// A line of the field, forwards or backwards, until it gets to a charge or too far.
fn follow(all: &[(DVec2, f64)], start: DVec2, sign: f64) -> Vec<DVec2> {
    let along = |p: DVec2| (field(all, p) * sign).normalize_or_zero();
    let mut points = vec![start];
    let mut p = start;
    for _ in 0..4000 {
        p = step(p, along);
        points.push(p);
        let is_there = |c: &(DVec2, f64)| c.1 * sign < 0.0 && c.0.distance(p) < RADIUS;
        if all.iter().any(is_there) || p.length() > 25.0 || along(p) == DVec2::ZERO {
            break;
        }
    }
    points
}

/// A smooth line through some of the points.
fn curve(points: &[DVec2], stroke: Stroke) -> VItem {
    let last = points.len() - 1;
    let some: Vec<Vec3> = (points.iter().enumerate())
        .filter(|(i, _)| i % 5 == 0 && i + 3 < last || *i == last)
        .map(|(_, p)| p.as_vec2().extend(0.0))
        .collect();
    let mut v = path(&some, stroke);
    v.make_smooth();
    v
}

/// A line with a head at its middle, or not far from its start if it goes on for long.
fn arrow(points: &[DVec2]) -> VItem {
    let mut v = curve(points, Stroke::new(WHITE, 2.5));
    let i = (points.len() / 2).min((1.6 / STEP) as usize);
    if i > 0 {
        let (p, along) = (
            points[i],
            (points[i] - points[i - 1]).normalize_or(DVec2::X),
        );
        let corners = [along * 0.12, along.perp() * 0.07 - along * 0.08];
        let corners = [corners[0], corners[1], -along.perp() * 0.07 - along * 0.08];
        let [a, b, c] = corners.map(|q| (p + q).as_vec2().extend(0.0));
        let mut head = VItem::empty();
        head.start_new_path(a)
            .add_line_to(b)
            .add_line_to(c)
            .close_path(a);
        head.fill = fernim_core::item::Fill::new(WHITE.into_paint(), 1.0);
        v.children.push(head);
    }
    v
}

/// A ball with its sign.
fn charge(at: Vec3, amount: f32) -> VItem {
    let color: Color = if amount < 0.0 { BLUE } else { RED };
    let ball = Circle::new(RADIUS as f32).fill(color.into_paint(), 1.0);
    let mut ball = ball.stroke(color.into_paint(), 0.0).build();
    ball.shift(at);
    let mut sign = VItem::empty();
    let arm = 0.12;
    if amount != 0.0 {
        sign.start_new_path(at - Vec3::X * arm)
            .add_line_to(at + Vec3::X * arm)
            .finish_path();
    }
    if amount > 0.0 {
        sign.start_new_path(at - Vec3::Y * arm)
            .add_line_to(at + Vec3::Y * arm)
            .finish_path();
    }
    sign.stroke = Stroke::new(WHITE, 4.0);
    VItem::group(vec![ball, sign])
}

/// [`Charges::new`] without `::new`: charges with where they are and how much each one has.
#[allow(non_snake_case)]
#[track_caller]
pub fn Charges(charges: impl IntoIterator<Item = ((f32, f32), f32)>) -> Charges {
    Charges::new(charges)
}
