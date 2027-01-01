//! [`EditExt`]: changing an item in place.

use super::bend::{divide_bent, map_points_of};
use super::{Cap, FillRule, IntoMatrix, IntoPaint, Join, Point, Visual};
use crate::scene::FrameRect;
use glam::Vec3;

/// Changing an item in place, whatever its type: a text, a number, some axes, a graph.
///
/// They are the methods of [`VItem`](super::VItem) with a `&mut`, on the
/// [root](Visual::root_mut) of the item.
/// So what [`Scene::set`](crate::scene::Scene::set), an updater of
/// [`Scene::always`](crate::scene::Scene::always) or
/// [`AnimBuilder::to`](crate::anim::AnimBuilder::to) gives is changed in the same way if it is a
/// circle or a formula. They give the item back, for one more.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// sc.set(axes, |axes| {
///     axes.shift(UP).stroke(GRAY, 1.0);
/// });
/// assert!((sc.get(axes).c2p(0.0, 0.0) - UP).length() < 1e-5);
/// ```
///
/// An item of your own in a variable, which is not a `&mut`, goes to those of
/// [`ItemExt`](super::ItemExt) with the same name, which give it back.
pub trait EditExt: Visual {
    /// Applies `f` to every point: see [`VItem::apply_fn`](super::VItem::apply_fn), and for some
    /// axes [`AnimBuilder::apply_fn`](crate::anim::AnimBuilder::apply_fn).
    fn apply_fn(&mut self, f: &impl Fn(Vec3) -> Vec3) -> &mut Self {
        divide_bent(self.root_mut(), f);
        map_points_of(self, f);
        self
    }

    /// Transforms every point by a matrix: see [`VItem::apply_matrix`](super::VItem::apply_matrix).
    fn apply_matrix(&mut self, mat: impl IntoMatrix) -> &mut Self {
        self.root_mut().apply_matrix(mat);
        self
    }

    /// Moves it by `v`: see [`VItem::shift`](super::VItem::shift).
    fn shift(&mut self, v: Vec3) -> &mut Self {
        self.root_mut().shift(v);
        self
    }

    /// Makes it `factor` times as large around its center: see
    /// [`VItem::scale`](super::VItem::scale).
    fn scale(&mut self, factor: f32) -> &mut Self {
        self.root_mut().scale(factor);
        self
    }

    /// Makes it `factor` times as large around `about`: see
    /// [`VItem::scale_about`](super::VItem::scale_about).
    fn scale_about(&mut self, factor: f32, about: impl Into<Point>) -> &mut Self {
        self.root_mut().scale_about(factor, about);
        self
    }

    /// Turns it `angle` radians around its center: see
    /// [`VItem::rotate`](super::VItem::rotate).
    fn rotate(&mut self, angle: f32) -> &mut Self {
        self.root_mut().rotate(angle);
        self
    }

    /// Turns it `angle` radians around `about`: see
    /// [`VItem::rotate_about`](super::VItem::rotate_about).
    fn rotate_about(&mut self, angle: f32, about: impl Into<Point>) -> &mut Self {
        self.root_mut().rotate_about(angle, about);
        self
    }

    /// Turns it `angle` radians around the line through `about` along `axis`: see
    /// [`VItem::rotate_axis`](super::VItem::rotate_axis).
    fn rotate_axis(&mut self, angle: f32, axis: Vec3, about: impl Into<Point>) -> &mut Self {
        self.root_mut().rotate_axis(angle, axis, about);
        self
    }

    /// Takes its center to `target`: see [`VItem::move_to`](super::VItem::move_to).
    fn move_to(&mut self, target: impl Into<Point>) -> &mut Self {
        self.root_mut().move_to(target);
        self
    }

    /// Scales it to this width: see [`VItem::fit_width`](super::VItem::fit_width).
    fn fit_width(&mut self, width: f32) -> &mut Self {
        self.root_mut().fit_width(width);
        self
    }

    /// Scales it to this height: see [`VItem::fit_height`](super::VItem::fit_height).
    fn fit_height(&mut self, height: f32) -> &mut Self {
        self.root_mut().fit_height(height);
        self
    }

    /// Stretches it along an axis: see [`VItem::stretch`](super::VItem::stretch).
    fn stretch(&mut self, factor: f32, dim: usize) -> &mut Self {
        self.root_mut().stretch(factor, dim);
        self
    }

    /// Takes it to the edge or the corner of the frame in `direction`: see
    /// [`VItem::to_edge`](super::VItem::to_edge).
    fn to_edge(&mut self, direction: Vec3, buff: f32) -> &mut Self {
        self.root_mut().to_edge(direction, buff);
        self
    }

    /// Takes it to the edge or the corner of `frame` in `direction`: see
    /// [`VItem::to_edge_of`](super::VItem::to_edge_of).
    fn to_edge_of(&mut self, frame: FrameRect, direction: Vec3, buff: f32) -> &mut Self {
        self.root_mut().to_edge_of(frame, direction, buff);
        self
    }

    /// Takes it next to `target`, on its side towards `direction`: see
    /// [`VItem::next_to`](super::VItem::next_to).
    fn next_to(&mut self, target: &impl Visual, direction: Vec3, buff: f32) -> &mut Self {
        self.root_mut().next_to(target, direction, buff);
        self
    }

    /// Aligns its edge in `direction` with that of `target`: see
    /// [`VItem::align_to`](super::VItem::align_to).
    fn align_to(&mut self, target: &impl Visual, direction: Vec3) -> &mut Self {
        self.root_mut().align_to(target, direction);
        self
    }

    /// Sets the paint and the width of its stroke: see
    /// [`VItem::stroke`](super::VItem::stroke).
    #[track_caller]
    fn stroke(&mut self, paint: impl IntoPaint, width: f32) -> &mut Self {
        self.root_mut().stroke(paint, width);
        self
    }

    /// Sets the paint of its stroke and of its fill: see
    /// [`VItem::color`](super::VItem::color).
    #[track_caller]
    fn color(&mut self, paint: impl IntoPaint) -> &mut Self {
        self.root_mut().color(paint);
        self
    }

    /// Sets the paint of its stroke: see
    /// [`VItem::stroke_color`](super::VItem::stroke_color).
    #[track_caller]
    fn stroke_color(&mut self, paint: impl IntoPaint) -> &mut Self {
        self.root_mut().stroke_color(paint);
        self
    }

    /// Sets the width of its stroke: see
    /// [`VItem::stroke_width`](super::VItem::stroke_width).
    fn stroke_width(&mut self, width: f32) -> &mut Self {
        self.root_mut().stroke_width(width);
        self
    }

    /// Sets the paint of its fill: see
    /// [`VItem::fill_color`](super::VItem::fill_color).
    #[track_caller]
    fn fill_color(&mut self, paint: impl IntoPaint) -> &mut Self {
        self.root_mut().fill_color(paint);
        self
    }

    /// Sets the opacity of its fill: see
    /// [`VItem::fill_opacity`](super::VItem::fill_opacity).
    fn fill_opacity(&mut self, opacity: f32) -> &mut Self {
        self.root_mut().fill_opacity(opacity);
        self
    }

    /// Sets its opacity, of the stroke and of the fill: see
    /// [`VItem::opacity`](super::VItem::opacity).
    fn opacity(&mut self, opacity: f32) -> &mut Self {
        self.root_mut().opacity(opacity);
        self
    }

    /// Draws it over what has a lower `z`: see
    /// [`VItem::z_index`](super::VItem::z_index).
    fn z_index(&mut self, z: i32) -> &mut Self {
        self.root_mut().z_index(z);
        self
    }

    /// Sets the ends of its strokes: see [`VItem::cap`](super::VItem::cap).
    fn cap(&mut self, cap: Cap) -> &mut Self {
        self.root_mut().cap(cap);
        self
    }

    /// Sets the corners of its strokes: see [`VItem::join`](super::VItem::join).
    fn join(&mut self, join: Join) -> &mut Self {
        self.root_mut().join(join);
        self
    }

    /// Draws an outline behind it: see [`VItem::backdrop`](super::VItem::backdrop).
    #[track_caller]
    fn backdrop(&mut self, paint: impl IntoPaint, width: f32) -> &mut Self {
        self.root_mut().backdrop(paint, width);
        self
    }

    /// Sets what is inside of it: see [`VItem::fill_rule`](super::VItem::fill_rule).
    fn fill_rule(&mut self, rule: FillRule) -> &mut Self {
        self.root_mut().fill_rule(rule);
        self
    }

    /// Sets the paint and the opacity of its fill: see [`VItem::fill`](super::VItem::fill).
    #[track_caller]
    fn fill(&mut self, paint: impl IntoPaint, opacity: f32) -> &mut Self {
        self.root_mut().fill(paint, opacity);
        self
    }

    /// Sets how much it shines under a light: see [`VItem::shine`](super::VItem::shine).
    fn shine(&mut self, shine: f32) -> &mut Self {
        self.root_mut().shine(shine);
        self
    }

    /// Multiplies its opacity by `k`: see [`VItem::scale_opacity`](super::VItem::scale_opacity).
    fn scale_opacity(&mut self, k: f32) -> &mut Self {
        self.root_mut().scale_opacity(k);
        self
    }

    /// Gives it the style of `other`: see [`VItem::match_style`](super::VItem::match_style).
    fn match_style(&mut self, other: &impl Visual) -> &mut Self {
        self.root_mut().match_style(other);
        self
    }
}

impl<T: Visual> EditExt for T {}
