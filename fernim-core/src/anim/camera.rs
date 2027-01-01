//! The steps of [`AnimBuilder`] for the [`Camera`].

use super::AnimBuilder;
use super::builder::{Goal, LateStep, Op, step, step_to};
use crate::coords::Place;
use crate::item::{Interpolate, Item, Placement};
use crate::scene::camera::{blend, blend_fov, blend_height, check_fov, check_zoom};
use crate::scene::{Camera, Follow, IntoTarget, Recorder, Scene, Target};
use glam::Vec3;
use std::sync::Arc;

/// Those that say where it goes, and nothing else, are also in the [`Camera`] itself, to place it
/// without an animation.
impl AnimBuilder<Camera> {
    /// For the steps that change the height: what all of them do to the focus goes as
    /// the height does.
    fn paced(self) -> Self {
        self.final_op("pace", |start, a, out| out.pace(start, a))
    }

    /// For the steps that change `theta`, also while the camera
    /// [turns](crate::timeline::Handle::spin) by itself.
    fn turned(self, stops: bool) -> Self {
        self.turning(stops, Camera::turn, |out, start| out.theta = start.theta)
    }

    /// Magnifies what is seen by `factor`: `2.0` shows half as much, and `0.5`
    /// twice as much. It is even: equal times magnify by the same factor.
    ///
    /// If the point it looks at changes too, with [`move_to`](Self::move_to) or
    /// [`shift`](Self::shift), it goes there as the height changes: fast at first when
    /// it magnifies, so the target of a large zoom stays in the frame.
    ///
    /// # Panics
    ///
    /// If `factor` is not finite and positive.
    #[track_caller]
    pub fn zoom(self, factor: f32) -> Self {
        check_zoom(factor);
        step!(self, zoom(factor), {
            self.op(move |_, a, out| out.height /= factor.powf(a))
                .paced()
        })
    }

    /// Looks at `target`: a point, coordinates such as `axes.at(2.0, 1.0)`, or an item where it is
    /// when the `play` begins (see [`Place`]). To go with something that moves, there is [`follow`](Self::follow).
    ///
    /// # Panics
    ///
    /// When played, if it is a place of another scene.
    pub fn move_to(self, target: impl Into<Place>) -> Self {
        let target = target.into();
        step_to!(self, move_to(=> target), {
            self.op_to(Goal::Center, target, |target, step, out| {
                out.aim_at(target, step.t);
            })
        })
    }

    /// Looks at `point`, and goes with it from then on: a point that moves, the handle of an item
    /// or anything else that a [`Follow`](struct@Follow) is made from.
    ///
    /// During the animation the point goes to the middle of the frame, in a straight line if it
    /// is still, also with a [`zoom`](Self::zoom). Then it stays there during all the `play`s and
    /// `wait`s that come, until the camera is told to look somewhere else, with
    /// [`move_to`](Self::move_to), [`frame`](Self::frame), [`reset`](Self::reset) or another
    /// `follow`, or its [`focus`](Camera#structfield.focus) is changed with [`Scene::set`].
    /// Those start from where it is, without jumps. All the other steps work meanwhile, and
    /// with [`shift`](Self::shift) the point is not in the middle, but always as far from it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(RIGHT * 3.0));
    /// let cam = sc.camera();
    /// sc.play(cam.anim().zoom(2.0).follow(dot));
    /// sc.play(dot.anim().rotate_about(PI, ORIGIN)); // in the middle all the time
    /// assert!((sc.get(cam).focus - LEFT * 3.0).length() < 1e-4);
    /// sc.play(cam.anim().reset());
    /// ```
    ///
    /// The image moves as the point does. One that turns at each step, as the
    /// tip of many vectors that draw a figure, makes it shake: follow something smoother that is
    /// near it, such as the tip of only some of them.
    ///
    /// An updater of the camera that changes its focus goes on top of this. While the point is
    /// nowhere, as at coordinates that are not in the scene, the camera looks where it did before
    /// it followed it.
    ///
    /// It has to be the camera of the scene: any other follows nothing.
    ///
    /// # Panics
    ///
    /// When played, if the point is of something in another scene.
    pub fn follow(self, point: impl Into<Follow>) -> Self {
        self.late(Following(point.into()))
    }

    /// Moves the point it looks at by `v`. If it [follows](Self::follow) something, it goes on
    /// doing so, from there.
    pub fn shift(self, v: Vec3) -> Self {
        step!(self, shift(crate::item::Point(v)), {
            self.op(move |_, a, out| out.aim_by(v * a))
        })
    }

    /// Turns to these angles, in radians: `theta` around `OUT` and `phi` away
    /// from it (see [`Camera`]). The angles are interpolated, so a `theta` that
    /// is `TAU` more than the present one is a full turn. A camera that
    /// [turns by itself](crate::timeline::Handle::spin) stops there, by the shortest way.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let cam = sc.camera();
    /// sc.play(cam.anim().orbit(30.0 * DEGREES, 60.0 * DEGREES));
    /// assert_eq!(sc.get(cam).phi, 60.0 * DEGREES);
    /// ```
    pub fn orbit(self, theta: f32, phi: f32) -> Self {
        step!(self, orbit(theta, phi), {
            self.op(move |_, a, out| {
                out.theta = blend(out.theta, theta, a);
                out.phi = blend(out.phi, phi, a);
            })
            .turned(true)
        })
    }

    /// Like [`orbit`](Self::orbit), from the present angles.
    pub fn orbit_by(self, dtheta: f32, dphi: f32) -> Self {
        step!(self, orbit_by(dtheta, dphi), {
            let step = self.op(move |_, a, out| {
                out.theta += dtheta * a;
                out.phi += dphi * a;
            });
            if dtheta == 0.0 {
                step
            } else {
                step.turned(false)
            }
        })
    }

    /// Turns the camera to `angle` radians around the line it looks along. The
    /// image turns the other way.
    pub fn roll(self, angle: f32) -> Self {
        step!(self, roll(angle), {
            self.op(move |_, a, out| out.roll = blend(out.roll, angle, a))
        })
    }

    /// Changes the vertical field of view to `angle` radians. `0` is without
    /// perspective. What is at the point it looks at keeps its size.
    ///
    /// # Panics
    ///
    /// If `angle` is not at least `0` and less than `PI`.
    #[track_caller]
    pub fn fov(self, angle: f32) -> Self {
        check_fov(angle);
        step!(self, fov(angle), {
            self.op(move |_, a, out| out.fov = blend_fov(out.fov, angle, a))
        })
    }

    /// Goes to where `item` fills the frame, with `margin` units of the scene on
    /// each side.
    ///
    /// It is for the item as it is when the animation ends, with its link and
    /// its updaters, and for the orientation and the field of view that all the
    /// steps leave. Only what is already recorded counts: in the same `play`,
    /// write the animations of the item before that of the camera. The result
    /// of a simulation is not known yet. Updaters of the camera itself are not
    /// taken into account.
    ///
    /// The frame is that of the [`SceneConfig`](crate::scene::SceneConfig). An
    /// item without points changes nothing, and one without size is only looked
    /// at. What is fixed on the screen does not count, and what
    /// [faces](crate::item::Placement::Facing) the camera counts as a point: its size
    /// in the frame is always the same.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let sq = sc.add(Square(2.0));
    /// let cam = sc.camera();
    /// sc.play((sq.anim().shift(UP), cam.anim().frame(sq, 0.5)));
    /// assert!((sc.get(cam).focus - UP).length() < 1e-4);
    /// assert!((sc.get(cam).height - 3.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If `margin` is not finite. When played, if `item` cannot be resolved (see
    /// [`Scene::resolve`]).
    #[track_caller]
    pub fn frame(self, item: impl IntoTarget, margin: f32) -> Self {
        assert!(
            margin.is_finite(),
            "fernim: margin must be finite, got {margin}"
        );
        let framing = Framing {
            item: item.into_target(),
            margin,
        };
        self.late(framing).unsaid(Self::paced)
    }

    /// Goes back to [`Camera::default`]. Angles are not taken modulo a turn: if `theta` is
    /// `TAU`, after a full turn, it turns all the way back. But a camera that
    /// [turns by itself](crate::timeline::Handle::spin), or has done so, goes by the shortest way,
    /// and stops.
    ///
    /// To go back to another place, there is [`Restore`](struct@super::Restore).
    pub fn reset(self) -> Self {
        step!(self, reset(), {
            self.op(|_, a, out| {
                let to = Camera::default();
                let mut now = out.interpolate(&to, a);
                // the height sets the pace of the focus afterwards
                now.aim_like(out);
                now.aim_at(to.focus, a);
                *out = now;
            })
            .paced()
            .turned(true)
        })
    }
}

/// The step of [`AnimBuilder::follow`].
struct Following(Follow);

impl LateStep<Camera> for Following {
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let point = crate::file::value(&self.0)?;
        Ok(serde_json::json!({ "follow": point }))
    }

    fn prepare(&mut self, _scene: &mut Scene) {}

    fn record(self: Box<Self>, rec: &mut Recorder, _end: &Camera, _duration: f32) -> Op<Camera> {
        let point = rec.followed(self.0);
        Arc::new(move |_, a, out| out.aim_after(point, a))
    }
}

/// The step of [`AnimBuilder::frame`].
struct Framing<T: Item> {
    item: Target<T>,
    margin: f32,
}

impl<T: Item> LateStep<Camera> for Framing<T> {
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let args = crate::file::value(&(&self.item, self.margin))?;
        Ok(serde_json::json!({ "frame": args }))
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.item = scene.resolve(&self.item).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder, end: &Camera, duration: f32) -> Op<Camera> {
        let item = rec.resolve(&self.item);
        let drawn = rec.drawn(item, duration);
        let end = rec.gone_on(rec.scene_camera(), *end, duration);
        let points = drawn.iter().flat_map(|v| match (v.placement, &v.pivot) {
            (Some(Placement::Screen), _) => &[],
            (Some(Placement::Facing), Some(pivot)) if !v.points.is_empty() => {
                std::slice::from_ref(pivot)
            }
            _ => &v.points[..],
        });
        let fit = end.fit(points.copied(), self.margin, rec.aspect());
        Arc::new(move |_, a, out| {
            let Some((focus, height)) = fit else { return };
            out.aim_at(focus, a);
            if let Some(height) = height {
                out.height = blend_height(out.height, height, a);
            }
        })
    }
}
