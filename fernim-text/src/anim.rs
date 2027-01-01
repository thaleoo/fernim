//! [`TransformMatchingStrings`].

use crate::frame::PieceKind;
use crate::select::{HasPieces, no_match};
use fernim_core::anim::Animation;
#[cfg(feature = "files")]
use fernim_core::file::{NotSaved, Registry, SavedAnimation, Value, Written, value, written};
use fernim_core::item::{VItem, align_vitems_arc};
use fernim_core::math::check_arc;
use fernim_core::math::rate::Rate;
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use glam::Vec3;
#[cfg(feature = "files")]
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

/// Reads the animations of this module, of an item with pieces.
#[cfg(feature = "files")]
pub(crate) fn register(registry: &mut Registry) {
    crate::typing::register(registry);
    registry.library_animation::<TransformMatchingStrings>(|v| {
        TransformMatchingStrings::deserialize(v)
            .map(Animation::boxed)
            .map_err(|e| e.to_string())
    });
}

/// Which pieces of `a` go to which pieces of `b`.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchPlan {
    /// Pieces of `a` and the pieces of `b` they turn into: explicit pairs
    /// first, then the text in common, longest first, then what expressions
    /// such as fractions and roots draw around it.
    pub matched: Vec<(Vec<usize>, Vec<usize>)>,
    /// Pieces of `a` that fade out.
    pub unmatched_a: Vec<usize>,
    /// Pieces of `b` that fade in.
    pub unmatched_b: Vec<usize>,
}

/// One character of a source, whitespace excluded.
struct SourceChar {
    c: char,
    bytes: Range<usize>,
    /// Whether some match has already used it.
    used: bool,
}

struct Piece {
    /// Range in the source. A piece without one is never matched.
    bytes: Option<Range<usize>>,
    /// The same range counted in characters, whitespace excluded.
    span: Option<Range<usize>>,
    matched: bool,
}

/// What is left to match on one side.
struct Side {
    chars: Vec<SourceChar>,
    pieces: Vec<Piece>,
}

/// A part of the source that draws something of its own around the pieces of
/// what is inside: a fraction, its line; a root, its sign and its line.
struct Expression {
    bytes: Range<usize>,
    /// The pieces with exactly that range.
    pieces: Vec<usize>,
    /// Whether each one is a shape and not a glyph.
    shapes: Vec<bool>,
}

fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

impl Side {
    fn new(source: &str, ranges: impl IntoIterator<Item = Option<Range<usize>>>) -> Self {
        let chars: Vec<SourceChar> = source
            .char_indices()
            .filter(|(_, c)| !c.is_whitespace())
            .map(|(at, c)| SourceChar {
                c,
                bytes: at..at + c.len_utf8(),
                used: false,
            })
            .collect();
        let span = |r: &Range<usize>| {
            let start = chars.partition_point(|ch| ch.bytes.end <= r.start);
            let end = chars.partition_point(|ch| ch.bytes.start < r.end);
            (start < end).then_some(start..end)
        };
        let pieces = ranges
            .into_iter()
            .map(|bytes| Piece {
                span: bytes.as_ref().and_then(span),
                bytes,
                matched: false,
            })
            .collect();
        Self { chars, pieces }
    }

    fn of(item: &impl HasPieces) -> Self {
        let ranges = (0..item.count()).map(|i| item.range_of(i));
        Self::new(item.source_text(), ranges)
    }

    /// Open pieces whose byte range lies inside `bytes`, in piece order.
    fn open_in(&self, bytes: &Range<usize>) -> Vec<usize> {
        let inside = |p: &Piece| p.bytes.as_ref().is_some_and(|r| contains(bytes, r));
        (0..self.pieces.len())
            .filter(|&i| !self.pieces[i].matched && inside(&self.pieces[i]))
            .collect()
    }

    /// Uses up the text in `bytes` and returns the open pieces inside it.
    fn take_bytes(&mut self, bytes: &Range<usize>) -> Vec<usize> {
        for ch in &mut self.chars {
            ch.used |= contains(bytes, &ch.bytes);
        }
        let taken = self.open_in(bytes);
        for &i in &taken {
            self.pieces[i].matched = true;
        }
        taken
    }

    /// Uses up the characters in `run` and returns the open pieces inside it,
    /// sorted by position: two sides with the same text and spans give their
    /// pieces in the same order, wherever each one is drawn.
    fn take_run(&mut self, run: Range<usize>) -> Vec<usize> {
        let mut taken = Vec::new();
        for (i, p) in self.pieces.iter_mut().enumerate() {
            if let Some(span) = &p.span
                && !p.matched
                && contains(&run, span)
            {
                p.matched = true;
                taken.push((span.start, span.end, i));
            }
        }
        for ch in &mut self.chars[run] {
            ch.used = true;
        }
        taken.sort_unstable();
        taken.into_iter().map(|(_, _, i)| i).collect()
    }

    /// For each character, the lengths of the open pieces that start there,
    /// shortest first.
    fn lengths(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.chars.len()];
        for p in self.pieces.iter().filter(|p| !p.matched) {
            if let Some(span) = &p.span {
                out[span.start].push(span.len());
            }
        }
        for v in &mut out {
            v.sort_unstable();
        }
        out
    }

    /// The expressions with open pieces, by position. One that contains another
    /// comes first.
    fn expressions(&self, is_shape: impl Fn(usize) -> bool) -> Vec<Expression> {
        let mut own: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, p) in self.pieces.iter().enumerate() {
            if let Some(r) = p.bytes.as_ref().filter(|_| !p.matched) {
                own.entry((r.start, Reverse(r.end))).or_default().push(i);
            }
        }
        own.into_iter()
            .map(|((start, Reverse(end)), pieces)| Expression {
                bytes: start..end,
                shapes: pieces.iter().map(|&i| is_shape(i)).collect(),
                pieces,
            })
            .filter(|e| (0..self.pieces.len()).any(|i| self.is_within(i, e)))
            .collect()
    }

    /// Whether piece `i` is inside `e`, and is not one of its own.
    fn is_within(&self, i: usize, e: &Expression) -> bool {
        let bytes = self.pieces[i].bytes.as_ref();
        bytes.is_some_and(|r| contains(&e.bytes, r) && *r != e.bytes)
    }

    fn unmatched(&self) -> Vec<usize> {
        (0..self.pieces.len())
            .filter(|&i| !self.pieces[i].matched)
            .collect()
    }
}

/// The smallest length that is not equally often in both (sorted) lists, or
/// `usize::MAX` if they are the same.
fn first_difference(x: &[usize], y: &[usize]) -> usize {
    let common = x.iter().zip(y).take_while(|(p, q)| p == q).count();
    let at = |v: &[usize]| v.get(common).copied().unwrap_or(usize::MAX);
    at(x).min(at(y))
}

/// A run of `len` characters that starts at character `a` of one source and
/// `b` of the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Run {
    len: usize,
    a: usize,
    b: usize,
}

/// The longest valid match in the text that is still unused, whitespace
/// aside. Ties go to the earliest start in `a`, then in `b`.
///
/// A match is valid if its text holds open pieces at the same positions on
/// both sides, and it starts where one of them starts and ends where one
/// ends.
///
/// `row` is a buffer, so that repeated calls do not allocate it again.
fn longest_common(a: &Side, b: &Side, row: &mut Vec<usize>) -> Option<Run> {
    let (lengths_a, lengths_b) = (a.lengths(), b.lengths());
    let (n, m) = (a.chars.len(), b.chars.len());
    // At step `i`, `row[j]` is the length of the longest common run from
    // (i, j) that contains no piece without a partner on the other side. It
    // follows from the run at (i + 1, j + 1): one character longer, but
    // shorter than any unpaired piece that starts right here. That value is
    // still in `row[j + 1]` when `j` goes up, so one row is enough.
    row.clear();
    row.resize(m + 1, 0);
    // Whether some piece that starts at `i` or later ends at each position.
    let mut is_end = vec![false; n + 1];
    // The last such end up to each position; only valid if a piece starts at `i`.
    let mut last_end = vec![0; n + 1];
    let mut best = Run::default();
    for i in (0..n).rev() {
        let x = &a.chars[i];
        // No run includes this character, so ends past it do not matter either.
        if x.used {
            row.fill(0);
            continue;
        }
        let here = &lengths_a[i];
        if !here.is_empty() {
            for len in here {
                is_end[i + len] = true;
            }
            for e in i + 1..=n {
                last_end[e] = if is_end[e] { e } else { last_end[e - 1] };
            }
        }
        for j in 0..m {
            let y = &b.chars[j];
            if x.c != y.c || y.used {
                row[j] = 0;
                continue;
            }
            row[j] = (row[j + 1] + 1).min(first_difference(here, &lengths_b[j]) - 1);
            if here.first().is_some_and(|&shortest| shortest <= row[j]) {
                // Every piece in the run is paired, so it is enough to look at
                // where those of `a` end.
                let len = last_end[i + row[j]] - i;
                // `i` goes down, so on a tie the later one starts earlier.
                if len > best.len || (len == best.len && i < best.a) {
                    best = Run { len, a: i, b: j };
                }
            }
        }
    }
    (best.len > 0).then_some(best)
}

/// Pairs the expressions that draw the same series of glyphs and shapes and have
/// pieces inside that go from one to the other, the most of them first. Ties go
/// to the first one in `a`, then in `b`.
fn match_expressions(
    (a, sa): (&impl HasPieces, &mut Side),
    (b, sb): (&impl HasPieces, &mut Side),
    matched: &mut Vec<(Vec<usize>, Vec<usize>)>,
) {
    let in_a = sa.expressions(|i| a.layout_of(i).kind != PieceKind::Glyph);
    let in_b = sb.expressions(|j| b.layout_of(j).kind != PieceKind::Glyph);
    let mut candidates = Vec::new();
    for (i, x) in in_a.iter().enumerate() {
        for (j, y) in in_b
            .iter()
            .enumerate()
            .filter(|(_, y)| y.shapes == x.shapes)
        {
            let shared = |(ia, ib): &(Vec<usize>, Vec<usize>)| {
                let from = ia.iter().map(|&i| sa.is_within(i, x));
                let to = ib.iter().map(|&j| sb.is_within(j, y));
                if ia.len() == ib.len() {
                    from.zip(to).filter(|&(p, q)| p && q).count()
                } else {
                    let count = from.filter(|p| *p).count();
                    count.min(to.filter(|q| *q).count())
                }
            };
            let shared: usize = matched.iter().map(shared).sum();
            if shared > 0 {
                candidates.push((Reverse(shared), i, j));
            }
        }
    }
    candidates.sort_unstable();
    for (_, i, j) in candidates {
        let (x, y) = (&in_a[i], &in_b[j]);
        let free = !sa.pieces[x.pieces[0]].matched && !sb.pieces[y.pieces[0]].matched;
        if free && !hides(b, x, y, matched) {
            for (side, e) in [(&mut *sa, x), (&mut *sb, y)] {
                for &i in &e.pieces {
                    side.pieces[i].matched = true;
                }
            }
            matched.push((x.pieces.clone(), y.pieces.clone()));
        }
    }
}

/// The pieces of `b` in a pair of [`MatchPlan::matched`], each with the piece of `a`
/// where it is drawn in the morph: a group goes where its first piece was.
fn drawn_at<'a>(ia: &'a [usize], ib: &'a [usize]) -> impl Iterator<Item = (usize, usize)> + 'a {
    let one_by_one = ia.len() == ib.len();
    let slot = move |n: usize| ia[if one_by_one { n } else { 0 }];
    ib.iter().enumerate().map(move |(n, &j)| (slot(n), j))
}

/// Whether the background of something would be drawn over it if the pieces of `x` went
/// to those of `y`. `b` draws the background first, but the morph draws in the order of
/// `a`: from `b #box(fill: red)[a]` to `#box(fill: red)[b a]` the box would hide the `b`.
///
/// It is the layout that counts, so it is the same wherever `b` is.
fn hides(
    b: &impl HasPieces,
    x: &Expression,
    y: &Expression,
    matched: &[(Vec<usize>, Vec<usize>)],
) -> bool {
    let hidden = |p: (usize, usize), q: (usize, usize)| {
        let ((slot, back), (other, front)) = if p.1 < q.1 { (p, q) } else { (q, p) };
        let (back, front) = (b.layout_of(back), b.layout_of(front));
        slot > other && back.kind == PieceKind::Filled && overlap(back.bounds, front.bounds)
    };
    let done = || matched.iter().flat_map(|(ia, ib)| drawn_at(ia, ib));
    drawn_at(&x.pieces, &y.pieces).any(|p| done().any(|q| hidden(p, q)))
}

/// Pairs the pieces of `a` and `b`: first the explicit pairs of `map`, then
/// the longest text in common drawn by the same pieces, again and again, and
/// then the expressions around it.
///
/// # Panics
///
/// If an item has lost or gained children, or a pattern of `map` selects
/// nothing.
fn match_pieces(a: &impl HasPieces, b: &impl HasPieces, map: &[(String, String)]) -> MatchPlan {
    a.check_children();
    b.check_children();
    let (mut sa, mut sb) = (Side::of(a), Side::of(b));
    let mut matched = Vec::new();
    for (pa, pb) in map {
        let mut in_a = occurrences(a, pa);
        let mut in_b = occurrences(b, pb);
        in_a.retain(|r| !sa.open_in(r).is_empty());
        in_b.retain(|r| !sb.open_in(r).is_empty());
        for (ra, rb) in in_a.iter().zip(&in_b) {
            matched.push((sa.take_bytes(ra), sb.take_bytes(rb)));
        }
    }
    let mut row = Vec::new();
    while let Some(Run { len, a, b }) = longest_common(&sa, &sb, &mut row) {
        matched.push((sa.take_run(a..a + len), sb.take_run(b..b + len)));
    }
    match_expressions((a, &mut sa), (b, &mut sb), &mut matched);
    MatchPlan {
        matched,
        unmatched_a: sa.unmatched(),
        unmatched_b: sb.unmatched(),
    }
}

fn occurrences(item: &impl HasPieces, pattern: &str) -> Vec<Range<usize>> {
    let found = item.occurrences(pattern);
    if found.is_empty() {
        no_match(pattern, item.source_text());
    }
    found
}

/// Whether the insides of two bounding boxes meet; touching edges do not
/// count. A flat line has no area, but one that crosses a box counts too.
fn overlap((p0, p1): (Vec3, Vec3), (q0, q1): (Vec3, Vec3)) -> bool {
    p0.x < q1.x && q0.x < p1.x && p0.y < q1.y && q0.y < p1.y
}

/// The start and the end of something that moves, with the same structure.
type Morph = (VItem, VItem);

/// Everything that moves: matched pieces, and unmatched ones, which fade while
/// they cross to the other item's center (or in place, if it draws nothing).
///
/// If `a` was left while it turned into something that is not made of curves, the
/// two children that stand for its points come first, and fade too. The next
/// `a.own_children().len()` morphs stand for the pieces of `a`, in order. The masks
/// and updaters of a part of `a` find it by its index among them, so every piece
/// keeps its index: a match that morphs as a group goes where its first piece was
/// and leaves the other places empty.
///
/// A piece that only `b` has comes after all of `a`, unless `b` draws it
/// behind something that already has a place, such as the background of some
/// text. Then it goes in one group with that morph, or with the first one if
/// there are several, just before it. The group changes what the parts of `a`
/// find at that index, so it is made only where the order can be seen.
///
/// They are aligned to go along an arc of `angle`.
fn morphs(plan: &MatchPlan, a: &VItem, b: &VItem, angle: f32) -> Vec<Morph> {
    let (in_a, in_b) = (a.own_children(), b.own_children());
    let group = |pieces: &[VItem], ids: &[usize]| {
        VItem::group(ids.iter().map(|&i| pieces[i].clone()).collect())
    };
    let faded_towards = |piece: &VItem, other: &VItem| {
        let mut v = piece.clone();
        if other.bounding_box().is_some() {
            v.move_to(other.center());
        }
        v.scale_opacity(0.0);
        v
    };
    let mut slots: Vec<Vec<Morph>> = vec![Vec::new(); in_a.len()];
    // Where each matched piece of `b` is drawn.
    let mut slot_of: Vec<Option<usize>> = vec![None; in_b.len()];
    for (ia, ib) in &plan.matched {
        if ia.len() == ib.len() {
            for (&i, &j) in ia.iter().zip(ib) {
                slots[i].push(align_vitems_arc(&in_a[i], &in_b[j], angle));
                slot_of[j] = Some(i);
            }
        } else {
            slots[ia[0]].push(align_vitems_arc(&group(in_a, ia), &group(in_b, ib), angle));
            for &j in ib {
                slot_of[j] = Some(ia[0]);
            }
        }
    }
    for &i in &plan.unmatched_a {
        let piece = &in_a[i];
        slots[i].push((piece.clone(), faded_towards(piece, b)));
    }
    // Backwards, so that a background behind another one follows it.
    let boxes: Vec<_> = in_b.iter().map(VItem::bounding_box).collect();
    let mut last = Vec::new();
    for (j, piece) in in_b.iter().enumerate().rev() {
        if slot_of[j].is_some() {
            continue;
        }
        let morph = (faded_towards(piece, a), piece.clone());
        let covered = (j + 1..boxes.len()).filter(|&k| {
            let both = boxes[j].zip(boxes[k]);
            both.is_some_and(|(p, q)| overlap(p, q))
        });
        slot_of[j] = covered.filter_map(|k| slot_of[k]).min();
        match slot_of[j] {
            Some(slot) => slots[slot].insert(0, morph),
            None => last.push(morph),
        }
    }
    let join = |mut slot: Vec<Morph>| match slot.len() {
        0 => (VItem::empty(), VItem::empty()),
        1 => slot.remove(0),
        _ => {
            let (from, to) = slot.into_iter().unzip();
            (VItem::group(from), VItem::group(to))
        }
    };
    let points = &a.children[..a.children.len() - in_a.len()];
    let points = points.iter().map(|v| (v.clone(), faded_towards(v, b)));
    points
        .chain(slots.into_iter().map(join))
        .chain(last.into_iter().rev())
        .collect()
}

/// `b` with as many children as `a`, each the one that that of `a` turns into, or
/// an empty one if there is none.
fn likeness(plan: &MatchPlan, a: &VItem, b: &VItem) -> VItem {
    let mut like = b.clone();
    like.children = vec![VItem::empty(); a.children.len()];
    let first = a.children.len() - a.own_children().len();
    for (ia, ib) in &plan.matched {
        for (&i, &j) in ia.iter().zip(ib) {
            like.children[first + i] = b.own_children()[j].clone();
        }
    }
    like
}

/// The two targets with their types erased, so that
/// [`TransformMatchingStrings`] needs no type parameters.
trait Ends {
    fn prepare(&mut self, sc: &mut Scene);
    fn plan(&self, sc: &mut Scene, map: &[(String, String)]) -> MatchPlan;
    fn record(&self, rec: &mut Recorder, tms: &TransformMatchingStrings);
    #[cfg(feature = "files")]
    fn written(&self) -> Result<(Value, Value), NotSaved>;
}

impl<A: HasPieces, B: HasPieces> Ends for (Target<A>, Target<B>) {
    #[cfg(feature = "files")]
    fn written(&self) -> Result<(Value, Value), NotSaved> {
        Ok((value(&self.0)?, value(&self.1)?))
    }

    fn prepare(&mut self, sc: &mut Scene) {
        self.0 = sc.resolve(&self.0).into_target();
        self.1 = sc.resolve(&self.1).into_target();
    }

    fn plan(&self, sc: &mut Scene, map: &[(String, String)]) -> MatchPlan {
        let (a, b) = (sc.resolve(&self.0), sc.resolve(&self.1));
        match_pieces(sc.get(a), sc.get(b), map)
    }

    fn record(&self, rec: &mut Recorder, tms: &TransformMatchingStrings) {
        let (duration, angle) = (tms.duration, tms.path_arc);
        let (a, b) = (rec.resolve(&self.0), rec.resolve(&self.1));
        let orig = rec.state(a).clone();
        let target = rec.target_state(a, b, duration);
        let plan = match_pieces(&orig, &target, &tms.map);
        let target = target.root().clone();
        let mut start = orig.root().clone();
        rec.place_like(a, &mut start, &likeness(&plan, orig.root(), &target));
        let morphs = morphs(&plan, &start, &target, angle);
        let mut base = orig.clone();
        *base.root_mut() = start.clone();
        base.root_mut().children.clear();
        rec.animate(a, 0.0, duration, tms.rate.clone(), move |t: f32| {
            let mut o = base.clone();
            let root = o.root_mut();
            root.children = morphs
                .iter()
                .map(|(from, to)| from.interpolate_arc(to, t, angle))
                .collect();
            root.place_between_arc(&start, &target, t, angle);
            o
        });
        rec.replace(a, duration, orig);
        rec.show(b, duration);
    }
}

/// Turns one [`Tex`](struct@crate::Tex) or [`Text`](struct@crate::Text) into another while
/// the text they have in common travels to its new place.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Tex, TransformMatchingStrings};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Tex("a^2 + b^2 = c^2"));
/// let b = sc.add_hidden(Tex("a^2 = c^2 - b^2"));
/// sc.play(TransformMatchingStrings(a, b));
/// sc.wait(1.0);
///
/// let tl = sc.finish();
/// assert!(tl.eval_item(a, 1.5).is_none());
/// assert!(tl.eval_item(b, 1.5).is_some());
/// ```
///
/// # What is matched
///
/// Pieces are paired by the source text that produced them, not by shape:
///
/// 1. The pairs given with [`map`](Self::map).
/// 2. The longest text that both sources still have in common and draw with
///    the same pieces, over and over until nothing is left. Whitespace does
///    not count, so `a+b` matches `a + b`. Equally long candidates are taken
///    from left to right.
/// 3. What expressions draw around their contents: the line of a fraction, the
///    sign and the line of a root, the brackets of a matrix. Two of them match
///    if they draw the same series of glyphs and lines and something inside of
///    one is already matched with something inside of the other. Those that
///    share more pieces go first, and equal ones from left to right. So from
///    `a/b + 1` to `2 + a/c` the line travels with the `a`.
///
/// "The same pieces" means that each piece covers the same characters of the
/// common text on both sides. The `i` inside `pi` never pairs with a lone `i`,
/// `2 x i` and `2 xi` share only the `2`, and of `t(x)` and `sqrt(x)` only the
/// `x` matches, because the parentheses of the second are not drawn. Characters
/// that draw nothing do not get in the way: `(a + b)/c` and `(a + b) c` share
/// `a + b` and `c`.
///
/// An automatic match therefore always moves piece by piece. So does a pair of
/// `map` with as many pieces on one side as on the other; if the numbers
/// differ, the two groups morph as a whole, as a
/// [`Transform`](struct@fernim_core::anim::Transform) of two groups does: the pieces
/// left over shrink into the other group, or grow out of it.
///
/// Everything else fades: pieces only `a` has go out towards the center of
/// `b`, and pieces only `b` has come in from the center of `a` (or stay in
/// place, if the other item draws nothing). That includes pieces without a
/// source range, such as the bars of `abs(x)`, even if both sides have them
/// (see [Source ranges](crate#source-ranges)). A root sign that Typst builds from
/// a different number of glyphs, because one root is much taller, fades too. And two
/// expressions do not match if a filled shape of `b`, such as the background of a
/// `#box`, would then be drawn over something that `b` draws on top of it.
///
/// # What is recorded
///
/// Only `a` moves. `b` keeps whatever visibility it has until the end, when
/// `a` is hidden and `b` shown, as in
/// [`ReplacementTransform`](struct@fernim_core::anim::ReplacementTransform); so add
/// `b` with [`Scene::add_hidden`]. While hidden, `a` keeps the state it had
/// before. Both items are taken as they are when the animation is recorded,
/// with any shift or recoloring made until then.
///
/// If `a` and `b` do not have the same
/// [`Placement`](fernim_core::item::Placement), `a` has that of `b` from the
/// start, but it starts where the camera of the scene sees it in that moment. What the
/// updaters of `a` do to it does not count: clear them before
/// ([`Scene::clear_updaters`](fernim_core::scene::Scene::clear_updaters)). If the
/// camera moves in the same `play`, write its animation before this one.
///
/// If `b` is linked to a coordinate system
/// ([`Scene::attach`](fernim_core::scene::Scene::attach)), `a` ends in what is seen of
/// it when the morph ends. A change of the system that is written later in
/// the same `play` is not in it. For that, link both items to the system in the
/// same way: both attached, or both pinned at the same distance.
///
/// Matched pieces are drawn in the order of `a`, and new pieces of `b` on top,
/// except for those that `b` draws behind another piece: a `#highlight` stays
/// behind its text.
///
/// Parts of `a` that were hidden, with a `FadeOut` of a
/// [`select`](crate::TextHandleExt::select)ion for example, stay hidden during
/// the morph, and updaters on parts of `a` keep acting on their piece. The
/// exception is a piece of `a` with a new piece of `b` behind it, like that
/// highlight: the two are one group during the morph, so what hides the piece
/// hides the background too, and an updater gets the group instead of the
/// piece. Bounding boxes decide what is behind what, so a new letter kerned
/// tightly before a matched one, like the `T` of `To`, counts as well.
///
/// A part hidden in `b` is drawn during the morph and vanishes when `b` takes
/// over. Points, stroke or `z_index` set on the root of `b`, and a `z_index`
/// set on its matched pieces, only show after the swap.
///
/// # Panics
///
/// When played, if children of either root were added or removed (see
/// [`TextHandleExt`](crate::TextHandleExt)), or if a pattern of
/// [`map`](Self::map) selects nothing.
#[must_use = "it does nothing until it is played"]
pub struct TransformMatchingStrings {
    ends: Box<dyn Ends>,
    map: Vec<(String, String)>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl TransformMatchingStrings {
    /// Turns `a` into `b` (1 s, `smooth`).
    pub fn new(a: impl IntoTarget<Item: HasPieces>, b: impl IntoTarget<Item: HasPieces>) -> Self {
        Self {
            ends: Box::new((a.into_target(), b.into_target())),
            map: Vec::new(),
            duration: 1.0,
            rate: Rate::default(),
            path_arc: 0.0,
        }
    }

    /// Pairs text of `a` with different text of `b`, before the automatic
    /// matching.
    ///
    /// The first occurrence of the first pattern goes to the first occurrence
    /// of the second, the second to the second, and so on; the ones left over
    /// on either side are matched automatically. Occurrences are those of
    /// [`select`](crate::TextHandleExt::select). The pairs apply in order, and
    /// a piece taken by one is out of reach for the next ones. Calling `map`
    /// again adds more pairs.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{Tex, TransformMatchingStrings};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Tex("x^2 + 1"));
    /// let b = sc.add_hidden(Tex("(y - 2)^2 + 1"));
    /// // `x` turns into the whole parenthesis; `2 + 1` matches by itself.
    /// sc.play(TransformMatchingStrings(a, b).map([("x", "(y - 2)")]));
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if a pattern selects nothing in its item.
    pub fn map<'a>(mut self, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        self.map.extend(
            pairs
                .into_iter()
                .map(|(a, b)| (a.to_string(), b.to_string())),
        );
        self
    }

    /// Sets the duration in seconds (default `1.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets the rate function (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }

    /// Makes every piece go along an arc of `angle` radians instead of a straight
    /// line (default `0.0`), also those that fade: see
    /// [`Transform::path_arc`](fernim_core::anim::Transform::path_arc).
    ///
    /// With a positive angle, what goes to the right passes below and what goes to
    /// the left, above. So symbols that change sides pass each other by. If they still
    /// touch, as wide formulas with tall symbols may, try a larger angle.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{Tex, TransformMatchingStrings};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Tex("x = y"));
    /// let b = sc.add_hidden(Tex("y = x"));
    /// sc.play(TransformMatchingStrings(a, b).path_arc(PI / 2.0));
    ///
    /// let half = sc.finish().eval_item(a, 0.5).unwrap();
    /// let [x, _, y] = &half.root().children[..] else { panic!() };
    /// assert!(x.top().y < y.bottom().y);
    /// ```
    ///
    /// # Panics
    ///
    /// If `angle` is not finite or is a full turn or more, in either direction.
    #[track_caller]
    pub fn path_arc(mut self, angle: f32) -> Self {
        check_arc(angle);
        self.path_arc = angle;
        self
    }

    /// The pairing that would be used if the animation were played now. For
    /// tests.
    #[doc(hidden)]
    pub fn plan(&self, sc: &mut Scene) -> MatchPlan {
        self.ends.plan(sc, &self.map)
    }
}

#[cfg(feature = "files")]
impl SavedAnimation for TransformMatchingStrings {
    const NAME: &'static str = "TransformMatchingStrings";
}

/// A [`TransformMatchingStrings`] as it is in a file, with its items as they are there.
#[cfg(feature = "files")]
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Matching {
    from: Value,
    to: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    map: Vec<(String, String)>,
    #[serde(default = "one")]
    duration: f32,
    #[serde(default)]
    rate: Rate,
    #[serde(default)]
    path_arc: f32,
}

#[cfg(feature = "files")]
fn one() -> f32 {
    1.0
}

#[cfg(feature = "files")]
impl Serialize for TransformMatchingStrings {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let (from, to) = self.ends.written().map_err(serde::ser::Error::custom)?;
        Matching {
            from,
            to,
            map: self.map.clone(),
            duration: self.duration,
            rate: self.rate.clone(),
            path_arc: self.path_arc,
        }
        .serialize(s)
    }
}

#[cfg(feature = "files")]
impl<'de> Deserialize<'de> for TransformMatchingStrings {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use crate::item::{Tex, Text};
        /// The items, if they are of these types.
        fn ends<A: HasPieces, B: HasPieces>(m: &Matching) -> Result<Box<dyn Ends>, String> {
            let a = Target::<A>::deserialize(&m.from).map_err(|e| e.to_string())?;
            let b = Target::<B>::deserialize(&m.to).map_err(|e| e.to_string())?;
            Ok(Box::new((a, b)))
        }
        let m = Matching::deserialize(d)?;
        let ends = (ends::<Tex, Tex>(&m).or_else(|_| ends::<Text, Text>(&m)))
            .or_else(|_| ends::<Tex, Text>(&m))
            .or_else(|_| ends::<Text, Tex>(&m))
            .map_err(serde::de::Error::custom)?;
        check_arc(m.path_arc);
        Ok(Self {
            ends,
            map: m.map,
            duration: m.duration,
            rate: m.rate,
            path_arc: m.path_arc,
        })
    }
}

impl Animation for TransformMatchingStrings {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = rate.clone();
    }

    #[cfg(feature = "files")]
    fn written(&self) -> Written {
        written(self)
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.ends.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        self.ends.record(rec, &self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The definition of a valid match, tried on every run from the longest.
    fn brute_force(a: &Side, b: &Side) -> Option<Run> {
        let inside = |s: &Side, from: usize, len: usize| {
            let mut v: Vec<(usize, usize)> = s
                .pieces
                .iter()
                .filter(|p| !p.matched)
                .filter_map(|p| p.span.clone())
                .filter(|r| from <= r.start && r.end <= from + len)
                .map(|r| (r.start - from, r.end - from))
                .collect();
            v.sort_unstable();
            v
        };
        let (n, m) = (a.chars.len(), b.chars.len());
        for len in (1..=n.min(m)).rev() {
            for i in 0..=n - len {
                for j in 0..=m - len {
                    let same_text = (0..len).all(|k| {
                        let (x, y) = (&a.chars[i + k], &b.chars[j + k]);
                        x.c == y.c && !x.used && !y.used
                    });
                    let pieces = inside(a, i, len);
                    if same_text
                        && pieces == inside(b, j, len)
                        && pieces.iter().any(|p| p.0 == 0)
                        && pieces.iter().any(|p| p.1 == len)
                    {
                        return Some(Run { len, a: i, b: j });
                    }
                }
            }
        }
        None
    }

    /// Xorshift with a fixed seed, so every run sees the same cases.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 16) as usize % n
        }

        fn side(&mut self) -> Side {
            let len = self.below(9);
            let source: String = (0..len)
                .map(|_| ['a', 'a', 'b', 'b', ' '][self.below(5)])
                .collect();
            // Mostly one piece per character, as in real sources, plus a few
            // longer, repeated or nested ones, and some without a range.
            let mut ranges = Vec::new();
            for at in 0..len {
                if self.below(4) > 0 {
                    ranges.push(Some(at..at + 1));
                }
                if self.below(5) == 0 {
                    let end = (at + 1 + self.below(4)).min(len);
                    ranges.push((self.below(6) > 0).then_some(at..end));
                }
            }
            let mut side = Side::new(&source, ranges);
            if len > 0 && self.below(4) == 0 {
                let at = self.below(len);
                side.take_bytes(&(at..at + 1));
            }
            side
        }
    }

    #[test]
    fn longest_common_agrees_with_the_definition() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let mut row = Vec::new();
        let (mut found, mut long, mut trimmed) = (0, 0, 0);
        for case in 0..50_000 {
            let (mut a, mut b) = (random.side(), random.side());
            loop {
                let run = longest_common(&a, &b, &mut row);
                assert_eq!(run, brute_force(&a, &b), "case {case}");
                let Some(Run { len, a: i, b: j }) = run else {
                    break;
                };
                found += 1;
                long += usize::from(len >= 3);
                // The text goes on in common after the end of the match.
                trimmed += usize::from(matches!((a.chars.get(i + len), b.chars.get(j + len)),
                        (Some(x), Some(y)) if x.c == y.c && !x.used && !y.used));
                let (ia, ib) = (a.take_run(i..i + len), b.take_run(j..j + len));
                assert!(!ia.is_empty() && ia.len() == ib.len());
                for (x, y) in ia.iter().zip(&ib) {
                    let (x, y) = (&a.pieces[*x].span, &b.pieces[*y].span);
                    let (x, y) = (x.clone().unwrap(), y.clone().unwrap());
                    assert_eq!((x.start - i, x.end - i), (y.start - j, y.end - j));
                }
            }
        }
        // The cases are worth something only if they reach the hard paths.
        println!("{found} matches, {long} long, {trimmed} trimmed");
        assert!(found > 10_000, "{found} matches");
        assert!(
            long > 1000 && trimmed > 1000,
            "{long} long, {trimmed} trimmed"
        );
    }
}
