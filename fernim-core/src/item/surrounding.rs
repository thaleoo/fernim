//! [`struct@SurroundingRectangle`]: a rectangle around something.

use super::geometry::{fill_setter, stroke_setter};
use super::style::{color_setters, outline_setters};
use super::{Fill, IntoItem, Rectangle, RoundedRectangle, Stroke, VItem};
use crate::math::consts::YELLOW;
use crate::scene::{Addable, InScene, Outline, Scene, Surround};
use crate::timeline::Handle;

/// A rectangle around something, 0.1 away from it.
///
/// It goes around anything that is a [`Surround`]: a handle, a part of an item, a `&` of an
/// item, some coordinates, or several of them.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let g = vgroup![Square(1.0), Circle(0.5)].arrange(RIGHT, 1.0).on(&mut sc);
/// sc.play(Create(g));
/// let frame = SurroundingRectangle(g.part(&[0])).buff(0.2).on(&mut sc);
/// sc.play(Create(frame));
/// // and now around the other one
/// sc.play(Transform(frame, SurroundingRectangle(g.part(&[1])).corner_radius(0.1)));
/// ```
///
/// # Where it is
///
/// Around what is seen of the item, without counting the width of its stroke. It does so once:
/// now for a `&` of an item, and for what is in the scene, when the rectangle is added, which is
/// when the `play` that takes it begins. For one that follows an item there is
/// [`Redraw`](struct@crate::scene::Redraw):
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let circle = sc.add(Circle(1.0));
/// sc.add(Redraw(move |cx| SurroundingRectangle(&cx.get(circle))));
/// sc.play(circle.anim().scale(2.0));
/// ```
///
/// It is on the same plane as [`Circumscribe`](struct@crate::anim::Circumscribe) would be, and
/// [fixed](crate::item::Placement::Screen) on the screen if the item is. It has the
/// [`z_index`](VItem#structfield.z_index) of the item, so if it is filled, it covers what was
/// added before it.
#[derive(Clone, Debug)]
pub struct SurroundingRectangle<P = Outline> {
    around: P,
    buff: f32,
    corner_radius: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl SurroundingRectangle {
    /// A yellow rectangle around `near`, without a fill.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<S: Surround>(near: S) -> SurroundingRectangle<S::Kept> {
        SurroundingRectangle {
            around: near.keep(),
            buff: 0.1,
            corner_radius: 0.0,
            stroke: Stroke::new(YELLOW, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
}

impl<P> SurroundingRectangle<P> {
    /// Sets the gap between the item and the rectangle (default `0.1`). With one that is
    /// negative it goes inside of the item.
    ///
    /// # Panics
    ///
    /// If `b` is not finite.
    #[track_caller]
    pub fn buff(mut self, b: f32) -> Self {
        assert!(
            b.is_finite(),
            "fernim: the buff of a surrounding rectangle must be finite, got {b}"
        );
        self.buff = b;
        self
    }

    /// Sets the radius of the corners (default `0`), or as much of it as fits.
    ///
    /// # Panics
    ///
    /// If `r` is negative or not finite.
    #[track_caller]
    pub fn corner_radius(mut self, r: f32) -> Self {
        assert!(
            r.is_finite() && r >= 0.0,
            "fernim: the corner_radius of a surrounding rectangle must be finite and not \
             negative, got {r}"
        );
        self.corner_radius = r;
        self
    }
    stroke_setter!();
    fill_setter!();

    /// The same around something else.
    fn around(self, outline: Outline) -> SurroundingRectangle {
        let Self {
            around: _,
            buff,
            corner_radius,
            stroke,
            backdrop,
            fill,
        } = self;
        SurroundingRectangle {
            around: outline,
            buff,
            corner_radius,
            stroke,
            backdrop,
            fill,
        }
    }
}

impl SurroundingRectangle {
    /// Builds the item. Around nothing, it has no points.
    pub fn build(self) -> VItem {
        let around = self.around.around();
        let mut v = around.map_or_else(VItem::empty, |around| {
            let size = ((around.half + self.buff) * 2.0).max(glam::Vec2::ZERO);
            let v = if self.corner_radius > 0.0 {
                RoundedRectangle::new(size.x, size.y, self.corner_radius).build()
            } else {
                Rectangle::new(size.x, size.y).build()
            };
            around.place_own(v, self.around.z_index())
        });
        (v.stroke, v.fill, v.backdrop) = (self.stroke, self.fill, self.backdrop);
        v
    }
}

impl From<SurroundingRectangle> for VItem {
    fn from(b: SurroundingRectangle) -> VItem {
        b.build()
    }
}

impl IntoItem for SurroundingRectangle {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

impl<P: InScene> Addable for SurroundingRectangle<P> {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        let outline = self.around.find(scene);
        self.around(outline).add_to(scene, visible)
    }
}

/// Short for [`SurroundingRectangle::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn SurroundingRectangle<S: Surround>(near: S) -> SurroundingRectangle<S::Kept> {
    SurroundingRectangle::new(near)
}
