//! In which order the items of a frame are drawn.
//!
//! Each `z_index` is a layer, over those before it. In a layer, the opaque meshes go
//! first, as they were added: depth tells what is in front of them. The items that are
//! fixed on the screen go last, also as they were added. An item that faces the camera
//! counts as a point: that from which it does. But the plane of a flat group goes on out
//! of it, so if that point is seen out of the group, the one that is compared with the
//! plane is the nearest one of the item where they overlap in the frame. With the rest:
//!
//! 1. The items on the same plane are a group, and keep the order in which they
//!    were added. If the plane of another group passes between them, those at each
//!    side are a group. This does not look at the camera, so it is the same from
//!    everywhere.
//! 2. Two groups whose boxes overlap in the frame are compared by their planes. If
//!    nothing of `b` is on the other side of the plane of `a`, as seen from the
//!    camera, `a` hides nothing of it and has to go before. If neither order is
//!    known to be right, the smaller one goes to the side of the plane of the
//!    larger where most of it is, and add order decides when it is about half and
//!    half. The distance only counts if none of them is flat.
//! 3. The groups are taken from back to front, each time one with no other left
//!    that has to go before. If all wait for others there is a cycle, which is
//!    broken where nobody else waits for it to be right: what is in front of a
//!    cycle still goes after it. The parts of one plane go one after another when
//!    they can, in the order in which they were added.
//!
//! Then, what [fades](fernim_core::item::Fading) together with solids goes after the last of
//! them, as it does when they are opaque.
//!
//! No order is right for two items that cross each other where one of them is seen through the
//! other. They go one after another, as what waits for some of them and has to go before
//! others, and are noted as [`Order::crossing`]: what draws them finds the order of each pixel.
//!
//! An image is a flat item. All the dots of an item go together, wherever they are.
//!
//! With `n` items and `g` groups that is `n * g` checks, most of which end at the
//! first point, and `g * g` comparisons, most of which only need the boxes.

use crate::dots::glow_radius;
use crate::draw_list::draws;
use crate::hull::Hull;
use crate::mesh::{fades_whole, is_in_scene, is_opaque};
use crate::plane::{Layout, fit};
use crate::project::{MIN_W, faces_from};
use fernim_core::item::{Kind, Placement, VItem};
use fernim_core::scene::{Camera, FRAME_HEIGHT};
use glam::{DMat3, DVec2, DVec3, Vec3};
use std::cmp::{Ordering, Reverse};
use std::ops::Range;

/// With more groups than this in a layer they are only sorted by distance, and
/// loose lines are not looked for a plane.
const MAX_GROUPS: usize = 256;
/// The points of an item may be off by this fraction of their coordinates, some
/// 30 times the rounding of an `f32`.
const ROUNDING: f64 = 2e-6;
/// The normal of a small item is not well known, but what is off its plane by a
/// larger angle than this, in radians, is not on it.
const MAX_SLOPE: f64 = 1e-4;
/// The sine of the angle between two lines that are parallel, or between a plane
/// and the direction of the camera when it is seen edge-on.
const PARALLEL: f64 = 1e-6;
/// Distances that differ in less than this, in frame units, are the same.
const STEP: f64 = 1e-5;
/// What touches a plane goes to its other side less than this, as a fraction of
/// what it goes to its own. If it is more it crosses the plane, although it still
/// is so near as to be on it: it has just begun to turn.
const TOUCH: f64 = 0.01;
/// How much more to one side of a plane than to the other something has to be, as
/// a fraction of all it takes across, to go to that side. A right triangle that
/// turns around the middle of its box is at 0.5, and one around its center at 0.33.
const BAND: f64 = 0.23;
/// A figure is larger than another if it is by more than this fraction. The same
/// one turned may not have the same size to the last bit.
const LARGER: f64 = 1e-3;

/// The items in the order they are drawn, as indices: from back to front in each
/// run with the same `z_index`.
///
/// If all of them are at the same `z`, as in a scene without depth, it is the order
/// they have, whatever the camera, but for the opaque meshes and for those that are
/// fixed on the screen. So it is if the camera makes no sense.
pub(crate) fn draw_order(items: &[VItem], camera: &Camera) -> Order {
    let viewer = Viewer::new(camera);
    let mut order = Vec::with_capacity(items.len());
    let mut crossing = Vec::new();
    for layer in items.chunk_by(|a, b| a.z_index == b.z_index) {
        let start = order.len();
        let all = |is: fn(&VItem) -> bool| (0..layer.len()).filter(move |i| is(&layer[*i]));
        let sorted = match &viewer {
            Some(viewer) if !is_level(layer) => back_to_front(&groups(layer), layer, viewer),
            _ => Order {
                items: (0..layer.len()).collect(),
                crossing: Vec::new(),
            },
        };
        let sorted = sorted.keep(|i| is_sorted(&layer[i]));
        let sorted = after_solids(sorted, layer);
        order.extend(all(is_opaque).map(|i| start + i));
        let first = order.len();
        crossing.extend((sorted.crossing.iter()).map(|r| first + r.start..first + r.end));
        order.extend(sorted.items.iter().map(|i| start + i));
        order.extend(all(is_fixed).map(|i| start + i));
    }
    Order {
        items: order,
        crossing,
    }
}

/// In which order some items are drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Order {
    /// Their indices, from back to front in each run with the same `z_index`.
    pub items: Vec<usize>,
    /// The parts of `items` with some that cross each other, in order. The order that they have
    /// is only that of what is in the same place.
    pub crossing: Vec<Range<usize>>,
}

impl Order {
    /// The same with only the items that are `kept`.
    fn keep(self, kept: impl Fn(usize) -> bool) -> Self {
        let before = |at: usize| self.items[..at].iter().filter(|i| kept(**i)).count();
        let crossing = self.crossing.iter().map(|r| before(r.start)..before(r.end));
        Self {
            crossing: crossing.filter(|r| r.len() > 1).collect(),
            items: self.items.iter().copied().filter(|i| kept(*i)).collect(),
        }
    }
}

/// `sorted`, which are some of `items`, with those that fade together with solids after them:
/// where they are seen, they are in front. Those that cross others stay where they are.
fn after_solids(order: Order, items: &[VItem]) -> Order {
    let Order {
        items: sorted,
        crossing,
    } = &order;
    let is_solid = |i: &usize| is_in_scene(&items[*i]) && fades_whole(&items[*i]);
    if !sorted.iter().any(is_solid) {
        return order;
    }
    let crossed = |at: usize| crossing.iter().position(|r| r.contains(&at));
    let place = |(own, i): (usize, &usize)| {
        let item = &items[*i];
        let is_with = |j: &usize| is_solid(j) && items[*j].fading == item.fading;
        let last = sorted.iter().rposition(is_with);
        let after = last.filter(|last| *last > own && !fades_whole(item));
        let after = after.filter(|_| crossed(own).is_none());
        // after all that crosses that one
        let after = after.map(|last| crossed(last).map_or(last, |c| crossing[c].end - 1));
        (
            (after.unwrap_or(own), after.is_some(), own),
            (*i, crossed(own)),
        )
    };
    let mut places: Vec<_> = sorted.iter().enumerate().map(place).collect();
    places.sort_unstable();
    let of = |c: usize| {
        let is_of = |(_, (_, own)): &(_, (usize, Option<usize>))| *own == Some(c);
        let start = places.iter().position(is_of).unwrap_or(0);
        start..start + crossing[c].len()
    };
    Order {
        crossing: (0..crossing.len()).map(of).collect(),
        items: places.iter().map(|(_, (i, _))| *i).collect(),
    }
}

/// Whether `item` is on the screen and not in the scene.
pub(crate) fn is_fixed(item: &VItem) -> bool {
    item.placement == Some(Placement::Screen)
}

/// Whether the distance to `item` matters for its order.
fn is_sorted(item: &VItem) -> bool {
    !is_fixed(item) && !is_opaque(item)
}

/// Whether all that has to be sorted has the same `z`.
fn is_level(items: &[VItem]) -> bool {
    let mut points = items.iter().filter(|v| is_sorted(v)).flat_map(places);
    let Some(first) = points.next() else {
        return true;
    };
    points.all(|p| p.z == first.z)
}

/// Where the camera is.
struct Viewer {
    focus: DVec3,
    /// To the right of the frame, up, and from the focus to the camera.
    axes: DMat3,
    /// The camera is at a distance `1 / k` from the focus.
    k: f64,
    /// Frame units in one of the scene.
    scale: f64,
}

impl Viewer {
    /// `None` if nothing is seen through `camera`.
    fn new(camera: &Camera) -> Option<Self> {
        camera.project(camera.focus)?;
        let height = f64::from(camera.height);
        Some(Self {
            focus: camera.focus.as_dvec3(),
            axes: camera.rotation().as_dmat3(),
            k: 2.0 * (f64::from(camera.fov) / 2.0).tan() / height,
            scale: f64::from(FRAME_HEIGHT) / height,
        })
    }

    /// The direction from `p` to the camera. It is not a unit vector.
    fn toward(&self, p: DVec3) -> DVec3 {
        self.axes.z_axis + (self.focus - p) * self.k
    }

    /// How near `p` is, in frame units from the focus.
    fn nearness(&self, p: DVec3) -> f64 {
        self.axes.z_axis.dot(p - self.focus) * self.scale
    }

    /// Where `p` is seen in the frame, and its divisor. `None` if it is behind the
    /// camera or almost touches it.
    fn see(&self, p: DVec3) -> Option<(DVec2, f64)> {
        let q = self.axes.transpose() * (p - self.focus);
        let w = 1.0 - self.k * q.z;
        (w >= MIN_W).then(|| (q.truncate() * (self.scale / w), w))
    }

    /// The box in the frame that has `items`, with their strokes or their dots. It
    /// has no limits if a part is behind the camera or almost touches it.
    fn frame_box<'a>(&self, items: impl Iterator<Item = &'a VItem>) -> (DVec2, DVec2) {
        let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for item in items {
            let (pad, light) = (pad(item), glow_radius(item));
            // what faces the camera is as large as it is drawn
            let around = faces_from(item).map(|c| {
                let from = |p: &Vec3| (p.as_dvec3() - c.as_dvec3()).truncate();
                item.points
                    .iter()
                    .map(from)
                    .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
                        (lo.min(p), hi.max(p))
                    })
            });
            let (before, after) = around.unwrap_or_default();
            for p in points(item) {
                let Some((at, w)) = self.see(p) else {
                    return (DVec2::NEG_INFINITY, DVec2::INFINITY);
                };
                let pad = match light {
                    Some(radius) if around.is_none() => pad + radius * self.scale / w,
                    _ => pad,
                };
                (lo, hi) = (lo.min(at + before - pad), hi.max(at + after + pad));
            }
        }
        (lo, hi)
    }
}

/// How far from its points what is drawn of `item` goes in the frame: twice what it
/// needs, but for the longest corners.
fn pad(item: &VItem) -> f64 {
    let width = match item.kind {
        Kind::Dots { radius } => 2.0 * radius,
        _ => item.stroke.width,
    };
    f64::from(width.max(1.0) * FRAME_HEIGHT / 1080.0)
}

/// What the points of an item are on.
#[derive(Clone, Copy, Debug, Default)]
enum Surface {
    Point,
    /// The line with this direction, and between which two points of it, as
    /// distances from the center.
    Line(DVec3, [f64; 2]),
    /// The plane with this normal.
    Plane(DVec3),
    /// Nothing flat.
    #[default]
    Bent,
}

/// Where the points of an item are, and how well that is known.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    center: DVec3,
    surface: Surface,
    /// How far from the surface something on it may be: at the center, and more
    /// for each unit away from it.
    error: f64,
    slope: f64,
}

/// The points of the scene where `item` is. A light is all in its center.
fn places(item: &VItem) -> &[Vec3] {
    let own = match item.kind {
        Kind::Glow { .. } => &item.points[..1.min(item.points.len())],
        _ => &item.points,
    };
    faces_from(item).map_or(own, std::slice::from_ref)
}

/// The same without those that are not finite, which are holes in a mesh.
fn points(item: &VItem) -> impl Iterator<Item = DVec3> {
    let points = places(item).iter().filter(|p| p.is_finite());
    points.map(|p| p.as_dvec3())
}

fn largest(p: DVec3) -> f64 {
    p.abs().max_element()
}

impl Place {
    /// `None` if `item` draws nothing that has to be sorted. `buffer` is only there to be
    /// reused.
    fn of(item: &VItem, buffer: &mut Vec<DVec3>) -> Option<Self> {
        if !is_sorted(item) || !draws(item) {
            return None;
        }
        buffer.clear();
        buffer.extend(points(item));
        let error = ROUNDING * buffer.iter().fold(0.0, |m: f64, p| m.max(largest(*p)));
        let fit = fit(buffer, error)?;
        let (surface, reach) = match fit.layout {
            Layout::Point => (Surface::Point, f64::INFINITY),
            Layout::Line(along) => {
                let ends = buffer.iter().map(|p| (*p - fit.center).dot(along));
                let ends = ends.fold([0.0_f64; 2], |[a, b], t| [a.min(t), b.max(t)]);
                (Surface::Line(along, ends), fit.size)
            }
            Layout::Flat(normal) => (Surface::Plane(normal), fit.width),
            Layout::Bent(_) => (Surface::Bent, f64::INFINITY),
        };
        Some(Self {
            center: fit.center,
            surface,
            error,
            slope: (error / reach).min(MAX_SLOPE),
        })
    }

    /// How far from the surface `p` may be and still be on it.
    fn tolerance(&self, p: DVec3) -> f64 {
        self.error + ROUNDING * largest(p) + self.slope * (p - self.center).abs().element_sum()
    }

    fn has(&self, p: DVec3) -> bool {
        let v = p - self.center;
        let off = match self.surface {
            Surface::Point => v.length(),
            Surface::Line(along, _) => v.cross(along).length(),
            Surface::Plane(normal) => normal.dot(v).abs(),
            Surface::Bent => return false,
        };
        off <= self.tolerance(p)
    }

    fn has_all(&self, item: &VItem) -> bool {
        points(item).all(|p| self.has(p))
    }

    /// The plane of two segments that touch, if they are not on the same line.
    fn plane_with(&self, other: &Self) -> Option<Self> {
        let (Surface::Line(u, [a, b]), Surface::Line(v, [c, d])) = (self.surface, other.surface)
        else {
            return None;
        };
        let normal = u.cross(v);
        let sine = normal.length();
        if sine <= MAX_SLOPE {
            return None;
        }
        // where they are nearest to each other
        let gap = other.center - self.center;
        let s = gap.cross(v).dot(normal) / (sine * sine);
        let t = gap.cross(u).dot(normal) / (sine * sine);
        let (p, q) = (self.center + u * s, other.center + v * t);
        let near = (self.tolerance(p) + other.tolerance(q)) / sine;
        let touch = p.distance(q) <= near
            && (a - near..=b + near).contains(&s)
            && (c - near..=d + near).contains(&t);
        touch.then_some(Self {
            center: p,
            surface: Surface::Plane(normal / sine),
            error: self.error.max(other.error),
            slope: ((self.slope + other.slope) / sine).min(MAX_SLOPE),
        })
    }
}

/// Whether something of `item` is as wide as it is long, and not only a line or some points.
fn covers(item: &VItem) -> bool {
    match item.kind {
        Kind::Mesh(_) | Kind::Image(_) => true,
        Kind::Curves => item.has_fill(),
        _ => false,
    }
}

/// Items that are drawn together.
#[derive(Default)]
struct Group {
    place: Place,
    /// Groups with the same number are parts of one.
    plane: usize,
    /// The indices of those that draw something, in order.
    drawn: Vec<usize>,
    /// And of all of them.
    members: Vec<usize>,
    /// The middle of their box, and half its size.
    middle: DVec3,
    half: DVec3,
    /// How far they go from the mean of their points, which does not change if they
    /// turn.
    size: f64,
}

/// The groups of the items of a layer. Each item is in one, unless none draws
/// anything.
fn groups(items: &[VItem]) -> Vec<Group> {
    let mut buffer = Vec::new();
    let places: Vec<Option<Place>> = items.iter().map(|v| Place::of(v, &mut buffer)).collect();
    // where each group is, and the group of each item
    let mut found: Vec<Place> = Vec::new();
    let mut home: Vec<Option<usize>> = vec![None; items.len()];

    // the planes, first those that are best known
    let mut flat: Vec<(usize, Place)> = Vec::new();
    for (i, place) in places.iter().enumerate() {
        flat.extend(
            place
                .filter(|p| matches!(p.surface, Surface::Plane(_)))
                .map(|p| (i, p)),
        );
    }
    flat.sort_by(|(_, a), (_, b)| a.slope.total_cmp(&b.slope));
    let mut seeds = Vec::new();
    for (i, place) in flat {
        if !found.iter().any(|p| p.has_all(&items[i])) {
            home[i] = Some(found.len());
            found.push(place);
            seeds.push(i);
        }
    }

    // the rest of what is on them. If it is on several, it goes with the last
    // item before it that is on one of them, or else with the first after it
    let planes = found.len();
    let mut last: Vec<Option<usize>> = vec![None; planes];
    for i in 0..items.len() {
        if home[i].is_none() && places[i].is_some() {
            let on = (0..planes).filter(|g| found[*g].has_all(&items[i]));
            home[i] = on.max_by_key(|g| (last[*g], Reverse(seeds[*g])));
        }
        if let Some(last) = home[i].and_then(|g| last.get_mut(g)) {
            *last = Some(i);
        }
    }

    // lines and points that are on no plane may make one, and what is not flat is
    // alone
    for i in 0..items.len() {
        let (None, Some(mut place)) = (home[i], places[i]) else {
            continue;
        };
        home[i] = Some(found.len());
        if found.len() < MAX_GROUPS && !matches!(place.surface, Surface::Bent) {
            let rest = || (i + 1..items.len()).filter(|j| home[*j].is_none());
            let plane = rest().find_map(|j| place.plane_with(places[j].as_ref()?));
            place = plane.unwrap_or(place);
            let on = rest().filter(|j| places[*j].is_some() && place.has_all(&items[*j]));
            for j in on.collect::<Vec<_>>() {
                home[j] = Some(found.len());
            }
        }
        found.push(place);
    }

    let new = |(plane, place)| Group {
        place,
        plane,
        ..Group::default()
    };
    let mut groups: Vec<Group> = found.into_iter().enumerate().map(new).collect();
    for (i, own) in home.iter().enumerate() {
        if let Some(g) = own {
            groups[*g].drawn.push(i);
        }
    }
    for group in &mut groups {
        group.measure(items);
    }
    divide(&mut groups, items);

    // what draws nothing goes with the item before it
    for (g, group) in groups.iter().enumerate() {
        for i in &group.drawn {
            home[*i] = Some(g);
        }
    }
    let mut now = home.iter().find_map(|g| *g);
    for (i, own) in home.iter().enumerate() {
        now = own.or(now);
        if let Some(g) = now {
            groups[g].members.push(i);
        }
    }
    groups
}

/// Divides the groups that have items at both sides of the plane of another, and
/// none that crosses it, while there are not too many.
fn divide(groups: &mut Vec<Group>, items: &[VItem]) {
    if groups.len() < 2 || groups.len() >= MAX_GROUPS {
        return;
    }
    let several = |g: &Group| g.drawn.len() > 1;
    // If a group is at one side of the plane of another, that is enough to know
    // which goes in front, and nothing is divided.
    let mut cuts = Vec::new();
    for (p, by) in groups.iter().enumerate() {
        let Surface::Plane(_) = by.place.surface else {
            continue;
        };
        let crossed = |g: &Group| match g.place.surface {
            Surface::Plane(normal) => {
                matches!(g.place.side(normal, by, items), Side::Both(_))
            }
            _ => true,
        };
        for (g, group) in groups.iter().enumerate() {
            if g != p && several(group) && crossed(group) {
                cuts.push((by.place, g));
            }
        }
    }
    // a part may be divided by a plane that the whole crossed
    let mut again = !cuts.is_empty();
    while again {
        again = false;
        for (by, plane) in &cuts {
            for g in 0..groups.len() {
                if groups.len() >= MAX_GROUPS {
                    return;
                }
                if groups[g].plane == *plane
                    && several(&groups[g])
                    && let Some(rest) = groups[g].cut(by, items)
                {
                    groups.push(rest);
                    again = true;
                }
            }
        }
    }
}

/// Where something is with respect to a plane, as seen from one of its sides.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    /// All of it is at this side, or on the plane.
    Near,
    /// All of it is at the other side, or on the plane.
    Far,
    /// It crosses the plane. The number is `1` if almost all of what it takes
    /// across is at this side, `-1` if at the other and `0` if it is half and half.
    Both(f64),
    /// It is on the plane, or there is no plane, or it is seen edge-on.
    Unknown,
}

impl Place {
    /// At which side `other` is of the plane with this `normal` that goes through
    /// the center. The near one is that of the normal.
    fn side(&self, normal: DVec3, other: &Group, items: &[VItem]) -> Side {
        let middle = normal.dot(other.middle - self.center);
        let reach = normal.abs().dot(other.half);
        if middle - reach > 0.0 {
            return Side::Near;
        }
        if middle + reach < 0.0 {
            return Side::Far;
        }
        self.side_of(normal, other.drawn.iter().flat_map(|i| points(&items[*i])))
    }

    /// The same for some points.
    fn side_of(&self, normal: DVec3, points: impl Iterator<Item = DVec3>) -> Side {
        let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
        let (mut near, mut far) = (false, false);
        for p in points {
            let height = normal.dot(p - self.center);
            (lo, hi) = (lo.min(height), hi.max(height));
            if height.abs() > self.tolerance(p) {
                near |= height > 0.0;
                far |= height < 0.0;
            }
        }
        match (near, far) {
            (false, false) => Side::Unknown,
            (true, false) if -lo <= TOUCH * hi => Side::Near,
            (false, true) if hi <= TOUCH * -lo => Side::Far,
            _ => Side::Both((hi + lo) / (hi - lo)),
        }
    }
}

impl Group {
    /// Sets what depends on where the points are.
    fn measure(&mut self, items: &[VItem]) {
        let places = || self.drawn.iter().flat_map(|i| points(&items[*i]));
        let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (lo, hi) = places().fold(start, |(lo, hi), p| (lo.min(p), hi.max(p)));
        let count = places().count() as f64;
        let center = places().map(|p| p / count).sum::<DVec3>();
        let farthest = places().map(|p| p.distance_squared(center));
        self.size = farthest.fold(0.0, f64::max).sqrt();
        (self.middle, self.half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
    }

    /// If the plane `by` leaves some items at each side and crosses none, takes out
    /// those that are not at the side of the first. What is on it stays with the
    /// item before.
    fn cut(&mut self, by: &Place, items: &[VItem]) -> Option<Self> {
        let Surface::Plane(normal) = by.surface else {
            return None;
        };
        let mut sides = Vec::with_capacity(self.drawn.len());
        for i in &self.drawn {
            sides.push(match by.side_of(normal, points(&items[*i])) {
                Side::Near => Some(true),
                Side::Far => Some(false),
                Side::Unknown => None,
                Side::Both(_) => return None,
            });
        }
        let first = sides.iter().find_map(|s| *s)?;
        if !sides.contains(&Some(!first)) {
            return None;
        }
        let (mut own, mut rest) = (Vec::new(), Vec::new());
        let mut now = first;
        for (i, side) in self.drawn.iter().zip(sides) {
            now = side.unwrap_or(now);
            if now == first {
                own.push(*i);
            } else {
                rest.push(*i);
            }
        }
        let mut rest = Self {
            place: self.place,
            plane: self.plane,
            drawn: rest,
            ..Self::default()
        };
        self.drawn = own;
        self.measure(items);
        rest.measure(items);
        Some(rest)
    }

    /// The normal of a plane that has the whole group, to compare it with `other`.
    ///
    /// Many have a line or a point. Between two lines the one that is taken leaves
    /// each of them at one side, and between a line and something else the one
    /// that faces it.
    fn normal(&self, other: &Self) -> Option<DVec3> {
        let along = match self.place.surface {
            Surface::Plane(normal) => return Some(normal),
            Surface::Bent => return None,
            Surface::Line(along, _) => along,
            Surface::Point => DVec3::ZERO,
        };
        if let Surface::Line(theirs, _) = other.place.surface {
            let normal = along.cross(theirs);
            if normal.length() > PARALLEL {
                return Some(normal.normalize());
            }
        }
        let gap = other.middle - self.place.center;
        let across = gap - along * along.dot(gap);
        let length = across.length();
        (length > self.place.tolerance(other.middle)).then(|| across / length)
    }

    /// At which side of the plane of this group `other` is. The near one is that of
    /// the camera.
    fn side(&self, other: &Self, items: &[VItem], viewer: &Viewer) -> Side {
        let Some(normal) = self.normal(other) else {
            return Side::Unknown;
        };
        let Some(normal) = self.toward(normal, viewer) else {
            return Side::Unknown;
        };
        self.place.side(normal, other, items)
    }

    /// `normal` or its opposite, the one that goes to the side of the camera. `None` if
    /// the plane is seen edge-on.
    fn toward(&self, normal: DVec3, viewer: &Viewer) -> Option<DVec3> {
        let toward = viewer.toward(self.place.center);
        let facing = normal.dot(toward);
        let is_edge_on = facing.abs() <= PARALLEL * toward.length();
        (!is_edge_on).then(|| normal * facing.signum())
    }

    fn is_flat(&self) -> bool {
        matches!(self.place.surface, Surface::Plane(_))
    }

    /// Whether some of what it has crosses some of what `other` has, where one is seen over the
    /// other and at least one of them covers something: neither can go first.
    fn crosses(&self, other: &Self, items: &[VItem], viewer: &Viewer) -> bool {
        let seen = |i: &usize| {
            let item = &items[*i];
            let depths = points(item).map(|p| viewer.nearness(p));
            let depths = depths.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], z| {
                [lo.min(z), hi.max(z)]
            });
            (item, viewer.frame_box(std::iter::once(item)), depths)
        };
        let is_across = |plane: &Self, item: &VItem| match plane.place.surface {
            Surface::Plane(normal) => {
                matches!(plane.place.side_of(normal, points(item)), Side::Both(_))
            }
            _ => true,
        };
        let theirs: Vec<_> = other.drawn.iter().map(seen).collect();
        self.drawn
            .iter()
            .map(seen)
            .any(|(a, (a_lo, a_hi), [a_far, a_near])| {
                theirs.iter().any(|(b, (b_lo, b_hi), [b_far, b_near])| {
                    let is_solid = |v: &VItem| is_in_scene(v) && fades_whole(v);
                    let fade_as_one =
                        a.fading.is_some() && a.fading == b.fading && (is_solid(a) || is_solid(b));
                    (covers(a) || covers(b))
                        && !fade_as_one
                        && a_lo.cmple(*b_hi).all()
                        && b_lo.cmple(a_hi).all()
                        && a_far + STEP < *b_near
                        && b_far + STEP < a_near
                        && is_across(self, b)
                        && is_across(other, a)
                })
            })
    }

    /// Whether what it has faces the camera from the same point.
    fn is_label(&self, items: &[VItem]) -> bool {
        matches!(self.place.surface, Surface::Point)
            && self.drawn.iter().all(|i| faces_from(&items[*i]).is_some())
    }
}

/// The groups of a layer as they are seen.
struct Seen<'a> {
    groups: &'a [Group],
    items: &'a [VItem],
    viewer: &'a Viewer,
    /// The box of each in the frame.
    boxes: Vec<(DVec2, DVec2)>,
    /// What each flat one covers in the frame, if some label has needed it.
    hulls: Vec<Option<Hull>>,
}

impl<'a> Seen<'a> {
    fn new(groups: &'a [Group], items: &'a [VItem], viewer: &'a Viewer) -> Self {
        let of = |g: &Group| viewer.frame_box(g.drawn.iter().map(|i| &items[*i]));
        Self {
            groups,
            items,
            viewer,
            boxes: groups.iter().map(of).collect(),
            hulls: Vec::new(),
        }
    }

    fn overlap(&self, a: usize, b: usize) -> bool {
        let ((a_lo, a_hi), (b_lo, b_hi)) = (self.boxes[a], self.boxes[b]);
        a_lo.cmple(b_hi).all() && b_lo.cmple(a_hi).all()
    }

    /// The convex hull in the frame of a group, or nothing if a part of it is behind the
    /// camera.
    fn hull(&mut self, group: usize) -> &Hull {
        if self.hulls.is_empty() {
            self.hulls.resize_with(self.groups.len(), || None);
        }
        self.hulls[group].get_or_insert_with(|| {
            let drawn = self.groups[group].drawn.iter();
            let points = drawn.flat_map(|i| points(&self.items[*i]));
            let seen = points.map(|p| Some(self.viewer.see(p)?.0));
            Hull::new(seen.collect::<Option<_>>().unwrap_or_default())
        })
    }

    /// At which side of the plane of the group `flat` the group `label` is, which faces
    /// the camera. `None` if they do not overlap in the frame.
    ///
    /// That is the side where its pivot is, if it is seen inside the figure. If not, the
    /// plane may pass between the pivot and what is over the figure, so it is the side of
    /// the point of the label that is nearest to the pivot where they overlap.
    fn side_of_label(&mut self, flat: usize, label: usize) -> Option<Side> {
        let (groups, items, viewer) = (self.groups, self.items, self.viewer);
        let of_strokes = groups[flat].drawn.iter().map(|i| pad(&items[*i]));
        let border = of_strokes.fold(0.0, f64::max);
        let (lo, hi) = self.boxes[label];
        let mut at = groups[label].place.center;
        if let Some((pivot, w)) = viewer.see(at) {
            let hull = self.hull(flat);
            if !hull.is_empty() {
                let nearest = hull.nearest(pivot, [lo - border, hi + border])?;
                let off = (nearest - pivot) * (w / viewer.scale);
                at += viewer.axes * off.extend(0.0);
            }
        }
        let flat = &groups[flat];
        let Surface::Plane(normal) = flat.place.surface else {
            return Some(Side::Unknown);
        };
        let normal = flat.toward(normal, viewer);
        Some(normal.map_or(Side::Unknown, |normal| {
            flat.place.side_of(normal, std::iter::once(at))
        }))
    }
}

/// Which of two groups goes before the other.
#[derive(Clone, Copy, Debug)]
struct Edge {
    first: usize,
    second: usize,
    /// Whether it is known from their planes. If not, it is only a good choice.
    firm: bool,
}

/// How `a` and `b` have to be drawn, or `None` if it does not matter.
fn compare(seen: &mut Seen, [a, b]: [usize; 2]) -> Option<Edge> {
    let (items, viewer) = (seen.items, seen.viewer);
    let (one, two) = (&seen.groups[a], &seen.groups[b]);
    if one.plane == two.plane {
        // Parts of one group. They only touch at the plane that divides them, so
        // either can go first. But strokes reach past their points: if something
        // else has to go between two parts, a stroke at the border may be over an
        // item of the other part that was added later. If not, they are normally
        // drawn as if they had not been divided.
        return None;
    }
    let edge = |a_first, firm| {
        let (first, second) = if a_first { (a, b) } else { (b, a) };
        Some(Edge {
            first,
            second,
            firm,
        })
    };
    let one_is_flat = one.is_flat() && two.is_label(items);
    if one_is_flat || two.is_flat() && one.is_label(items) {
        let (flat, label) = if one_is_flat { (a, b) } else { (b, a) };
        match seen.side_of_label(flat, label)? {
            Side::Near => return edge(one_is_flat, true),
            Side::Far => return edge(!one_is_flat, true),
            _ => {}
        }
    }
    let of_two = one.side(two, items, viewer);
    let of_one = two.side(one, items, viewer);
    let one_hides = of_two != Side::Near && of_one != Side::Far;
    let two_hides = of_one != Side::Near && of_two != Side::Far;
    match (one_hides, two_hides) {
        (false, false) => return None,
        (false, true) => return edge(true, true),
        (true, false) => return edge(false, true),
        (true, true) => {}
    }
    let by_add = one.drawn[0] < two.drawn[0];
    if !one.is_flat() && !two.is_flat() {
        // The difference is what is rounded. If each distance were, two that
        // change together would be the same and not in turns.
        let nearer = viewer.nearness(one.middle) - viewer.nearness(two.middle);
        let is_behind = if nearer.abs() < STEP {
            by_add
        } else {
            nearer < 0.0
        };
        return edge(is_behind, false);
    }
    let one_is_larger = if one.is_flat() != two.is_flat() {
        one.is_flat()
    } else if one.size > two.size * (1.0 + LARGER) {
        true
    } else if two.size > one.size * (1.0 + LARGER) {
        false
    } else {
        by_add
    };
    let smaller = if one_is_larger { of_two } else { of_one };
    match smaller {
        // the larger goes before what is in front of it
        Side::Both(side) if side > BAND => edge(one_is_larger, false),
        Side::Both(side) if side < -BAND => edge(!one_is_larger, false),
        _ => edge(by_add, false),
    }
}

/// The items of `groups`, from back to front.
fn back_to_front(groups: &[Group], items: &[VItem], viewer: &Viewer) -> Order {
    let all_in = |items: Vec<usize>| Order {
        items,
        crossing: Vec::new(),
    };
    if groups.len() < 2 {
        return all_in((0..items.len()).collect());
    }
    let nearness: Vec<f64> = groups.iter().map(|g| viewer.nearness(g.middle)).collect();
    let farthest = |a: &usize, b: &usize| {
        let by_add = || groups[*a].drawn[0].cmp(&groups[*b].drawn[0]);
        nearness[*a].total_cmp(&nearness[*b]).then_with(by_add)
    };
    let mut left: Vec<usize> = (0..groups.len()).collect();
    if groups.len() > MAX_GROUPS {
        left.sort_by(farthest);
        let members = left.iter().flat_map(|g| &groups[*g].members);
        return all_in(members.copied().collect());
    }

    let mut seen = Seen::new(groups, items, viewer);
    let mut edges = Vec::new();
    let mut knots = Knots::new(groups.len());
    for a in 0..groups.len() {
        for b in a + 1..groups.len() {
            // without this there would be cycles that nobody sees
            if seen.overlap(a, b)
                && let Some(edge) = compare(&mut seen, [a, b])
            {
                edges.push(edge);
                if !edge.firm && groups[a].crosses(&groups[b], items, viewer) {
                    knots.join(a, b);
                }
            }
        }
    }

    left.sort_by_key(|g| groups[*g].drawn[0]);
    let mut graph = Graph::new(groups.len());
    edges.iter().for_each(|e| graph.add(*e));
    let sorted = graph.sort(left.clone(), |g| groups[g].plane, farthest);
    let mut order = all_in(Vec::with_capacity(items.len()));
    if !knots.any {
        order.add(groups, &sorted);
        return order;
    }

    // each knot is as one group, with what has to go between two of its own
    knots.close(&edges);
    let mut graph = Graph::new(groups.len());
    for e in &edges {
        let (first, second) = (knots.of[e.first], knots.of[e.second]);
        if first != second {
            graph.add(Edge {
                first,
                second,
                firm: e.firm,
            });
        }
    }
    let mut heads = Vec::new();
    for g in left {
        if !heads.contains(&knots.of[g]) {
            heads.push(knots.of[g]);
        }
    }
    let heads = graph.sort(heads, |g| groups[g].plane, farthest);
    let is_knot = |head: usize| knots.of.iter().filter(|of| **of == head).count() > 1;
    for run in heads.chunk_by(|a, b| !is_knot(*a) && !is_knot(*b)) {
        if !is_knot(run[0]) {
            order.add(groups, run);
            continue;
        }
        let own = sorted.iter().copied().filter(|g| knots.of[*g] == run[0]);
        let start = order.items.len();
        order.add(groups, &own.collect::<Vec<_>>());
        order.crossing.push(start..order.items.len());
    }
    order
}

impl Order {
    /// Adds the items of these groups, which are sorted.
    fn add(&mut self, groups: &[Group], sorted: &[usize]) {
        for parts in sorted.chunk_by(|a, b| groups[*a].plane == groups[*b].plane) {
            // with nothing between them, they are in the order they were added
            let start = self.items.len();
            let members = parts.iter().flat_map(|g| &groups[*g].members);
            self.items.extend(members);
            self.items[start..].sort_unstable();
        }
    }
}

/// Which groups have to be drawn together, because they cross each other.
struct Knots {
    /// One of those that go with each group, the same for all of them.
    of: Vec<usize>,
    /// Whether some do.
    any: bool,
}

impl Knots {
    fn new(count: usize) -> Self {
        Self {
            of: (0..count).collect(),
            any: false,
        }
    }

    fn join(&mut self, a: usize, b: usize) {
        let (keep, gone) = (self.of[a].min(self.of[b]), self.of[a].max(self.of[b]));
        for of in self.of.iter_mut().filter(|of| **of == gone) {
            *of = keep;
        }
        self.any = true;
    }

    /// Joins to a knot what goes after some of it and before some of it.
    fn close(&mut self, edges: &[Edge]) {
        let size = |own: &Self, head: usize| own.of.iter().filter(|of| **of == head).count();
        loop {
            let mut seen = std::collections::HashSet::new();
            let both = edges.iter().find(|e| {
                let (first, second) = (self.of[e.first], self.of[e.second]);
                let in_knot = size(self, first) > 1 || size(self, second) > 1;
                seen.insert((first, second));
                first != second && in_knot && seen.contains(&(second, first))
            });
            let Some(edge) = both else { return };
            self.join(edge.first, edge.second);
        }
    }
}

/// Some groups, a bit for each.
#[derive(Clone, Copy, Default)]
struct Set([u64; MAX_GROUPS / 64]);

impl Set {
    fn insert(&mut self, g: usize) {
        self.0[g / 64] |= 1 << (g % 64);
    }

    fn remove(&mut self, g: usize) {
        self.0[g / 64] &= !(1 << (g % 64));
    }

    fn has(&self, g: usize) -> bool {
        self.0[g / 64] >> (g % 64) & 1 == 1
    }

    fn meets(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    /// Takes out one that is in `other` too.
    fn take(&mut self, other: &Self) -> Option<usize> {
        let i = (0..self.0.len()).find(|i| self.0[*i] & other.0[*i] != 0)?;
        let g = i * 64 + (self.0[i] & other.0[i]).trailing_zeros() as usize;
        self.remove(g);
        Some(g)
    }
}

/// Which groups wait for which, for all reasons or only for firm ones.
struct Graph {
    /// Those that each group goes after.
    before: [Vec<Set>; 2],
    /// And those that it goes before.
    after: [Vec<Set>; 2],
}

const ANY: usize = 0;
const FIRM: usize = 1;

impl Graph {
    /// For `count` groups, up to [`MAX_GROUPS`].
    fn new(count: usize) -> Self {
        let none = || [ANY, FIRM].map(|_| vec![Set::default(); count]);
        Self {
            before: none(),
            after: none(),
        }
    }

    fn add(&mut self, edge: Edge) {
        let whys = if edge.firm { &[ANY, FIRM][..] } else { &[ANY] };
        for why in whys {
            self.after[*why][edge.first].insert(edge.second);
            self.before[*why][edge.second].insert(edge.first);
        }
    }

    /// All the groups, which `list` has in the order they were added, so that none
    /// goes before what it waits for if that is possible. Those with the same `plane`
    /// go together if they can.
    fn sort(
        &self,
        mut list: Vec<usize>,
        plane: impl Fn(usize) -> usize,
        farthest: impl Fn(&usize, &usize) -> Ordering,
    ) -> Vec<usize> {
        let mut left = Set::default();
        list.iter().for_each(|g| left.insert(*g));
        let mut sorted: Vec<usize> = Vec::with_capacity(list.len());
        while !list.is_empty() {
            // Any of those that wait for nobody will do. The first that was added, but
            // before it one of the same plane as the last, or else one of a plane
            // with no other part that waits.
            let is_ready = |g: &usize| !self.before[ANY][*g].meets(&left);
            let mut waits = Set::default();
            let waiting = list.iter().filter(|g| !is_ready(g));
            waiting.for_each(|g| waits.insert(plane(*g)));
            let last = sorted.last().map(|g| plane(*g));
            let goes_on = |g: &usize| Some(plane(*g)) == last && is_ready(g);
            let at = list.iter().position(goes_on);
            let at = at.or_else(|| list.iter().position(|g| !waits.has(plane(*g))));
            let at = at.or_else(|| list.iter().position(is_ready));
            let at = at.unwrap_or_else(|| {
                // Only those of a cycle that waits for nobody else. The edges that
                // are not firm are the first to go.
                let cycle = self.source(&list, left, ANY);
                let cycle_waits = |g: &usize| self.before[FIRM][*g].meets(&cycle);
                let within = || list.iter().copied().filter(|g| cycle.has(*g));
                let free = within().filter(|g| !cycle_waits(g)).min_by(&farthest);
                let next = free.or_else(|| {
                    let firm = self.source(&list, cycle, FIRM);
                    within().filter(|g| firm.has(*g)).min_by(&farthest)
                });
                list.iter().position(|g| Some(*g) == next).unwrap_or(0)
            });
            let next = list.remove(at);
            left.remove(next);
            sorted.push(next);
        }
        sorted
    }

    /// Some of the groups in `among` that all wait for each other, directly or not,
    /// and for no other of them. `list` has them all, and maybe others.
    fn source(&self, list: &[usize], among: Set, why: usize) -> Set {
        // moves what is reached from `from` out of `unseen`
        let flood = |from: usize, unseen: &mut Set, edges: &[Set]| {
            let mut found = Set::default();
            let mut next = vec![from];
            unseen.remove(from);
            while let Some(g) = next.pop() {
                found.insert(g);
                while let Some(to) = unseen.take(&edges[g]) {
                    next.push(to);
                }
            }
            found
        };
        // Whoever makes the last one wait has not been seen before it, so it is
        // seen from it: they wait for each other.
        let mut unseen = among;
        let mut last = None;
        for g in list {
            if unseen.has(*g) {
                flood(*g, &mut unseen, &self.after[why]);
                last = Some(*g);
            }
        }
        let mut among = among;
        last.map_or(among, |g| flood(g, &mut among, &self.before[why]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What can be reached from each group by some edges.
    fn reach(count: usize, edges: &[Edge]) -> Vec<Vec<bool>> {
        let mut to = vec![vec![false; count]; count];
        for e in edges {
            to[e.first][e.second] = true;
        }
        for k in 0..count {
            for a in 0..count {
                for b in 0..count {
                    to[a][b] |= to[a][k] && to[k][b];
                }
            }
        }
        to
    }

    #[test]
    fn only_cycles_are_out_of_order() {
        let mut seed = 1_u64;
        let mut random = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as usize % n
        };
        let (mut kept, mut broken) = (0, 0);
        for _ in 0..3000 {
            let count = 2 + random(9);
            let plane: Vec<usize> = (0..count).map(|_| random(count)).collect();
            let mut edges = Vec::new();
            let mut graph = Graph::new(count);
            for a in 0..count {
                for b in 0..a {
                    let (first, second) = if random(2) == 0 { (a, b) } else { (b, a) };
                    let firm = random(2) == 0;
                    if random(5) < 2 && plane[a] != plane[b] {
                        edges.push(Edge {
                            first,
                            second,
                            firm,
                        });
                        graph.add(edges[edges.len() - 1]);
                    }
                }
            }
            let distance: Vec<usize> = (0..count).map(|_| random(4)).collect();
            let farthest = |a: &usize, b: &usize| (distance[*a], a).cmp(&(distance[*b], b));
            let sorted = graph.sort((0..count).collect(), |g| plane[g], farthest);
            let mut all = sorted.clone();
            all.sort_unstable();
            assert!(all.into_iter().eq(0..count));

            let any = reach(count, &edges);
            let firm: Vec<Edge> = edges.iter().copied().filter(|e| e.firm).collect();
            let firm = reach(count, &firm);
            let at = |g| sorted.iter().position(|s| *s == g);
            for e in &edges {
                let cycles = if e.firm { &firm } else { &any };
                if at(e.first) < at(e.second) {
                    kept += 1;
                } else {
                    broken += 1;
                    assert!(cycles[e.second][e.first], "{e:?} in {edges:?}: {sorted:?}");
                }
            }
        }
        assert!(kept > 10_000 && broken > 100, "{kept}, {broken}");
    }
}
