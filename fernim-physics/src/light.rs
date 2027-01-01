//! [`struct@Bench`] and [`struct@Shine`].

use crate::path;
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{GRAY, WHITE, YELLOW};
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::{DVec2, Vec2, Vec3};

/// The children of the root: what is on the bench, and the light.
const LIGHT: usize = 1;

/// A light goes on after this many turns only as a line that ends there.
const TURNS: usize = 200;

/// The wavelengths of white light, in nanometers.
const WHITE_LIGHT: (f64, f64, usize) = (400.0, 700.0, 40);

/// The wavelength for which the index of a glass is the one that is given, that of sodium.
const YELLOW_LIGHT: f64 = 589.0;

#[derive(Clone, Debug)]
enum Part {
    Mirror(DVec2, DVec2),
    Screen(DVec2, DVec2),
    Lens(DVec2, DVec2, f64),
    /// Its corners, counterclockwise, and its index.
    Glass(Vec<DVec2>, f64),
    /// A ball of water that the light leaves after it has turned once inside.
    Drop(DVec2, f64),
}

#[derive(Clone, Copy, Debug)]
struct Source {
    at: DVec2,
    along: DVec2,
    /// Without one it is white.
    color: Option<Color>,
    wave: f64,
}

/// A line of light, with when it gets to each point, in units of length without glass.
#[derive(Clone, Debug)]
struct Way {
    points: Vec<(DVec2, f64)>,
    color: Color,
}

/// Glass, mirrors and lenses, with light that finds its way through them.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_physics::{Bench, Shine};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let bench = Bench()
///     .glass([(-1.5, -1.0), (1.5, -1.0), (0.0, 1.6)], 1.5) // a prism
///     .white((-6.0, -1.2), (-0.8, 0.2)) // from the first point towards the second one
///     .dark() // until it shines
///     .on(&mut sc);
/// sc.play(FadeIn(bench));
/// sc.play(Shine(bench));
/// ```
///
/// The light goes straight, turns as Snell's law says where glass starts and ends, and is reflected if it
/// cannot get out. What is only partly reflected is not drawn. Pieces of glass must not overlap.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Bench {
    parts: Vec<Part>,
    sources: Vec<Source>,
    color: Color,
    reach: f64,
    dispersion: f64,
    width: f32,
    /// How far the light has got.
    front: f64,
    ways: Vec<Way>,
    /// Its marks are its origin, and one unit to the right and up.
    root: VItem,
}

fn d(p: (f32, f32)) -> DVec2 {
    DVec2::new(p.0.into(), p.1.into())
}

impl Default for Bench {
    fn default() -> Self {
        Self::new()
    }
}

impl Bench {
    /// Nothing yet. All the points are from the middle of the scene, until it is moved.
    pub fn new() -> Self {
        let mut root = VItem::group(vec![VItem::group(Vec::new()), VItem::group(Vec::new())]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        Self {
            parts: Vec::new(),
            sources: Vec::new(),
            color: YELLOW,
            reach: 20.0,
            dispersion: 1.0,
            width: 3.0,
            front: f64::INFINITY,
            ways: Vec::new(),
            root,
        }
    }

    /// Adds a mirror between two points, which reflects on both sides.
    ///
    /// # Panics
    ///
    /// If both points are the same, as [`screen`](Self::screen) and [`lens`](Self::lens).
    #[track_caller]
    pub fn mirror(self, from: (f32, f32), to: (f32, f32)) -> Self {
        let line = ends(from, to);
        let drawing = self.line(&line, Stroke::new(Color(0.75, 0.85, 0.95, 1.0), 7.0));
        self.with(Part::Mirror(line[0], line[1]), drawing)
    }

    /// Adds a wall between two points, where the light ends.
    #[track_caller]
    pub fn screen(self, from: (f32, f32), to: (f32, f32)) -> Self {
        let line = ends(from, to);
        let drawing = self.line(&line, Stroke::new(GRAY, 7.0));
        self.with(Part::Screen(line[0], line[1]), drawing)
    }

    /// Adds a thin lens between two points. The light that comes straight to it meets `focal` units
    /// behind it, or seems to come from that far before it if `focal` is negative.
    #[track_caller]
    pub fn lens(self, from: (f32, f32), to: (f32, f32), focal: f32) -> Self {
        let [a, b] = ends(from, to);
        assert!(
            focal.is_finite() && focal != 0.0,
            "fernim: the focal length of a lens is not {focal}"
        );
        let side = (b - a).perp() * 0.11;
        let mut v = VItem::empty();
        let p = |p: DVec2| p.as_vec2().extend(0.0);
        let bow = |v: &mut VItem, from: DVec2, to: DVec2, by: DVec2| {
            v.add_cubic_bezier_curve_to(
                p(from.lerp(to, 0.3) + by),
                p(from.lerp(to, 0.7) + by),
                p(to),
            );
        };
        if focal > 0.0 {
            v.start_new_path(p(a));
            bow(&mut v, a, b, side);
            bow(&mut v, b, a, -side);
        } else {
            v.start_new_path(p(a + side));
            bow(&mut v, a + side, b + side, -side);
            v.add_line_to(p(b - side));
            bow(&mut v, b - side, a - side, side);
            v.add_line_to(p(a + side));
        }
        v.finish_path();
        let v = self.glassy(v);
        self.with(Part::Lens(a, b, focal.into()), v)
    }

    /// Adds a piece of glass with these corners, and its index of refraction: 1.5 for glass, 1.33 for
    /// water, 2.42 for diamond.
    ///
    /// # Panics
    ///
    /// If there are fewer than three corners, they enclose nothing, or the index is under 1.
    #[track_caller]
    pub fn glass(self, corners: impl IntoIterator<Item = (f32, f32)>, index: f32) -> Self {
        let mut corners: Vec<DVec2> = corners.into_iter().map(d).collect();
        let next = |i: usize| corners[(i + 1) % corners.len()];
        let area: f64 = (0..corners.len())
            .map(|i| corners[i].perp_dot(next(i)))
            .sum();
        assert!(
            corners.len() > 2 && area.is_finite() && area.abs() > 1e-9,
            "fernim: a piece of glass needs three corners or more that enclose something"
        );
        assert!(
            index.is_finite() && index >= 1.0,
            "fernim: the index of refraction of a glass is 1 or more, not {index}"
        );
        if area < 0.0 {
            corners.reverse();
        }
        let mut v = VItem::empty();
        let first = corners[0].as_vec2().extend(0.0);
        v.start_new_path(first);
        for p in &corners[1..] {
            v.add_line_to(p.as_vec2().extend(0.0));
        }
        v.close_path(first);
        let v = self.glassy(v);
        self.with(Part::Glass(corners, index.into()), v)
    }

    /// Adds a drop of water, which the light leaves after it has been reflected once inside: what makes
    /// a rainbow.
    ///
    /// # Panics
    ///
    /// If the radius is not positive and finite.
    #[track_caller]
    pub fn drop(self, middle: (f32, f32), radius: f32) -> Self {
        assert!(
            radius.is_finite() && radius > 0.0,
            "fernim: a drop has a positive radius, not {radius}"
        );
        let mut v = Circle::new(radius).build();
        v.shift(d(middle).as_vec2().extend(0.0));
        let v = self.glassy(v);
        self.with(Part::Drop(d(middle), radius.into()), v)
    }

    /// Sets the color of the light that is added from now on (default yellow).
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Adds a ray that starts at a point and goes towards another one.
    ///
    /// # Panics
    ///
    /// If both points are the same, as the others that add light.
    #[track_caller]
    pub fn ray(self, from: (f32, f32), towards: (f32, f32)) -> Self {
        let [a, b] = ends(from, towards);
        self.shine(&[(a, b - a)], false)
    }

    /// Adds a ray of all the colors, which are apart after some glass.
    #[track_caller]
    pub fn white(self, from: (f32, f32), towards: (f32, f32)) -> Self {
        let [a, b] = ends(from, towards);
        self.shine(&[(a, b - a)], true)
    }

    /// Adds `count` rays that start between two points and go to the side, all in the same direction:
    /// to the right, if the first point is above the second one.
    #[track_caller]
    pub fn beam(self, from: (f32, f32), to: (f32, f32), count: usize) -> Self {
        let [a, b] = ends(from, to);
        let place = |i: usize| (i as f64 + 0.5) / count as f64;
        let rays: Vec<_> = (0..count)
            .map(|i| (a.lerp(b, place(i)), (b - a).perp()))
            .collect();
        self.shine(&rays, false)
    }

    /// Adds `count` rays that go from one point to those that are between two others.
    #[track_caller]
    pub fn fan(self, from: (f32, f32), first: (f32, f32), last: (f32, f32), count: usize) -> Self {
        let [a, b] = ends(first, last);
        let share = 1.0 / count.saturating_sub(1).max(1) as f64;
        let from = d(from);
        let to = |i: usize| (from, a.lerp(b, i as f64 * share) - from);
        self.shine(&(0..count).map(to).collect::<Vec<_>>(), false)
    }

    /// Sets how far the light goes after the last thing that it finds (default `20.0`).
    #[track_caller]
    pub fn reach(mut self, units: f32) -> Self {
        assert!(
            units.is_finite() && units > 0.0,
            "fernim: light goes some way, not {units}"
        );
        self.reach = units.into();
        self.trace();
        self
    }

    /// Sets how much more than in real glass the colors go apart (default `1.0`).
    #[track_caller]
    pub fn dispersion(mut self, times: f32) -> Self {
        assert!(
            times.is_finite() && times >= 0.0,
            "fernim: the colors cannot go {times} times as far apart"
        );
        self.dispersion = times.into();
        self.trace();
        self
    }

    /// Sets how wide the rays are (default `3.0`).
    pub fn ray_width(mut self, width: f32) -> Self {
        self.width = width;
        self.trace();
        self
    }

    /// Has no light until [`Shine`](struct@Shine) is played.
    pub fn dark(mut self) -> Self {
        self.front = 0.0;
        self.light_up();
        self
    }

    /// The points where a ray starts, turns and ends, in the order in which they were added. For a white
    /// one, those of its yellow light.
    ///
    /// They are those of the bench before it was moved.
    ///
    /// # Panics
    ///
    /// If there is no such ray.
    #[track_caller]
    pub fn ray_points(&self, ray: usize) -> Vec<Vec2> {
        let source = self.sources[ray];
        self.follow(source, source.wave)
            .iter()
            .map(|p| p.0.as_vec2())
            .collect()
    }

    fn line(&self, ends: &[DVec2; 2], stroke: Stroke) -> VItem {
        path(&ends.map(|p| p.as_vec2().extend(0.0)), stroke)
    }

    fn glassy(&self, mut v: VItem) -> VItem {
        let light = Color(0.6, 0.8, 1.0, 1.0);
        v.fill = fernim_core::item::Fill::new(light.into_paint(), 0.18);
        v.stroke = Stroke::new(light, 2.5);
        v
    }

    fn with(mut self, part: Part, mut drawing: VItem) -> Self {
        let place = self.place();
        drawing.map_points(&|p| place(p.truncate().as_dvec2()));
        drawing.z_index(self.root.z_index);
        self.root.children[0].children.push(drawing);
        self.parts.push(part);
        self.trace();
        self
    }

    fn shine(mut self, rays: &[(DVec2, DVec2)], is_white: bool) -> Self {
        for &(at, along) in rays {
            self.sources.push(Source {
                at,
                along: along.normalize_or(DVec2::X),
                color: (!is_white).then_some(self.color),
                wave: YELLOW_LIGHT,
            });
        }
        self.trace();
        self
    }

    /// Where the points of the bench are in the scene.
    fn place(&self) -> impl Fn(DVec2) -> Vec3 + use<> {
        let marks = self.root.marks.first_chunk();
        let [zero, right, up] = *marks.unwrap_or(&[Vec3::ZERO, Vec3::X, Vec3::Y]);
        move |p| zero + (right - zero) * p.x as f32 + (up - zero) * p.y as f32
    }

    /// Finds all the ways of the light again.
    fn trace(&mut self) {
        let mut ways = Vec::new();
        for source in &self.sources {
            if let Some(color) = source.color {
                let points = self.follow(*source, source.wave);
                ways.push(Way { points, color });
                continue;
            }
            let (from, to, count) = WHITE_LIGHT;
            let wave = |i: usize| from + (to - from) * i as f64 / (count - 1) as f64;
            let all: Vec<_> = (0..count).map(|i| self.follow(*source, wave(i))).collect();
            // they are white together while they are as near as a few lines are wide: 100 of a
            // stroke are one unit
            let near = f64::from(self.width) / 100.0 * 7.0;
            let is_same = |k: usize| {
                let first = all[0].get(k);
                all.iter().all(|w| match (w.get(k), first) {
                    (Some(p), Some(q)) => p.0.distance(q.0) < near,
                    _ => false,
                })
            };
            let together = (0..all[0].len()).take_while(|k| is_same(*k)).count().max(1);
            if together < all[0].len() {
                for (i, way) in all.iter().enumerate() {
                    ways.push(Way {
                        points: way[together - 1..].to_vec(),
                        color: wavelength_color(wave(i) as f32),
                    });
                }
            }
            ways.push(Way {
                points: all[count / 2][..together].to_vec(),
                color: WHITE,
            });
        }
        self.ways = ways;
        self.light_up();
    }

    /// Draws the light as far as it has got.
    fn light_up(&mut self) {
        let place = self.place();
        let (front, width, z) = (self.front, self.width, self.root.z_index);
        let draw = |way: &Way| {
            if way.points.first().is_none_or(|p| p.1 >= front) {
                return VItem::empty(); // it has not come out yet
            }
            let mut points = Vec::with_capacity(way.points.len());
            for (i, &(p, when)) in way.points.iter().enumerate() {
                if when <= front {
                    points.push(place(p));
                    continue;
                }
                if let Some(&(before, then)) = i.checked_sub(1).and_then(|i| way.points.get(i)) {
                    points.push(place(before.lerp(p, (front - then) / (when - then))));
                }
                break;
            }
            let mut v = path(&points, Stroke::new(way.color, width));
            v.z_index(z);
            v
        };
        let light = self.ways.iter().map(draw).collect();
        if let Some(group) = self.root.children.get_mut(LIGHT) {
            group.children = light;
        }
    }

    /// When all of the light has got as far as it gets.
    fn last(&self) -> f64 {
        let ends = self.ways.iter().filter_map(|w| w.points.last());
        ends.map(|p| p.1).fold(0.0, f64::max)
    }

    /// The index of a glass for a color: Cauchy's formula, with the numbers of common glass for 1.5.
    fn index(&self, yellow: f64, wave: f64) -> f64 {
        let spread = 0.0084 * (yellow - 1.0) * self.dispersion;
        let part = |wave: f64| 1.0 / (wave / 1000.0).powi(2);
        (yellow + spread * (part(wave) - part(YELLOW_LIGHT))).max(1.0)
    }

    /// The way of one ray, with how long it has taken to each point.
    fn follow(&self, source: Source, wave: f64) -> Vec<(DVec2, f64)> {
        let (mut at, mut along, mut time) = (source.at, source.along, 0.0);
        let mut points = vec![(at, time)];
        let mut index = self.index_at(at, wave);
        let mut turns = 0; // inside of the drop
        for _ in 0..TURNS {
            let hits = self.parts.iter().filter_map(|part| hit(part, at, along));
            let Some((far, normal, part)) = hits.min_by(|a, b| a.0.total_cmp(&b.0)) else {
                points.push((at + along * self.reach, time + self.reach * index));
                return points;
            };
            at += along * far;
            time += far * index;
            points.push((at, time));
            let goes_in = along.dot(normal) < 0.0;
            match part {
                Part::Screen(..) => return points,
                Part::Mirror(..) => along = reflect(along, normal),
                Part::Lens(a, b, focal) => {
                    let up = (b - a).normalize();
                    let axis = up.perp() * along.dot(up.perp()).signum();
                    let slope = along.dot(up) / along.dot(axis);
                    let height = (at - a.midpoint(*b)).dot(up);
                    along = (axis + up * (slope - height / focal)).normalize();
                }
                Part::Glass(_, yellow) => {
                    let glass = self.index(*yellow, wave);
                    let next = if goes_in { glass } else { 1.0 };
                    let (from, to) = if goes_in { (1.0, glass) } else { (glass, 1.0) };
                    if let Some(turned) = refract(along, normal, from / to) {
                        (along, index) = (turned, next);
                    } else {
                        along = reflect(along, normal);
                    }
                }
                Part::Drop(..) => {
                    // the formula for water, whose colors go apart less than those of glass
                    let water = self.index(1.333, wave);
                    if goes_in {
                        turns = 0;
                        along = refract(along, normal, 1.0 / water).unwrap_or(along);
                        index = water;
                    } else if turns == 0 {
                        turns = 1;
                        along = reflect(along, normal);
                    } else if let Some(turned) = refract(along, normal, water) {
                        (along, index) = (turned, 1.0);
                    } else {
                        along = reflect(along, normal);
                    }
                }
            }
        }
        points
    }

    /// The index where a ray starts, which may be inside of a glass.
    fn index_at(&self, at: DVec2, wave: f64) -> f64 {
        for part in &self.parts {
            match part {
                Part::Glass(corners, index) if is_inside(corners, at) => {
                    return self.index(*index, wave);
                }
                Part::Drop(middle, radius) if middle.distance(at) < *radius => {
                    return self.index(1.333, wave);
                }
                _ => {}
            }
        }
        1.0
    }
}

/// Two points that are not the same.
#[track_caller]
fn ends(from: (f32, f32), to: (f32, f32)) -> [DVec2; 2] {
    let ends = [d(from), d(to)];
    assert!(
        ends[0].is_finite() && ends[1].is_finite() && ends[0] != ends[1],
        "fernim: {from:?} and {to:?} are not the ends of a line"
    );
    ends
}

fn is_inside(corners: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

/// How far a part is along a ray, with the normal there, which goes out of what is closed.
fn hit(part: &Part, at: DVec2, along: DVec2) -> Option<(f64, DVec2, &Part)> {
    let line = |a: DVec2, b: DVec2| {
        let side = b - a;
        let across = along.perp_dot(side);
        if across.abs() < 1e-12 {
            return None;
        }
        let far = (a - at).perp_dot(side) / across;
        let place = (a - at).perp_dot(along) / across;
        // what it is on now is not found again
        ((0.0..=1.0).contains(&place) && far > 1e-7).then(|| (far, -side.perp().normalize()))
    };
    let found = match part {
        Part::Mirror(a, b) | Part::Screen(a, b) | Part::Lens(a, b, _) => line(*a, *b),
        Part::Glass(corners, _) => {
            let next = |i: usize| corners[(i + 1) % corners.len()];
            let sides = (0..corners.len()).filter_map(|i| line(corners[i], next(i)));
            sides.min_by(|a, b| a.0.total_cmp(&b.0))
        }
        Part::Drop(middle, radius) => {
            let to = at - *middle;
            let half = to.dot(along);
            let inside = half * half - to.length_squared() + radius * radius;
            (inside > 0.0).then_some(()).and_then(|()| {
                let mut ways = [-half - inside.sqrt(), -half + inside.sqrt()].into_iter();
                let far = ways.find(|far| *far > 1e-7)?;
                Some((far, (to + along * far) / radius))
            })
        }
    };
    found.map(|(far, normal)| (far, normal, part))
}

fn reflect(along: DVec2, normal: DVec2) -> DVec2 {
    (along - normal * (2.0 * along.dot(normal))).normalize()
}

/// Snell's law, with the index where it comes from over that of where it goes. Nothing if it cannot go.
fn refract(along: DVec2, normal: DVec2, ratio: f64) -> Option<DVec2> {
    let normal = normal * -along.dot(normal).signum(); // against the light
    let before = -along.dot(normal);
    let inside = 1.0 - ratio * ratio * (1.0 - before * before);
    if inside < 0.0 {
        return None;
    }
    Some((along * ratio + normal * (ratio * before - inside.sqrt())).normalize())
}

/// The color of light with this wavelength in nanometers, from violet at 400 to red at 700. It is close
/// to what is seen, as no screen has those colors.
///
/// ```
/// use fernim_physics::wavelength_color;
///
/// let red = wavelength_color(660.0);
/// assert!(red.0 > 0.9 && red.1 < 0.1 && red.2 < 0.1);
/// ```
pub fn wavelength_color(nanometers: f32) -> Color {
    let l = nanometers.clamp(380.0, 780.0);
    let up = |a: f32, b: f32| ((l - a) / (b - a)).clamp(0.0, 1.0);
    let (r, g, b) = match l {
        ..440.0 => (1.0 - up(380.0, 440.0), 0.0, 1.0),
        ..490.0 => (0.0, up(440.0, 490.0), 1.0),
        ..510.0 => (0.0, 1.0, 1.0 - up(490.0, 510.0)),
        ..580.0 => (up(510.0, 580.0), 1.0, 0.0),
        ..645.0 => (1.0, 1.0 - up(580.0, 645.0), 0.0),
        _ => (1.0, 0.0, 0.0),
    };
    // the eye sees less at the ends
    let seen = 0.35 + 0.65 * up(380.0, 420.0).min(1.0 - up(700.0, 780.0));
    let one = |c: f32| (c * seen).powf(0.8);
    Color(one(r), one(g), one(b), 1.0)
}

/// The light of a [`Bench`](struct@Bench) goes out of where it starts, all of it as fast, and slower in
/// the glass (3 s).
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Shine {
    target: Target<Bench>,
    duration: f32,
}

impl Shine {
    /// Turns the light of `bench` on.
    pub fn new(bench: impl IntoTarget<Item = Bench>) -> Self {
        Self {
            target: bench.into_target(),
            duration: 3.0,
        }
    }

    /// Sets how long it takes, in seconds (default `3.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

impl Animation for Shine {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let last = start.last();
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            out.front = if a >= 1.0 {
                f64::INFINITY
            } else {
                last * f64::from(a)
            };
            out.light_up();
            out
        });
    }
}

/// [`Bench::new`] without `::new`: nothing yet.
#[allow(non_snake_case)]
pub fn Bench() -> Bench {
    Bench::new()
}

/// [`Shine::new`] without `::new`: turns the light of `bench` on.
#[allow(non_snake_case)]
pub fn Shine(bench: impl IntoTarget<Item = Bench>) -> Shine {
    Shine::new(bench)
}
