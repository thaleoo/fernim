//! What a text looks like now, to put other words in its place.
//!
//! The scene edits the tree of an item directly, so the item is not told about it. The tree is
//! compared with the text as it was set.

use crate::compile::Typeset;
use crate::item::apply_t2c;
use crate::plane::{Plane, Slot, fit};
use fernim_core::item::{Paint, Stroke, VItem};
use fernim_core::math::color::Color;
use glam::{DVec3, Vec3};

/// Where a text is.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    /// Takes the text as it was set to where it is.
    pub(crate) map: Plane,
    /// Whether the points are those of the text, moved, and not of something else.
    pub(crate) is_own: bool,
    /// Where the first baseline starts, before `map`. `None` if the text draws nothing and
    /// does not know where it is.
    pub(crate) start: Option<Vec3>,
}

impl Seen {
    /// Where the text `set`, with its first baseline at `start`, is if its root is `root` now.
    pub(crate) fn new(set: &Typeset, start: Option<Vec3>, root: &VItem) -> Self {
        let slot = |outline| Slot { outline, x: 0.0 };
        let slots: Vec<Slot> = set.root.children.iter().map(slot).collect();
        let own = fit(&slots, root.own_children());
        match (own, marked(set, root)) {
            (Some(map), _) => Self {
                map,
                is_own: true,
                start,
            },
            (None, Some(map)) => Self {
                map,
                is_own: false,
                start: Some(Vec3::ZERO),
            },
            (None, None) => Self {
                map: from_box(set, root),
                is_own: false,
                start,
            },
        }
    }

    pub(crate) fn at(&self, p: Vec3) -> Vec3 {
        self.map.at(p.truncate().as_dvec2()).as_vec3()
    }

    /// Leaves in `root`, which draws nothing, where its first baseline would be, for
    /// [`marked`].
    pub(crate) fn mark(&self, root: &mut VItem) {
        if let Some(start) = self.start {
            root.marks = [Vec3::ZERO, Vec3::X, Vec3::Y]
                .map(|p| self.at(start + p))
                .into();
        }
    }
}

/// The plane that the marks of a text that draws nothing say, with the start of the first
/// baseline at its origin.
fn marked(set: &Typeset, root: &VItem) -> Option<Plane> {
    let [origin, x, y] = root.marks[..] else {
        return None;
    };
    let is_empty =
        set.root.children.is_empty() && root.family().iter().all(|v| v.points.is_empty());
    let [origin, x, y] = [origin, x, y].map(|p| p.as_dvec3());
    is_empty.then(|| Plane {
        origin,
        x: x - origin,
        y: y - origin,
    })
}

/// The text with the center and the height of the box of `root`, or with its own if there
/// are none.
fn from_box(set: &Typeset, root: &VItem) -> Plane {
    let (center, height) = match root.bounding_box() {
        Some((lo, hi)) if lo.is_finite() && hi.is_finite() => ((lo + hi) * 0.5, hi.y - lo.y),
        _ => (Vec3::ZERO, 0.0),
    };
    let natural = set.root.height();
    let scale = if natural > 0.0 && height > 0.0 {
        f64::from(height / natural)
    } else {
        1.0
    };
    Plane {
        origin: center.as_dvec3(),
        x: DVec3::X * scale,
        y: DVec3::Y * scale,
    }
}

/// The options that color a text: the color of all of it, and that of some words.
#[derive(Clone, Copy)]
pub(crate) struct Colors<'a> {
    pub(crate) base: Color,
    pub(crate) pairs: &'a [(String, Color)],
}

/// What was done to all the letters of a text, over what its options give.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub(crate) paint: Option<Paint>,
    opacity: Option<f32>,
    stroke: Option<Stroke>,
    /// How many of the pairs, from the first one, `stroke` was set over. The pairs that came
    /// later color it.
    pairs_under_stroke: usize,
    pub(crate) backdrop: Option<Option<Stroke>>,
}

impl Look {
    /// That of the text `set`, which is at `seen`, if its root is `root` now, and whether it
    /// was painted over the pairs of `colors`. The text had the look `last`, in the scene,
    /// when it was made: it is still that of the letters it does not have.
    pub(crate) fn new(
        set: &Typeset,
        colors: Colors,
        last: &Self,
        seen: &Seen,
        root: &VItem,
    ) -> (Self, bool) {
        let pieces = root.own_children();
        let was = &set.root.children;
        // what has no fill, as a frame around the text, does not count
        let has_fill = |&i: &usize| {
            let as_set = if seen.is_own { &was[i] } else { &pieces[i] };
            as_set.fill.opacity > 0.0
        };
        let letters: Vec<usize> = (0..pieces.len()).filter(has_fill).collect();
        if letters.is_empty() {
            return (last.clone(), false);
        }

        let selected = selected(set, colors.pairs);
        let mut as_made = set.clone();
        last.give(&mut as_made, colors);
        let as_made = &as_made.root.children;
        let is_same_text = pieces.len() == was.len();

        let is_selected = |i: usize| is_same_text && selected[i];
        let is_repainted = |i: usize| !is_same(&pieces[i].fill.paint, &as_made[i].fill.paint);
        let has_paint =
            |i: usize| is_selected(i) || is_same_text && !is_near(&was[i].fill.paint, colors.base);
        let paints = |i: usize| &pieces[i].fill.paint;
        let (paint, over) = whole(&letters, paints, has_paint, is_repainted);
        let is_new = |p: &Paint| last.paint.is_some() || !is_near(p, colors.base);
        let paint = paint.filter(is_new).or_else(|| last.paint.clone());
        let is_over = |&i: &usize| is_selected(i) && is_repainted(i);
        let is_over_pairs = seen.is_own && over && letters.iter().any(is_over);

        let mut look = Self {
            paint,
            opacity: common(letters.iter().map(|&i| &pieces[i].fill.opacity)).or(last.opacity),
            stroke: None,
            pairs_under_stroke: 0,
            backdrop: None,
        };
        if seen.is_own {
            let is_redrawn = |i: usize| {
                let (now, made) = (&pieces[i].stroke, &as_made[i].stroke);
                let is_seen = now.width > 0.0;
                now.width != made.width || is_seen && !is_same(&now.paint, &made.paint)
            };
            let has_stroke = |i: usize| selected[i] || was[i].stroke.width > 0.0;
            let (stroke, over) = whole(&letters, |i| &pieces[i].stroke, has_stroke, is_redrawn);
            look.stroke = stroke.or_else(|| last.stroke.clone());
            let is_over = over && letters.iter().any(|&i| selected[i] && is_redrawn(i));
            look.pairs_under_stroke = match (is_over_pairs, is_over) {
                // there are none any more
                (true, _) => 0,
                (false, true) => colors.pairs.len(),
                (false, false) => last.pairs_under_stroke,
            };
            let backdrops = letters.iter().map(|&i| &pieces[i].backdrop);
            look.backdrop = common(backdrops).or_else(|| last.backdrop.clone());
        }
        (look, is_over_pairs)
    }

    /// Gives it to `new`, that was set with the base of `colors`, and then the pairs. What its
    /// source paints or outlines by itself stays so.
    pub(crate) fn give(&self, new: &mut Typeset, colors: Colors) {
        let is_bare = |v: &VItem| v.stroke.width == 0.0;
        let bare: Vec<bool> = new.root.children.iter().map(is_bare).collect();
        let is_filled = |v: &VItem| v.fill.opacity > 0.0;
        let filled: Vec<bool> = new.root.children.iter().map(is_filled).collect();
        if let Some(paint) = &self.paint {
            for v in new.root.children.iter_mut().filter(|v| is_filled(v)) {
                if is_near(&v.fill.paint, colors.base) {
                    v.fill.paint = paint.clone();
                }
            }
        }
        let under = self.pairs_under_stroke.min(colors.pairs.len());
        let (under, over) = colors.pairs.split_at(under);
        apply_t2c(new, under);
        if let Some(stroke) = &self.stroke {
            let pieces = new.root.children.iter_mut().zip(bare);
            for (v, _) in pieces.filter(|(_, is_bare)| *is_bare) {
                v.stroke = stroke.clone();
            }
        }
        apply_t2c(new, over);
        // after the pairs, which leave alone a fill that is not seen
        if let Some(opacity) = self.opacity {
            let pieces = new.root.children.iter_mut().zip(filled);
            for (v, _) in pieces.filter(|(_, is_filled)| *is_filled) {
                v.fill.opacity = opacity;
            }
        }
    }

    /// Gives the backdrop to `new`.
    pub(crate) fn give_backdrop(&self, new: &mut Typeset) {
        if let Some(backdrop) = &self.backdrop {
            for v in &mut new.root.children {
                v.backdrop = backdrop.clone();
            }
        }
    }

    /// The same look with its gradients measured from the start of the first line of the
    /// text at `seen`, to keep it while the text moves.
    pub(crate) fn in_text(&self, seen: &Seen) -> Self {
        let start = seen.start.unwrap_or_default();
        self.moved(&|p| match seen.map.before(p.as_dvec3()) {
            Some(q) => q.as_vec2().extend(0.0) - start,
            None => Vec3::ZERO,
        })
    }

    /// The opposite of [`in_text`](Self::in_text).
    pub(crate) fn in_scene(&self, seen: &Seen) -> Self {
        let start = seen.start.unwrap_or_default();
        self.moved(&|p| seen.at(start + p))
    }

    /// The same look with its gradients `factor` times as large, from the origin.
    pub(crate) fn scaled(&self, factor: f32) -> Self {
        self.moved(&|p| p * factor)
    }

    fn moved(&self, f: &impl Fn(Vec3) -> Vec3) -> Self {
        let paint = |paint: &Paint| {
            // the gradients of an item go with it
            let mut v = VItem::empty();
            v.fill.paint = paint.clone();
            v.map_points(f);
            v.fill.paint
        };
        let stroke = |s: &Stroke| {
            let mut s = s.clone();
            s.paint = paint(&s.paint);
            s
        };
        Self {
            paint: self.paint.as_ref().map(paint),
            opacity: self.opacity,
            stroke: self.stroke.as_ref().map(stroke),
            pairs_under_stroke: self.pairs_under_stroke,
            backdrop: self.backdrop.as_ref().map(|b| b.as_ref().map(stroke)),
        }
    }
}

/// Which pieces the `pairs` select.
fn selected(set: &Typeset, pairs: &[(String, Color)]) -> Vec<bool> {
    let mut selected = vec![false; set.root.children.len()];
    for (pattern, _) in pairs {
        for i in set.pieces_for(pattern) {
            selected[i] = true;
        }
    }
    selected
}

/// What was given to all the `letters` as a whole, if it is one thing, and whether it was over
/// those that have something of their own. If it was not, these do not count.
fn whole<'a, T: Clone + PartialEq + 'a>(
    letters: &[usize],
    value: impl Fn(usize) -> &'a T,
    has_own: impl Fn(usize) -> bool,
    is_changed: impl Fn(usize) -> bool,
) -> (Option<T>, bool) {
    if letters.iter().any(|&i| has_own(i) && is_changed(i))
        && let Some(all) = common(letters.iter().map(|&i| value(i)))
    {
        return (Some(all), true);
    }
    let others = letters.iter().filter(|&&i| !has_own(i));
    (common(others.map(|&i| value(i))), false)
}

/// What all of them are, if there are some and they are the same.
fn common<'a, T: Clone + PartialEq + 'a>(mut all: impl Iterator<Item = &'a T>) -> Option<T> {
    let first = all.next()?;
    all.all(|v| v == first).then(|| first.clone())
}

/// Whether `paint` is `base` everywhere, but for the rounding of Typst.
fn is_near(paint: &Paint, base: Color) -> bool {
    let Paint::Solid(c) = paint else {
        return false;
    };
    let pairs = [(c.0, base.0), (c.1, base.1), (c.2, base.2), (c.3, base.3)];
    pairs
        .iter()
        .all(|(a, b)| (a - b.clamp(0.0, 1.0)).abs() < 1e-3)
}

/// Whether both are the same, but for the rounding of Typst.
fn is_same(a: &Paint, b: &Paint) -> bool {
    match b {
        Paint::Solid(b) => is_near(a, *b),
        b => a == b,
    }
}
