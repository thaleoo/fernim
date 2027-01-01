//! Ornaments that draw attention to an item and do not touch it: [`Flash`], [`FocusOn`],
//! [`Circumscribe`], [`ShowPassingFlash`] and [`Broadcast`].

use super::create::partial_range;
use super::fields::{fields, written};
use super::several::takes_several;
use super::{Animation, Eval, timing_methods};
use crate::coords::Place;
use crate::item::{Circle, Fill, IntoColor, Placed, Rectangle, Stroke, VItem, Visual};
use crate::math::bezier::line_bezier;
use crate::math::color::Color;
use crate::math::consts::{GRAY, TRANSPARENT, YELLOW};
use crate::math::rate::{Rate, linear};
use crate::scene::{Around, FRAME_HEIGHT, IntoTarget, Recorder, Scene, Target, UpdateCx};
use crate::timeline::Handle;
use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// The gap between an item and what goes around it, where it cannot be set.
const GAP: f32 = 0.1;

/// Width of the strokes that cannot be set, in pixels of a frame 1080 pixels high.
const WIDTH: f32 = 4.0;

/// How much of a stroke is drawn at `a`, as fractions of it, if a piece of length `width`
/// goes along it and comes in and out by its ends.
fn window(a: f32, width: f32) -> (f32, f32) {
    let to = a * (1.0 + width);
    ((to - width).clamp(0.0, 1.0), to.clamp(0.0, 1.0))
}

/// The `z_index` that is over all of `members`.
fn over(members: &[(VItem, Placed)]) -> i32 {
    let highest = members.iter().map(|(v, _)| v.z_index).max();
    highest.unwrap_or(0).saturating_add(1)
}

/// What a [`Flash`], a [`FocusOn`] or a [`Broadcast`] points to.
enum Aim<T: Visual> {
    Item(Target<T>),
    Place(Place),
}

/// The same, once it is known which item it is.
enum Found<T: Visual> {
    Item(Handle<T>),
    Place(Place),
}

impl<T: Visual> Aim<T> {
    fn prepare(&mut self, scene: &mut Scene) {
        match self {
            Self::Item(target) => *target = scene.resolve(&*target).into_target(),
            Self::Place(place) => place.prepare(scene),
        }
    }

    fn resolve(&self, rec: &mut Recorder) -> Found<T> {
        match self {
            Self::Item(target) => Found::Item(rec.resolve(target)),
            Self::Place(place) => {
                rec.check_place(place);
                Found::Place(rec.found(place.clone()))
            }
        }
    }
}

#[cfg(feature = "files")]
impl<T: Visual> Aim<T> {
    fn write(&self, to: &mut crate::file::Fields) -> Result<(), crate::file::NotSaved> {
        match self {
            Self::Item(target) => to.put("item", target),
            Self::Place(place) => to.put("at", place),
        }
    }

    fn read(from: &mut crate::file::Fields) -> Result<Self, String> {
        Ok(match from.get("at")? {
            Some(place) => Self::Place(place),
            None => Self::Item(from.take("item")?),
        })
    }
}

/// As [`fields!`] does, for what is aimed.
macro_rules! aimed_fields {
    ($name:ident { $($key:literal: $field:ident),* } checked $check:ident $($also:ident)*) => {
        #[cfg(feature = "files")]
        impl<T: Visual> crate::file::Fielded for $name<T> {
            const NAME: &'static str = stringify!($name);
            fn write(
                &self,
                to: &mut crate::file::Fields,
            ) -> Result<(), crate::file::NotSaved> {
                let default = Self::aimed(Aim::Place(Vec3::ZERO.into()));
                self.aim.write(to)?;
                $(to.put_unless($key, &self.$field, &default.$field)?;)*
                Ok(())
            }
            fn read(from: &mut crate::file::Fields) -> Result<Self, String> {
                let mut out = Self::aimed(Aim::read(from)?);
                $(out.$field = from.or($key, out.$field)?;)*
                let value = out.$check;
                let out = out.$check(value);
                $(
                    let value = out.$also;
                    let out = out.$also(value);
                )*
                Ok(out)
            }
        }
    };
}
aimed_fields!(Flash {
    "duration": duration, "rate": rate, "color": color, "lines": lines, "length": length
} checked lines length);
aimed_fields!(FocusOn {
    "duration": duration, "rate": rate, "color": color, "opacity": opacity
} checked opacity);
aimed_fields!(Broadcast {
    "duration": duration, "rate": rate, "color": color, "waves": waves, "radius": radius,
    "lag_ratio": lag_ratio
} checked waves radius lag_ratio);

impl<T: Visual> Found<T> {
    /// Where it is, and the `z_index` that is over it. That of a place is over everything.
    /// `None` if it is nowhere.
    fn look(&self, cx: &mut UpdateCx) -> Option<(Around, i32)> {
        match self {
            &Self::Item(h) => {
                let members = cx.family(h);
                let around = Around::seen(&members, &cx.camera())?;
                Some((around, over(&members)))
            }
            Self::Place(place) => {
                let (p, placed) = cx.place(place)?;
                Some((Around::point(p, placed), i32::MAX))
            }
        }
    }
}

/// What draws an ornament.
fn drawn(draw: impl Fn(f32) -> VItem + Send + Sync + 'static) -> Option<Box<dyn Eval<VItem>>> {
    Some(Box::new(draw))
}

/// Rays that come out from around an item, or from a point, and go away.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let dot = sc.add(Dot(UP));
/// sc.play(Flash(dot));
/// sc.play(Flash::at(axes.at(2.0, 1.0)).color(RED).lines(8).length(0.5));
/// ```
///
/// # Where it is
///
/// Around the item as it is seen when the animation starts: with its updaters, its link, its
/// simulation, what earlier steps of a [`Succession`](struct@super::Succession) have done to it and
/// what other animations of the same `play` are doing. After that it does not follow the
/// item. The item is not changed. One that is hidden stays so, and the flash is where it
/// would be shown.
///
/// Without points there is no flash, as when [`Create`](struct@super::Create) starts to draw the item
/// at that moment, or for a [`Trace`](struct@super::Trace).
///
/// The rays of an item that is [fixed](crate::item::Placement::Screen) on the screen are
/// fixed too. Any others face the camera: they surround what is seen of the item, and their
/// length does not depend on the zoom or on the angle.
///
/// They are drawn over the item, with its [`z_index`](VItem#structfield.z_index) plus one, so
/// also over anything else with that of the item, such as a title that is fixed on the screen.
/// Those of a point are drawn over everything.
///
/// # Panics
///
/// When played, if the item cannot be resolved (see [`Scene::resolve`]) or the coordinates are
/// of a system of another scene.
#[must_use = "it does nothing until it is played"]
pub struct Flash<T: Visual> {
    aim: Aim<T>,
    duration: f32,
    rate: Rate,
    color: Color,
    lines: usize,
    length: f32,
}

impl<T: Visual> Flash<T> {
    /// A flash around `h` (1 s, `smooth`, 12 rays of 0.25 units, `YELLOW`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self::aimed(Aim::Item(h.into_target()))
    }

    fn aimed(aim: Aim<T>) -> Self {
        Self {
            aim,
            duration: 1.0,
            rate: Rate::default(),
            color: YELLOW,
            lines: 12,
            length: 0.25,
        }
    }

    timing_methods!("smooth");

    /// Sets the color of the rays (default `YELLOW`).
    #[track_caller]
    pub fn color(mut self, c: impl IntoColor) -> Self {
        self.color = c.into_color();
        self
    }

    /// Sets how many rays there are (default `12`).
    ///
    /// # Panics
    ///
    /// If `n` is `0`.
    #[track_caller]
    pub fn lines(mut self, n: usize) -> Self {
        assert!(n > 0, "fernim: a flash needs at least one of its lines");
        self.lines = n;
        self
    }

    /// Sets the length of each ray in units of the frame (default `0.25`).
    ///
    /// # Panics
    ///
    /// If `l` is negative or not finite.
    #[track_caller]
    pub fn length(mut self, l: f32) -> Self {
        assert!(
            l.is_finite() && l >= 0.0,
            "fernim: the length of a flash must be finite and not negative, got {l}"
        );
        self.length = l;
        self
    }
}

impl Flash<VItem> {
    /// A flash around a point: one of the scene, or coordinates such as `axes.at(2.0, 1.0)`,
    /// where they are when the animation starts.
    pub fn at(p: impl Into<Place>) -> Self {
        Self::aimed(Aim::Place(p.into()))
    }
}

impl<T: Visual> Animation for Flash<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.aim.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let aim = self.aim.resolve(rec);
        let Self { lines, length, .. } = *self;
        let stroke = Stroke::new(self.color, WIDTH);
        rec.adorn(self.duration, self.rate, move |cx| {
            let (around, z_index) = aim.look(cx)?;
            // from an ellipse, so that they are spread along something wide
            let radii = around.half * around.stretch + GAP;
            let ray = |i: usize| {
                let (sin, cos) = (TAU * i as f32 / lines as f32).sin_cos();
                let away = Vec2::new(cos / radii.x, sin / radii.y).normalize_or_zero();
                (Vec2::new(cos, sin) * radii, away * length)
            };
            let rays: Vec<(Vec2, Vec2)> = (0..lines).map(ray).collect();
            let stroke = stroke.clone();
            drawn(move |a: f32| {
                let mut v = VItem::empty();
                v.stroke = stroke.clone();
                let (from, to) = window(a, 1.0);
                // without length a ray would still have its round ends
                if (to - from) * length > 0.0 {
                    let line = |(start, way): &(Vec2, Vec2)| {
                        let at = |s: f32| (*start + *way * s).extend(0.0);
                        line_bezier(at(from), at(to))
                    };
                    v.points = rays.iter().flat_map(line).collect();
                    v.subpath_starts = (0..rays.len()).map(|i| 4 * i).collect();
                }
                around.place(v, z_index)
            })
        });
    }
}

/// For which part of a [`FocusOn`] its disc appears, and for which it goes away.
const FADE: f32 = 0.2;

/// How many times farther than the corners of the frame a [`FocusOn`] starts, so that it
/// still covers them once it has appeared.
const BEYOND: f32 = 1.1;

/// A translucent disc that covers the screen and closes on an item, or on a point.
///
/// It appears at the start and goes away at the end, when it surrounds the item.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(UP));
/// sc.play(FocusOn(dot));
/// sc.play(FocusOn::at(RIGHT * 3.0).color(BLUE).opacity(0.4));
/// ```
///
/// It closes on the item as it is seen when the animation starts, as [`Flash`](struct@Flash) does,
/// and is a circle on the screen whatever the camera. It is drawn over everything. If what it
/// closes on is behind the camera, there is no disc.
///
/// Its size is measured with the camera of that moment. If the camera moves in the same
/// `play`, the disc may not cover the whole screen at first.
///
/// # Panics
///
/// When played, if the item cannot be resolved (see [`Scene::resolve`]) or the coordinates are
/// of a system of another scene.
#[must_use = "it does nothing until it is played"]
pub struct FocusOn<T: Visual> {
    aim: Aim<T>,
    duration: f32,
    rate: Rate,
    color: Color,
    opacity: f32,
}

impl<T: Visual> FocusOn<T> {
    /// Closes a disc on `h` (2 s, `smooth`, `GRAY`, with an opacity of 0.2).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self::aimed(Aim::Item(h.into_target()))
    }

    fn aimed(aim: Aim<T>) -> Self {
        Self {
            aim,
            duration: 2.0,
            rate: Rate::default(),
            color: GRAY,
            opacity: 0.2,
        }
    }

    timing_methods!("smooth", "2.0");

    /// Sets the color of the disc (default `GRAY`).
    #[track_caller]
    pub fn color(mut self, c: impl IntoColor) -> Self {
        self.color = c.into_color();
        self
    }

    /// Sets the opacity of the disc (default `0.2`).
    ///
    /// # Panics
    ///
    /// If `o` is not between `0` and `1`.
    #[track_caller]
    pub fn opacity(mut self, o: f32) -> Self {
        assert!(
            (0.0..=1.0).contains(&o),
            "fernim: the opacity of a focus must be between 0 and 1, got {o}"
        );
        self.opacity = o;
        self
    }
}

impl FocusOn<VItem> {
    /// Closes a disc on a point: one of the scene, or coordinates such as
    /// `axes.at(2.0, 1.0)`, where they are when the animation starts.
    pub fn at(p: impl Into<Place>) -> Self {
        Self::aimed(Aim::Place(p.into()))
    }
}

impl<T: Visual> Animation for FocusOn<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.aim.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let aim = self.aim.resolve(rec);
        let frame = Vec2::new(rec.aspect(), 1.0) * (FRAME_HEIGHT / 2.0);
        let (color, opacity, rate) = (self.color, self.opacity, self.rate);
        // it appears and goes away in its time, and closes at its rate
        rec.adorn(self.duration, Rate::new(linear), move |cx| {
            let (around, _) = aim.look(cx)?;
            let at = around.placed.see(around.center, &cx.camera())?;
            let last = match aim {
                Found::Item(_) => around.radius + GAP,
                Found::Place(_) => 0.0,
            };
            let first = ((at.abs() + frame).length() * BEYOND).max(last);
            let (disc, rate) = (Circle::new(1.0).build(), rate.clone());
            drawn(move |t: f32| {
                let radius = (first + (last - first) * rate.apply(t)).max(0.0);
                let shown = (t.min(1.0 - t) / FADE).clamp(0.0, 1.0);
                let mut v = disc.clone();
                v.scale_about(radius, Vec3::ZERO);
                v.stroke = Stroke::new(TRANSPARENT, 0.0);
                v.fill = Fill::new(color, opacity * shown);
                around.place(v, i32::MAX)
            })
        });
    }
}

/// A rectangle that is drawn around an item and then erased from its start.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let g = sc.add(vgroup![Square(1.0), Circle(0.5).shift(RIGHT * 2.0)]);
/// sc.play(Circumscribe(g));
/// sc.play(Circumscribe(g.part(&[1])).circle().color(RED).buff(0.2));
/// ```
///
/// # Where it is
///
/// Around the item when the animation starts, as with [`Flash`](struct@Flash). It does not follow
/// the item after that. It has the placement of the item and is drawn over it and over anything
/// else with the same [`z_index`](VItem#structfield.z_index), also fixed titles:
///
/// - If the item is in the scene and flat, the rectangle lies on the same plane, so with a
///   tilted camera both are seen tilted, and both grow with a zoom. On the XY plane its sides
///   go along the axes. On another one they are either horizontal and as vertical as they can
///   be, or those of the XY plane turned as little as possible: what gives the smaller
///   rectangle. On one tilted less than about 6 degrees they are always the latter.
/// - If the item is [fixed](crate::item::Placement::Screen) on the screen or
///   [faces](crate::item::Placement::Facing) the camera, so does the rectangle.
/// - If it is not flat, as a sphere, if it is a line that leaves the XY plane, or if its
///   members do not have the same placement, as some axes with numbers, the rectangle faces
///   the camera from its center and surrounds what is seen of it.
///
/// # Panics
///
/// When played, if the item cannot be resolved (see [`Scene::resolve`]).
#[must_use = "it does nothing until it is played"]
pub struct Circumscribe<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    color: Color,
    buff: f32,
    is_circle: bool,
}

impl<T: Visual> Circumscribe<T> {
    /// Draws a rectangle around `h` (1 s, `smooth`, `YELLOW`, 0.1 units away).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            color: YELLOW,
            buff: 0.1,
            is_circle: false,
        }
    }

    timing_methods!("smooth");

    /// Sets the color of the line (default `YELLOW`).
    #[track_caller]
    pub fn color(mut self, c: impl IntoColor) -> Self {
        self.color = c.into_color();
        self
    }

    /// Sets the gap between the item and the line (default `0.1`). It is in units of the
    /// scene, or of the frame if the line is fixed on the screen or faces the camera.
    ///
    /// # Panics
    ///
    /// If `b` is negative or not finite.
    #[track_caller]
    pub fn buff(mut self, b: f32) -> Self {
        assert!(
            b.is_finite() && b >= 0.0,
            "fernim: the buff of a circumscribe must be finite and not negative, got {b}"
        );
        self.buff = b;
        self
    }

    /// Draws a circle instead of a rectangle.
    pub fn circle(mut self) -> Self {
        self.is_circle = true;
        self
    }
}

fields!(Circumscribe [T] { "item": target }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "color": color = YELLOW,
    "buff": buff = 0.1, "circle": is_circle = false; checked buff);

impl<T: Visual> Animation for Circumscribe<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let (color, buff, is_circle) = (self.color, self.buff, self.is_circle);
        rec.adorn(self.duration, self.rate, move |cx| {
            let members = cx.family(h);
            let around = Around::on_plane(&members, &cx.camera())?;
            let mut line = if is_circle {
                Circle::new(around.radius + buff).build()
            } else {
                let size = (around.half + buff) * 2.0;
                Rectangle::new(size.x, size.y).build()
            };
            line.stroke = Stroke::new(color, WIDTH);
            let line = around.place(line, over(&members));
            drawn(move |a: f32| {
                let mut v = line.clone();
                let (from, to) = window(a, 1.0);
                partial_range(&mut v, from, to);
                v
            })
        });
    }
}

/// A flash of light that goes along the outline of an item.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let curve = sc.add(axes.plot(f32::sin).stroke(BLUE, 4.0));
/// sc.play(ShowPassingFlash(curve).time_width(0.5).duration(2.0));
/// ```
///
/// In a group each member has its own, all at the same time: over a text there
/// is one along each letter. It goes from the first curve of the member to the last, and every
/// curve takes the same time, as in [`Create`](struct@super::Create).
///
/// The item needs no stroke: one that is only filled has an outline too. Only
/// [curves](crate::item::Kind::Curves) have it, so there is no flash along images, meshes
/// and dots.
///
/// The outline is that of the item when the animation starts, with its placement, as with
/// [`Flash`](struct@Flash). It does not follow the item after that, and is drawn over it and over
/// anything else with the same [`z_index`](VItem#structfield.z_index), also fixed titles.
///
/// # Panics
///
/// When played, if the item cannot be resolved (see [`Scene::resolve`]).
#[must_use = "it does nothing until it is played"]
pub struct ShowPassingFlash<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    color: Color,
    stroke_width: f32,
    time_width: f32,
}

impl<T: Visual> ShowPassingFlash<T> {
    /// Sends a flash along `h` (1 s, `smooth`, `YELLOW`, 6 pixels wide, with 0.3 of the
    /// outline lit).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            color: YELLOW,
            stroke_width: 6.0,
            time_width: 0.3,
        }
    }

    timing_methods!("smooth");

    /// Sets the color of the flash (default `YELLOW`).
    #[track_caller]
    pub fn color(mut self, c: impl IntoColor) -> Self {
        self.color = c.into_color();
        self
    }

    /// Sets the width of its stroke, in pixels of a frame 1080 pixels high (default `6.0`).
    ///
    /// # Panics
    ///
    /// If `w` is negative or not finite.
    #[track_caller]
    pub fn stroke_width(mut self, w: f32) -> Self {
        assert!(
            w.is_finite() && w >= 0.0,
            "fernim: the stroke_width of a passing flash must be finite and not negative, got {w}"
        );
        self.stroke_width = w;
        self
    }

    /// Sets how much of the outline is lit at a time, as a fraction of it (default `0.3`).
    /// With `1.0` all of it is drawn and then erased.
    ///
    /// # Panics
    ///
    /// If `w` is not greater than `0` and at most `1`.
    #[track_caller]
    pub fn time_width(mut self, w: f32) -> Self {
        assert!(
            w > 0.0 && w <= 1.0,
            "fernim: the time_width of a passing flash must be greater than 0 and at most 1, \
             got {w}"
        );
        self.time_width = w;
        self
    }
}

fields!(ShowPassingFlash [T] { "item": target }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "color": color = YELLOW,
    "stroke_width": stroke_width = 6.0, "time_width": time_width = 0.3;
    checked stroke_width, time_width);

impl<T: Visual> Animation for ShowPassingFlash<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let (stroke, time_width) = (Stroke::new(self.color, self.stroke_width), self.time_width);
        rec.adorn(self.duration, self.rate, move |cx| {
            let members = cx.family(h);
            let z_index = over(&members);
            // what has a point that is not finite is not drawn, and so has no outline
            let has_outline =
                |v: &VItem| v.curves().len() >= 4 && v.points.iter().all(|p| p.is_finite());
            let outlines = members.into_iter().filter(|(v, _)| has_outline(v));
            let outlines = outlines.map(|(mut v, placed)| {
                placed.set_on(&mut v);
                v.stroke = stroke.clone();
                v.z_index = z_index;
                v
            });
            let outlines: Vec<VItem> = outlines.collect();
            if outlines.is_empty() {
                return None;
            }
            drawn(move |a: f32| {
                let (from, to) = window(a, time_width);
                let mut v = VItem::group(outlines.clone());
                for c in &mut v.children {
                    partial_range(c, from, to);
                }
                v
            })
        });
    }
}

/// Waves that come out of an item, or of a point, one after another, and fade as they grow.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let antenna = sc.add(Dot(UP));
/// sc.play(Broadcast(antenna));
/// sc.play(Broadcast::at(RIGHT * 3.0).color(BLUE).waves(3).radius(1.0));
/// ```
///
/// They are circles, whose radius grows from zero as the rate says. They come out of the center of
/// the item as it is seen when the animation starts, and are placed and drawn over it as the rays
/// of a [`Flash`](struct@Flash). The item is not changed.
///
/// # Panics
///
/// When played, if the item cannot be resolved (see [`Scene::resolve`]) or the coordinates are
/// of a system of another scene.
#[must_use = "it does nothing until it is played"]
pub struct Broadcast<T: Visual> {
    aim: Aim<T>,
    duration: f32,
    rate: Rate,
    color: Color,
    waves: usize,
    radius: f32,
    lag_ratio: f32,
}

impl<T: Visual> Broadcast<T> {
    /// Waves from the center of `h` (3 s, `smooth`, 5 waves of 2 units, `YELLOW`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self::aimed(Aim::Item(h.into_target()))
    }

    fn aimed(aim: Aim<T>) -> Self {
        Self {
            aim,
            duration: 3.0,
            rate: Rate::default(),
            color: YELLOW,
            waves: 5,
            radius: 2.0,
            lag_ratio: 0.2,
        }
    }

    timing_methods!("smooth", "3.0");

    /// Sets the color of the waves (default `YELLOW`).
    #[track_caller]
    pub fn color(mut self, c: impl IntoColor) -> Self {
        self.color = c.into_color();
        self
    }

    /// Sets how many waves there are (default `5`).
    ///
    /// # Panics
    ///
    /// If `n` is `0`.
    #[track_caller]
    pub fn waves(mut self, n: usize) -> Self {
        assert!(n > 0, "fernim: a broadcast needs at least one of its waves");
        self.waves = n;
        self
    }

    /// Sets the radius with which a wave goes away, in units of the frame (default `2.0`).
    ///
    /// # Panics
    ///
    /// If `r` is negative or not finite.
    #[track_caller]
    pub fn radius(mut self, r: f32) -> Self {
        assert!(
            r.is_finite() && r >= 0.0,
            "fernim: the radius of a broadcast must be finite and not negative, got {r}"
        );
        self.radius = r;
        self
    }

    /// Sets when each wave starts: when the one before is this part of its way (default `0.2`).
    /// The whole lasts the same.
    ///
    /// # Panics
    ///
    /// If `lag` is negative or not finite.
    #[track_caller]
    pub fn lag_ratio(mut self, lag: f32) -> Self {
        assert!(
            lag.is_finite() && lag >= 0.0,
            "fernim: invalid lag ratio {lag} in Broadcast"
        );
        self.lag_ratio = lag;
        self
    }
}

impl Broadcast<VItem> {
    /// Waves from a point: one of the scene, or coordinates such as `axes.at(2.0, 1.0)`, where
    /// they are when the animation starts.
    pub fn at(p: impl Into<Place>) -> Self {
        Self::aimed(Aim::Place(p.into()))
    }
}

impl<T: Visual> Animation for Broadcast<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.aim.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let aim = self.aim.resolve(rec);
        let (color, waves, lag, last) = (self.color, self.waves, self.lag_ratio, self.radius);
        let rate = self.rate;
        // in parts of what one wave lasts
        let whole = 1.0 + lag * (waves - 1) as f32;
        rec.adorn(self.duration, Rate::new(linear), move |cx| {
            let (around, z_index) = aim.look(cx)?;
            let (circle, rate) = (Circle::new(1.0).build(), rate.clone());
            drawn(move |t: f32| {
                // one that has not started, or has gone away, is not there
                let wave = |i: usize| {
                    let part = t * whole - lag * i as f32;
                    let gone = rate.apply(part.clamp(0.0, 1.0));
                    let radius = gone * last;
                    let is_seen = part > 0.0 && gone < 1.0 && radius > 0.0;
                    is_seen.then(|| {
                        let mut v = circle.clone();
                        v.scale_about(radius, Vec3::ZERO);
                        v.stroke = Stroke::new(color, WIDTH);
                        v.scale_opacity(1.0 - gone);
                        around.place(v, z_index)
                    })
                };
                VItem::group((0..waves).filter_map(wave).collect())
            })
        });
    }
}

takes_several!(Flash FocusOn Circumscribe ShowPassingFlash Broadcast);
