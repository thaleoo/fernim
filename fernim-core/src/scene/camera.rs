//! [`Camera`]: from where a scene is seen.

use super::aim::Following;
use super::update::ItemSource;
use super::{FrameRect, Recorder, Run, RunUntil, Runs, Scene, Words};
use crate::item::{Interpolate, Item, RenderList, VItem};
use crate::math::consts::PI;
use crate::scene::FRAME_HEIGHT;
use crate::timeline::{Evaluator, Handle};
use glam::{DMat3, DVec2, DVec3, Mat3, Vec2, Vec3};
use std::any::Any;
use std::f64::consts::TAU;

/// From where a scene is seen: a point to look at, an orientation, how much is
/// seen and how strong the perspective is.
///
/// A scene has one, [`Scene::camera`], which is animated like any other item.
/// With the default, the XY plane is seen from the front, 8 units tall and
/// with the origin in the middle, and the coordinates of the scene are those
/// of the frame.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(RIGHT * 2.0));
/// sc.play(sc.camera().anim().zoom(2.0).move_to(RIGHT));
///
/// let frame = sc.finish().frame_at(1.0).unwrap();
/// let at = frame.camera.project(frame.items[0].center()).unwrap();
/// assert!((at.x - 2.0).abs() < 1e-4 && at.y.abs() < 1e-4);
/// # let _ = dot;
/// ```
///
/// An item can also be fixed on the screen, or always face the camera: see
/// [`Placement`](crate::item::Placement).
///
/// It draws nothing. `sc.add(Camera::default())` is allowed, but gives an item
/// that nobody looks through: only that of [`Scene::camera`] counts.
///
/// What is nearer to the camera is drawn over what is farther, and figures that go through
/// each other are cut where they do: see [`Frame`](crate::timeline::Frame).
///
/// Nothing but the background is seen through a camera that makes no sense: with
/// a field that is not finite, a `height` that is not positive or a `fov` out of
/// its limits.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, deny_unknown_fields)
)]
pub struct Camera {
    /// The point it looks at, which is seen in the middle of the frame.
    pub focus: Vec3,
    /// Turn around [`OUT`](crate::math::consts::OUT), in radians. At `0` a tilted
    /// camera is on the [`DOWN`](crate::math::consts::DOWN) side of what it looks
    /// at, and a positive angle takes it from there towards
    /// [`RIGHT`](crate::math::consts::RIGHT).
    pub theta: f32,
    /// Tilt away from `OUT`, in radians. At `0` the camera is right above the
    /// XY plane, and at a quarter turn it is on it: with `theta` at `0`, on the
    /// `DOWN` side and looking towards [`UP`](crate::math::consts::UP).
    pub phi: f32,
    /// Turn of the camera around the line it looks along, in radians.
    pub roll: f32,
    /// How many units of the scene fit in the height of the frame, measured at
    /// `focus`. [`FRAME_HEIGHT`] by default.
    pub height: f32,
    /// Vertical field of view, in radians, from `0` to less than half a turn. At
    /// `0`, the default, there is no perspective. What is at `focus` keeps its
    /// size whatever this is.
    pub fov: f32,
    /// What it follows. It is not in a camera that is read with its updaters, nor in that of a
    /// frame: they look at a point.
    #[cfg_attr(feature = "files", serde(skip))]
    pub(super) following: Option<Following>,
}

impl Default for Camera {
    /// The XY plane from the front, without perspective.
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            theta: 0.0,
            phi: 0.0,
            roll: 0.0,
            height: FRAME_HEIGHT,
            fov: 0.0,
            following: None,
        }
    }
}

/// Anything nearer to the camera than this fraction of its distance to the focus
/// is not seen.
const NEAR: f64 = 0.01;

/// How far in front of the focus and behind it depth tells points apart, for a
/// camera as high as the frame.
const DEPTH: f64 = 1000.0;

/// The widest field of view.
const MAX_FOV: f32 = PI.next_down();

#[track_caller]
pub(crate) fn check_zoom(factor: f32) {
    assert!(
        factor.is_finite() && factor > 0.0,
        "fernim: zoom must be finite and positive, got {factor}"
    );
}

#[track_caller]
pub(crate) fn check_fov(angle: f32) {
    assert!(
        (0.0..PI).contains(&angle),
        "fernim: fov must be at least 0 and less than PI, got {angle}"
    );
}

/// To say where a camera is, with the words that [animate](crate::anim::AnimBuilder) it: each one
/// leaves it where its animation ends. [`Scene::set_camera`] places that of the scene.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.set_camera(
///     Camera::default()
///         .orbit(-40.0 * DEGREES, 68.0 * DEGREES)
///         .fov(30.0 * DEGREES),
/// );
/// assert_eq!(sc.get(sc.camera()).fov, 30.0 * DEGREES);
/// ```
impl Camera {
    /// Turned to these angles, in radians: [`theta`](Self#structfield.theta) around `OUT` and
    /// [`phi`](Self#structfield.phi) away from it.
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn orbit(mut self, theta: f32, phi: f32) -> Self {
        (self.theta, self.phi) = (theta, phi);
        self
    }

    /// Like [`orbit`](Self::orbit), from the present angles.
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn orbit_by(self, dtheta: f32, dphi: f32) -> Self {
        self.orbit(self.theta + dtheta, self.phi + dphi)
    }

    /// Turned to `angle` radians around the line it looks along. The image turns the other way.
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn roll(mut self, angle: f32) -> Self {
        self.roll = angle;
        self
    }

    /// With a vertical field of view of `angle` radians. `0` is without perspective.
    ///
    /// # Panics
    ///
    /// If `angle` is not at least `0` and less than `PI`.
    #[track_caller]
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn fov(mut self, angle: f32) -> Self {
        check_fov(angle);
        self.fov = angle;
        self
    }

    /// Magnifies what is seen by `factor`, on top of what it did already: `2.0` shows half as
    /// much, and `0.5` twice as much.
    ///
    /// # Panics
    ///
    /// If `factor` is not finite and positive.
    #[track_caller]
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn zoom(mut self, factor: f32) -> Self {
        check_zoom(factor);
        self.height /= factor;
        self
    }

    /// Looking at `point`.
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn move_to(mut self, point: Vec3) -> Self {
        self.aim_at(point, 1.0);
        self
    }

    /// Looking at a point that is `v` away from the present one.
    #[must_use = "it gives another camera, and this one stays as it is"]
    pub fn shift(mut self, v: Vec3) -> Self {
        self.aim_by(v);
        self
    }
}

impl Camera {
    /// The axes of the camera in the scene, as columns: to the right of the
    /// frame, up the frame and towards the viewer.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut cam = Camera::default();
    /// cam.phi = 90.0 * DEGREES;
    /// assert!((cam.rotation() * UP - OUT).length() < 1e-6);
    /// ```
    pub fn rotation(&self) -> Mat3 {
        self.axes().as_mat3()
    }

    fn axes(&self) -> DMat3 {
        DMat3::from_rotation_z(self.theta.into())
            * DMat3::from_rotation_x(self.phi.into())
            * DMat3::from_rotation_z(self.roll.into())
    }

    fn is_turned(&self) -> bool {
        self.theta != 0.0 || self.phi != 0.0 || self.roll != 0.0
    }

    /// `v` measured along the axes of the camera.
    fn along_axes(&self, v: DVec3) -> DVec3 {
        if self.is_turned() {
            self.axes().transpose() * v
        } else {
            v // to the last bit
        }
    }

    fn makes_sense(&self) -> bool {
        self.focus.is_finite()
            && [self.theta, self.phi, self.roll, self.height]
                .iter()
                .all(|v| v.is_finite())
            && self.height > 0.0
            && (0.0..PI).contains(&self.fov)
    }

    fn half_fov_tan(&self) -> f64 {
        (f64::from(self.fov) / 2.0).tan()
    }

    /// Where `p` is seen: `x` and `y` in the frame, which is [`FRAME_HEIGHT`]
    /// tall with the origin in the middle, and in `z` the depth, from `0` far
    /// away to `1` next to the camera.
    ///
    /// `None` if it is behind the camera or almost touches it, if it is too far
    /// for an `f32`, and always if the camera makes no sense (see [`Camera`]).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut cam = Camera::default();
    /// cam.height = 4.0;
    /// let p = cam.project(RIGHT).unwrap();
    /// assert_eq!((p.x, p.y), (2.0, 0.0));
    /// ```
    pub fn project(&self, p: Vec3) -> Option<Vec3> {
        if !self.makes_sense() {
            return None;
        }
        let q = self.along_axes(p.as_dvec3() - self.focus.as_dvec3());
        let height = f64::from(self.height);
        // the camera is at a distance of 1 / k from the focus
        let k = 2.0 * self.half_fov_tan() / height;
        let w = 1.0 - k * q.z;
        if w < NEAR {
            return None;
        }
        let at = q.truncate() * (f64::from(FRAME_HEIGHT) / height) / w;
        let far = DEPTH * (height / f64::from(FRAME_HEIGHT)).max(1.0);
        let near = if k > 0.0 {
            far.min((1.0 - NEAR) / k)
        } else {
            far
        };
        let depth = (q.z + far) / (near + far) * (1.0 - k * near) / w;
        let seen = at.extend(depth.clamp(0.0, 1.0)).as_vec3();
        seen.is_finite().then_some(seen)
    }

    /// The point of the scene that is seen at `frame`, on the plane through
    /// `focus` that faces the camera. The inverse of [`project`](Self::project)
    /// there.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut cam = Camera::default();
    /// (cam.focus, cam.height) = (UP, 4.0);
    /// assert_eq!(cam.unproject(Vec2::new(2.0, 0.0)), RIGHT + UP);
    /// ```
    pub fn unproject(&self, frame: Vec2) -> Vec3 {
        self.at(frame.as_dvec2(), 0.0)
    }

    /// Like [`unproject`](Self::unproject), on the plane that is `near` nearer than
    /// `p`, in units of the frame as large as they are seen there. `None` if `p` is not
    /// seen or that is behind the camera.
    pub(crate) fn unproject_nearer(&self, frame: Vec2, p: Vec3, near: f32) -> Option<Vec3> {
        self.project(p)?;
        let z = self.towards(p);
        let z = z + f64::from(near) * self.unit(z);
        let shrink = self.shrink(z);
        (shrink >= NEAR).then(|| self.at(frame.as_dvec2() * shrink, z))
    }

    /// How much nearer than `from` the point `p` is, in units of the frame as large as
    /// they are seen at `from`.
    pub(crate) fn nearer(&self, p: Vec3, from: Vec3) -> f32 {
        let z = self.towards(from);
        ((self.towards(p) - z) / self.unit(z)) as f32
    }

    /// How much nearer than the focus `p` is.
    fn towards(&self, p: Vec3) -> f64 {
        self.along_axes(p.as_dvec3() - self.focus.as_dvec3()).z
    }

    /// How large a unit of the frame is in the scene, `z` nearer than the focus.
    fn unit(&self, z: f64) -> f64 {
        f64::from(self.height) / f64::from(FRAME_HEIGHT) * self.shrink(z)
    }

    /// The point at a place of the frame, measured where the focus is, that is `z`
    /// nearer than the focus.
    fn at(&self, frame: DVec2, z: f64) -> Vec3 {
        let scale = f64::from(self.height) / f64::from(FRAME_HEIGHT);
        let mut v = (frame * scale).extend(z);
        if self.is_turned() {
            v = self.axes() * v;
        }
        (self.focus.as_dvec3() + v).as_vec3()
    }

    /// How many times smaller than at the focus things are seen that are `z` nearer.
    fn shrink(&self, z: f64) -> f64 {
        // the camera is at a distance of 1 / k from the focus
        let k = 2.0 * self.half_fov_tan() / f64::from(self.height);
        1.0 - k * z
    }

    /// How far `p` is from the camera, where the focus is at a distance of 1.
    /// Without perspective all is at that distance.
    pub(crate) fn distance(&self, p: Vec3) -> f32 {
        let q = self.along_axes(p.as_dvec3() - self.focus.as_dvec3());
        self.shrink(q.z) as f32
    }

    /// This camera, looking at `focus` with this `height` and as far from it as it is from
    /// its own focus. It is itself if nothing is seen through it.
    pub(super) fn closer(&self, focus: Vec3, height: f32) -> Self {
        if self.project(self.focus).is_none() {
            return *self;
        }
        let part = f64::from(height) / f64::from(self.height);
        let fov = 2.0 * (self.half_fov_tan() * part).atan();
        Self {
            focus,
            height,
            fov: (fov as f32).min(MAX_FOV),
            following: None,
            ..*self
        }
    }

    /// The focus and the height with which `points` fit exactly in a frame of
    /// this `aspect`, with `margin` around them and without turning the camera.
    ///
    /// `None` without points, and no height if it would be zero.
    pub(crate) fn fit(
        &self,
        points: impl Iterator<Item = Vec3>,
        margin: f32,
        aspect: f32,
    ) -> Option<(Vec3, Option<f32>)> {
        let points: Vec<DVec3> = points
            .filter(|p| p.is_finite())
            .map(|p| self.along_axes(p.as_dvec3()))
            .collect();
        let first = *points.first()?;
        let (lo, hi) = points
            .iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let center = (lo + hi) / 2.0;
        let focus = if self.is_turned() {
            self.axes() * center
        } else {
            center
        };
        let (margin, aspect) = (f64::from(margin), f64::from(aspect));
        let tan = self.half_fov_tan();
        let half = points.iter().map(|p| {
            // it is seen larger the nearer it is
            let q = *p - center;
            let half = DVec2::new((q.x.abs() + margin) / aspect, q.y.abs() + margin);
            // and it has to be in front of the camera, with something to spare
            (half.max_element() + q.z * tan).max(q.z * tan * 1.001 / (1.0 - NEAR))
        });
        let height = (2.0 * half.fold(0.0, f64::max)) as f32;
        let height = (height > 0.0 && height.is_finite()).then_some(height);
        Some((focus.as_vec3(), height)).filter(|(focus, _)| focus.is_finite())
    }
}

impl Item for Camera {
    crate::anim::fields::mixed!();

    #[cfg(feature = "files")]
    fn number(&self, field: &str) -> Option<f64> {
        match field {
            "x" => Some(self.focus.x.into()),
            "y" => Some(self.focus.y.into()),
            "z" => Some(self.focus.z.into()),
            "theta" => Some(self.theta.into()),
            "phi" => Some(self.phi.into()),
            "roll" => Some(self.roll.into()),
            "height" => Some(self.height.into()),
            "fov" => Some(self.fov.into()),
            _ => None,
        }
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        crate::file::describe_bare("Camera", self)
    }

    #[cfg(feature = "files")]
    fn step(
        b: crate::anim::AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<crate::anim::AnimBuilder<Self>, String> {
        use super::Target;
        use crate::coords::Place;
        use crate::file::{args as arg, no_step};
        use crate::item::{Point, VItem};
        Ok(match name {
            "zoom" => b.zoom(arg(name, args)?),
            "move_to" => b.move_to(arg::<Place>(name, args)?),
            "shift" => b.shift(arg::<Point>(name, args)?.0),
            "orbit" => {
                let (theta, phi) = arg(name, args)?;
                b.orbit(theta, phi)
            }
            "orbit_by" => {
                let (theta, phi) = arg(name, args)?;
                b.orbit_by(theta, phi)
            }
            "roll" => b.roll(arg(name, args)?),
            "fov" => b.fov(arg(name, args)?),
            "frame" => {
                let (item, margin) = arg::<(Target<VItem>, f32)>(name, args)?;
                b.frame(item, margin)
            }
            "follow" => b.follow(arg::<super::Follow>(name, args)?),
            "reset" => b.reset(),
            _ => return Err(no_step(name)),
        })
    }
}

impl Camera {
    /// `theta` in turns.
    pub(crate) fn turn(&self) -> f64 {
        f64::from(self.theta) / TAU
    }

    /// Gives `item`, if it is a camera, the `theta` of `other`.
    pub(crate) fn keep_turn<T: Item>(item: &mut T, other: &T) {
        let other = (other as &dyn Any).downcast_ref::<Self>();
        if let (Some(item), Some(other)) = ((item as &mut dyn Any).downcast_mut::<Self>(), other) {
            item.theta = other.theta;
        }
    }
}

impl Runs for Camera {
    const WORDS: Words = Words {
        run: "spin",
        runs: "turns",
        value: "turn",
        stop: "`spin(0.0)` or `spin_until`",
        all: "`spin` or `spin_until`",
    };
    fn read(&self) -> f64 {
        self.turn()
    }
    /// Less than half a turn to either side, so that what comes after goes the short way.
    fn put(&mut self, turn: f64) {
        self.theta = ((turn - turn.round()) * TAU) as f32;
    }
    fn from_rest(far: f64) -> f64 {
        8.0 * far
    }
}

impl Handle<Camera> {
    /// Makes the camera turn around [`OUT`](crate::math::consts::OUT) by itself, at `speed` turns
    /// per second, during all the `play`s and `wait`s that follow. It goes to the other side if
    /// it is negative, and `spin(0.0)` stops it.
    ///
    /// The animation is the change of speed, from the one that it has: it lasts 1 s, unless
    /// there is a [`duration`](Run::duration), and is as slow at the start as at the end. With
    /// [`until`](Run::until) it gets to a turn with that speed.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let cam = sc.camera();
    /// let ball = Sphere(1.0).on(&mut sc);
    /// // it leans while it begins to turn
    /// sc.play((cam.spin(0.1), cam.anim().orbit_by(0.0, 60.0 * DEGREES)));
    /// sc.play(Create(ball)); // it goes on
    /// sc.play(cam.anim().zoom(2.0)); // and here
    /// sc.wait(3.0); // and here
    /// sc.play(cam.anim().reset()); // it stops, and goes back
    /// ```
    ///
    /// # While it turns
    ///
    /// All the steps of [`Handle::anim`] work. [`orbit_by`](crate::anim::AnimBuilder::orbit_by)
    /// goes on top, and then it goes on turning. [`orbit`](crate::anim::AnimBuilder::orbit),
    /// [`reset`](crate::anim::AnimBuilder::reset) and
    /// [`Restore`](struct@crate::anim::Restore) stop it: they take it from where it is to their
    /// angle, without jumps and by the shortest way.
    ///
    /// [`theta`](Camera#structfield.theta) is never more than half a turn to either side. What
    /// changes it in another way, as [`Scene::set`] or
    /// [`to`](crate::anim::AnimBuilder::to), panics. An updater of the camera acts on top.
    ///
    /// # Panics
    ///
    /// When played, if `speed` is not finite, or if another animation changes it or turns the
    /// camera at the same time.
    pub fn spin(self, speed: f32) -> Run {
        Run::new(self, speed)
    }

    /// Turns the camera until `theta` is `turn` turns, and leaves it there.
    ///
    /// If it [turns by itself](Self::spin), it keeps its speed and slows down in the last second,
    /// and the turns that it has done since it began count: after one and a half, `2.0` is half a
    /// turn away. If not, it starts and stops slowly, and takes 8 s for each turn. With a
    /// [`duration`](RunUntil::duration) it gets there just in that time.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let cam = sc.camera();
    /// sc.play(cam.spin(0.2));
    /// sc.play(cam.spin_until(1.0)); // all around, back to where it was
    /// ```
    ///
    /// # Panics
    ///
    /// As [`spin`](Self::spin), and if `turn` is not ahead of a camera that turns by itself.
    #[track_caller]
    pub fn spin_until(self, turn: f32) -> RunUntil {
        RunUntil::new(self, turn)
    }
}

/// The value at `t` from `a` to `b`, and exactly `b` at the end.
pub(crate) fn blend(a: f32, b: f32, t: f32) -> f32 {
    if t == 1.0 { b } else { a + (b - a) * t }
}

/// [`blend`] for points.
pub(crate) fn blend_point(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    if t == 1.0 { b } else { a + (b - a) * t }
}

/// The height at `t` from `a` to `b`: equal times multiply it by the same.
pub(crate) fn blend_height(a: f32, b: f32, t: f32) -> f32 {
    if t == 1.0 || a <= 0.0 || b <= 0.0 {
        return blend(a, b, t);
    }
    let (a, b) = (f64::from(a), f64::from(b));
    (a * (b / a).powf(t.into())) as f32
}

/// The logarithm of how many times taller `b` is than `a`, and `0` if they are not
/// heights that can be seen through.
pub(super) fn growth(a: f32, b: f32) -> f64 {
    let growth = (f64::from(b) / f64::from(a)).ln();
    if a > 0.0 && growth.is_finite() {
        growth
    } else {
        0.0
    }
}

/// How much of its way the focus has gone at `t`, while the height grows as much as [`growth`]
/// says.
///
/// It goes as the height does, and not as the time. What will be in the middle would
/// otherwise leave the frame in a large zoom, which shows less and less before the focus
/// is there.
pub(super) fn portion(growth: f64, t: f32) -> f64 {
    let t = f64::from(t);
    if growth == 0.0 || t == 1.0 {
        return t;
    }
    (t * growth).exp_m1() / growth.exp_m1()
}

/// By how much to multiply what the focus has gone at `t`, if it went evenly in time, for it to go
/// as the height does. That one has grown by `so_far`.
pub(super) fn pace(so_far: f64, t: f32) -> f64 {
    if so_far == 0.0 || t == 0.0 || t == 1.0 {
        return 1.0;
    }
    let t = f64::from(t);
    // all of it is `so_far / t`
    so_far.exp_m1() / (t * (so_far / t).exp_m1())
}

/// The field of view at `t` from `a` to `b`. An easing that goes past the end does
/// not take it out of its limits.
pub(crate) fn blend_fov(a: f32, b: f32, t: f32) -> f32 {
    let fov = blend(a, b, t);
    let limits = 0.0..=MAX_FOV;
    if limits.contains(&a) && limits.contains(&b) {
        fov.clamp(0.0, MAX_FOV)
    } else {
        fov
    }
}

impl Interpolate for Camera {
    /// Interpolates the height in a logarithmic scale, so that a zoom is even, and
    /// the focus in proportion to how much the height has changed, so that a large
    /// zoom does not lose what it goes to. The rest goes linearly. The angles are not
    /// taken modulo a turn: from `0` to `TAU` the camera goes around. A `t` out of
    /// `[0, 1]` goes past the ends, but `fov` stays within its limits.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let mut aimed = *self;
        aimed.aim_between(other, t);
        Self {
            theta: blend(self.theta, other.theta, t),
            phi: blend(self.phi, other.phi, t),
            roll: blend(self.roll, other.roll, t),
            height: blend_height(self.height, other.height, t),
            fov: blend_fov(self.fov, other.fov, t),
            ..aimed
        }
    }
}

impl Scene {
    /// The camera of the scene. It is always the same one, and it is there from
    /// the beginning.
    ///
    /// It is animated with [`Handle::anim`], and works with everything that takes
    /// an item: [`Scene::set`], [`Scene::always`] to follow something,
    /// [`Scene::simulate`]. An updater of another item can read it with
    /// [`UpdateCx::get`](super::UpdateCx::get). [`Scene::remove`] does nothing to
    /// what is seen.
    ///
    /// [`set_camera`](Self::set_camera) places it without an animation.
    ///
    /// The width of the strokes does not depend on the camera.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(ORIGIN));
    /// let cam = sc.camera();
    /// sc.play(cam.anim().zoom(2.0));
    /// sc.always(cam, move |cam, cx| cam.focus = cx.get(dot).center());
    /// sc.play(dot.anim().shift(RIGHT * 3.0));
    /// assert!((sc.get(cam).focus - RIGHT * 3.0).length() < 1e-4);
    /// assert_eq!(sc.get(cam).height, 4.0);
    /// ```
    pub fn camera(&self) -> Handle<Camera> {
        let id = self.timeline.camera().expect("fernim: missing camera");
        Handle::new(id, self.timeline.scene_id())
    }

    /// Places the [camera](Self::camera) at the cursor, without an animation. Nothing is left of
    /// how it was, so it lets go of what it [followed](crate::anim::AnimBuilder::follow). Its
    /// updaters go on.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.set_camera(Camera::default().orbit(0.0, 60.0 * DEGREES).zoom(1.5));
    /// let cam = sc.camera();
    /// sc.set_camera(sc.get(cam).orbit_by(20.0 * DEGREES, 0.0)); // from where it is
    /// assert_eq!(sc.get(cam).phi, 60.0 * DEGREES);
    /// ```
    ///
    /// To change only a field there is [`set`](Self::set):
    /// `sc.set(sc.camera(), |cam| cam.height = 6.0)`.
    ///
    /// # Panics
    ///
    /// If it [turns by itself](Handle::spin) and the new one has another `theta`.
    #[track_caller]
    pub fn set_camera(&mut self, camera: Camera) {
        self.set(self.camera(), |cam| *cam = camera);
    }

    /// Adds the camera of a new scene.
    pub(super) fn add_camera(&mut self) {
        let h = self.register(Camera::default(), "Camera".to_owned());
        self.show_at(h, 0.0);
        self.timeline.set_camera(h.id);
    }

    /// What `h` draws at `t` as far as it is recorded, with its link and its
    /// updaters, also if it is hidden.
    fn drawn_at<T: Item>(&self, h: Handle<T>, t: f32) -> Vec<VItem> {
        let mut out = RenderList::default();
        let mut ev = Evaluator::frame(&self.timeline, t);
        if let Some(p) = self.timeline.part(h.id) {
            // it may inherit its placement
            let state = ev.read(p.root).unwrap_or(self.root_state(p.root));
            if let Some(root) = (p.ops.root)(state) {
                for (part, above) in p.sel.placed(root) {
                    out.push_inside(part, above);
                }
            }
            return out.into_items();
        }
        match ev.read(h.id).and_then(|s| s.downcast_ref::<T>()) {
            Some(item) => item.render(&mut out),
            None => self.state(h).render(&mut out),
        }
        out.into_items()
    }
}

impl Recorder<'_> {
    pub(crate) fn scene_camera(&self) -> Handle<Camera> {
        self.scene.camera()
    }

    /// The camera of the scene when this animation starts, with its updaters.
    pub(crate) fn camera(&self) -> Camera {
        let mut ev = Evaluator::frame(&self.scene.timeline, self.start());
        let camera = ev.read(self.scene.camera().id);
        let camera = camera.and_then(|c| c.downcast_ref::<Camera>());
        camera.copied().unwrap_or_default()
    }

    /// What `h` draws `offset` seconds after the start of this animation, as far
    /// as it is recorded.
    pub(crate) fn drawn<T: Item>(&self, h: Handle<T>, offset: f32) -> Vec<VItem> {
        self.scene.drawn_at(h, self.instant(offset))
    }

    /// Width of the frame over its height.
    pub(crate) fn aspect(&self) -> f32 {
        let frame = self.frame();
        frame.width() / frame.height()
    }

    /// The frame of the video.
    pub(crate) fn frame(&self) -> FrameRect {
        self.scene.frame()
    }
}
