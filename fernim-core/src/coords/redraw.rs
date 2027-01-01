//! Drawing again, for a new range, what was drawn from functions.
//!
//! A drawing can be edited as any other item, so before it is replaced we have
//! to know what was done to it. If it was moved or half drawn at most, the new
//! one is moved and cut in the same way. If not, it has become something else
//! and can only be stretched.
//!
//! Two marks at corners of the box of the axes tell: they move with the points,
//! and drawing only a part leaves them. So they give the shift, and if they
//! moved differently it was not only a shift. The points alone cannot tell half
//! a line from a line made shorter. What the marks do not see, such as a
//! morph or a part that was edited, the points do.

use super::{CoordChange, CoordMap};
use crate::anim::partial_points;
use crate::item::{Kind, VItem, for_family_mut};
use crate::math::bezier::subdivide_bezier;
use crate::math::expr::Expr;
use glam::Vec3;

/// Something drawn from functions, on any coordinates.
pub(crate) trait Drawing: Send + Sync {
    /// The drawing where `map` says, or `None` if it cannot be made there.
    /// Equal maps have to give equal drawings.
    fn draw(&self, map: &CoordMap) -> Option<VItem>;

    /// Whether the drawing after `change`, which leaves the scales of the axes as they are, is
    /// not the old one stretched.
    fn needs_redraw(&self, change: &CoordChange) -> bool;

    /// Whether the colors are part of the drawing too, and change when it is drawn again. Those
    /// that somebody has changed stay.
    fn repaints(&self) -> bool {
        false
    }

    /// The function that it shows, if it was given as text.
    fn expr(&self) -> Option<&Expr> {
        None
    }

    /// How it is in a file. `None` if it is drawn from a closure.
    #[cfg(feature = "files")]
    fn saved(&self) -> Option<super::on_axes::Saved> {
        None
    }
}

/// Moves `root`, made from `drawing`, with the axes: draws it again if it needs
/// it and is still what `drawing` gives, and stretches it if not.
pub(crate) fn follow(root: &mut VItem, drawing: &dyn Drawing, change: &CoordChange) {
    let is_other = change.changes_scales() || drawing.needs_redraw(change);
    if is_other && redraw(root, drawing, change) {
        return;
    }
    // The marks go to the new corners, not to the coordinates of the old ones,
    // and stay as far from them as they were.
    let moved = moves(root, change.from());
    root.map_points(&|p| change.apply(p));
    if let Some(moved) = moved {
        let corners = change.to().corners();
        root.marks = (0..2)
            .map(|i| corners[i] + change.apply_vector(moved[i]))
            .collect();
    }
}

/// Draws `root` again after `change`, keeping its style, its shift and how much
/// of it is drawn. Returns `false`, and leaves it as it is, if it is no longer
/// what `drawing` gives.
fn redraw(root: &mut VItem, drawing: &dyn Drawing, change: &CoordChange) -> bool {
    let Some(whole) = drawing.draw(change.from()) else {
        return false;
    };
    let Some(edits) = Edits::find(root, &whole, change.from()) else {
        return false;
    };
    let Some(new) = drawing.draw(change.to()).filter(|n| same_tree(root, n)) else {
        return false;
    };
    if drawing.repaints() {
        repaint(root, &whole, &new);
    }
    let shift = change.apply_vector(edits.shift);
    for_family_mut(root, &mut |v| v.move_references(&|p| change.apply(p)));
    replace(root, new, shift, &mut edits.drawn.into_iter());
    root.marks = change.to().corners().map(|c| c + shift).to_vec();
    true
}

/// Gives `v` the colors of `new`, where it still has those of `whole`.
fn repaint(v: &mut VItem, whole: &VItem, new: &VItem) {
    if v.fill.paint == whole.fill.paint {
        v.fill.paint = new.fill.paint.clone();
    }
    if v.stroke.paint == whole.stroke.paint {
        v.stroke.paint = new.stroke.paint.clone();
    }
    let children = whole.children.iter().zip(&new.children);
    for (v, (whole, new)) in v.children.iter_mut().zip(children) {
        repaint(v, whole, new);
    }
}

/// How far each mark of `root` is from its corner, or `None` if it has others.
fn moves(root: &VItem, map: &CoordMap) -> Option<[Vec3; 2]> {
    let marks: [Vec3; 2] = root.marks.as_slice().try_into().ok()?;
    let corners = map.corners();
    Some([marks[0] - corners[0], marks[1] - corners[1]])
}

/// What has been done to a drawing, apart from its style.
struct Edits {
    shift: Vec3,
    /// How much of each member of the family is drawn, from 0 to 1.
    drawn: Vec<f32>,
}

/// Points this near, as a fraction of the box of the axes plus their distance to
/// the origin, are the same: about a quarter of a pixel at most in the frame.
/// Moving a drawing many times, or a large zoom, leaves some rounding in it.
pub(crate) const NEAR: f32 = 1e-4;

/// The larger these are, the larger the rounding of their difference.
fn size(p: Vec3, q: Vec3) -> f32 {
    p.abs().max_element().max(q.abs().max_element())
}

/// How far apart the points of `a` and `b` are at most, as a fraction like
/// [`NEAR`]. Infinite if they do not have as many of them, of the same kinds.
pub(crate) fn distance(a: &VItem, b: &VItem, map: &CoordMap) -> f32 {
    let (x, y) = (a.family(), b.family());
    let pairs = || x.iter().zip(&y);
    if !same_tree(a, b) || pairs().any(|(v, w)| v.points.len() != w.points.len()) {
        return f32::INFINITY;
    }
    let extent = map.extent();
    pairs()
        .flat_map(|(v, w)| v.points.iter().zip(&w.points))
        .map(|(p, q)| (*p - *q).abs().max_element() / (extent + size(*p, *q)))
        .fold(0.0, f32::max)
}

impl Edits {
    /// How `root` was made from `whole`, or `None` if there is more to it than
    /// a shift and a cut.
    fn find(root: &VItem, whole: &VItem, map: &CoordMap) -> Option<Self> {
        if !same_tree(root, whole) {
            return None;
        }
        let extent = map.extent();
        let [first, last] = moves(root, map)?;
        let near =
            |p: Vec3, q: Vec3, size: f32| (p - q).abs().max_element() <= NEAR * (extent + size);
        let far = root.marks.iter().map(|m| m.abs().max_element());
        let shifted = near(first, last, far.fold(0.0, f32::max));
        // Rounding must not become a shift: a zoom would enlarge it.
        let shift = if !shifted || near(first, Vec3::ZERO, 0.0) {
            Vec3::ZERO
        } else {
            first
        };
        let (now, whole) = (root.family(), whole.family());
        // What has no points has no shape to lose.
        if !shifted && whole.iter().any(|w| !w.points.is_empty()) {
            return None;
        }
        // a hole in a surface is one wherever it is
        let hole = |p: Vec3| !p.is_finite();
        let same = |p: Vec3, q: Vec3| near(p - shift, q, size(p, q)) || hole(p) && hole(q);
        let drawn = now.iter().zip(&whole).map(|(n, w)| {
            let fits = starts_like(n, w);
            fits.then(|| match n.kind {
                Kind::Curves => drawn_part(&n.points, &w.points, &same),
                _ => shown_part(&n.points, &w.points, &same),
            })?
        });
        let drawn = drawn.collect::<Option<_>>()?;
        Some(Self { shift, drawn })
    }
}

/// Whether both families have the same shape, with points of the same kinds.
fn same_tree(a: &VItem, b: &VItem) -> bool {
    a.kind.compatible(&b.kind)
        && a.children.len() == b.children.len()
        && a.children
            .iter()
            .zip(&b.children)
            .all(|(x, y)| same_tree(x, y))
}

/// Whether the subpaths of `v` are the first ones of `whole`, or its points can be, if they are
/// not those of curves.
fn starts_like(v: &VItem, whole: &VItem) -> bool {
    let n = v.points.len();
    match v.kind {
        Kind::Curves => {}
        // only some of the first ones may be there
        Kind::Dots { .. } => return n <= whole.points.len(),
        // the triangles say how much of it is there
        _ => return n == whole.points.len(),
    }
    let starts = whole.subpath_starts.iter().filter(|&&s| s == 0 || s < n);
    n.is_multiple_of(4) && n <= whole.points.len() && starts.eq(&v.subpath_starts)
}

/// How much of `whole` there is in `points`, or `None` if it is not its
/// beginning according to `same`.
fn drawn_part(points: &[Vec3], whole: &[Vec3], same: &impl Fn(Vec3, Vec3) -> bool) -> Option<f32> {
    let same_all = |p: &[Vec3], q: &[Vec3]| p.iter().zip(q).all(|(p, q)| same(*p, *q));
    let count = points.len() / 4;
    let Some(last) = count.checked_sub(1) else {
        return Some(if whole.is_empty() { 1.0 } else { 0.0 });
    };
    let total = (whole.len() / 4) as f32;
    if same_all(points, whole) {
        return Some(count as f32 / total);
    }
    // The last curve is cut: its first handle has been shortened as much.
    let (cut, curve) = (&points[4 * last..], whole[4 * last..].first_chunk()?);
    let (handle, full) = (cut[1] - cut[0], (curve[1] - curve[0]).as_dvec3());
    let part = handle.as_dvec3().dot(full) / full.length_squared().max(f64::MIN_POSITIVE);
    let part = part.clamp(0.0, 1.0) as f32;
    let expected = subdivide_bezier(curve, part).0;
    let fits = same_all(&points[..4 * last], whole) && same_all(cut, &expected);
    fits.then(|| (last as f32 + part) / total)
}

/// How many of the points of `whole` there are in `points`, as a fraction, or `None` if they are
/// not the first ones.
fn shown_part(points: &[Vec3], whole: &[Vec3], same: &impl Fn(Vec3, Vec3) -> bool) -> Option<f32> {
    let fits = points.iter().zip(whole).all(|(p, q)| same(*p, *q));
    fits.then(|| points.len() as f32 / whole.len().max(1) as f32)
}

/// Gives `v` the points of `new`, shifted and cut, and nothing else of it.
fn replace(v: &mut VItem, mut new: VItem, shift: Vec3, drawn: &mut impl Iterator<Item = f32>) {
    let drawn_here = drawn.next().unwrap_or(1.0);
    partial_points(&mut new, drawn_here);
    if let Kind::Dots { .. } = new.kind {
        let shown = f64::from(drawn_here) * new.points.len() as f64;
        new.points.truncate(shown.round() as usize);
    }
    v.points = new.points;
    v.subpath_starts = new.subpath_starts;
    for p in &mut v.points {
        *p += shift;
    }
    for (c, new) in v.children.iter_mut().zip(new.children) {
        replace(c, new, shift, drawn);
    }
}
