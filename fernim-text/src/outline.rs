//! Glyph outlines and Typst curves as cubic [`VItem`] paths.

use fernim_core::item::VItem;
use glam::Vec3;
use ttf_parser::{GlyphId, OutlineBuilder};

/// Builds a [`VItem`] path from outline commands, mapping each point with
/// `map` (font units to world units). Quadratics are raised to cubics.
pub(crate) struct PathBuilder<F: Fn(f32, f32) -> Vec3> {
    pub(crate) item: VItem,
    map: F,
    start: Vec3,
    open: bool,
}

impl<F: Fn(f32, f32) -> Vec3> PathBuilder<F> {
    pub(crate) fn new(map: F) -> Self {
        Self {
            item: VItem::empty(),
            map,
            start: Vec3::ZERO,
            open: false,
        }
    }

    fn current(&self) -> Vec3 {
        self.item.points.last().copied().unwrap_or(self.start)
    }

    pub(crate) fn finish(mut self) -> VItem {
        if self.open {
            self.item.finish_path();
        }
        self.item
    }
}

impl<F: Fn(f32, f32) -> Vec3> OutlineBuilder for PathBuilder<F> {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.open {
            self.item.finish_path();
        }
        self.start = (self.map)(x, y);
        self.item.start_new_path(self.start);
        self.open = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.item.add_line_to((self.map)(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let a = self.current();
        let c = (self.map)(x1, y1);
        let e = (self.map)(x, y);
        self.item.add_cubic_bezier_curve_to(
            a + (c - a) * (2.0 / 3.0),
            e + (c - e) * (2.0 / 3.0),
            e,
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1, c2, e) = ((self.map)(x1, y1), (self.map)(x2, y2), (self.map)(x, y));
        self.item.add_cubic_bezier_curve_to(c1, c2, e);
    }

    fn close(&mut self) {
        if self.open {
            self.item.close_path(self.start);
            self.open = false;
        }
    }
}

/// The outline of glyph `id` of `face`, each point mapped with `map`.
/// `None` for glyphs without an outline (spaces, bitmap-only glyphs).
pub(crate) fn glyph(
    face: &ttf_parser::Face<'_>,
    id: u16,
    map: impl Fn(f32, f32) -> Vec3,
) -> Option<VItem> {
    let mut b = PathBuilder::new(map);
    face.outline_glyph(GlyphId(id), &mut b)?;
    let v = b.finish();
    (!v.points.is_empty()).then_some(v)
}
