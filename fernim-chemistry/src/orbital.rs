//! [`struct@Orbital`].

use crate::mesh::level;
use fernim_core::item::{Dots, IntoItem, MeshTopology, Paint, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, ORANGE};
use fernim_core::math::random::Random;
use glam::Vec3;
use std::fmt;
use std::str::FromStr;

/// Where an electron of hydrogen is, by its orbital: the surface that has most of it inside, blue where
/// its wave is positive and orange where it is negative.
///
/// ```
/// use fernim_chemistry::Orbital;
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.set_camera(Camera::default().orbit(35.0 * DEGREES, 65.0 * DEGREES));
/// let p = Orbital("2p_z").on(&mut sc);
/// sc.play(FadeIn(p));
/// sc.play(Transform(p, Orbital("3d_z2")));
/// // its positive lobes, and its negative ones
/// sc.play(p.part(&[0]).anim().color(GREEN));
/// ```
///
/// The names are `1s`, `2p_x`, `3d_xy`, `3d_x2-y2`, `4f_xyz` and so on, with or without the `_`. The
/// electron has 90 % of its chance to be inside, or [another part](Self::holds). It is 3.5 units wide
/// at most, unless [`unit`](Self::unit) says how much an atom is, to compare some of them.
///
/// [`mix`](Self::mix) adds some of them up: the hybrids of an atom, or those of a molecule, if they are
/// [at](Self::at) different places.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Orbital {
    terms: Vec<Term>,
    part: f64,
    unit: Option<f32>,
    colors: [Color; 2],
    opacity: f32,
    cells: usize,
}

/// One of an atom, with how much of it there is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Term {
    much: f64,
    n: u32,
    l: u32,
    /// Positive for a cosine around the third axis, and negative for a sine.
    m: i32,
    /// In radii of Bohr.
    at: Vec3,
    charge: f64,
}

/// What is wrong with the name of an [`Orbital`](struct@Orbital).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrbitalError(String);

impl fmt::Display for OrbitalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = &self.0;
        write!(
            f,
            "there is no orbital `{name}`: they are as `1s`, `2p_x`, `3d_xy` and `4f_z3`"
        )
    }
}

impl std::error::Error for OrbitalError {}

/// The names of the orbitals of each kind, with their `m`.
const KINDS: [(char, &[(&str, i32)]); 4] = [
    ('s', &[("", 0)]),
    ('p', &[("x", 1), ("y", -1), ("z", 0)]),
    (
        'd',
        &[("z2", 0), ("xz", 1), ("yz", -1), ("x2-y2", 2), ("xy", -2)],
    ),
    (
        'f',
        &[
            ("z3", 0),
            ("xz2", 1),
            ("yz2", -1),
            ("zx2-zy2", 2),
            ("xyz", -2),
            ("x3-3xy2", 3),
            ("3x2y-y3", -3),
        ],
    ),
];

impl FromStr for Orbital {
    type Err = OrbitalError;

    fn from_str(name: &str) -> Result<Self, OrbitalError> {
        let error = || OrbitalError(name.into());
        let plain: String = name.chars().filter(|c| !"_^ {}".contains(*c)).collect();
        let digits = plain.len() - plain.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let n: u32 = plain[..digits].parse().map_err(|_| error())?;
        let mut rest = plain[digits..].chars();
        let kind = rest.next().ok_or_else(error)?;
        let l = KINDS.iter().position(|k| k.0 == kind).ok_or_else(error)?;
        let mut ways = KINDS[l].1.iter();
        let way = ways.find(|w| w.0 == rest.as_str()).ok_or_else(error)?;
        if !(1..=9).contains(&n) || l as u32 >= n {
            return Err(error());
        }
        Ok(Self::with(vec![Term {
            much: 1.0,
            n,
            l: l as u32,
            m: way.1,
            at: Vec3::ZERO,
            charge: 1.0,
        }]))
    }
}

/// `k!`
fn factorial(k: u32) -> f64 {
    (1..=k).map(f64::from).product()
}

impl Term {
    /// The part that depends on how far it is, in radii of Bohr.
    fn radial(&self, r: f64) -> f64 {
        let (n, l) = (self.n, self.l);
        let scale = 2.0 * self.charge / f64::from(n);
        let rho = scale * r;
        // the polynomial of Laguerre, from those before it
        let (k, a) = (n - l - 1, f64::from(2 * l + 1));
        let (mut before, mut now) = (0.0, 1.0);
        for i in 0..k {
            let i = f64::from(i);
            let next = ((2.0 * i + 1.0 + a - rho) * now - (i + a) * before) / (i + 1.0);
            (before, now) = (now, next);
        }
        let whole = scale.powi(3) * factorial(k) / (2.0 * f64::from(n) * factorial(n + l));
        whole.sqrt() * (-rho / 2.0).exp() * rho.powi(l as i32) * now
    }

    /// The part that depends on the way, for one of length 1.
    fn angular(&self, way: [f64; 3]) -> f64 {
        let [x, y, z] = way;
        let (l, m) = (self.l, self.m.unsigned_abs());
        // the function of Legendre without its power of the sine
        let mut own = (1..=m).map(|k| f64::from(2 * k - 1)).product::<f64>();
        let mut before = 0.0;
        for k in m..l {
            let (k, m) = (f64::from(k), f64::from(m));
            let next = ((2.0 * k + 1.0) * z * own - (k + m) * before) / (k + 1.0 - m);
            (before, own) = (own, next);
        }
        // the cosine and the sine of m turns, with that power
        let (mut cos, mut sin) = (1.0, 0.0);
        for _ in 0..m {
            (cos, sin) = (cos * x - sin * y, cos * y + sin * x);
        }
        let turn = if self.m < 0 { sin } else { cos };
        let both = if m == 0 { 1.0 } else { 2.0 };
        let whole = both * f64::from(2 * l + 1) * factorial(l - m) / factorial(l + m);
        (whole / (4.0 * std::f64::consts::PI)).sqrt() * own * turn
    }

    fn value(&self, p: Vec3) -> f64 {
        let by = [0, 1, 2].map(|k| f64::from(p[k]) - f64::from(self.at[k]));
        let r = by.iter().map(|x| x * x).sum::<f64>().sqrt();
        let way = by.map(|x| if r > 0.0 { x / r } else { 0.0 });
        // at the middle, only those without a direction are not zero
        if r == 0.0 && self.l > 0 {
            return 0.0;
        }
        self.much * self.radial(r) * self.angular(way)
    }

    /// How far almost all of it is.
    fn reach(&self) -> f32 {
        let (n, z) = (f64::from(self.n), self.charge);
        let step = n * n / z / 100.0;
        let (mut r, mut inside) = (0.0, 0.0);
        while inside < 0.998 && r < 20.0 * n * n / z {
            r += step;
            inside += (r * self.radial(r)).powi(2) * step;
        }
        r as f32
    }
}

impl Orbital {
    fn with(terms: Vec<Term>) -> Self {
        Self {
            terms,
            part: 0.9,
            unit: None,
            colors: [BLUE, ORANGE],
            opacity: 1.0,
            cells: 56,
        }
    }

    /// The one with this name.
    ///
    /// # Panics
    ///
    /// If there is none. With `name.parse::<Orbital>()` that is an error instead.
    #[track_caller]
    pub fn new(name: &str) -> Self {
        match name.parse() {
            Ok(orbital) => orbital,
            Err(e) => panic!("fernim: {e}"),
        }
    }

    /// The sum of some orbitals, with how much of each one. It is made as large as one electron, so only
    /// the proportion counts.
    ///
    /// ```
    /// use fernim_chemistry::Orbital;
    /// use fernim_core::prelude::*;
    ///
    /// // one of the four that carbon has when it is joined to four atoms. The sign of 2s is the one that
    /// // it has far from the center, so that they add up on the side of (1, 1, 1)
    /// let parts = [(-1.0, "2s"), (1.0, "2p_x"), (1.0, "2p_y"), (1.0, "2p_z")];
    /// let sp3 = Orbital::mix(parts.map(|(much, name)| (much, Orbital(name))));
    /// assert!(sp3.value((2.0, 2.0, 2.0)) > sp3.value((-2.0, -2.0, -2.0)).abs());
    ///
    /// // the two electrons that join a molecule of hydrogen, 1.4 radii of Bohr long
    /// let [a, b] = [-0.7, 0.7].map(|x| Orbital("1s").at((x, 0.0, 0.0)));
    /// let bond = Orbital::mix([(1.0, a.clone()), (1.0, b.clone())]);
    /// let anti = Orbital::mix([(1.0, a), (-1.0, b)]);
    /// assert!(bond.value(ORIGIN) > 0.29 && anti.value(ORIGIN).abs() < 1e-6);
    /// ```
    ///
    /// # Panics
    ///
    /// If there is nothing in it, or nothing is left.
    #[track_caller]
    pub fn mix(parts: impl IntoIterator<Item = (f32, Self)>) -> Self {
        let mut out: Option<Self> = None;
        let mut terms = Vec::new();
        for (much, orbital) in parts {
            let own = orbital.terms.iter().map(|t| Term {
                much: t.much * f64::from(much),
                ..*t
            });
            terms.extend(own.filter(|t| t.much != 0.0));
            out.get_or_insert(orbital);
        }
        let out = out.filter(|_| !terms.is_empty());
        let Some(out) = out else {
            panic!("fernim: a mix of orbitals needs one at least");
        };
        let mut out = Self { terms, ..out };
        // what they have in common counts too, if they are at different places
        let all: f64 = (out.terms.iter())
            .flat_map(|a| out.terms.iter().map(move |b| (a, b)))
            .map(|(a, b)| a.much * b.much * common(a, b))
            .sum();
        assert!(
            all > 1e-9,
            "fernim: nothing is left of that mix of orbitals"
        );
        for term in &mut out.terms {
            term.much /= all.sqrt();
        }
        out
    }

    /// Puts its nucleus somewhere else, in radii of Bohr (0.529 ångströms), for a
    /// [`mix`](Self::mix).
    pub fn at(mut self, place: impl Into<fernim_core::item::Point>) -> Self {
        let place = place.into().0;
        for term in &mut self.terms {
            term.at += place;
        }
        self
    }

    /// Sets the charge of the nucleus (default `1.0`, that of hydrogen). With more it is nearer to it.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn charge(mut self, charge: f32) -> Self {
        assert!(
            charge > 0.0 && charge.is_finite(),
            "fernim: the charge of a nucleus must be positive and finite, got {charge}"
        );
        for term in &mut self.terms {
            term.charge = charge.into();
        }
        self
    }

    /// Sets the part of the chance to find the electron that is inside of the surface (default `0.9`).
    ///
    /// # Panics
    ///
    /// Unless it is from 0.05 to 0.98.
    #[track_caller]
    pub fn holds(mut self, part: f32) -> Self {
        assert!(
            (0.05..=0.98).contains(&part),
            "fernim: an orbital holds from 0.05 to 0.98 of an electron, got {part}"
        );
        self.part = part.into();
        self
    }

    /// Sets how many units of the scene a radius of Bohr is, so that all of them have the same measure.
    /// Those of the first shells are some 5 radii wide, and those of the fourth, 60.
    pub fn unit(mut self, units: f32) -> Self {
        self.unit = Some(units);
        self
    }

    /// Sets the colors of where it is positive and where it is negative (default blue and orange).
    pub fn colors(mut self, positive: Color, negative: Color) -> Self {
        self.colors = [positive, negative];
        self
    }

    /// Sets the opacity of the surface (default `1.0`).
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Sets how many cells there are along each side of what is around it (default 56). The surface has
    /// the more triangles the more there are.
    ///
    /// # Panics
    ///
    /// Unless it is from 8 to 200.
    #[track_caller]
    pub fn resolution(mut self, cells: usize) -> Self {
        assert!(
            (8..=200).contains(&cells),
            "fernim: an orbital takes from 8 to 200 cells, got {cells}"
        );
        self.cells = cells;
        self
    }

    /// The wave at a place, in radii of Bohr. Its square is how likely it is to find the electron near
    /// there.
    pub fn value(&self, place: impl Into<fernim_core::item::Point>) -> f32 {
        let place = place.into().0;
        self.wave(place) as f32
    }

    fn wave(&self, p: Vec3) -> f64 {
        self.terms.iter().map(|t| t.value(p)).sum()
    }

    /// How likely it is to find the electron at each distance of its nucleus, in radii of Bohr, for
    /// `axes.plot(..)`. All of it is 1. In a mix, each one is around its own nucleus.
    ///
    /// ```
    /// use fernim_chemistry::Orbital;
    ///
    /// // that of hydrogen is most often at one radius of Bohr
    /// let one = Orbital("1s").radial();
    /// assert!(one(1.0) > one(0.9) && one(1.0) > one(1.1));
    /// ```
    pub fn radial(&self) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let terms = self.terms.clone();
        move |r| {
            let r = f64::from(r.max(0.0));
            // those with the same shape add up before the square
            let mut waves: Vec<(u32, i32, f64)> = Vec::new();
            for t in &terms {
                let own = t.much * t.radial(r);
                match waves.iter_mut().find(|w| (w.0, w.1) == (t.l, t.m)) {
                    Some(wave) => wave.2 += own,
                    None => waves.push((t.l, t.m, own)),
                }
            }
            (r * r * waves.iter().map(|w| w.2 * w.2).sum::<f64>()) as f32
        }
    }

    /// The corners of a box with almost all of it.
    fn space(&self) -> (Vec3, Vec3) {
        let corners = self.terms.iter().map(|t| {
            let reach = Vec3::splat(t.reach());
            (t.at - reach, t.at + reach)
        });
        corners.fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |a, b| {
            (a.0.min(b.0), a.1.max(b.1))
        })
    }

    /// The wave in the corners of cubes that fill a box, by rows, with how many there are.
    fn sampled(&self, low: Vec3, high: Vec3) -> (Vec<f32>, [usize; 3], f32) {
        let size = high - low;
        let side = size.max_element() / self.cells as f32;
        let count = [0, 1, 2].map(|k| (size[k] / side).ceil() as usize + 1);
        let mut out = Vec::with_capacity(count.iter().product());
        for k in 0..count[2] {
            for j in 0..count[1] {
                for i in 0..count[0] {
                    let p = low + Vec3::new(i as f32, j as f32, k as f32) * side;
                    out.push(self.wave(p) as f32);
                }
            }
        }
        (out, count, side)
    }

    /// What its surface takes up, in radii of Bohr, or nothing if there is none.
    fn extent(&self, waves: &[f32], least: f32, (low, high): (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
        let wave = |p| self.wave(p) as f32;
        let sides = level(&wave, waves, least, low, high, self.cells);
        let mut points = sides.iter().flat_map(|side| &side.0);
        let first = *points.next()?;
        Some(points.fold((first, first), |(from, to), p| (from.min(*p), to.max(*p))))
    }

    /// The middle of its nuclei, which is where the item has its origin.
    fn middle(&self) -> Vec3 {
        let mut places: Vec<Vec3> = Vec::new();
        for t in &self.terms {
            if !places.contains(&t.at) {
                places.push(t.at);
            }
        }
        places.iter().sum::<Vec3>() / places.len() as f32
    }

    /// The least wave that is inside, so that there is as much as it says.
    fn least(&self, waves: &[f32]) -> f32 {
        let mut all: Vec<f32> = waves.iter().map(|w| w.abs()).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        let whole: f64 = all.iter().map(|w| f64::from(w * w)).sum();
        let mut inside = 0.0;
        for w in &all {
            inside += f64::from(w * w);
            if inside >= self.part * whole {
                return *w;
            }
        }
        0.0
    }

    /// How many units a radius of Bohr is, if what is drawn is as wide as this.
    fn scale(&self, wide: f32) -> f32 {
        self.unit.unwrap_or(3.5 / wide.max(1e-6))
    }

    /// Some places where the electron could be found, as dots, from a source of numbers at random.
    ///
    /// Each one has the color of the wave there. They are where the surface is, and as large as it.
    ///
    /// ```
    /// use fernim_chemistry::Orbital;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let cloud = Orbital("3p_z").cloud(5000, &mut Random(1)).on(&mut sc);
    /// assert_eq!(sc.get(cloud).points.len(), 5000);
    /// ```
    pub fn cloud(&self, dots: usize, random: &mut Random) -> VItem {
        let (low, high) = self.space();
        let (waves, count, side) = self.sampled(low, high);
        // up to each cube, how much there is
        let mut sum = 0.0;
        let sums: Vec<f64> = waves
            .iter()
            .map(|w| {
                sum += f64::from(w * w);
                sum
            })
            .collect();
        let part = |random: &mut Random| (random.bits() >> 11) as f64 / (1_u64 << 53) as f64;
        let mut points = Vec::with_capacity(dots);
        let mut colors = Vec::with_capacity(dots);
        while points.len() < dots {
            let at = part(random) * sum;
            let i = sums.partition_point(|s| *s <= at).min(sums.len() - 1);
            let [x, y, z] = [
                i % count[0],
                i / count[0] % count[1],
                i / count[0] / count[1],
            ];
            let jitter = Vec3::from([0; 3].map(|_| part(random) as f32 - 0.5));
            let p = low + (Vec3::new(x as f32, y as f32, z as f32) + jitter) * side;
            let wave = self.wave(p);
            points.push(p);
            colors.push(self.colors[usize::from(wave < 0.0)]);
        }
        // that of the surface, so that both are as large
        let scale = self.unit.unwrap_or_else(|| {
            let extent = self.extent(&waves, self.least(&waves), (low, high));
            self.scale(extent.map_or(0.0, |(from, to)| (to - from).max_element()))
        });
        let middle = self.middle();
        let dots = Dots::new(points.into_iter().map(|p| (p - middle) * scale)).radius(2.0);
        dots.fill(Paint::per_point(colors), self.opacity).build()
    }

    /// Its surface: a group with where the wave is positive and where it is negative.
    pub fn build(self) -> VItem {
        let (low, high) = self.space();
        let (waves, _, _) = self.sampled(low, high);
        let least = self.least(&waves);
        // again, with all the cells around the surface
        let Some((from, to)) = self.extent(&waves, least, (low, high)) else {
            return VItem::group(vec![VItem::empty(); 2]);
        };
        let room = (to - from).max_element() * 1.5 / self.cells as f32;
        let (near, far) = (from - room, to + room);
        let (waves, _, _) = self.sampled(near, far);
        let sides = level(
            &|p| self.wave(p) as f32,
            &waves,
            least,
            near,
            far,
            self.cells,
        );
        let scale = self.scale((to - from).max_element());
        let middle = self.middle();
        let mesh = |((points, triangles), color): ((Vec<Vec3>, Vec<[u32; 3]>), Color)| {
            if triangles.is_empty() {
                return VItem::empty();
            }
            let topology = MeshTopology::new(points.len(), triangles);
            let topology =
                topology.unwrap_or_else(|_| unreachable!("the corners are of its points"));
            let points = points.into_iter().map(|p| (p - middle) * scale).collect();
            let mut v = VItem::mesh(points, topology);
            v.fill(color, self.opacity).shine(0.3);
            v
        };
        VItem::group(sides.into_iter().zip(self.colors).map(mesh).collect())
    }
}

/// How much two orbitals have in common: 1 if they are the same, and 0 if they are different ones of
/// the same nucleus.
fn common(a: &Term, b: &Term) -> f64 {
    if a.at == b.at && a.charge == b.charge {
        let same = (a.n, a.l, a.m) == (b.n, b.l, b.m);
        return f64::from(u8::from(same));
    }
    // a sum over a box with both
    let reach = a.reach().max(b.reach());
    let (low, high) = (
        a.at.min(b.at) - Vec3::splat(reach),
        a.at.max(b.at) + Vec3::splat(reach),
    );
    let one = |t: &Term, p| Term { much: 1.0, ..*t }.value(p);
    const SIDE: usize = 60;
    let step = (high - low) / SIDE as f32;
    let mut sum = 0.0;
    for k in 0..SIDE {
        for j in 0..SIDE {
            for i in 0..SIDE {
                let p = low + step * (Vec3::new(i as f32, j as f32, k as f32) + 0.5);
                sum += one(a, p) * one(b, p);
            }
        }
    }
    sum * f64::from(step.x * step.y * step.z)
}

impl IntoItem for Orbital {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

impl From<Orbital> for VItem {
    fn from(orbital: Orbital) -> Self {
        orbital.build()
    }
}

/// [`Orbital::new`] without `::new`: the one with this name.
#[allow(non_snake_case)]
#[track_caller]
pub fn Orbital(name: &str) -> Orbital {
    Orbital::new(name)
}
