//! Stroke tessellation with antialiasing coordinates.
//!
//! The fragment shader takes coverage from `d`, the signed distance to the
//! centerline in pixels, interpolated linearly in the image across each triangle,
//! also in perspective.
//!
//! Across the body of the stroke that is exact with `d = ±reach` at every
//! vertex. lyon places each body vertex at a join on both offset lines of the
//! two segments it joins: on the convex side at `reach` along a segment's
//! normal, on the concave side at the miter point, `reach / cos(θ/2)` from the
//! path for a turn of θ. That includes the joins between the straight steps
//! that flatten a curve. A body triangle spans one segment, all its vertices
//! lie on that segment's two offset lines, and the signed perpendicular
//! distance to a line is linear, so interpolating `±reach` gives it exactly.
//! (`|pos - position_on_path|` would not: at a miter vertex it is too large
//! by `1 / cos(θ/2)`.)
//!
//! A sharp turn between segments that are shorter than the stroke is wide is the
//! exception. lyon folds it: the segments there have no vertex of their own on
//! the concave side, and take one from the convex side of the join. That one is
//! on the other side of the segment, and nearer than `reach`, so with the `d` of
//! its side the triangle would be faint or empty inside the stroke. There each
//! vertex gets its distance to the line of the segment, which is exact again.
//!
//! lyon's round caps and joins are another matter. They are built from rim
//! vertices only, with no vertex at the center, so any chord between two rim
//! vertices interpolates to `|d| = reach` (coverage 0) although it lies inside
//! the stroke, and a cap's two halves carry opposite sides, so the chord to
//! its tip interpolates through 0. Drawn that way, round joins come out
//! chamfered and caps come out as lopsided wedges.
//!
//! So every cap and join is re-triangulated as a fan from its center, which
//! gets `d = 0`. Along each spoke `d` then grows linearly with the distance
//! from the center: exact along the spokes, and off by at most the arc's
//! flattening error between them. A cap or join is a connected set of
//! triangles (they share vertex ids) whose vertices all have the same
//! `position_on_path`, its center; this does not depend on the order lyon
//! emits triangles in, and two joins at the same point never share vertices.
//! When lyon folds a join (a turn so sharp that the inner side overlaps), the
//! arc's closing chord passes beside the center; the fan then starts from the
//! point of the chord nearest the center, with `d` equal to that distance, so
//! it covers exactly lyon's region.
//!
//! The same goes for a bevel, which is a join of a single step: its edge is
//! `hw` from the center along the two spokes, so it is where it has to be. A
//! miter has nothing around a center: its tip is on the outer offset line of
//! both segments. A straight end is that of the body, and only MSAA smooths it.
//! A square one is a straight end after a segment `hw` long.

use crate::project::{Depths, Outline, Place};
use crate::shade::Shade;
use crate::tess::{Ends, Sink, Vertex, trace};
use fernim_core::item::{Cap, Join};
use lyon::geom::CubicBezierSegment;
use lyon::math::{Point, Vector};
use lyon::path::builder::Build;
use lyon::path::traits::PathBuilder;
use lyon::path::{self, Path};
use lyon::tessellation::{
    BuffersBuilder, LineCap, LineJoin, Side, StrokeBuilder, StrokeOptions, StrokeTessellator,
    StrokeVertex, StrokeVertexConstructor, VertexBuffers,
};

/// How far the tip of a miter may be from its corner, in half widths. A longer
/// one is cut to a bevel.
pub(crate) const MITER_LIMIT: f32 = 4.0;

/// A stroke vertex as lyon emits it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawStrokeVertex {
    /// Position in frame units.
    pub pos: Point,
    /// The point on the path this vertex was offset from.
    pub on_path: Point,
    /// Whether lyon put it on the positive side of the path.
    pub positive: bool,
    /// Where `on_path` is, counted in curves from the start of the item. Always
    /// `0` if neither the color nor the depth depend on it.
    pub s: f32,
    /// The same as a curve and the parameter in it. At the end of a subpath it is
    /// the end of its last curve, and not the start of the next one.
    pub place: Place,
}

/// What every vertex of one stroke shares.
pub(crate) struct StrokeStyle<'l> {
    /// The color.
    pub shade: Shade,
    /// How far each vertex is.
    pub depths: &'l Depths,
    /// Shape of the ends.
    pub cap: Cap,
    /// Shape of the corners.
    pub join: Join,
    /// Half the drawn width in px: the shader's `hw`.
    pub hw: f32,
    /// Half the tessellated width in px, `hw + 0.5`: the `|d|` of every
    /// vertex off the centerline.
    pub reach: f32,
    /// Frame units per px.
    pub px: f32,
}

impl StrokeStyle<'_> {
    /// A mesh vertex at `p` with distance `d` from the centerline, for the point
    /// of the path of `from`.
    fn vertex(&self, p: Point, d: f32, from: &RawStrokeVertex) -> Vertex {
        let spot = self.depths.spot(p, from.place);
        self.shade.vertex(p, spot, from.s, [d, self.hw])
    }
}

/// Strokes `outline`, which is `path`, `2 * reach` px wide and appends the
/// result to `out` (see [`build`]). Returns `false`, appending nothing, if lyon
/// fails.
pub(crate) fn tessellate(
    outline: &Outline,
    path: &Path,
    style: &StrokeStyle,
    out: &mut VertexBuffers<Vertex, u32>,
) -> bool {
    let round = style.cap == Cap::Round && style.join == Join::Round;
    // where the curves jump, lyon would take the first one after it as if it
    // started at the end of the one before
    let follow = style.depths.follow_path();
    let raw = if round && !style.shade.runs_along() && !(follow && outline.jumps()) {
        if follow {
            let mut placed = Placed(Path::builder_with_attributes(2), 0.0);
            trace(outline, false, &mut placed);
            raw_stroke(&placed.0.build(), style)
        } else {
            raw_stroke(path, style)
        }
    } else {
        raw_outline(outline, style)
    };
    match raw {
        Some(raw) => {
            build(&raw, style, out);
            true
        }
        None => false,
    }
}

/// lyon's options for `style`, with round joins and caps.
fn options(style: &StrokeStyle) -> StrokeOptions {
    // lyon rounds a round join's or cap's subdivisions to a power of two, so
    // its chords can sag twice the tolerance; at 0.125 px the antialiased
    // edge of a cap or join is off by at most 0.25 px
    StrokeOptions::default()
        .with_line_width(2.0 * style.reach * style.px)
        .with_tolerance(0.125 * style.px)
        .with_line_join(LineJoin::Round)
        .with_start_cap(LineCap::Round)
        .with_end_cap(LineCap::Round)
}

/// A lyon path, each point with two attributes: its `s` and that of the start of
/// its subpath, which is also the second field.
struct Placed(path::BuilderWithAttributes, f32);

impl Sink for Placed {
    fn begin(&mut self, at: Point, s: f32, _: Ends) {
        self.1 = s;
        self.0.begin(at, &[s, s]);
    }

    fn line_to(&mut self, to: Point, s: f32) {
        self.0.line_to(to, &[s, self.1]);
    }

    fn curve_to(&mut self, ctrl1: Point, ctrl2: Point, to: Point, [_, s]: [f32; 2]) {
        self.0.cubic_bezier_to(ctrl1, ctrl2, to, &[s, self.1]);
    }

    fn end(&mut self, closed: bool) {
        self.0.end(closed);
    }
}

/// lyon's stroke of `path`, `2 * reach` px wide, with round joins and caps, or
/// `None` if lyon fails. The vertices have a place if the path is [`Placed`].
fn raw_stroke(path: &Path, style: &StrokeStyle) -> Option<VertexBuffers<RawStrokeVertex, u32>> {
    let mut raw = VertexBuffers::new();
    let mut buffers = BuffersBuilder::new(&mut raw, WithPlace::default());
    StrokeTessellator::new()
        .tessellate_path(path, &options(style), &mut buffers)
        .ok()?;
    Some(raw)
}

/// lyon's stroke of `outline` with the cap and join of `style`, and with `s` in
/// its vertices, or `None` if lyon fails.
fn raw_outline(
    outline: &Outline,
    style: &StrokeStyle,
) -> Option<VertexBuffers<RawStrokeVertex, u32>> {
    let cap = match style.cap {
        Cap::Butt | Cap::Square => LineCap::Butt,
        _ => LineCap::Round,
    };
    let options = options(style)
        .with_start_cap(cap)
        .with_end_cap(cap)
        // lyon compares it with the whole width
        .with_miter_limit(MITER_LIMIT / 2.0);
    let mut raw = VertexBuffers::new();
    let mut tessellator = StrokeTessellator::new();
    let mut buffers = BuffersBuilder::new(&mut raw, WithPlace::default());
    let mut stroker = Stroker {
        builder: tessellator.builder_with_attributes(2, &options, &mut buffers),
        join: match style.join {
            Join::Miter => LineJoin::Miter,
            Join::Bevel => LineJoin::Bevel,
            _ => LineJoin::Round,
        },
        tolerance: options.tolerance,
        half_width: options.line_width / 2.0,
        square: (style.cap == Cap::Square).then_some(style.hw * style.px),
        ends: Ends::Open,
        begun: false,
        start: 0.0,
        first: Point::zero(),
        second: Point::zero(),
        departure: Vector::zero(),
        held: Point::zero(),
        s: 0.0,
        arrival: Vector::zero(),
        before: Point::zero(),
        steps: Vec::new(),
    };
    trace(outline, false, &mut stroker);
    stroker.builder.build().ok()?;
    Some(raw)
}

/// Sends an outline to lyon as straight segments, each point with two
/// attributes: its `s` and that of the start of its subpath.
///
/// lyon could take the curves, but it would put the join of the stroke where
/// one of them turns back or goes smoothly into the next one, and in a bend
/// tighter than the stroke that shows.
struct Stroker<'l> {
    builder: StrokeBuilder<'l>,
    /// Join of the corners.
    join: LineJoin,
    tolerance: f32,
    half_width: f32,
    /// How far the ends go beyond the path, if they are square.
    square: Option<f32>,
    /// Of the current subpath: how it ends, whether it has left its first
    /// point, and the `s` of that point.
    ends: Ends,
    begun: bool,
    start: f32,
    /// Its first point, the next one, and the direction in which it leaves.
    first: Point,
    second: Point,
    departure: Vector,
    /// The point that lyon does not have yet, because its join depends on where
    /// the outline goes next; its `s`, and the direction in which the outline
    /// gets there.
    held: Point,
    s: f32,
    arrival: Vector,
    /// The point before it.
    before: Point,
    steps: Vec<(Point, f32)>,
}

/// The unit vector of the first of `v` that has a direction.
fn first_direction(v: [Vector; 3]) -> Option<Vector> {
    let v = v.into_iter().find(|v| v.square_length() > 1e-14)?;
    Some(v.normalize())
}

/// Two directions with a greater dot product, 1.8 degrees apart, are the same.
const SMOOTH: f32 = 0.9995;

impl Stroker<'_> {
    /// Whether the segments that meet at the held point turn so little that the
    /// tip of a miter is within the tolerance of the arc.
    fn is_flat(&self, next: Point) -> bool {
        let (a, b) = (self.held - self.before, next - self.held);
        let cos = a.dot(b) / (a.length() * b.length());
        // the tip is at half_width / cos(half the turn)
        cos > 0.0 && ((1.0 + cos) / 2.0).sqrt() * (1.0 + self.tolerance / self.half_width) > 1.0
    }

    /// Gives lyon the held point, from which the outline goes to `next` leaving
    /// in the direction `d`.
    fn release(&mut self, next: Point, d: Vector) {
        let join = if self.arrival.dot(d) < SMOOTH {
            self.join
        } else if self.is_flat(next) {
            LineJoin::Miter
        } else {
            LineJoin::Round
        };
        self.builder.set_line_join(join);
        self.builder.line_to(self.held, &[self.s, self.start]);
    }

    /// Goes on to `to`, leaving in the direction `d` and arriving in `arrival`.
    fn go(&mut self, to: Point, s: f32, d: Vector, arrival: Vector) {
        if self.begun {
            self.release(to, d);
            self.before = self.held;
        } else {
            self.begun = true;
            (self.second, self.departure) = (to, d);
            self.builder.set_line_join(self.join);
            let attributes = [self.start; 2];
            match self.square.filter(|_| self.ends == Ends::Open) {
                Some(length) => {
                    self.before = self.first - d * length;
                    self.builder.begin(self.before, &attributes);
                    self.arrival = d;
                    self.release(to, d);
                }
                None => {
                    self.builder.begin(self.first, &attributes);
                }
            }
            self.before = self.first;
        }
        (self.held, self.s, self.arrival) = (to, s, arrival);
    }
}

impl Sink for Stroker<'_> {
    fn begin(&mut self, at: Point, s: f32, ends: Ends) {
        (self.first, self.held) = (at, at);
        (self.start, self.s) = (s, s);
        (self.ends, self.begun) = (ends, false);
    }

    fn line_to(&mut self, to: Point, s: f32) {
        if self.ends == Ends::Point {
            return;
        }
        if let Some(d) = first_direction([to - self.held; 3]) {
            self.go(to, s, d, d);
        }
    }

    fn curve_to(&mut self, ctrl1: Point, ctrl2: Point, to: Point, [start, s]: [f32; 2]) {
        if self.ends == Ends::Point {
            return;
        }
        let from = self.held;
        let (Some(departure), Some(arrival)) = (
            first_direction([ctrl1 - from, ctrl2 - from, to - from]),
            first_direction([to - ctrl2, to - ctrl1, to - from]),
        ) else {
            return;
        };
        let curve = CubicBezierSegment {
            from,
            ctrl1,
            ctrl2,
            to,
        };
        let mut steps = std::mem::take(&mut self.steps);
        steps.clear();
        curve.for_each_flattened_with_t(self.tolerance, &mut |line, t| {
            // lyon would skip the end of the curve, and with it the join, if
            // the step before is too near
            if t.end < 1.0 && (line.to - to).length() > self.tolerance {
                steps.push((line.to, start + (s - start) * t.end));
            }
        });
        steps.push((to, s));
        // between two steps any direction will do, if it is the same
        let mut d = departure;
        for &(to, s) in &steps {
            self.go(to, s, d, arrival);
            d = arrival;
        }
        self.steps = steps;
    }

    fn end(&mut self, _: bool) {
        if !self.begun {
            // A point: a dot, a square or nothing. lyon makes the dot.
            let side = Vector::new(self.square.unwrap_or(0.0), 0.0);
            let attributes = [self.start; 2];
            self.builder.begin(self.first - side, &attributes);
            self.builder.line_to(self.first + side, &attributes);
            self.builder.end(false);
            return;
        }
        let closed = self.ends == Ends::Closed;
        if closed {
            // exactly there, or lyon would add a tiny segment in any direction
            self.held = self.first;
            self.release(self.second, self.departure);
        } else {
            let d = self.arrival;
            let end = self.held + d * self.square.unwrap_or(0.0);
            self.release(end, d);
            if self.square.is_some() {
                self.builder.line_to(end, &[self.s, self.start]);
            }
        }
        self.builder.end(closed);
    }
}

/// Makes the vertices of a path that has the attributes of a [`Stroker`], or none.
#[derive(Default)]
struct WithPlace {
    /// Start of the subpath of the last vertex, and how far it was along it.
    last: Option<(f32, f32)>,
}

impl StrokeVertexConstructor<RawStrokeVertex> for WithPlace {
    fn new_vertex(&mut self, mut v: StrokeVertex) -> RawStrokeVertex {
        let advancement = v.advancement();
        let mut raw = RawStrokeVertex {
            pos: v.position(),
            on_path: v.position_on_path(),
            positive: v.side() == Side::Positive,
            s: 0.0,
            place: (0, 0.0),
        };
        let &[mut s, start] = v.interpolated_attributes() else {
            return raw;
        };
        // The last vertices of a subpath are those of its start. If it is
        // closed, lyon gives them the attributes of the end.
        match self.last {
            Some((same, before)) if same == start && advancement < before => s = start,
            _ => self.last = Some((start, advancement)),
        }
        let mut curve = s as usize;
        if curve as f32 == s && s > start {
            curve -= 1;
        }
        raw.s = s;
        raw.place = (curve, s - curve as f32);
        raw
    }
}

/// Buffers reused across the caps and joins of one stroke.
#[derive(Default)]
struct Scratch {
    /// Triangles of the current cap or join.
    tris: Vec<[u32; 3]>,
    /// The same triangles in px relative to the center.
    region: Vec<[Vector; 3]>,
    /// Vertex ids of the current cap or join, sorted by angle.
    ids: Vec<u32>,
    /// The fan being built.
    fan: Vec<FanTriangle>,
    /// `(original id, copy id)` for vertices copied with `d = +reach`.
    flipped: Vec<(u32, u32)>,
}

/// Converts lyon's stroke geometry into mesh vertices with `aa = [d, hw]`
/// and appends them to `out`, which must start empty.
///
/// Body vertices get `d = ±reach` by side and keep lyon's triangles, in
/// lyon's order. Caps and joins follow, each replaced by a fan from its
/// center (see the module docs). Returns how many caps and joins the fan
/// could not reproduce and kept lyon's triangles.
pub(crate) fn build(
    raw: &VertexBuffers<RawStrokeVertex, u32>,
    style: &StrokeStyle,
    out: &mut VertexBuffers<Vertex, u32>,
) -> usize {
    for v in &raw.vertices {
        let d = if (v.pos - v.on_path).length() < 1e-3 * style.reach * style.px {
            0.0
        } else if v.positive {
            style.reach
        } else {
            -style.reach
        };
        out.vertices.push(style.vertex(v.pos, d, v));
    }

    // union-find over the vertex ids of triangles around one center
    let mut parent: Vec<u32> = (0..raw.vertices.len() as u32).collect();
    fn find(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            let up = parent[parent[i as usize] as usize];
            parent[i as usize] = up;
            i = up;
        }
        i
    }
    let mut round: Vec<(u32, [u32; 3])> = Vec::new();
    for t in raw.indices.chunks_exact(3) {
        let t = [t[0], t[1], t[2]];
        let c = raw.vertices[t[0] as usize].on_path;
        if t.iter().all(|&i| raw.vertices[i as usize].on_path == c) {
            for k in 1..3 {
                let (a, b) = (find(&mut parent, t[0]), find(&mut parent, t[k]));
                parent[a.max(b) as usize] = a.min(b);
            }
            round.push((0, t));
        } else if let Some(d) = folded(t.map(|i| &raw.vertices[i as usize])) {
            for (i, d) in t.into_iter().zip(d) {
                let v = &raw.vertices[i as usize];
                out.indices.push(out.vertices.len() as u32);
                out.vertices.push(style.vertex(v.pos, d / style.px, v));
            }
        } else {
            out.indices.extend(t);
        }
    }
    for r in &mut round {
        r.0 = find(&mut parent, r.1[0]);
    }
    // stable: each cap or join keeps lyon's triangle order
    round.sort_by_key(|r| r.0);

    let mut scratch = Scratch::default();
    let mut fallbacks = 0;
    for group in round.chunk_by(|a, b| a.0 == b.0) {
        scratch.tris.clear();
        scratch.tris.extend(group.iter().map(|r| r.1));
        let center = &raw.vertices[group[0].1[0] as usize];
        if !emit_round(raw, style, center, &mut scratch, out) {
            fallbacks += 1;
        }
    }
    fallbacks
}

/// The signed distances of the vertices of a body triangle to the line of its
/// segment, in frame units, if they are not on the sides that lyon says: it is
/// next to a folded join.
fn folded(t: [&RawStrokeVertex; 3]) -> Option<[f32; 3]> {
    let from = t[0].on_path;
    let to = t[1..].iter().find(|v| v.on_path != from)?.on_path;
    let along = (to - from).try_normalize()?;
    let d = t.map(|v| along.cross(v.pos - from));
    // which way the segment goes is not known, but it is the same for the three
    let most = d.iter().fold(0.0_f32, |m, d| m.max(d.abs()));
    let agrees = |way: f32| {
        let mut both = t.iter().zip(d);
        both.all(|(v, d)| d * if v.positive { way } else { -way } > -1e-3 * most)
    };
    (!agrees(1.0) && !agrees(-1.0)).then_some(d)
}

/// Appends the cap or join `scratch.tris` around the center of its vertex
/// `center` as a fan, or as lyon's own triangles if the fan cannot reproduce its
/// shape (returning `false`).
fn emit_round(
    raw: &VertexBuffers<RawStrokeVertex, u32>,
    style: &StrokeStyle,
    center: &RawStrokeVertex,
    scratch: &mut Scratch,
    out: &mut VertexBuffers<Vertex, u32>,
) -> bool {
    let Some((apex_pos, apex_d)) = fan(raw, center.on_path, style.px, scratch) else {
        for t in &scratch.tris {
            out.indices.extend(t);
        }
        return false;
    };
    let apex = out.vertices.len() as u32;
    out.vertices.push(style.vertex(apex_pos, apex_d, center));
    scratch.flipped.clear();
    for t in &scratch.fan {
        let [a, b] = [t.a, t.b].map(|i| {
            if t.signed || out.vertices[i as usize].aa[0] >= 0.0 {
                return i;
            }
            if let Some(&(_, copy)) = scratch.flipped.iter().find(|f| f.0 == i) {
                return copy;
            }
            let copy = out.vertices.len() as u32;
            out.vertices
                .push(style.vertex(raw.vertices[i as usize].pos, style.reach, center));
            scratch.flipped.push((i, copy));
            copy
        });
        out.indices.extend([apex, a, b]);
    }
    true
}

/// One fan triangle `(apex, a, b)`.
struct FanTriangle {
    a: u32,
    b: u32,
    /// Keep the vertices' signed `d`: `a` and `b` lie across the centerline
    /// (an inner miter vertex and an outer one). Otherwise both are on the
    /// round part and get `d = +reach`.
    signed: bool,
}

/// Builds in `scratch.fan` the fan that covers exactly the region of
/// `scratch.tris` (a cap or join around the center `c`) and returns its apex
/// and the apex's `d`, or `None` if that region is not a star around its apex
/// made of these vertices.
///
/// Works in px relative to `c`. The apex is the point of the region nearest
/// `c`. The vertices are sorted by angle around it, and each consecutive pair
/// less than 180° apart becomes a triangle if its centroid lies in the
/// region. A cap's base (the 180° gap across the body) is skipped as
/// degenerate; a join's inner miter vertex closes its fan. The result must
/// have the region's area.
fn fan(
    raw: &VertexBuffers<RawStrokeVertex, u32>,
    c: Point,
    px: f32,
    scratch: &mut Scratch,
) -> Option<(Point, f32)> {
    let Scratch {
        tris,
        region,
        ids,
        fan,
        ..
    } = scratch;
    let from_c = |i: u32| (raw.vertices[i as usize].pos - c) / px;
    region.clear();
    region.extend(tris.iter().map(|t| t.map(from_c)));
    let region_area: f32 = region.iter().map(|t| area(t).abs()).sum();
    let apex = if region.iter().any(|t| contains(t, Vector::zero())) {
        Vector::zero()
    } else {
        region
            .iter()
            .flat_map(|t| [0, 1, 2].map(|k| nearest_to_origin(t[k], t[(k + 1) % 3])))
            .min_by(|a, b| a.square_length().total_cmp(&b.square_length()))?
    };
    let rel = |i: u32| from_c(i) - apex;

    ids.clear();
    ids.extend(tris.iter().flatten());
    ids.sort_unstable();
    ids.dedup();
    if ids.iter().any(|&i| rel(i).length() < 1e-3) {
        return None;
    }
    let angle = |i: u32| rel(i).angle_from_x_axis().radians;
    ids.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));

    fan.clear();
    let mut fan_area = 0.0;
    for k in 0..ids.len() {
        let (a, b) = (ids[k], ids[(k + 1) % ids.len()]);
        let (pa, pb) = (rel(a), rel(b));
        if pa.cross(pb) <= 1e-6 * pa.length() * pb.length()
            || !region.iter().any(|r| contains(r, apex + (pa + pb) / 3.0))
        {
            continue;
        }
        fan_area += area(&[Vector::zero(), pa, pb]);
        let (va, vb) = (raw.vertices[a as usize], raw.vertices[b as usize]);
        let signed = va.positive != vb.positive && from_c(a).dot(from_c(b)) < 0.0;
        if signed && apex != Vector::zero() {
            // an inner miter vertex in a folded join: not a shape this handles
            return None;
        }
        fan.push(FanTriangle { a, b, signed });
    }
    (!fan.is_empty() && (fan_area - region_area).abs() <= 1e-3 * region_area)
        .then(|| (c + apex * px, apex.length()))
}

/// Signed area of a triangle, positive when counter-clockwise.
fn area(t: &[Vector; 3]) -> f32 {
    (t[1] - t[0]).cross(t[2] - t[0]) / 2.0
}

/// Whether `p` is inside the triangle `t` or on its boundary, either winding.
fn contains(t: &[Vector; 3], p: Vector) -> bool {
    let eps = 1e-4
        * (t[1] - t[0])
            .square_length()
            .max((t[2] - t[0]).square_length());
    let s = [0, 1, 2].map(|i| (t[(i + 1) % 3] - t[i]).cross(p - t[i]));
    s.iter().all(|&x| x >= -eps) || s.iter().all(|&x| x <= eps)
}

/// The point of the segment `a`–`b` nearest the origin.
fn nearest_to_origin(a: Vector, b: Vector) -> Vector {
    let ab = b - a;
    let len2 = ab.square_length();
    if len2 == 0.0 {
        return a;
    }
    a + ab * (-a.dot(ab) / len2).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Lens, from_the_front};
    use crate::tess::to_path;
    use crate::view::View;
    use fernim_core::prelude::*;
    use std::sync::LazyLock;

    /// The plane of the frame.
    static DEPTHS: LazyLock<Depths> = LazyLock::new(|| {
        let lens = Lens::new(&Camera::default()).unwrap();
        let view = View {
            width: 1920,
            height: 1080,
        };
        let square = Square::new(1.0).build();
        let seen = lens.project_item(&square, &view).unwrap();
        seen.stroke.unwrap().depths
    });

    /// 108 px wide at 1080 px: `hw` 54, `reach` 54.5.
    fn style() -> StrokeStyle<'static> {
        StrokeStyle {
            depths: &DEPTHS,
            shade: Shade::Solid([1.0; 4]),
            cap: Cap::Round,
            join: Join::Round,
            hw: 54.0,
            reach: 54.5,
            px: 8.0 / 1080.0,
        }
    }

    /// lyon's raw stroke of `item` at 108 px.
    fn raw(item: VItem) -> VertexBuffers<RawStrokeVertex, u32> {
        raw_stroke(&to_path(&from_the_front(&item)), &style()).expect("lyon failed")
    }

    /// Reorders the triangles (Fisher–Yates with a fixed LCG) and rotates the
    /// vertices of every other one.
    fn shuffle(raw: &mut VertexBuffers<RawStrokeVertex, u32>) {
        let mut tris: Vec<[u32; 3]> = raw
            .indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        let mut s = 12345u64;
        for i in (1..tris.len()).rev() {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            tris.swap(i, (s >> 33) as usize % (i + 1));
        }
        for t in tris.iter_mut().step_by(2) {
            t.rotate_left(1);
        }
        raw.indices = tris.into_iter().flatten().collect();
    }

    fn seg_dist(p: Point, a: Point, b: Point) -> f32 {
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.square_length()).clamp(0.0, 1.0);
        (p - (a + ab * t)).length()
    }

    fn polyline(pts: &[(f32, f32)], closed: bool) -> impl Fn(Point) -> f32 + '_ {
        move |p| {
            let n = if closed { pts.len() } else { pts.len() - 1 };
            (0..n)
                .map(|i| {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    seg_dist(p, Point::new(a.0, a.1), Point::new(b.0, b.1))
                })
                .fold(f32::INFINITY, f32::min)
        }
    }

    /// Worst gap, in px, between the interpolated `|d|` and `dist` (frame
    /// units) over sample points of every triangle of `m`.
    fn worst_error(m: &VertexBuffers<Vertex, u32>, dist: impl Fn(Point) -> f32) -> f32 {
        let px = style().px;
        let mut samples = vec![[1.0 / 3.0; 3]];
        for i in 0..3 {
            let mut s = [0.05; 3];
            s[i] = 0.9;
            samples.push(s);
            let mut s = [0.5; 3];
            s[i] = 0.0;
            samples.push(s);
        }
        let mut worst = 0.0f32;
        for t in m.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| m.vertices[t[k] as usize]);
            for s in &samples {
                let (mut x, mut y, mut d) = (0.0, 0.0, 0.0);
                for (v, w) in v.iter().zip(s) {
                    x += v.pos[0] * w;
                    y += v.pos[1] * w;
                    d += v.aa[0] * w;
                }
                worst = worst.max((d.abs() - dist(Point::new(x, y)) / px).abs());
            }
        }
        worst
    }

    const OPEN: [(f32, f32); 5] = [
        (-3.0, -1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (1.2, 1.5),
        (3.0, 1.5),
    ];
    const TRI: [(f32, f32); 3] = [(-1.5, -1.0), (1.5, -1.0), (0.0, 1.6)];

    fn vecs(pts: &[(f32, f32)]) -> Vec<Vec3> {
        pts.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect()
    }

    /// Builds the mesh of `raw`, asserting no fallback, and returns its worst
    /// distance error.
    fn check(raw: &VertexBuffers<RawStrokeVertex, u32>, dist: impl Fn(Point) -> f32) -> f32 {
        let mut out = VertexBuffers::new();
        assert_eq!(build(raw, &style(), &mut out), 0, "a cap or join fell back");
        worst_error(&out, dist)
    }

    #[test]
    fn grouping_does_not_depend_on_triangle_order() {
        let mut r = raw(Polyline::new(vecs(&OPEN)).build());
        shuffle(&mut r);
        let w = check(&r, polyline(&OPEN, false));
        println!("shuffled polyline: worst error {w} px");
        assert!(w <= 0.25, "{w}");
        let mut r = raw(Circle::new(2.0).build());
        shuffle(&mut r);
        let w = check(&r, |p| (p.to_vector().length() - 2.0).abs());
        println!("shuffled circle: worst error {w} px");
        assert!(w <= 0.375, "{w}");
    }

    #[test]
    fn standard_shapes_take_no_fallback() {
        let line = [(-1.0, 0.0), (1.0, 0.0)];
        let sq = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let w = check(
            &raw(Polyline::new(vecs(&line)).build()),
            polyline(&line, false),
        );
        assert!(w <= 0.25, "line: {w}");
        let w = check(
            &raw(Polyline::new(vecs(&OPEN)).build()),
            polyline(&OPEN, false),
        );
        assert!(w <= 0.25, "polyline: {w}");
        let w = check(&raw(Polygon::new(vecs(&sq)).build()), polyline(&sq, true));
        assert!(w <= 0.25, "square: {w}");
        let w = check(&raw(Polygon::new(vecs(&TRI)).build()), polyline(&TRI, true));
        assert!(w <= 0.25, "triangle: {w}");
        let w = check(&raw(Circle::new(2.0).build()), |p| {
            (p.to_vector().length() - 2.0).abs()
        });
        assert!(w <= 0.375, "circle: {w}");
    }

    /// lyon's stroke of `item` at 108 px, with this cap and join.
    fn outline(item: VItem, cap: Cap, join: Join) -> VertexBuffers<RawStrokeVertex, u32> {
        let style = StrokeStyle {
            cap,
            join,
            ..style()
        };
        raw_outline(&from_the_front(&item), &style).expect("lyon failed")
    }

    #[test]
    fn segments_sent_one_by_one_give_the_same_distances() {
        let round = |item| outline(item, Cap::Round, Join::Round);
        let w = check(
            &round(Polyline::new(vecs(&OPEN)).build()),
            polyline(&OPEN, false),
        );
        assert!(w <= 0.25, "polyline: {w}");
        let w = check(&round(Circle::new(2.0).build()), |p| {
            (p.to_vector().length() - 2.0).abs()
        });
        assert!(w <= 0.375, "circle: {w}");
    }

    /// lyon folds the joins of a turn that is sharp and short. No place inside the
    /// stroke may be left out, nor be seen through.
    #[test]
    fn sharp_turns_that_are_short_are_whole() {
        let turns: [&[(f32, f32)]; 4] = [
            &[(-1.0, 0.0), (0.0, 0.0), (-0.1, 0.12), (-1.0, 0.5)],
            &[
                (-1.0, 0.0),
                (0.0, 0.0),
                (0.05, 0.1),
                (-0.1, 0.05),
                (0.8, 0.6),
            ],
            &[(0.0, 0.0), (0.2, 0.0), (0.05, 0.1), (0.2, 0.2), (0.0, 0.2)],
            &[(0.0, 0.0), (0.2, 0.02), (0.0, 0.0)],
        ];
        let (px, reach) = (style().px, style().reach);
        for turn in turns {
            let raw = raw(Polyline::new(vecs(turn)).build());
            let mut out = VertexBuffers::new();
            build(&raw, &style(), &mut out);
            let far = polyline(turn, false);
            let mut worst = f32::NEG_INFINITY;
            for i in 0..160 {
                for j in 0..120 {
                    let p = Point::new(-1.6 + i as f32 * 0.02, -0.6 + j as f32 * 0.02);
                    let own = far(p) / px;
                    if own > reach - 1.0 {
                        continue;
                    }
                    let near = out.indices.chunks_exact(3).filter_map(|t| {
                        let v = [0, 1, 2].map(|k| out.vertices[t[k] as usize]);
                        let q = v.map(|v| lyon::math::Vector::new(v.pos[0], v.pos[1]));
                        let p = p.to_vector();
                        let part = |a, b| area(&[p, a, b]) / area(&q);
                        let w = [part(q[1], q[2]), part(q[2], q[0]), part(q[0], q[1])];
                        let d = (0..3).map(|k| w[k] * v[k].aa[0]).sum::<f32>();
                        w.iter().all(|w| *w > -1e-4).then_some(d.abs())
                    });
                    let near = near.fold(f32::INFINITY, f32::min);
                    // as in the shader; here all of it is inside
                    worst = worst.max(near - style().hw + 0.5);
                }
            }
            println!("{turn:?}: worst {worst}");
            // an arc of a cap or a join may be off by as much
            assert!(worst < 0.25, "{turn:?}: {worst} of a pixel is seen through");
        }
    }

    #[test]
    fn a_bevel_is_the_edge_between_the_two_sides() {
        let (a, o, b) = ((-3.0, -3.0), (0.0, 0.0), (3.0, -3.0));
        let corner = Polyline::new(vecs(&[a, o, b])).build();
        let mut out = VertexBuffers::new();
        let raw = outline(corner, Cap::Butt, Join::Bevel);
        assert_eq!(build(&raw, &style(), &mut out), 0);
        // the true edge is horizontal, at hw / sqrt(2): coverage is 0.5 there
        let y = style().hw * style().px / 2.0_f32.sqrt();
        let mut found = false;
        for t in out.indices.chunks_exact(3) {
            let [p, q, r] = [0, 1, 2].map(|k| out.vertices[t[k] as usize]);
            let at = |v: Vertex| lyon::math::vector(v.pos[0], v.pos[1]);
            let (e1, e2, e) = (
                at(q) - at(p),
                at(r) - at(p),
                lyon::math::vector(0.0, y) - at(p),
            );
            let area = e1.cross(e2);
            let (u, v) = (e.cross(e2) / area, e1.cross(e) / area);
            if u >= -1e-4 && v >= -1e-4 && u + v <= 1.0 + 1e-4 {
                let d = p.aa[0] + (q.aa[0] - p.aa[0]) * u + (r.aa[0] - p.aa[0]) * v;
                assert!((d.abs() - style().hw).abs() < 0.05, "{d}");
                found = true;
            }
        }
        assert!(found);
    }

    #[test]
    fn places_go_from_start_to_end_and_never_back() {
        let ring = Annulus::new(1.0, 2.0).build();
        let curves = (ring.points.len() / 4) as f32;
        let raw = outline(ring, Cap::Round, Join::Round);
        for t in raw.indices.chunks_exact(3) {
            let s = [0, 1, 2].map(|k| raw.vertices[t[k] as usize].s);
            let (lo, hi) = (s[0].min(s[1]).min(s[2]), s[0].max(s[1]).max(s[2]));
            assert!((0.0..=curves).contains(&lo) && hi <= curves);
            assert!(hi - lo <= 1.0, "a triangle goes from {lo} to {hi}");
        }
        for end in [0.0, curves / 2.0, curves] {
            assert!(raw.vertices.iter().any(|v| v.s == end), "{end}");
        }
    }
}
