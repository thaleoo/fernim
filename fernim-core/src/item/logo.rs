//! The logo of fernim, for the videos made with it: [`struct@FernimLogo`] and
//! [`struct@FernimBanner`].

use super::{Fill, Interpolate, IntoItem, Item, Paint, RenderList, Stroke, VItem, Visual};
use crate::anim::{AnimBuilder, draw_family, step};
use crate::math::bezier::{arc_bezier_points, line_bezier, subdivide_bezier};
use crate::math::color::Color;
use crate::math::consts::TRANSPARENT;
use crate::scene::FrameRect;
use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::OnceLock;

// Its measures are those of `assets/logo-light.svg`, with `y` down, and this turns them into
// units of the scene: the f is some 2 of them high.
const UNIT: f32 = 1.0 / 80.0;

/// The size of the letters of the name, where their baseline is, and how wide their pen is.
const EM: f32 = 80.0;
const BASELINE: f32 = 160.0;
const PEN: f32 = 0.19;

/// The children of the root of a [`BannerItem`].
const NAME: usize = 0;
const SIGN: usize = 1;

/// What the sign takes of [`AnimBuilder::expand`] to go to its place, when the first letter of the
/// name and the last one start, and what each one takes.
const ASIDE: f32 = 0.6;
const LETTERS: (f32, f32) = (0.2, 0.7);
const LETTER: f32 = 0.3;

// ---- Strokes of a pen ----

/// A part of a [`Drawing`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    /// The outline of a stroke that goes through so many curves: those of its left side, the 2 of
    /// its end, those of its right side backwards, and the 2 of its start.
    Pen(usize),
    /// A circle of 4 curves.
    Dot,
}

impl Piece {
    /// How many points it has.
    fn len(self) -> usize {
        match self {
            Self::Pen(n) => 4 * (2 * n + 4),
            Self::Dot => 16,
        }
    }
}

/// Outlines that can be drawn up to any point as if by a pen, wherever they were taken.
#[derive(Clone, Debug, Default)]
struct Drawing {
    points: Vec<Vec3>,
    pieces: Vec<Piece>,
}

/// What a pen has drawn up to a point.
struct Drawn {
    points: Vec<Vec3>,
    starts: Vec<usize>,
    /// The middle of the end of the first stroke, if it has started.
    tip: Option<Vec3>,
}

/// Half a turn around the middle of `from` and `to`, through the side of `way`.
fn cap(from: Vec3, to: Vec3, way: Vec3) -> [Vec3; 8] {
    // the handles of a quarter of a circle
    const K: f32 = 0.552_284_8;
    let center = (from + to) / 2.0;
    let side = from - center;
    let out = way.normalize_or_zero() * side.length();
    let top = center + out;
    [
        from,
        from + out * K,
        top + side * K,
        top,
        top,
        top - side * K,
        to + out * K,
        to,
    ]
}

/// The curve `i` of `points`.
fn curve(points: &[Vec3], i: usize) -> [Vec3; 4] {
    [0, 1, 2, 3].map(|k| points[4 * i + k])
}

/// Where a curve goes at `t`.
fn way(c: &[Vec3; 4], t: f32) -> Vec3 {
    let (a, b) = subdivide_bezier(c, t);
    if t > 0.5 { a[3] - a[2] } else { b[1] - b[0] }
}

impl Drawing {
    /// Adds a stroke through `curves`, that starts `widths.0` wide and ends `widths.1` wide.
    fn pen(mut self, curves: &[Vec3], widths: (f32, f32)) -> Self {
        let n = curves.len() / 4;
        let width = |i: usize| widths.0 + (widths.1 - widths.0) * i as f32 / n as f32;
        let side = |sign: f32| {
            let mut out = Vec::with_capacity(4 * n);
            for i in 0..n {
                let c = curve(curves, i);
                let beside = |at: Vec3, way: Vec3, width: f32| {
                    let way = way.normalize_or_zero();
                    at + Vec3::new(-way.y, way.x, 0.0) * (sign * width / 2.0)
                };
                let (first, last) = (c[1] - c[0], c[3] - c[2]);
                let from = beside(c[0], first, width(i));
                let to = beside(c[3], last, width(i + 1));
                // longer outside of a bend, and shorter inside
                let k = from.distance(to) / c[0].distance(c[3]);
                out.extend([from, from + first * k, to - last * k, to]);
            }
            out
        };
        let (left, mut right) = (side(1.0), side(-1.0));
        right.reverse();
        let (start, end) = (curve(curves, 0), curve(curves, n - 1));
        self.points.extend(&left);
        let end_cap = cap(left[4 * n - 1], right[0], way(&end, 1.0));
        self.points.extend(end_cap);
        self.points.extend(&right);
        let start_cap = cap(right[4 * n - 1], left[0], -way(&start, 0.0));
        self.points.extend(start_cap);
        self.pieces.push(Piece::Pen(n));
        self
    }

    fn dot(mut self, center: Vec3, radius: f32) -> Self {
        let circle = arc_bezier_points(radius, 0.0, -2.0 * PI, 4);
        self.points.extend(circle.iter().map(|p| center + *p));
        self.pieces.push(Piece::Dot);
        self
    }

    /// Where each piece starts in the points.
    fn starts(&self) -> Vec<usize> {
        let before = |at: &mut usize, piece: &Piece| {
            let start = *at;
            *at += piece.len();
            Some(start)
        };
        self.pieces.iter().scan(0, before).collect()
    }

    fn map(&self, f: impl Fn(Vec3) -> Vec3) -> Self {
        Self {
            points: self.points.iter().map(|p| f(*p)).collect(),
            pieces: self.pieces.clone(),
        }
    }

    /// The same pieces with these points, unless they are not theirs any more.
    fn at(&self, points: &[Vec3]) -> Option<Self> {
        (points.len() == self.points.len()).then(|| Self {
            points: points.to_vec(),
            pieces: self.pieces.clone(),
        })
    }

    /// What is drawn when the pen has gone through `part` of the way, one piece after another.
    fn upto(&self, part: f32) -> Drawn {
        let mut out = Drawn {
            points: Vec::new(),
            starts: Vec::new(),
            tip: None,
        };
        let starts = self.starts();
        let pieces = || self.pieces.iter().zip(&starts);
        let of = |piece: &Piece, start: usize| &self.points[start..start + piece.len()];
        let all: f32 = pieces().map(|(p, s)| length(*p, of(p, *s))).sum();
        let mut left = part.clamp(0.0, 1.0) * all;
        for (piece, start) in pieces() {
            let points = of(piece, *start);
            let length = length(*piece, points);
            let own = left.min(length);
            if own <= 0.0 {
                break;
            }
            left -= own;
            out.starts.push(out.points.len());
            match *piece {
                Piece::Pen(n) => {
                    let tip = stroke_upto(points, n, own, &mut out.points);
                    out.tip.get_or_insert(tip);
                }
                Piece::Dot => {
                    let center = (points[0] + points[8]) / 2.0;
                    let k = own / length;
                    out.points
                        .extend(points.iter().map(|p| center + (*p - center) * k));
                }
            }
        }
        if part >= 1.0 {
            // as it was, whatever the sums are
            out.points.clone_from(&self.points);
            out.starts.clone_from(&starts);
        } else if out.starts.is_empty() {
            out.starts.push(0);
        }
        out
    }

    /// As an item of this color.
    fn item(&self, paint: impl Into<Paint>) -> VItem {
        let mut v = VItem::empty();
        v.points = self.points.clone();
        v.subpath_starts = self.starts();
        v.stroke = Stroke::new(TRANSPARENT, 0.0);
        v.fill = Fill::new(paint.into(), 1.0);
        v
    }
}

/// How long the curve `i` of a stroke through `n` of them is, more or less.
fn step_length(points: &[Vec3], n: usize, i: usize) -> f32 {
    let (left, right) = (curve(points, i), curve(points, 2 * n + 1 - i));
    ((left[0] + right[3]) / 2.0).distance((left[3] + right[0]) / 2.0)
}

/// How long the way of the pen is.
fn length(piece: Piece, points: &[Vec3]) -> f32 {
    match piece {
        Piece::Pen(n) => (0..n).map(|i| step_length(points, n, i)).sum(),
        Piece::Dot => points[0].distance(points[8]),
    }
}

/// Adds to `out` the first `length` of a stroke through `n` curves, and tells where it ends.
fn stroke_upto(points: &[Vec3], n: usize, length: f32, out: &mut Vec<Vec3>) -> Vec3 {
    let (mut i, mut left) = (0, length);
    while i + 1 < n && left > step_length(points, n, i) {
        left -= step_length(points, n, i);
        i += 1;
    }
    let t = (left / step_length(points, n, i).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    let back = 2 * n + 1 - i;
    let (there, here) = (curve(points, i), curve(points, back));
    let (drawn, _) = subdivide_bezier(&there, t);
    let (_, returned) = subdivide_bezier(&here, 1.0 - t);
    out.extend(&points[..4 * i]);
    out.extend(drawn);
    out.extend(cap(drawn[3], returned[0], way(&there, t)));
    out.extend(returned);
    out.extend(&points[4 * (back + 1)..]);
    (drawn[3] + returned[0]) / 2.0
}

// ---- The shapes ----

/// Curves from `from` to each of `to`, all of them straight.
fn lines(from: (f32, f32), to: &[(f32, f32)]) -> Vec<Vec3> {
    let point = |(x, y): (f32, f32)| Vec3::new(x, y, 0.0);
    let ends = to.iter().map(|p| point(*p));
    let starts = std::iter::once(point(from)).chain(ends.clone());
    starts
        .zip(ends)
        .flat_map(|(a, b)| line_bezier(a, b))
        .collect()
}

/// An arc around `center`, in curves of an eighth of a turn or less.
fn arc(center: (f32, f32), radius: f32, from: f32, angle: f32) -> Vec<Vec3> {
    let n = (angle.abs() / (PI / 4.0)).ceil() as usize;
    let at = Vec3::new(center.0, center.1, 0.0);
    let points = arc_bezier_points(radius, from, angle, n);
    points.into_iter().map(|p| at + p).collect()
}

/// What there is in the files of the logo, around its center, in units of the scene.
struct Shapes {
    /// The f without its dot.
    sign: Drawing,
    dot: Drawing,
    /// Each letter of the name.
    name: [Drawing; 6],
    /// How far from its place in a [`FernimBanner`](struct@FernimBanner) the sign is when it is
    /// alone.
    aside: Vec3,
}

fn shapes() -> &'static Shapes {
    static SHAPES: OnceLock<Shapes> = OnceLock::new();
    SHAPES.get_or_init(|| {
        // the sign is in a box of 100
        let place = |x: f32, y: f32| Vec3::new(1.96 * x + 20.0, 1.96 * y + 18.08, 0.0);
        let hook = [
            [(14.0, 80.0), (16.0, 94.0), (34.0, 96.0), (40.0, 80.0)],
            [(40.0, 80.0), (45.0, 64.0), (50.0, 44.0), (55.0, 28.0)],
            [(55.0, 28.0), (60.0, 12.0), (78.0, 8.0), (84.0, 20.0)],
        ];
        let mut way = Vec::new();
        for part in hook {
            const N: usize = 8;
            let mut rest = part.map(|(x, y)| place(x, y));
            for left in (1..=N).rev() {
                let (first, after) = subdivide_bezier(&rest, 1.0 / left as f32);
                way.extend(first);
                rest = after;
            }
        }
        let bar = line_bezier(place(30.0, 46.0), place(70.0, 46.0));
        let sign = Drawing::default();
        let sign = sign.pen(&way, (8.82, 19.6)).pen(&bar, (19.6, 19.6));
        let dot = Drawing::default().dot(place(84.0, 20.0), 15.68);

        // the letters have `y` up, from the baseline
        let pen = |d: Drawing, way: Vec<Vec3>| d.pen(&way, (PEN, PEN));
        let stem = || pen(Drawing::default(), lines((0.0, 0.0), &[(0.0, 1.0)]));
        let arch = |center: f32, r: f32| {
            let mut way = arc((center, 1.0 - r), r, PI, -PI);
            way.extend(lines((center + r, 1.0 - r), &[(center + r, 0.0)]));
            way
        };
        let f = {
            let mut way = lines((0.3, 0.0), &[(0.3, 1.12)]);
            way.extend(arc((0.62, 1.12), 0.32, PI, -FRAC_PI_2));
            way.extend(lines((0.62, 1.44), &[(0.78, 1.44)]));
            let bar = lines((0.0, 1.0), &[(0.64, 1.0)]);
            pen(pen(Drawing::default(), way), bar)
        };
        let e = {
            let bar = lines((0.02, 0.5), &[(0.98, 0.5)]);
            let round = arc((0.5, 0.5), 0.48, 0.0, 1.75 * PI);
            pen(pen(Drawing::default(), bar), round)
        };
        let r = {
            let mut way = arc((0.48, 0.52), 0.48, PI, -FRAC_PI_2);
            way.extend(lines((0.48, 1.0), &[(0.66, 1.0)]));
            pen(stem(), way)
        };
        let n = pen(stem(), arch(0.48, 0.48));
        let i = stem().dot(Vec3::new(0.0, 1.42, 0.0), 0.11775);
        let m = pen(pen(stem(), arch(0.39, 0.39)), arch(1.17, 0.39));
        let name = [f, e, r, n, i, m];
        let places = [246.0, 330.0, 431.6, 506.0, 610.0, 637.2];

        // around the center of everything, and with `y` up
        let letter =
            |(d, x): (Drawing, f32)| d.map(|p| Vec3::new(x + EM * p.x, BASELINE - EM * p.y, 0.0));
        let mut letters = name.into_iter().zip(places).map(letter);
        let name: [Drawing; 6] = std::array::from_fn(|_| letters.next().expect("six letters"));
        let center = |all: &[&Drawing]| {
            let (lo, hi) = all
                .iter()
                .flat_map(|d| &d.points)
                .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(*p), hi.max(*p))
                });
            (lo + hi) / 2.0
        };
        let alone = center(&[&sign, &dot]);
        let mut all = vec![&sign, &dot];
        all.extend(&name);
        let whole = center(&all);
        let scaled = |d: &Drawing, from: Vec3| d.map(|p| (p - from) * Vec3::new(UNIT, -UNIT, UNIT));
        Shapes {
            sign: scaled(&sign, alone),
            dot: scaled(&dot, alone),
            name: name.each_ref().map(|d| scaled(d, whole)),
            aside: (alone - whole) * Vec3::new(UNIT, -UNIT, UNIT),
        }
    })
}

fn hex(color: &str) -> Color {
    Color::from_hex(color).expect("a color")
}

/// The f and its dot, around the origin.
fn sign(light: bool) -> VItem {
    let Shapes { sign, dot, .. } = shapes();
    let (ink, tip) = if light {
        (hex("#B8481D"), hex("#1D8571"))
    } else {
        (hex("#E0743A"), hex("#4FB8A3"))
    };
    // the pen starts without much ink
    let clear = |alpha: f32| Color(ink.0, ink.1, ink.2, alpha);
    let from = sign
        .points
        .iter()
        .map(|p| p.x)
        .fold(f32::INFINITY, f32::min);
    let stops = [
        (0.0, 0.55),
        (0.18, 0.72),
        (0.35, 0.9),
        (0.6, 0.97),
        (1.0, 1.0),
    ];
    let ink = Paint::Linear {
        from: Vec3::new(from, 0.0, 0.0),
        to: Vec3::new(from + 24.0 * UNIT, 0.0, 0.0),
        stops: stops.map(|(at, alpha)| (at, clear(alpha))).into(),
    };
    VItem::group(vec![sign.item(ink), dot.item(tip)])
}

/// Leaves of the f what there is of it when `part` of it is drawn, with the dot at the tip of the
/// pen. It is `false`, and nothing is done, if it is not an f any more.
fn draw_sign(v: &mut VItem, part: f32) -> bool {
    let [sign, dot] = &mut v.children[..] else {
        return false;
    };
    let Some(whole) = shapes().sign.at(&sign.points) else {
        return false;
    };
    if part >= 1.0 {
        return true;
    }
    let drawn = whole.upto(part);
    let end = whole.upto(1.0).tip;
    sign.points = drawn.points;
    sign.subpath_starts = drawn.starts;
    if let (Some(tip), Some(end)) = (drawn.tip, end) {
        dot.shift(tip - end);
        // from as large as the start of the stroke
        dot.scale(0.3 + 0.7 * (part / 0.1).min(1.0));
    } else {
        dot.points.clear();
    }
    true
}

// ---- The logo ----

/// The logo of fernim: an f written by a pen, with a dot at its tip. It is some 2 units high.
///
/// It is an item like any other, made of figures without an outline, so it looks the same at any
/// size. [`Create`](struct@crate::anim::Create) writes it, and
/// [`Uncreate`](struct@crate::anim::Uncreate) goes back. Its colors are for a dark background,
/// unless it is told [otherwise](Self::light_background).
///
/// With the name at its side, it is a [`FernimBanner`](struct@FernimBanner).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let logo = FernimLogo().scale(2.0).on(&mut sc);
/// sc.play(Create(logo).duration(1.5));
/// sc.play(logo.anim().scale(0.3).to_edge(DR, 0.5));
/// assert!((sc.get(logo).root().height() - 1.26).abs() < 0.01);
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct FernimLogo {
    #[cfg_attr(feature = "files", serde(default))]
    light_background: bool,
}

impl FernimLogo {
    /// The logo, for a dark background.
    pub fn new() -> Self {
        Self::default()
    }

    /// With the colors for a light background.
    pub fn light_background(mut self) -> Self {
        self.light_background = true;
        self
    }

    fn drawing(&self) -> LogoItem {
        LogoItem {
            root: sign(self.light_background),
        }
    }
}

/// What a [`FernimLogo`](struct@FernimLogo) is in a scene.
#[derive(Clone, Debug)]
pub struct LogoItem {
    root: VItem,
}

impl Item for LogoItem {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    crate::anim::fields::saved_visual!();
}

impl Visual for LogoItem {
    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }

    fn draw_upto(&mut self, part: f32) {
        if !draw_sign(&mut self.root, part) {
            draw_family(&mut self.root, part);
        }
    }
}

impl Interpolate for LogoItem {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            root: self.root.interpolate(&other.root, t),
        }
    }
}

// ---- The banner ----

/// The logo of fernim with its name, which is not seen until the banner is
/// [expanded](AnimBuilder::expand).
///
/// Before that it is the same as a [`FernimLogo`](struct@FernimLogo). Then the f goes to the left
/// and the name is written at its right, all of it around where the f was: it is 9 units wide and 2
/// high. To have the name from the start, as in the last frame of a video, there is
/// [`expanded`](Self::expanded).
///
/// The name is made of curves, so it needs no font.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let banner = FernimBanner().on(&mut sc);
/// sc.play(Create(banner));
/// sc.play(banner.anim().expand().duration(1.5));
/// assert!(sc.get(banner).root().width() > 9.0);
/// sc.play(Uncreate(banner));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct FernimBanner {
    #[cfg_attr(feature = "files", serde(default))]
    light_background: bool,
    #[cfg_attr(feature = "files", serde(default))]
    expanded: bool,
}

impl FernimBanner {
    /// The banner before it is expanded, for a dark background.
    pub fn new() -> Self {
        Self::default()
    }

    /// With the colors for a light background.
    pub fn light_background(mut self) -> Self {
        self.light_background = true;
        self
    }

    /// With the name from the start.
    pub fn expanded(mut self) -> Self {
        self.expanded = true;
        self
    }

    fn drawing(&self) -> BannerItem {
        let light = self.light_background;
        let ink = hex(if light { "#2A1A14" } else { "#FBF3EC" });
        let name = shapes().name.iter().map(|letter| letter.item(ink));
        let mut root = VItem::group(vec![VItem::group(name.collect()), sign(light)]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
        if self.expanded {
            root.children[SIGN].shift(shapes().aside);
        } else {
            for letter in &mut root.children[NAME].children {
                leave(letter, Drawing::default().upto(0.0));
            }
        }
        BannerItem {
            root,
            made: self.clone(),
        }
    }
}

/// Changes the points of `v` for these ones.
fn leave(v: &mut VItem, drawn: Drawn) {
    v.points = drawn.points;
    v.subpath_starts = drawn.starts;
}

/// How much of the letter `i` is written when the whole name is at `part`.
fn letter_part(i: usize, part: f32) -> f32 {
    let (first, last) = LETTERS;
    let start = first + (last - first) * i as f32 / (shapes().name.len() - 1) as f32;
    ((part - start) / LETTER).clamp(0.0, 1.0)
}

/// What a [`FernimBanner`](struct@FernimBanner) is in a scene.
#[derive(Clone, Debug)]
pub struct BannerItem {
    root: VItem,
    /// What it was made with, and whether it is expanded now.
    made: FernimBanner,
}

impl BannerItem {
    /// Whether the name is seen.
    pub fn is_expanded(&self) -> bool {
        self.made.expanded
    }

    /// Leaves it `part` of the way from the f alone to all of it, wherever it was taken.
    fn expand(&mut self, part: f32) {
        let ([o, x, y, z], [name, sign]) = (&self.root.marks[..], &mut self.root.children[..])
        else {
            return;
        };
        let (o, x, y, z) = (*o, *x - *o, *y - *o, *z - *o);
        let place = |p: Vec3| x * p.x + y * p.y + z * p.z;
        let aside = (part / ASIDE).clamp(0.0, 1.0);
        let aside = aside * aside * (3.0 - 2.0 * aside);
        sign.shift(place(shapes().aside) * aside);
        for (i, (v, letter)) in name.children.iter_mut().zip(&shapes().name).enumerate() {
            let written = letter_part(i, part);
            leave(v, letter.map(|p| o + place(p)).upto(written));
        }
    }
}

impl Item for BannerItem {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    crate::anim::fields::saved_visual!();

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        _args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        match name {
            "expand" => Ok(b.expand()),
            _ => Err(crate::file::no_step(name)),
        }
    }
}

impl Visual for BannerItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        use crate::file::{describe_as, describe_changed, describe_made};
        let made = describe_made(&self.root).or_else(|_| describe_as(&self.made, &self.root));
        made.or_else(|_| describe_changed(&self.made, &self.root))
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }

    fn draw_upto(&mut self, part: f32) {
        let [name, sign] = &mut self.root.children[..] else {
            return draw_family(&mut self.root, part);
        };
        if !self.made.expanded {
            if !draw_sign(sign, part) {
                draw_family(sign, part);
            }
            return;
        }
        if !draw_sign(sign, (part / ASIDE).min(1.0)) {
            draw_family(sign, part);
        }
        for (i, (v, letter)) in name.children.iter_mut().zip(&shapes().name).enumerate() {
            let written = letter_part(i, part);
            match letter.at(&v.points) {
                Some(whole) => leave(v, whole.upto(written)),
                None => draw_family(v, written),
            }
        }
    }
}

impl Interpolate for BannerItem {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let near = if t < 1.0 { self } else { other };
        Self {
            root: self.root.interpolate(&other.root, t),
            made: near.made.clone(),
        }
    }
}

impl AnimBuilder<BannerItem> {
    /// Takes the f of a [`FernimBanner`](struct@FernimBanner) to the left and writes the name at its
    /// right, wherever the banner is and whatever its size. One that is expanded already stays as it
    /// is.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let banner = sc.add(FernimBanner().scale(0.5));
    /// sc.play(banner.anim().expand().duration(1.5));
    /// assert!(sc.get(banner).is_expanded());
    /// ```
    pub fn expand(self) -> Self {
        step!(self, expand(), {
            self.op(|_, a, out: &mut BannerItem| {
                if out.made.expanded {
                    return;
                }
                out.expand(a);
                if a >= 1.0 {
                    out.made.expanded = true;
                    #[cfg(feature = "files")]
                    crate::file::forget(&mut out.root);
                }
            })
        })
    }
}

// ---- How they enter in a scene ----

macro_rules! made {
    ($($object:ident => $item:ident),*) => {$(
        impl From<$item> for VItem {
            fn from(item: $item) -> VItem {
                item.root
            }
        }

        impl From<$object> for VItem {
            fn from(object: $object) -> VItem {
                object.into_item().root
            }
        }

        impl IntoItem for $object {
            type Item = $item;
            fn into_item(self) -> $item {
                #[cfg(feature = "files")]
                {
                    crate::file::made(self)
                }
                #[cfg(not(feature = "files"))]
                {
                    self.drawing()
                }
            }
        }

        #[cfg(feature = "files")]
        impl crate::file::Object for $object {
            const NAME: &'static str = stringify!($object);
            type Item = $item;
            fn draw(&self) -> $item {
                self.drawing()
            }
        }

        #[doc = concat!("Short for [`", stringify!($object), "::new`].")]
        #[allow(non_snake_case)]
        pub fn $object() -> $object {
            $object::new()
        }
    )*};
}

made!(FernimLogo => LogoItem, FernimBanner => BannerItem);
