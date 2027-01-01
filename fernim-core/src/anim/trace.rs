//! [`Trace`]: the line that something leaves as it moves.

use crate::item::{IntoPaint, Stroke, VItem, Visual};
use crate::math::consts::WHITE;
use crate::scene::target::or_panic;
use crate::scene::{Addable, IntoTarget, Scene, Spot, SpotFn, Target, UpdateCx};
use crate::timeline::{Handle, ItemId};
use glam::Vec3;
use std::sync::Arc;

/// The item that it follows, if it is the center of one, and where that is.
type Source = dyn Fn(&mut Scene) -> (Option<ItemId>, Arc<SpotFn>) + Send + Sync;

/// The line along which a point has gone since the trace was added. It always ends
/// exactly where the point is.
///
/// [`Handle::trace`] follows the center of an item, whatever moves it: animations,
/// updaters, simulations or the axes that it is linked to. [`Trace::new`] follows any
/// point. It is white and 4 wide unless [`stroke`](Self::stroke) says otherwise.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(RIGHT));
/// let trail = sc.add(dot.trace().stroke(YELLOW, 4.0));
/// sc.play(dot.anim().rotate_about(PI, ORIGIN));
/// sc.play((dot.anim().shift(UP), trail.anim().color(RED)));
/// let end = sc.get(dot).center();
///
/// let trail = sc.finish().eval_item(trail, 2.0).unwrap();
/// assert_eq!(trail.points.first(), Some(&RIGHT));
/// assert!((*trail.points.last().unwrap() - end).length() < 1e-4);
/// ```
///
/// Its style can be animated while it grows, but not its shape: moving it does nothing,
/// and [`Create`](struct@super::Create) just shows it.
///
/// # What it is made of
///
/// Straight lines between places where the point has been: in each frame, or in each step if
/// there are [`substeps`](Scene::substeps), where something starts or ends, and as many more as
/// it takes between them for a curve to look like one, whatever the frames per second. So a
/// corner is still a corner. What a simulation moves goes straight from one step to the next: if
/// it goes fast, more substeps make it smoother. If the point jumps, as with [`Scene::set`], the line goes straight to where it lands. While it is
/// still nothing is added, and a position that is not finite is left out.
///
/// These places are only known when the recording ends. Until then the trace is empty: for
/// [`Scene::get`], for animations that use its shape and for the functions of simulations
/// and of other traces. So the trace of an item whose updater reads a trace is wrong.
/// [`Scene::clear_updaters`] erases it.
///
/// # Where it is drawn
///
/// Over the item, if they have the same `z_index`, because it was added later. To put it
/// behind:
///
/// ```
/// # use fernim_core::prelude::*;
/// # let mut sc = Scene::new(SceneConfig::default());
/// # let dot = sc.add(Dot(ORIGIN));
/// let trail = sc.add(dot.trace());
/// sc.set(trail, |v| v.z_index = -1);
/// ```
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Trace {
    source: Arc<Source>,
    stroke: Stroke,
    last: Option<f32>,
}

impl Trace {
    /// Follows the point that `point` gives at each instant, which can depend on several
    /// items.
    ///
    /// The trace is in the scene. If the points are places in the frame, set its
    /// [`placement`](VItem#structfield.placement) with [`Scene::set`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Dot(LEFT));
    /// let b = sc.add(Dot(RIGHT));
    /// let middle = sc.add(Trace::new(move |cx| {
    ///     (cx.get(a).center() + cx.get(b).center()) / 2.0
    /// }));
    /// sc.play((a.anim().shift(UP), b.anim().shift(UP)));
    /// let trail = sc.finish().eval_item(middle, 1.0).unwrap();
    /// assert!((trail.height() - 1.0).abs() < 1e-4);
    /// ```
    pub fn new(point: impl Fn(&mut UpdateCx) -> Vec3 + Send + Sync + 'static) -> Self {
        let spot: Arc<SpotFn> = Arc::new(move |cx: &mut UpdateCx| Spot {
            point: Some(point(cx)),
            placement: None,
        });
        Self::from_source(move |_| (None, spot.clone()))
    }

    fn from_source(
        source: impl Fn(&mut Scene) -> (Option<ItemId>, Arc<SpotFn>) + Send + Sync + 'static,
    ) -> Self {
        Self {
            source: Arc::new(source),
            stroke: Stroke::new(WHITE, 4.0),
            last: None,
        }
    }

    /// Sets its paint and its width.
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Stroke::new(paint, width);
        self
    }

    /// Leaves only what the point has gone through in the last `seconds`. When it stops,
    /// the line shrinks until nothing is left.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(ORIGIN));
    /// let trail = sc.add(dot.trace().last(0.5));
    /// sc.play(dot.anim().shift(RIGHT * 4.0).duration(2.0).rate(linear));
    /// sc.wait(1.0);
    /// let tl = sc.finish();
    /// let length = |t| tl.eval_item(trail, t).unwrap().width();
    /// assert!((length(1.0) - 1.0).abs() < 1e-3);
    /// assert!((length(2.25) - 0.5).abs() < 1e-3);
    /// assert_eq!(length(3.0), 0.0);
    /// ```
    ///
    /// # Panics
    ///
    /// If `seconds` is not finite and positive.
    #[track_caller]
    pub fn last(mut self, seconds: f32) -> Self {
        assert!(
            seconds.is_finite() && seconds > 0.0,
            "fernim: a trace cannot last {seconds}s; it must be finite and positive"
        );
        self.last = Some(seconds);
        self
    }
}

impl Addable for Trace {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        let (of, spot) = (self.source)(scene);
        #[cfg(feature = "files")]
        let saved = of.map(|id| TraceData {
            item: crate::file::Traced::new(id),
            stroke: self.stroke.clone(),
            last: self.last,
        });
        let h = scene.quietly(|scene| {
            let mut line = VItem::empty();
            line.stroke = self.stroke;
            let h = line.add_to(scene, visible);
            scene.trace(h, spot, self.last);
            h
        });
        #[cfg(feature = "files")]
        if let Some(saved) = saved {
            scene.said_object(h, visible, "Trace", &saved);
            return h;
        }
        let _ = of;
        scene.said_drawn_by_code(h, visible, "Trace");
        h
    }
}

/// The [`Trace`] of an item as it is in a file.
#[cfg(feature = "files")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TraceData {
    item: crate::file::Traced,
    stroke: Stroke,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<f32>,
}

#[cfg(feature = "files")]
impl crate::file::SceneObject for TraceData {
    const NAME: &'static str = "Trace";
}

#[cfg(feature = "files")]
impl Addable for TraceData {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        let mut trace = self.item.trace();
        trace.stroke = self.stroke;
        if let Some(seconds) = self.last {
            trace = trace.last(seconds);
        }
        trace.add_to(scene, visible)
    }
}

impl<T: Visual> Handle<T> {
    /// The line that the center of this item leaves from the moment when the trace is
    /// added: see [`Trace`](struct@Trace).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.add(dot.trace().stroke(YELLOW, 3.0).last(1.0));
    /// sc.play(dot.anim().shift(RIGHT * 3.0));
    /// ```
    ///
    /// That of an item [fixed](crate::item::Placement::Screen) on the screen is fixed too.
    /// Any other is a line in the scene. If the item faces the camera, the line goes through
    /// the places of the scene where its center has been seen. An item that changes from one
    /// to the other takes all of its trace with it, and what was drawn is not converted.
    ///
    /// The trace of a part of something that faces the camera depends on the camera, so a
    /// camera that follows it is a [cycle](crate::timeline::EvalError::Cycle).
    ///
    /// It follows the axes that the item is linked to only through the item: what is
    /// already drawn stays if they change. It goes on if the item is hidden, but stops,
    /// until it is shown again, if it turns into another one, as in
    /// [`ReplacementTransform`](struct@super::ReplacementTransform), or is undrawn by
    /// [`Uncreate`](struct@super::Uncreate).
    ///
    /// While the item is drawn by [`Create`](struct@super::Create) or [`Write`](struct@super::Write),
    /// undrawn, or changes its shape, its center moves and leaves a line. Add the trace after that.
    pub fn trace(self) -> Trace {
        self.into_target().trace()
    }
}

impl<T: Visual> Target<T> {
    /// Like [`Handle::trace`], for the item that this refers to when the trace is added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Dot(RIGHT)]);
    /// sc.add(g.part(&[1]).trace());
    /// sc.play(g.anim().rotate(PI));
    /// ```
    pub fn trace(&self) -> Trace {
        let target = self.clone();
        Trace::from_source(move |scene| {
            let h = or_panic(scene.find(target.clone()));
            (Some(h.id), Arc::new(move |cx: &mut UpdateCx| cx.spot(h)))
        })
    }
}

crate::short::short! {
    Trace (point: impl Fn(&mut UpdateCx) -> Vec3 + Send + Sync + 'static) -> Trace;
}
