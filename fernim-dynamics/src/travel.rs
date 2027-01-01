//! [`struct@Travel`]: an item goes where a function of the time says.

use fernim_core::anim::Animation;
use fernim_core::item::Visual;
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use glam::Vec3;
use std::sync::Arc;

/// Takes the center of an item to `path(t)`, with `t` in seconds from when it starts. Shows the item
/// if it was hidden.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_dynamics::Travel;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(ORIGIN));
/// sc.play(Travel(dot, |t| RIGHT * t + UP * t.sin()).duration(4.0));
/// assert!((sc.get(dot).center().x - 4.0).abs() < 1e-5);
/// ```
///
/// With [`Orbit::on`](crate::Orbit::on) it is what goes along a solution. The next one starts from 0
/// again, unless it says [`start_at`](Self::start_at) when.
#[must_use = "it does nothing until it is played"]
pub struct Travel<T: Visual> {
    target: Target<T>,
    path: Arc<dyn Fn(f32) -> Vec3 + Send + Sync>,
    from: f32,
    speed: f32,
    duration: f32,
}

impl<T: Visual> Travel<T> {
    /// Takes the center of `item` along `path` (1 s).
    pub fn new(
        item: impl IntoTarget<Item = T>,
        path: impl Fn(f32) -> Vec3 + Send + Sync + 'static,
    ) -> Self {
        Self {
            target: item.into_target(),
            path: Arc::new(path),
            from: 0.0,
            speed: 1.0,
            duration: 1.0,
        }
    }

    /// Starts at this instant of the path (default `0.0`).
    pub fn start_at(mut self, t: f32) -> Self {
        self.from = t;
        self
    }

    /// Sets how many seconds of the path go by in each one of the animation (default `1.0`).
    ///
    /// # Panics
    ///
    /// If it is not finite.
    #[track_caller]
    pub fn speed(mut self, speed: f32) -> Self {
        assert!(
            speed.is_finite(),
            "fernim: the speed of a travel must be finite, got {speed}"
        );
        self.speed = speed;
        self
    }

    /// Sets how long it lasts, in seconds (default `1.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

impl<T: Visual> Animation for Travel<T> {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let (path, from) = (self.path, self.from);
        let lasts = self.duration * self.speed;
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let to = path(from + a * lasts);
            if to.is_finite() {
                out.root_mut().move_to(to);
            }
            out
        });
    }
}

/// [`Travel::new`] without `::new`: takes the center of `item` along `path`.
#[allow(non_snake_case)]
pub fn Travel<T: Visual>(
    item: impl IntoTarget<Item = T>,
    path: impl Fn(f32) -> Vec3 + Send + Sync + 'static,
) -> Travel<T> {
    Travel::new(item, path)
}
