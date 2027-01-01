//! [`DecimalNumber`]: a number on screen whose value can be animated.
//!
//! The scene's `shift`, `scale`, `color` and so on edit the item's tree
//! directly, so the item is not told about them. When the digits change, the
//! tree is compared with the layout it was drawn from to find out where the
//! number has gone and what it looks like, and the new digits are drawn there.

use crate::compile::{self, Mode, PT_PER_UNIT};
use crate::error::TextError;
use crate::fonts;
use crate::outline;
use crate::plane::{Plane, Slot, fit, spread};
use fernim_core::anim::AnimBuilder;
use fernim_core::item::{
    HasValue, Interpolate, IntoColor, IntoPaint, Item, Kind, Placement, RenderList, Stroke, VItem,
    Visual,
};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{LEFT, WHITE};
use fernim_core::scene::FrameRect;
use glam::{DVec2, DVec3, Vec3};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use typst::layout::Abs;
use typst::text::{FontVariant, FontVariations};

/// U+2212. Drawn for a negative number; `text()` has an ASCII `-` instead.
const MINUS: char = '\u{2212}';

/// Every character a number can need.
const CHARS: [char; 14] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ',', '.', '+', MINUS,
];

// ---- Glyphs and unit: everything that does not depend on the value ----

/// A character's outline and advance, in world units, at one font size. The
/// pen starts at the origin.
#[derive(Debug)]
struct Glyph {
    outline: VItem,
    advance: f64,
}

type Glyphs = HashMap<char, Glyph>;

/// The glyphs of [`CHARS`] in `family` at `size` pt, read from the font once
/// per process. Typst is not involved.
fn glyphs(family: &str, size: f32) -> Result<Arc<Glyphs>, TextError> {
    type Cache = Mutex<HashMap<(String, u32), Arc<Glyphs>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    // The map is complete at every moment, so a poisoned lock is usable.
    let lock = || {
        let cache = CACHE.get_or_init(Default::default);
        cache.lock().unwrap_or_else(|e| e.into_inner())
    };
    let key = (family.to_lowercase(), size.to_bits());
    if let Some(hit) = lock().get(&key) {
        return Ok(hit.clone());
    }
    let set = Arc::new(read_glyphs(family, size)?);
    lock().insert(key, set.clone());
    Ok(set)
}

fn read_glyphs(family: &str, size: f32) -> Result<Glyphs, TextError> {
    let set = fonts::for_family(family)?;
    // A family without, say, U+2212 borrows it from the default one.
    let faces: Vec<_> = [family, fonts::TEXT_FAMILY]
        .iter()
        .filter_map(|f| {
            let variant = FontVariant::default();
            let index = set.book.select(&f.to_lowercase(), variant)?;
            let size = Abs::pt(f64::from(size));
            Some(
                set.font(index)?
                    .instantiate(variant, size, &FontVariations::default()),
            )
        })
        .collect();
    let read = |c: char| {
        faces.iter().find_map(|font| {
            let id = font.ttf().glyph_index(c)?.0;
            let em = f64::from(size) / f64::from(PT_PER_UNIT);
            let scale = em / font.units_per_em();
            let world = |u: f32| (f64::from(u) * scale) as f32;
            let mut outline =
                outline::glyph(font.ttf(), id, |x, y| Vec3::new(world(x), world(y), 0.0))?;
            outline.stroke.width = 0.0;
            outline.fill.paint = WHITE.into();
            outline.fill.opacity = 1.0;
            let advance = font.x_advance(id)?.get() * em;
            Some((c, Glyph { outline, advance }))
        })
    };
    let glyphs: Glyphs = CHARS.into_iter().filter_map(read).collect();
    debug_assert_eq!(glyphs.len(), CHARS.len(), "the default family has them all");
    Ok(glyphs)
}

/// What a number is drawn with: its glyphs and the pieces of its unit.
#[derive(Debug)]
struct Kit {
    glyphs: Arc<Glyphs>,
    /// Unit pieces in their own colors, relative to the point where the
    /// number ends (its advance, on the baseline).
    unit: Vec<VItem>,
    /// How far the unit reaches to the right of that point.
    unit_width: f64,
}

impl Kit {
    /// Lays out `text` and the unit in the number's own plane: baseline at
    /// `y = 0`, and the point `anchor` (`0` left end, `1` right end) of the
    /// advance box at `x = 0`.
    fn layout(&self, text: &str, anchor: f64) -> Vec<Slot<'_>> {
        let mut pen = 0.0;
        let mut slots = Vec::with_capacity(text.len() + self.unit.len());
        for c in text.chars() {
            let c = if c == '-' { MINUS } else { c };
            let glyph = &self.glyphs[&c];
            slots.push(Slot {
                outline: &glyph.outline,
                x: pen,
            });
            pen += glyph.advance;
        }
        slots.extend(self.unit.iter().map(|outline| Slot { outline, x: pen }));
        let fixed = anchor * (pen + self.unit_width);
        for s in &mut slots {
            s.x -= fixed;
        }
        slots
    }
}

// ---- Options ----

#[derive(Clone, Debug, PartialEq)]
struct Options {
    decimals: usize,
    include_sign: bool,
    commas: bool,
    unit: String,
    font_size: f32,
    family: Option<String>,
    color: Color,
    backdrop: Option<Stroke>,
    anchor: Vec3,
}

impl Options {
    fn format(&self, value: f64) -> String {
        let digits = format!("{:.*}", self.decimals, value.abs());
        let zero = digits.chars().all(|c| matches!(c, '0' | '.'));
        let mut out = String::new();
        if value < 0.0 && !zero {
            out.push('-');
        } else if self.include_sign {
            out.push('+');
        }
        let int = digits.find('.').unwrap_or(digits.len());
        for (i, c) in digits.char_indices() {
            if self.commas && 0 < i && i < int && (int - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    }

    /// Position of the anchor along the advance box, from 0 to 1.
    fn anchor(&self) -> f64 {
        (f64::from(self.anchor.x).clamp(-1.0, 1.0) + 1.0) / 2.0
    }

    /// Reads the glyphs and compiles the unit, both from their caches.
    fn kit(&self) -> Result<Kit, TextError> {
        let family = self.family.as_deref().unwrap_or(fonts::TEXT_FAMILY);
        let glyphs = glyphs(family, self.font_size)?;
        if self.unit.is_empty() {
            return Ok(Kit {
                glyphs,
                unit: Vec::new(),
                unit_width: 0.0,
            });
        }
        // Typst sets the unit after a zero, which gives the spacing and the
        // baseline; the zero is then used to find where the unit goes.
        let mut opts = compile::Options::new(Mode::Markup, format!("0{}", self.unit));
        opts.set_font_size(self.font_size);
        opts.set_color(self.color);
        opts.family = self.family.clone();
        let typeset = compile::typeset(&opts)?;
        let zero = typeset.ranges.iter().position(|r| *r == Some(0..1));
        let mut unit = typeset.root.children;
        let Some(typeset_zero) = zero.map(|i| unit.remove(i)) else {
            return Err(TextError::Compile {
                message: format!(
                    "the unit {:?} does not continue the line of the number before it\n",
                    self.unit
                ),
            });
        };
        let zero = &glyphs[&'0'];
        let corner = |v: &VItem| v.bounding_box().map_or(Vec3::ZERO, |(lo, _)| lo);
        let end = Vec3::X * zero.advance as f32;
        let delta = corner(&zero.outline) - corner(&typeset_zero) - end;
        let mut unit_width = 0.0;
        for v in &mut unit {
            v.shift(delta);
            unit_width = f64::max(unit_width, v.right().x.into());
        }
        Ok(Kit {
            glyphs,
            unit,
            unit_width,
        })
    }

    /// Whether `other` lays out the same value the same way.
    fn same_layout(&self, other: &Self) -> bool {
        let restyled = Self {
            color: other.color,
            backdrop: other.backdrop.clone(),
            ..self.clone()
        };
        restyled == *other
    }
}

// ---- Transform and style ----

/// The style of a [`VItem`], in one without points. The fill rule is left out:
/// it belongs to the outline, not to the look.
#[derive(Clone, Debug)]
struct Style(VItem);

impl Style {
    fn of(v: &VItem) -> Self {
        let mut style = VItem::empty();
        style.match_style(v).z_index = v.z_index;
        Self(style)
    }

    fn apply(&self, v: &mut VItem) {
        v.match_style(&self.0);
        v.z_index = self.0.z_index;
    }

    /// The `z_index` stays.
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Self(self.0.interpolate(&other.0, t))
    }
}

/// Where a number is and what it looks like.
#[derive(Clone, Debug)]
struct Placed {
    map: Plane,
    style: Style,
}

// ---- The item ----

/// A point of the tree and where it was when `placed` was last worked out.
#[derive(Clone, Copy, Debug)]
struct Mark {
    piece: usize,
    point: usize,
    at: Vec3,
}

/// The drawn number.
#[derive(Clone, Debug)]
struct Built {
    kit: Arc<Kit>,
    root: VItem,
    /// Transform and style, as of the last rebuild or [`refresh`](Self::refresh).
    placed: Placed,
    /// While these have not moved, neither has the number, and
    /// `placed.map` is still exact.
    marks: Vec<Mark>,
    /// The center of the ink in the layout, which was at the origin when it was built.
    center: DVec2,
}

/// Where a number was and what it looked like when an option dropped its drawing.
#[derive(Clone, Debug)]
struct Kept {
    /// From a drawing with its center at the origin, which is what stays in place.
    map: Plane,
    /// If it was painted.
    style: Option<Style>,
    pivot: Option<Vec3>,
    pull: f32,
    z_index: i32,
}

impl Built {
    fn new(opts: &Options, value: f64) -> Result<Self, TextError> {
        let kit = Arc::new(opts.kit()?);
        let text = opts.format(value);
        let slots = kit.layout(&text, opts.anchor());
        let ink = slots
            .iter()
            .flat_map(|s| s.outline.points.iter().map(|p| s.local(*p)))
            .map(|p| (p, p))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        let center = ink.map_or(DVec2::ZERO, |(lo, hi)| (lo + hi) / 2.0);
        let map = Plane {
            origin: -center.extend(0.0),
            x: DVec3::X,
            y: DVec3::Y,
        };
        let mut root = VItem::empty();
        root.stroke.width = 0.0;
        root.children = slots.iter().map(|s| s.draw(&map)).collect();
        // The rest is the unit, which Typst has colored already.
        for digit in &mut root.children[..text.len()] {
            digit.fill.paint = opts.color.into();
        }
        if let Some(b) = &opts.backdrop {
            root.backdrop(b.paint.clone(), b.width);
        }
        let placed = Placed {
            map,
            style: Style::of(&root.children[0]),
        };
        let marks = marks(&slots, &root.children);
        drop(slots);
        Ok(Self {
            kit,
            root,
            placed,
            marks,
            center,
        })
    }

    /// Takes a new drawing to where another one was. [`refresh`](Self::refresh) finds where that
    /// is, as after any other edit.
    fn put(&mut self, kept: &Kept) {
        self.root
            .put_on_plane(kept.map.axes(), kept.pull, kept.z_index);
        if let Some(style) = &kept.style {
            for piece in &mut self.root.children {
                style.apply(piece);
            }
        }
    }

    /// Whether the number is still where `placed` says.
    fn unmoved(&self) -> bool {
        self.marks.iter().all(|m| {
            let piece = self.root.children.get(m.piece);
            piece.and_then(|c| c.curves().get(m.point)) == Some(&m.at)
        })
    }

    /// Brings `placed` and the marks up to date with the edits made to the
    /// tree, which should show `text`. They stay as they are if the tree is
    /// not that number now, so that they keep the last good answer.
    fn refresh(&mut self, text: &str, anchor: f64) {
        if !self.unmoved() {
            let slots = self.kit.layout(text, anchor);
            let children = &self.root.children;
            let Some(map) = fit(&slots, children) else {
                return;
            };
            self.placed.map = map;
            for m in &mut self.marks {
                // A piece that is half drawn may lack the point. Its mark
                // then stays behind, which only means fitting again.
                if let Some(p) = children.get(m.piece).and_then(|c| c.curves().get(m.point)) {
                    m.at = *p;
                }
            }
            // The style of a half drawn piece, or of a digit that a
            // `Transform` turned into another, is not taken for the number's.
            let whole = |(c, s): &(&VItem, &Slot)| c.curves().len() == s.outline.points.len();
            if let Some((c, _)) = children.iter().zip(&slots).find(whole) {
                self.placed.style = Style::of(c);
            }
            return;
        }
        if let Some(first) = self.root.children.first() {
            self.placed.style = Style::of(first);
        }
    }
}

/// The points to watch: three that pin down the transform, and the last one of
/// the first piece, which is missing while that piece is half drawn.
fn marks(slots: &[Slot], children: &[VItem]) -> Vec<Mark> {
    let refs = spread(slots, 0..slots.len());
    let last = (0, children[0].points.len() - 1);
    let mark = |(piece, point): (usize, usize)| Mark {
        piece,
        point,
        at: children[piece].points[point],
    };
    refs.into_iter().flatten().chain([last]).map(mark).collect()
}

/// A number on screen that can count: `1,234.50`, `-3.00 cm`.
///
/// Change the value with [`set_value`](DecimalNumber::set_value), typically
/// from an updater that follows a
/// [`ValueTracker`](struct@fernim_core::item::ValueTracker), or animate it with
/// `n.anim().value(..)` from [`DecimalAnimExt`]:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::DecimalNumber;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let x = sc.add(ValueTracker(0.0));
/// let dot = sc.add(Dot(ORIGIN));
/// let label = sc.add(DecimalNumber(0.0).unit(" cm"));
/// sc.always(dot, move |dot, cx| {
///     dot.move_to(RIGHT * cx.value(x));
/// });
/// sc.always(label, move |n, cx| {
///     n.set_value(cx.value(x));
///     n.root_mut().next_to(&cx.get(dot), UP, 0.2);
/// });
/// sc.play(x.anim().value(5.0).rate(linear));
/// let tl = sc.finish();
/// assert_eq!(tl.eval_item(label, 0.5).unwrap().text(), "2.50");
/// ```
///
/// # Layout
///
/// A new number is centered at the origin by its ink, like
/// [`Text`](struct@crate::Text). From then on its [`anchor`](DecimalNumber::anchor)
/// stays put: by default the left end, so the number grows to the right.
///
/// Characters are placed by the font's advances, without kerning. In a font
/// whose digits are all equally wide, as in the bundled ones, a digit that
/// changes moves none of the others.
///
/// The root has one child per character of [`text`](DecimalNumber::text),
/// then the pieces of the unit. Their number changes with the value, so avoid
/// keeping handles to single digits of a number that counts.
///
/// # What survives a value change
///
/// Changing the value redraws the pieces if the text changes. The new ones
/// take over:
///
/// - the position, size, rotation and any other affine transform of the item,
///   worked out from where its points are now;
/// - the style of the *first* piece: fill, stroke, backdrop and `z_index`. So
///   `color` on the whole number lasts, but colors given to single
///   digits do not, nor do the unit's own. If the first piece is half drawn
///   or has turned into another digit, the next one that has not decides.
///
/// If one digit was moved on its own, the others decide, and it goes back in
/// line.
///
/// Some trees are not this number any more: a `Transform` into a circle, a
/// number bent out of shape, or one that `Write`, `Create` or `Uncreate` has
/// half drawn. The new digits then appear complete, where the number was, and
/// as it was, before that edit. So:
///
/// - If the text changes during `Write` or `Create`, the whole number is seen
///   from that moment on. In a `Write` of few pieces its opacity also dips
///   around the middle (to about 40 % for `0.00`): half of the pieces are
///   drawn by then and the first one, which gives the style, is still filling
///   in. Let the value rest until they finish to see them properly.
/// - `Uncreate` does not erase a number whose updater shows another value
///   than the recorded one; stop the updater first with
///   [`Scene::clear_updaters`](fernim_core::scene::Scene::clear_updaters).
/// - A `Transform` changes the drawing but not the value. Setting the value
///   that the number already has changes nothing on screen, so the circle
///   stays. To go from one number to another use `value`.
///
/// # Cost
///
/// Glyphs are read from the font once per font and size, and Typst runs only
/// once, for the unit. Changing the value compiles nothing.
#[derive(Clone, Debug)]
pub struct DecimalNumber {
    value: f64,
    opts: Options,
    /// The placement of the drawing, if an option has dropped it.
    placement: Option<Placement>,
    /// The other edits of the drawing, if an option has dropped it.
    kept: Option<Kept>,
    built: OnceLock<Built>,
}

#[track_caller]
fn check_finite(value: f64) {
    assert!(
        value.is_finite(),
        "fernim: the value of a DecimalNumber must be finite, got {value}"
    );
}

/// The value at `t` between `from` and `to`: exactly `to` at 1, and constant if
/// they are equal. Never subtracts them, which could overflow.
fn mix(from: f64, to: f64, t: f32) -> f64 {
    if t == 1.0 || from == to {
        return to;
    }
    let t = f64::from(t);
    from * (1.0 - t) + to * t
}

impl HasValue for DecimalNumber {
    type Value = f64;
    fn item_value(&self) -> f64 {
        self.value
    }
}

impl DecimalNumber {
    /// A number with two decimals, commas every three digits, 48 pt, white.
    ///
    /// # Panics
    ///
    /// If `value` is infinite or NaN.
    #[track_caller]
    pub fn new(value: impl Into<f64>) -> Self {
        let value = value.into();
        check_finite(value);
        Self {
            value,
            opts: Options {
                decimals: 2,
                include_sign: false,
                commas: true,
                unit: String::new(),
                font_size: 48.0,
                family: None,
                color: WHITE,
                backdrop: None,
                anchor: LEFT,
            },
            placement: None,
            kept: None,
            built: OnceLock::new(),
        }
    }

    /// Changes an option. Like the builder methods of `Text`, this drops the
    /// drawn tree, and the next one has again what was done to the whole number.
    fn with(mut self, f: impl FnOnce(&mut Options)) -> Self {
        if self.built.get().is_some() {
            self.keep();
        }
        f(&mut self.opts);
        self
    }

    /// Drops the drawing, and notes what was done to it since it was built.
    fn keep(&mut self) {
        let placed = self.refreshed().placed.clone();
        let as_built = self.build().unwrap_or_else(|e| panic!("{e}"));
        let Some(Built { root, .. }) = self.built.take() else {
            return;
        };
        self.placement = root.placement;
        if as_built.root == root {
            return; // and what was kept before stays
        }
        // the center of the digits, and not where the first one starts
        let map = Plane {
            origin: placed.map.at(as_built.center),
            ..placed.map
        };
        let mut style = as_built.placed.style.0;
        style.z_index = placed.style.0.z_index;
        let is_repainted = placed.style.0 != style;
        self.kept = Some(Kept {
            map,
            style: is_repainted.then_some(placed.style),
            pivot: root.pivot,
            pull: root.center_pull(),
            z_index: root.z_index,
        });
    }

    /// [`with`](Self::with) for an option that wins over how the number was painted.
    fn painted(self, f: impl FnOnce(&mut Options), paint: impl FnOnce(&mut VItem)) -> Self {
        let mut out = self.with(f);
        if let Some(Style(style)) = out.kept.as_mut().and_then(|kept| kept.style.as_mut()) {
            paint(style);
        }
        out
    }

    /// Digits after the decimal point (default 2). With 0 there is no point.
    ///
    /// The value is rounded to the nearest; an exact tie goes to the even
    /// digit, as in Python, so `0.125` shows as `0.12`.
    pub fn decimals(self, decimals: usize) -> Self {
        self.with(|o| o.decimals = decimals)
    }

    /// Writes a `+` before the numbers that are not negative, also before zero.
    pub fn include_sign(self) -> Self {
        self.with(|o| o.include_sign = true)
    }

    /// Whether thousands are separated by commas (default `true`).
    pub fn group_with_commas(self, group: bool) -> Self {
        self.with(|o| o.commas = group)
    }

    /// Something to show right after the number, in Typst markup: `"%"`,
    /// `" cm"` (with a space), `" $\"m/s\"^2$"`.
    ///
    /// Typst compiles it once, after a `0` that takes the place of the
    /// number; an error in the unit quotes the source with that `0`.
    pub fn unit(self, markup: &str) -> Self {
        self.with(|o| o.unit = markup.to_string())
    }

    /// Font size in Typst points (default 48). One point is 1/80 of a world
    /// unit.
    pub fn font_size(self, size: f32) -> Self {
        self.with(|o| o.font_size = size)
    }

    /// Font family (default "New Computer Modern"), for the number and the
    /// unit. A family that is not bundled is looked up among the system fonts;
    /// if it is not there either, building fails with
    /// [`TextError::UnknownFont`].
    pub fn font(self, family: &str) -> Self {
        self.with(|o| o.family = Some(family.to_string()))
    }

    /// Fill color (white by default). Colors set inside the unit's markup
    /// win over it, until the value changes.
    #[track_caller]
    pub fn color(self, color: impl IntoColor) -> Self {
        let color = color.into_color();
        self.painted(|o| o.color = color, |v| v.fill.paint = color.into())
    }

    /// Puts an outline of this paint and width behind the number and its unit,
    /// to read them over a drawing: see
    /// [`VItem::backdrop`](VItem#structfield.backdrop). It lasts when the value
    /// changes.
    #[track_caller]
    pub fn backdrop(self, paint: impl IntoPaint, width: f32) -> Self {
        let backdrop = Stroke::new(paint, width);
        let same = Some(backdrop.clone());
        self.painted(|o| o.backdrop = Some(backdrop), |v| v.backdrop = same)
    }

    /// The part of the number that stays in place when its width changes
    /// (default `LEFT`): `RIGHT` makes it grow to the left, `ORIGIN` to both
    /// sides.
    ///
    /// It is a point of the box made by the advances of the characters plus
    /// the unit, not of the ink, which would make the number shake. Height
    /// does not matter, because the baseline never moves: `UL` is the same as
    /// `LEFT`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::DecimalNumber;
    ///
    /// let mut n = DecimalNumber(5.0).anchor(RIGHT);
    /// let right = n.root().right().x;
    /// n.set_value(12345.0);
    /// assert!((n.root().right().x - right).abs() < 1e-5);
    /// ```
    pub fn anchor(self, direction: Vec3) -> Self {
        self.with(|o| o.anchor = direction)
    }

    /// Reads the font and compiles the unit now, and returns the error
    /// instead of panicking at the first use.
    pub fn try_build(self) -> Result<Self, TextError> {
        if self.built.get().is_none() {
            let built = self.build()?;
            let _ = self.built.set(built);
        }
        Ok(self)
    }

    /// The value, not rounded.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Changes the value, keeping position and style; see
    /// [the type](DecimalNumber#what-survives-a-value-change).
    ///
    /// # Panics
    ///
    /// If `value` is infinite or NaN, or, as the first use of the item, if
    /// its font or unit is wrong.
    #[track_caller]
    pub fn set_value(&mut self, value: impl Into<f64>) {
        let value = value.into();
        check_finite(value);
        let text = self.opts.format(value);
        if text != self.text() {
            // Reads the tree of the old value, so it goes first.
            let placed = self.refreshed().placed.clone();
            self.redraw(&text, placed);
        }
        self.value = value;
        // another value may be shown with the same digits
        #[cfg(feature = "files")]
        if let Some(built) = self.built.get_mut() {
            fernim_core::file::forget(&mut built.root);
        }
    }

    /// The number as shown, without the unit. A minus sign is an ASCII `-`
    /// here, though it is drawn as a true minus.
    pub fn text(&self) -> String {
        self.opts.format(self.value)
    }

    #[cfg(feature = "files")]
    fn data(&self) -> crate::saved::NumberData {
        let Options {
            decimals,
            include_sign,
            commas,
            unit,
            font_size,
            family,
            color,
            backdrop,
            anchor,
        } = self.opts.clone();
        crate::saved::NumberData {
            value: self.value,
            decimals,
            include_sign,
            group_with_commas: commas,
            unit,
            font_size,
            font: family,
            color,
            backdrop,
            anchor,
        }
    }

    fn build(&self) -> Result<Built, TextError> {
        let mut built = Built::new(&self.opts, self.value)?;
        if let Some(kept) = &self.kept {
            built.put(kept);
        }
        built.root.place(self.placement);
        if let Some(kept) = &self.kept {
            built.root.pivot = kept.pivot;
        }
        Ok(built)
    }

    #[track_caller]
    fn get(&self) -> &Built {
        self.built
            .get_or_init(|| self.build().unwrap_or_else(|e| panic!("{e}")))
    }

    fn get_mut(&mut self) -> &mut Built {
        self.get();
        self.built.get_mut().expect("just built")
    }

    /// The drawn number, with `placed` up to date.
    fn refreshed(&mut self) -> &mut Built {
        let (text, anchor) = (self.text(), self.opts.anchor());
        let built = self.get_mut();
        built.refresh(&text, anchor);
        built
    }

    /// Replaces the pieces with those of `text`.
    fn redraw(&mut self, text: &str, placed: Placed) {
        let anchor = self.opts.anchor();
        let built = self.get_mut();
        let kit = built.kit.clone();
        let slots = kit.layout(text, anchor);
        let children = slots.iter().map(|s| {
            let mut v = s.draw(&placed.map);
            placed.style.apply(&mut v);
            v
        });
        built.root.children = children.collect();
        // Only a transform into something else leaves points in the root.
        built.root.kind = Kind::Curves;
        built.root.points.clear();
        built.root.subpath_starts = vec![0];
        built.marks = marks(&slots, &built.root.children);
        built.placed = placed;
    }
}

impl Item for DecimalNumber {
    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        Some(self.interpolate(other, t))
    }

    #[cfg(feature = "files")]
    fn number(&self, field: &str) -> Option<f64> {
        match field {
            "" | "value" => Some(self.value),
            _ => None,
        }
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(self.root());
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        self.describe()
    }

    #[cfg(feature = "files")]
    fn drawn(&self) -> Option<&VItem> {
        Some(self.root())
    }

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &fernim_core::file::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        match name {
            "value" => Ok(b.value(fernim_core::file::args::<f64>(name, args)?)),
            _ => Err(fernim_core::file::no_step(name)),
        }
    }
}

impl Visual for DecimalNumber {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        crate::saved::describe(&self.data(), self)
    }

    #[track_caller]
    fn root(&self) -> &VItem {
        &self.get().root
    }
    #[track_caller]
    fn root_mut(&mut self) -> &mut VItem {
        // The scene's edits all come through here, including the first step
        // of `Write` or `Transform`. This is the last chance to see where
        // the number is before it is taken apart.
        &mut self.refreshed().root
    }
}

impl From<DecimalNumber> for VItem {
    fn from(n: DecimalNumber) -> VItem {
        #[allow(unused_mut)]
        let mut v = n.root().clone();
        #[cfg(feature = "files")]
        fernim_core::file::remember_before(&mut v, n.data());
        v
    }
}

impl Interpolate for DecimalNumber {
    /// Interpolates the value, the transform, the style, the placement and the
    /// marks of the root, and shows the digits of the value in between.
    ///
    /// Both numbers must have the same options, except for the color and the
    /// backdrop. Otherwise this returns a clone of `self` when `t < 1.0` and of
    /// `other` from there on, like the [`VItem`] implementation.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::DecimalNumber;
    ///
    /// let m = DecimalNumber(0.0).interpolate(&DecimalNumber(9.0), 0.5);
    /// assert_eq!(m.text(), "4.50");
    /// ```
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 {
            return self.clone();
        }
        if t == 1.0 || !self.opts.same_layout(&other.opts) {
            return if t < 1.0 { self.clone() } else { other.clone() };
        }
        let mut out = self.clone();
        let a = out.refreshed().placed.clone();
        let b = other.clone().refreshed().placed.clone();
        out.value = mix(self.value, other.value, t);
        let text = out.text();
        if text == self.text() && text == other.text() {
            // The same digits all along: no need to lose their own colors.
            *out.root_mut() = self.root().interpolate(other.root(), t);
        } else {
            let map = a.map.lerp(&b.map, t.into());
            let style = a.style.lerp(&b.style, t);
            out.redraw(&text, Placed { map, style });
            Style::of(self.root())
                .lerp(&Style::of(other.root()), t)
                .apply(out.root_mut());
            let (from, to) = (&self.root().marks, &other.root().marks);
            if from.len() == to.len() {
                let marks = from.iter().zip(to).map(|(p, q)| p.lerp(*q, t));
                out.root_mut().marks = marks.collect();
            }
            out.root_mut().place_between(self.root(), other.root(), t);
        }
        out
    }
}

/// Animates the value of a [`DecimalNumber`].
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{DecimalAnimExt, DecimalNumber};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let n = sc.add(DecimalNumber(0.0).decimals(0));
/// sc.play(n.anim().value(1500.0).shift(UP).rate(linear));
/// let tl = sc.finish();
/// assert_eq!(tl.eval_item(n, 0.5).unwrap().text(), "750");
/// assert_eq!(tl.eval_item(n, 1.0).unwrap().text(), "1,500");
/// ```
pub trait DecimalAnimExt {
    /// Counts from the current value to `v`, and ends at exactly `v`.
    ///
    /// Combines with the other steps of the builder in any order. Mind that
    /// `scale` and `rotate` turn around the center of the number as it is at
    /// that step, so before or after `value` they act around different
    /// points if the width changes. A color step after `value` that adds
    /// digits to a number with a colored unit may give some digits a tint of
    /// the unit's color on the way; the end is right.
    ///
    /// # Panics
    ///
    /// If `v` is infinite or NaN.
    fn value(self, v: impl Into<f64>) -> Self;
}

impl DecimalAnimExt for AnimBuilder<DecimalNumber> {
    #[track_caller]
    fn value(self, v: impl Into<f64>) -> Self {
        let v = v.into();
        check_finite(v);
        let step = |b: Self| {
            b.op(move |start, a, out| {
                out.set_value(mix(start.value, v, a));
            })
        };
        #[cfg(feature = "files")]
        return self.as_step("value", &v, step);
        #[cfg(not(feature = "files"))]
        step(self)
    }
}
