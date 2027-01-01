//! [`Union`], [`Intersection`], [`Difference`] and [`Exclusion`]: a shape made of two others.

use super::*;
use crate::item::{FillRule, IntoItem, Visual};
use kurbo::{Affine, BezPath, CubicBez, ParamCurve, ParamCurveNearest, PathEl, PathSeg, Shape};
use linesweeper::{BinaryOp, binary_op_with_eps};

/// The outline of two shapes put together, as [`Union`], [`Intersection`], [`Difference`] and
/// [`Exclusion`] make it. It is white and has no fill, whatever those two have.
///
/// The two shapes can be anything with an outline: figures, text, groups, or another one of
/// these. What counts is the region that each one fills, or would fill if it had a fill, so a
/// group is all of its members together, and the ends of an open curve are joined. They are taken
/// as they are seen from the front, in `x` and `y`, and what has no outline, such as an image or
/// a solid, is left out.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let (left, right) = (Circle(1.5).shift(LEFT), Circle(1.5).shift(RIGHT));
/// let lens = Intersection(left.clone(), right.clone()).fill(YELLOW, 0.8);
/// sc.add(vgroup![left, right]);
/// sc.play(Create(lens));
/// ```
///
/// It is made once, from the shapes as they are then. In a [`Redraw`](struct@crate::scene::Redraw)
/// it follows them:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = Circle(1.5).shift(LEFT * 3.0).on(&mut sc);
/// let b = Square(2.0).on(&mut sc);
/// let common = Redraw(move |cx| {
///     Intersection(cx.get(a).clone(), cx.get(b).clone()).fill(YELLOW, 0.8)
/// });
/// let common = common.on(&mut sc);
/// assert!(sc.get(common).points.is_empty()); // they do not touch yet
/// sc.play(a.anim().move_to(ORIGIN));
/// assert!(!sc.get(common).points.is_empty());
/// ```
#[derive(Clone, Debug)]
pub struct Combined {
    /// The curves of each closed outline, 4 points per curve.
    pub(super) outlines: Vec<Vec<Vec3>>,
    pub(super) stroke: Stroke,
    pub(super) backdrop: Option<Stroke>,
    pub(super) fill: Fill,
}

impl Combined {
    #[track_caller]
    fn new<A, B>(a: A, b: B, op: BinaryOp) -> Self
    where
        A: IntoItem<Item: Visual>,
        B: IntoItem<Item: Visual>,
    {
        let (a, b) = (a.into_item(), b.into_item());
        let (a, b) = (a.root(), b.root());
        let points = || {
            [a, b]
                .into_iter()
                .flat_map(VItem::family)
                .flat_map(VItem::curves)
        };
        assert!(
            points().all(|p| p.is_finite()),
            "fernim: a shape with points that are not finite cannot be put together with another"
        );
        let size = points().fold(0.0, |s: f32, p| s.max(p.x.abs()).max(p.y.abs()));
        let z = points().next().map_or(0.0, |p| p.z);
        let near = Near(f64::from(size) * 2e-6 + 1e-9);
        let result = near.combine(
            &near.region(a),
            &near.region(b),
            linesweeper::FillRule::NonZero,
            op,
        );
        Self {
            outlines: near.outlines(&result, z),
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item, which has no points if there is nothing left.
    pub fn build(self) -> VItem {
        let mut v = styled(Vec::new(), self.stroke, self.fill, self.backdrop);
        for outline in self.outlines {
            if !v.points.is_empty() {
                v.subpath_starts.push(v.points.len());
            }
            v.points.extend(outline);
        }
        v
    }
}

/// `segment` as a cubic, unless it is a line.
fn curved(segment: PathSeg) -> PathSeg {
    match segment {
        PathSeg::Quad(_) => PathSeg::Cubic(segment.to_cubic()),
        _ => segment,
    }
}

/// `curve` from `from` to `to`, which can be before it.
fn part(curve: PathSeg, from: f64, to: f64) -> CubicBez {
    if from <= to {
        curve.subsegment(from..to).to_cubic()
    } else {
        let CubicBez { p0, p1, p2, p3 } = curve.subsegment(to..from).to_cubic();
        CubicBez::new(p3, p2, p1, p0)
    }
}

/// How far a piece can be from where it comes from, in times of [`Near`].
const NEAR_ENOUGH: f64 = 32.0;

/// Points this near are the same one: what is lost by keeping them in `f32`. Two edges that were
/// drawn in the same place would leave slivers between them otherwise.
#[derive(Clone, Copy)]
struct Near(f64);

impl Near {
    /// The regions of `a` and `b`, put together.
    ///
    /// They are swept from below upwards, which goes wrong now and then with what is level: a
    /// side that both share, or a curve that ends so. So they are turned first, by an angle that
    /// no drawing has, and by another one if a piece of the result is not on `a` nor on `b`.
    fn combine(
        self,
        a: &BezPath,
        b: &BezPath,
        rule: linesweeper::FillRule,
        op: BinaryOp,
    ) -> BezPath {
        let mut best: Option<(usize, BezPath)> = None;
        for angle in [0.374_19, 1.187_03, 2.316_57, 0.791_31, 2.763_89] {
            let turn = Affine::rotate(angle);
            let (a, b) = (turn * a.clone(), turn * b.clone());
            let result = binary_op_with_eps(&self.level(&a), &self.level(&b), rule, op, self.0);
            let contours = result.expect("closed paths with finite points");
            let sources: Vec<PathSeg> = a.segments().chain(b.segments()).collect();
            let (mut all, mut lost) = (BezPath::new(), 0);
            for contour in contours.contours() {
                let path = &contour.path;
                // a sliver
                if path.area().abs() > path.perimeter(self.0) * self.0 * 8.0 {
                    lost += self.restore(path, &sources, &mut all);
                }
            }
            if best.as_ref().is_none_or(|(least, _)| lost < *least) {
                best = Some((lost, turn.inverse() * all));
            }
            if lost == 0 {
                break;
            }
        }
        best.expect("there is some angle").1
    }

    /// `path` with the ends of its curves level if they are so but for the rounding. The curve
    /// would turn next to them, too near to be cut there.
    fn level(self, path: &BezPath) -> BezPath {
        let mut at = kurbo::Point::ZERO;
        let elements = path.elements().iter().map(|element| {
            let mut element = *element;
            if let PathEl::CurveTo(a, b, end) = &mut element {
                if (a.y - at.y).abs() <= self.0 {
                    a.y = at.y;
                }
                if (b.y - end.y).abs() <= self.0 {
                    b.y = end.y;
                }
            }
            at = element.end_point().unwrap_or(at);
            element
        });
        elements.collect()
    }

    /// Adds `path` to `all` with each curve as the part of one of `sources` that it comes from.
    ///
    /// The curves of the result are cut by their height, which says little about where they are
    /// if they end level: they could be a thousandth away.
    ///
    /// Returns how many pieces are not on any of `sources`.
    fn restore(self, path: &BezPath, sources: &[PathSeg], all: &mut BezPath) -> usize {
        let mut lost = 0;
        // the source of the last curve, and which part of it
        let mut last: Option<(usize, f64, f64)> = None;
        for segment in path.segments() {
            if last.is_none() {
                all.move_to(segment.start());
            }
            let PathSeg::Cubic(curve) = curved(segment) else {
                if !self.is_on(segment, sources) {
                    lost += 1;
                }
                all.line_to(segment.end());
                last = Some((usize::MAX, 0.0, 0.0));
                continue;
            };
            let before = last.map(|l| l.0);
            let Some((source, from, to)) = self.source(&curve, sources, before) else {
                lost += 1;
                all.curve_to(curve.p1, curve.p2, curve.p3);
                last = Some((usize::MAX, 0.0, 0.0));
                continue;
            };
            let mut start = curve.p0;
            let mut from = from;
            if let Some((s, first, end)) = last {
                let onwards = (end - first).signum() == (to - from).signum();
                if s == source && onwards && (end - from).abs() < 1e-3 {
                    // it goes on from the last one, which it takes the place of
                    let mut elements = std::mem::take(all).into_elements();
                    elements.pop();
                    *all = BezPath::from_vec(elements);
                    start = all
                        .elements()
                        .last()
                        .and_then(PathEl::end_point)
                        .unwrap_or(start);
                    from = first;
                }
            }
            let part = part(sources[source], from, to);
            all.curve_to(
                part.p1 + (start - part.p0),
                part.p2 + (curve.p3 - part.p3),
                curve.p3,
            );
            last = Some((source, from, to));
        }
        all.close_path();
        lost
    }

    /// Whether a straight piece is on one of `sources`.
    fn is_on(self, piece: PathSeg, sources: &[PathSeg]) -> bool {
        let places = [0.0, 0.5, 1.0].map(|t| piece.eval(t));
        let near = self.0 * NEAR_ENOUGH;
        let box_of = piece.bounding_box();
        sources.iter().any(|source| {
            let around = source.bounding_box().inflate(near, near);
            around.overlaps(box_of)
                && places.iter().all(|p| {
                    let on = source.nearest(*p, self.0 * 0.1);
                    on.distance_sq <= near * near
                })
        })
    }

    /// Which of `sources` has `curve`, and from where to where. `first` is tried before the rest.
    fn source(
        self,
        curve: &CubicBez,
        sources: &[PathSeg],
        first: Option<usize>,
    ) -> Option<(usize, f64, f64)> {
        let box_of = curve.bounding_box();
        let size = box_of.width().max(box_of.height());
        // how far an end can be, and the middle
        let near = self.0 * NEAR_ENOUGH;
        let about = near + (self.0 * size).sqrt() * 4.0;
        let first = first.filter(|i| *i < sources.len());
        let mut best = None;
        for i in first.into_iter().chain(0..sources.len()) {
            let source = sources[i];
            if !source.bounding_box().inflate(about, about).overlaps(box_of) {
                continue;
            }
            let at = |p: kurbo::Point| {
                let on = source.nearest(p, self.0 * 0.1);
                (on.distance_sq <= near * near).then_some(on.t)
            };
            let (Some(from), Some(to)) = (at(curve.p0), at(curve.p3)) else {
                continue;
            };
            let part = part(source, from, to);
            let far = [0.25, 0.5, 0.75].map(|t| part.eval(t).distance(curve.eval(t)));
            let far = far.into_iter().fold(0.0, f64::max);
            if far <= about && best.is_none_or(|(_, least)| far < least) {
                best = Some(((i, from, to), far));
            }
            // two in the same place are as good as each other
            if best.is_some() && Some(i) == first && far <= near {
                break;
            }
        }
        best.map(|(source, _)| source)
    }

    /// What `root` and its children fill, where the outlines go around it once.
    fn region(self, root: &VItem) -> BezPath {
        let family = root.family().into_iter();
        let family: Vec<_> = family.filter(|v| !v.curves().is_empty()).collect();
        if let [one] = &*family
            && one.fill.rule == FillRule::NonZero
        {
            return self.path(one);
        }
        let mut all = BezPath::new();
        for v in family {
            let rule = match v.fill.rule {
                FillRule::NonZero => linesweeper::FillRule::NonZero,
                FillRule::EvenOdd => linesweeper::FillRule::EvenOdd,
            };
            // Each on its own first: two that go in opposite directions would cancel out.
            let nothing = BezPath::new();
            all.extend(self.combine(&self.path(v), &nothing, rule, BinaryOp::Union));
        }
        all
    }

    /// The outlines of `v`, closed.
    fn path(self, v: &VItem) -> BezPath {
        let to = |p: Vec3| kurbo::Point::new(p.x.into(), p.y.into());
        let mut path = BezPath::new();
        for range in v.subpath_ranges() {
            let points = &v.points[range];
            let Some(&first) = points.first() else {
                continue;
            };
            let first = to(first);
            path.move_to(first);
            let mut at = first;
            for c in points.chunks_exact(4) {
                let [a, b, mut end] = [to(c[1]), to(c[2]), to(c[3])];
                if end.distance(first) <= self.0 {
                    end = first;
                }
                if self.is_straight([at, a, b, end]) {
                    if end != at {
                        path.line_to(end);
                    }
                } else {
                    path.curve_to(a, b, end);
                }
                at = end;
            }
            if at != first {
                path.line_to(first);
            }
            path.close_path();
        }
        path
    }

    fn is_straight(self, [from, a, b, to]: [kurbo::Point; 4]) -> bool {
        let way = to - from;
        let length = way.hypot();
        if length <= self.0 {
            return a.distance(from) <= self.0 && b.distance(from) <= self.0;
        }
        [a, b].into_iter().all(|p| {
            let (along, across) = (way.dot(p - from) / length, way.cross(p - from) / length);
            across.abs() <= self.0 && (-self.0..=length + self.0).contains(&along)
        })
    }

    /// The curves of each outline of `path`, without the pieces that are too short to be seen.
    fn outlines(self, path: &BezPath, z: f32) -> Vec<Vec<Vec3>> {
        let to = |p: kurbo::Point| Vec3::new(p.x as f32, p.y as f32, z);
        let mut all = Vec::new();
        let mut curves: Vec<[kurbo::Point; 4]> = Vec::new();
        let (mut at, mut first) = (kurbo::Point::ZERO, kurbo::Point::ZERO);
        let straight =
            |a: kurbo::Point, b: kurbo::Point| [a, a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b];
        for element in path.elements().iter().chain([&PathEl::MoveTo(first)]) {
            let curve = match *element {
                PathEl::LineTo(p) => straight(at, p),
                PathEl::QuadTo(a, p) => [at, at.lerp(a, 2.0 / 3.0), p.lerp(a, 2.0 / 3.0), p],
                PathEl::CurveTo(a, b, p) => [at, a, b, p],
                PathEl::ClosePath => straight(at, first),
                PathEl::MoveTo(p) => {
                    let outline = self.simpler(std::mem::take(&mut curves));
                    if !outline.is_empty() {
                        all.push(outline.into_iter().flatten().map(to).collect());
                    }
                    (at, first) = (p, p);
                    continue;
                }
            };
            at = curve[3];
            curves.push(curve);
        }
        all
    }

    /// The closed outline of `curves` with each side in one piece.
    fn simpler(self, curves: Vec<[kurbo::Point; 4]>) -> Vec<[kurbo::Point; 4]> {
        let short = |c: &[kurbo::Point; 4]| self.0 * 8.0 > c[0].distance(c[3]) && self.is_flat(c);
        let mut out: Vec<[kurbo::Point; 4]> = Vec::new();
        for mut curve in curves {
            if short(&curve) {
                continue;
            }
            // where the piece before it ended, if there was a short one in between
            if let Some(last) = out.last() {
                curve[0] = last[3];
            }
            match out.last_mut() {
                Some(last) if self.go_on(last, &curve) => *last = self.line(last[0], curve[3]),
                _ => out.push(curve),
            }
        }
        // the outline may have started in the middle of a side
        if out.len() > 2 && self.go_on(&out[out.len() - 1], &out[0]) {
            let last = out.pop().expect("there are more than two");
            out[0] = self.line(last[0], out[0][3]);
        }
        if let (Some(start), Some(last)) = (out.first().map(|c| c[0]), out.last_mut()) {
            last[3] = start;
        }
        // what is left of an outline with no inside
        if out.iter().all(|c| self.is_flat(c)) && out.len() < 3 {
            out.clear();
        }
        out
    }

    fn line(self, a: kurbo::Point, b: kurbo::Point) -> [kurbo::Point; 4] {
        [a, a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b]
    }

    fn is_flat(self, c: &[kurbo::Point; 4]) -> bool {
        let near = Self(self.0 * 8.0);
        near.is_straight(*c)
    }

    /// Whether `b` is straight and goes on in the direction of `a`, which is straight too.
    fn go_on(self, a: &[kurbo::Point; 4], b: &[kurbo::Point; 4]) -> bool {
        let forward = (a[3] - a[0]).dot(b[3] - b[0]) > 0.0;
        let whole = [a[0], a[3], b[0], b[3]];
        forward && self.is_straight(*a) && self.is_straight(*b) && self.is_straight(whole)
    }
}

into_vitem!(Combined);

macro_rules! combine {
    ($($(#[$doc:meta])* $name:ident;)*) => {$(
        $(#[$doc])*
        #[allow(non_snake_case)]
        #[must_use = "it does nothing until it is played or added to a scene"]
        #[track_caller]
        pub fn $name<A, B>(a: A, b: B) -> Combined
        where
            A: IntoItem<Item: Visual>,
            B: IntoItem<Item: Visual>,
        {
            Combined::new(a, b, BinaryOp::$name)
        }
    )*};
}

combine! {
    /// What is in `a`, in `b` or in both, with one outline. See [`Combined`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let wide = Rectangle(4.0, 1.0);
    /// let cross = Union(wide.clone(), wide.rotate(PI / 2.0)).build();
    /// assert_eq!(cross.points.len(), 12 * 4); // a corner for each side
    /// // more than two, one after another
    /// let three = Union(Union(Circle(1.0), Circle(1.0).shift(RIGHT)), Circle(1.0).shift(UP));
    /// assert!((three.build().width() - 3.0).abs() < 1e-3);
    /// ```
    Union;
    /// What `a` and `b` have in common. See [`Combined`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let corner = Intersection(Square(2.0), Square(2.0).shift(UR)).build();
    /// assert!((corner.width() - 1.0).abs() < 1e-4);
    /// ```
    Intersection;
    /// What is in `a` and not in `b`. See [`Combined`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let frame = Difference(Square(4.0), Circle(1.0)).fill(BLUE, 1.0).build();
    /// assert_eq!(frame.subpath_ranges().len(), 2); // it has a hole
    /// ```
    Difference;
}

/// What is in `a` or in `b`, but not in both. See [`Combined`].
///
/// ```
/// use fernim_core::prelude::*;
///
/// let two = Exclusion(Circle(1.0), Circle(1.0).shift(RIGHT)).fill(BLUE, 1.0).build();
/// assert!((two.width() - 3.0).abs() < 1e-3);
/// ```
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
#[track_caller]
pub fn Exclusion<A, B>(a: A, b: B) -> Combined
where
    A: IntoItem<Item: Visual>,
    B: IntoItem<Item: Visual>,
{
    Combined::new(a, b, BinaryOp::Xor)
}
