//! [`struct@WorldMap`] and [`struct@Reproject`].

use crate::clip::{Cap, cut, wrap};
use crate::countries::{find, lands};
use crate::projection::{Form, Projection, Spot};
use crate::{Country, EARTH_KM, countries};
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, Fill, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{WHITE, YELLOW};
use fernim_core::math::rate::{Rate, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::{DVec2, DVec3, Vec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The children of the root.
const SEA: usize = 0;
// 1 is the lines of latitude and longitude
const LANDS: usize = 2;
const DRAWN: usize = 3;

/// What is drawn over the countries.
#[derive(Clone, Debug)]
enum Mark {
    Line(Vec<Spot>),
    Place(Spot),
    /// An outline whose longitudes may go past 180 degrees.
    Area(Vec<Spot>),
}

/// The world, with its countries.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_geo::{Projection, WorldMap};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let map = WorldMap(Projection::Mercator)
///     .paint("Greenland", RED)
///     .paint("COD", RED)
///     .circle((0.0, 0.0), 1000.0) // of 1000 km around a place
///     .circle((0.0, 60.0), 1000.0)
///     .on(&mut sc);
/// sc.play(FadeIn(map));
/// ```
///
/// Places are their longitude and their latitude, in degrees: to the east and to the north they are
/// positive. It can be moved, turned and scaled as any item, and what is drawn on it goes with it.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct WorldMap {
    projection: Projection,
    grid: Vec<Vec<Spot>>,
    drawn: Vec<Mark>,
    color: Color,
    root: VItem,
}

impl WorldMap {
    /// The world in this projection, as large as the scene has room for.
    pub fn new(projection: Projection) -> Self {
        let styled = |fill: Option<Color>, stroke: Stroke| {
            let mut v = VItem::empty();
            if let Some(color) = fill {
                v.fill = Fill::new(color.into_paint(), 1.0);
            }
            v.stroke = stroke;
            v
        };
        let sea = styled(Some(Color(0.10, 0.19, 0.31, 1.0)), Stroke::new(WHITE, 0.0));
        let grid = styled(None, Stroke::new(Color(1.0, 1.0, 1.0, 0.16), 1.5));
        let border = Color(0.09, 0.16, 0.24, 1.0);
        let country = |_| {
            let mut v = styled(Some(Color(0.45, 0.62, 0.47, 1.0)), Stroke::new(border, 0.0));
            v.children.push(styled(None, Stroke::new(border, 1.3)));
            v
        };
        let all = lands().iter().map(country).collect();
        let mut root = VItem::group(vec![sea, grid, VItem::group(all), VItem::group(Vec::new())]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let mut map = Self {
            projection,
            grid: Vec::new(),
            drawn: Vec::new(),
            color: YELLOW,
            root,
        };
        map = map.grid(30.0);
        map
    }

    /// Sets how many degrees there are between the lines of latitude and longitude (default `30.0`), or
    /// `0.0` for none.
    ///
    /// # Panics
    ///
    /// If it is under one degree and not 0.
    #[track_caller]
    pub fn grid(mut self, degrees: f32) -> Self {
        assert!(
            degrees == 0.0 || (1.0..=180.0).contains(&degrees),
            "fernim: the lines of a map are 1 degree apart or more, not {degrees}"
        );
        self.grid.clear();
        if degrees > 0.0 {
            let each = f64::from(degrees);
            let count = (180.0 / each) as i32;
            for i in -count..=count {
                let lon = f64::from(i) * each;
                if lon > -180.0 && lon < 180.0 {
                    let lat = |k: i32| Spot::new(lon, f64::from(k) * 2.0 - 90.0);
                    self.grid.push((0..=90).map(lat).collect());
                }
                let lat = f64::from(i) * each;
                if lat.abs() < 90.0 {
                    let lon = |k: i32| Spot::new(f64::from(k) * 2.0 - 180.0, lat);
                    self.grid.push((0..=180).map(lon).collect());
                }
            }
        }
        self.draw(Form::still(self.projection));
        self
    }

    /// Paints a country, by its name or its code of three letters.
    ///
    /// # Panics
    ///
    /// If there is no country with that name in [`countries`].
    #[track_caller]
    pub fn paint(mut self, country: &str, color: Color) -> Self {
        let country = find(country);
        self.root.children[LANDS].children[country].fill = Fill::new(color.into_paint(), 1.0);
        self
    }

    /// Paints each country with what `color` gives for it, and leaves those for which it gives nothing.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_geo::{Projection, WorldMap};
    ///
    /// let map = WorldMap(Projection::Robinson)
    ///     .paint_all(|country| (country.continent == "Africa").then_some(ORANGE));
    /// ```
    pub fn paint_all(mut self, color: impl Fn(Country) -> Option<Color>) -> Self {
        for (v, country) in self.root.children[LANDS]
            .children
            .iter_mut()
            .zip(countries())
        {
            if let Some(color) = color(country) {
                v.fill = Fill::new(color.into_paint(), 1.0);
            }
        }
        self
    }

    /// Sets the color of the sea.
    pub fn sea(mut self, color: Color) -> Self {
        self.root.children[SEA].fill = Fill::new(color.into_paint(), 1.0);
        self
    }

    /// Sets the color of what is drawn on it from now on: routes, places and circles (default yellow).
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Draws the shortest way between two places.
    pub fn route(self, from: (f32, f32), to: (f32, f32)) -> Self {
        let [a, b] = [from, to].map(|p| Spot::degrees(p).up());
        let whole = a.cross(b).length().atan2(a.dot(b));
        // to the side of the first one, towards the second one
        let side = (b - a * a.dot(b)).try_normalize();
        let side = side.unwrap_or_else(|| a.any_orthonormal_vector());
        let count = (whole / 0.03).ceil().max(1.0) as usize;
        let at = |i: usize| {
            let (sin, cos) = (whole * i as f64 / count as f64).sin_cos();
            Spot::of(a * cos + side * sin)
        };
        let mut v = VItem::empty();
        v.stroke = Stroke::new(self.color, 4.0);
        self.with(Mark::Line((0..=count).map(at).collect()), v)
    }

    /// Draws a dot at a place.
    pub fn place(self, place: (f32, f32)) -> Self {
        let paint = self.color.into_paint();
        let dot = Circle::new(0.07)
            .fill(paint.clone(), 1.0)
            .stroke(paint, 0.0);
        self.with(Mark::Place(Spot::degrees(place)), dot.build())
    }

    /// Draws all that is up to this many kilometers away from a place. All of them are as large on the
    /// Earth, so they show how a projection stretches it.
    ///
    /// # Panics
    ///
    /// If a pole is in it, or the distance is not positive.
    #[track_caller]
    pub fn circle(self, middle: (f32, f32), km: f32) -> Self {
        let place = Spot::degrees(middle);
        let far = f64::from(km) / EARTH_KM;
        assert!(
            far > 0.0 && far + place.lat.abs() < FRAC_PI_2,
            "fernim: a circle of {km} km around {middle:?} has a pole in it, or nothing"
        );
        let up = place.up();
        let east = DVec3::new(-place.lon.sin(), place.lon.cos(), 0.0);
        let north = up.cross(east);
        let at = |i: usize| {
            let (sin, cos) = (TAU * i as f64 / 72.0).sin_cos();
            let mut p = Spot::of(up * far.cos() + (east * cos + north * sin) * far.sin());
            // all on the same side as its middle
            p.lon += ((place.lon - p.lon) / TAU).round() * TAU;
            p
        };
        let mut v = VItem::empty();
        v.fill = Fill::new(self.color.into_paint(), 0.45);
        v.stroke = Stroke::new(self.color, 0.0);
        self.with(Mark::Area((0..72).map(at).collect()), v)
    }

    fn with(mut self, mark: Mark, mut v: VItem) -> Self {
        v.z_index(self.root.z_index);
        self.root.children[DRAWN].children.push(v);
        self.drawn.push(mark);
        self.draw(Form::still(self.projection));
        self
    }

    /// The projection that it has now.
    pub fn projection(&self) -> Projection {
        self.projection
    }

    /// Where a place is in the scene, or nothing if it is behind the globe.
    pub fn at(&self, place: (f32, f32)) -> Option<Vec3> {
        let form = Form::still(self.projection);
        let place = Spot::degrees(place);
        let is_seen = form.cap().is_none_or(|cap| Cap::new(cap).has(place));
        is_seen.then(|| self.frame()(form.at(place)))
    }

    /// Where the points of the map are in the scene.
    fn frame(&self) -> impl Fn(DVec2) -> Vec3 + use<> {
        let marks = self.root.marks.first_chunk();
        let [zero, right, up] = *marks.unwrap_or(&[Vec3::ZERO, Vec3::X, Vec3::Y]);
        move |p| zero + (right - zero) * p.x as f32 + (up - zero) * p.y as f32
    }

    /// Puts all of it where it is in this form, with the styles that it has.
    fn draw(&mut self, form: Form) {
        let frame = self.frame();
        let cap = form.cap().map(Cap::new);
        let put = |v: &mut VItem, parts: &[Vec<Spot>], is_closed: bool| {
            let parts = parts.iter().map(|part| {
                let points = part.iter().map(|p| frame(form.at(*p)));
                points.collect::<Vec<_>>()
            });
            set(v, parts, is_closed);
        };
        let is_flat = !matches!(form, Form::Round(..));
        let lines = |line: &[Spot], is_closed: bool| {
            let seen = match &cap {
                Some(cap) => cap.line(line, is_closed),
                None if is_closed => vec![line.iter().chain(line.first()).copied().collect()],
                None => vec![line.to_vec()],
            };
            if is_flat {
                seen.iter().flat_map(|l| cut(l)).collect()
            } else {
                seen
            }
        };
        let inside = |ring: &[Spot]| match &cap {
            Some(cap) => cap.ring(ring),
            None => vec![ring.to_vec()],
        };

        let [sea, grid, land, drawn] = &mut self.root.children[..] else {
            return; // it has turned into something else
        };
        set(
            sea,
            std::iter::once(form.edge().into_iter().map(&frame).collect()),
            true,
        );
        let all: Vec<_> = self
            .grid
            .iter()
            .flat_map(|line| lines(line, false))
            .collect();
        put(grid, &all, false);
        for (v, land) in land.children.iter_mut().zip(lands()) {
            let areas: Vec<_> = land.rings.iter().flat_map(|ring| inside(ring)).collect();
            put(v, &areas, true);
            if let Some(border) = v.children.first_mut() {
                let borders: Vec<_> = (land.rings.iter())
                    .flat_map(|ring| lines(ring, true))
                    .flat_map(|line| without_seams(&line))
                    .collect();
                put(border, &borders, false);
            }
        }
        for (v, mark) in drawn.children.iter_mut().zip(&self.drawn) {
            match mark {
                Mark::Line(line) => put(v, &lines(line, false), false),
                Mark::Area(ring) if is_flat => {
                    let parts: Vec<_> = wrap(ring).iter().flat_map(|part| inside(part)).collect();
                    put(v, &parts, true);
                }
                Mark::Area(ring) => put(v, &inside(ring), true),
                Mark::Place(place) => {
                    let is_seen = cap.as_ref().is_none_or(|cap| cap.has(*place));
                    let at = frame(form.at(*place));
                    let size = (frame(DVec2::X) - frame(DVec2::ZERO)).length();
                    let mut dot = Circle::new(0.07 * size).build();
                    dot.shift(at);
                    let points = if is_seen { dot.points } else { Vec::new() };
                    (v.points, v.subpath_starts) = (points, vec![0]);
                }
            }
        }
    }
}

/// Gives an item these paths, with straight parts, and leaves its style.
fn set(v: &mut VItem, parts: impl Iterator<Item = Vec<Vec3>>, is_closed: bool) {
    let mut new = VItem::empty();
    for part in parts {
        let [first, rest @ ..] = &part[..] else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        new.start_new_path(*first);
        new.add_points_as_corners(rest);
        if is_closed {
            new.close_path(*first);
        } else {
            new.finish_path();
        }
    }
    (v.points, v.subpath_starts) = (new.points, new.subpath_starts);
}

/// The parts of a border that are not where the map is cut: at 180 degrees and at the south pole.
fn without_seams(line: &[Spot]) -> Vec<Vec<Spot>> {
    let is_seam = |p: Spot, q: Spot| {
        let is_side = |p: Spot| p.lon.abs() > PI - 1e-6;
        let is_pole = |p: Spot| p.lat < -FRAC_PI_2 + 2e-2;
        (is_side(p) && is_side(q)) || (is_pole(p) && is_pole(q))
    };
    let mut out: Vec<Vec<Spot>> = vec![Vec::new()];
    for (i, &p) in line.iter().enumerate() {
        if i > 0 && is_seam(line[i - 1], p) {
            out.push(Vec::new());
        }
        if let Some(last) = out.last_mut() {
            last.push(p);
        }
    }
    out
}

/// The parts of a [`WorldMap`](struct@WorldMap) in a scene.
pub trait WorldMapHandleExt {
    /// A country, by its name or its code of three letters, to paint it or to move it away.
    ///
    /// # Panics
    ///
    /// If there is no country with that name in [`countries`].
    #[track_caller]
    fn country(self, name: &str) -> Target<VItem>;

    /// What was drawn on it: a route, a place or a circle, from 0 on, in the order in which they were
    /// added.
    fn drawn(self, i: usize) -> Target<VItem>;
}

impl WorldMapHandleExt for Handle<WorldMap> {
    #[track_caller]
    fn country(self, name: &str) -> Target<VItem> {
        self.part(&[LANDS, find(name)])
    }

    fn drawn(self, i: usize) -> Target<VItem> {
        self.part(&[DRAWN, i])
    }
}

/// Takes a [`WorldMap`](struct@WorldMap) to another projection (3 s).
///
/// Between two globes it turns, as many degrees as there are from one longitude to the other:
/// `Globe(360.0, 0.0)` after `Globe(0.0, 0.0)` is a whole turn. Between two flat maps it bends, and between
/// a globe and a flat map it opens or closes.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Reproject {
    target: Target<WorldMap>,
    to: Projection,
    duration: f32,
    rate: Rate,
}

impl Reproject {
    /// Takes `map` to this projection.
    pub fn new(map: impl IntoTarget<Item = WorldMap>, to: Projection) -> Self {
        Self {
            target: map.into_target(),
            to,
            duration: 3.0,
            rate: Rate::new(smooth),
        }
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

impl Animation for Reproject {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let (from, to) = (start.projection, self.to);
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut out = start.clone();
            out.projection = if a >= 1.0 { to } else { from };
            out.draw(Form::between(from, to, a.into()));
            out
        });
    }
}

/// [`WorldMap::new`] without `::new`: the world in this projection.
#[allow(non_snake_case)]
pub fn WorldMap(projection: Projection) -> WorldMap {
    WorldMap::new(projection)
}

/// [`Reproject::new`] without `::new`: takes `map` to this projection.
#[allow(non_snake_case)]
pub fn Reproject(map: impl IntoTarget<Item = WorldMap>, to: Projection) -> Reproject {
    Reproject::new(map, to)
}
