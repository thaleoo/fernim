//! [`ChangeSpeed`]: animations that go faster or slower in some stretches.

use super::Animation;
use super::compose::stretch;
use crate::math::rate::Rate;
use crate::scene::{Pace, Recorder, Scene, check_duration};

/// Plays an animation, or a group of them, with changes of speed: slow motion for the moment that
/// matters, for example.
///
/// Each pair is a fraction of the animation and the speed it has there: `1.0` is its own, `0.5`
/// goes at half of it. It starts at `1.0`, the speed changes evenly from each pair to the next one,
/// and after the last one it stays. Two pairs with the same fraction change it at once.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let ball = sc.add(Dot(LEFT * 4.0));
/// let ring = sc.add(Circle(1.0));
/// // ten times slower around the middle
/// sc.play(ChangeSpeed(
///     (ball.anim().shift(RIGHT * 8.0).rate(linear), Indicate(ring)),
///     [(0.4, 1.0), (0.45, 0.1), (0.55, 0.1), (0.6, 1.0)],
/// ));
/// // what takes 1 s takes 0.8 + 0.1 / 0.55 + 0.1 / 0.1
/// assert!((sc.time() - 1.982).abs() < 1e-3);
/// ```
///
/// It lasts what those speeds make it last, unless it has a [`duration`](Self::duration). All of
/// what is inside slows down together, also when each animation of a
/// [`LaggedStart`](struct@crate::anim::LaggedStart) starts. The rates are those of each animation.
///
/// Only the animations change: updaters, simulations and what goes on by itself follow the time of
/// the scene.
#[must_use = "it does nothing until it is played"]
pub struct ChangeSpeed {
    anim: Box<dyn Animation>,
    speeds: Vec<(f32, f32)>,
    /// What it has been told to last.
    told: Option<f32>,
}

impl ChangeSpeed {
    /// `anim`, which can be a tuple or a list, with those `speeds`.
    ///
    /// # Panics
    ///
    /// If a fraction is not between `0` and `1` or is less than the one before, or if a speed is
    /// not finite and positive.
    #[track_caller]
    pub fn new(
        anim: impl Animation + 'static,
        speeds: impl IntoIterator<Item = (f32, f32)>,
    ) -> Self {
        let speeds: Vec<_> = speeds.into_iter().collect();
        let mut last = 0.0;
        for &(part, speed) in &speeds {
            assert!(
                (0.0..=1.0).contains(&part) && part >= last,
                "fernim: the fractions of a change of speed go from 0 to 1 in order, got {part} \
                 after {last}"
            );
            assert!(
                speed.is_finite() && speed > 0.0,
                "fernim: a speed must be finite and positive, got {speed}"
            );
            last = part;
        }
        Self {
            anim: anim.boxed(),
            speeds,
            told: None,
        }
    }

    /// Sets how long the whole lasts, in seconds. The speeds keep their proportion.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.told = Some(seconds);
        self
    }

    /// Sets the rate function of each animation inside, whatever it had.
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.anim.set_rate(&rate.into());
        self
    }

    fn pace(&self) -> Pace {
        let natural = self.anim.duration();
        check_duration(natural, "ChangeSpeed");
        Pace::new(natural.into(), &self.speeds)
    }
}

impl Animation for ChangeSpeed {
    fn duration(&self) -> f32 {
        self.told.unwrap_or_else(|| self.pace().seconds() as f32)
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.anim.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (pace, seconds) = (self.pace(), Animation::duration(&*self));
        rec.stretched(stretch(pace.seconds() as f32, seconds), |rec| {
            rec.paced(pace, |rec| self.anim.record(rec));
        });
    }

    fn set_rate(&mut self, rate: &Rate) {
        self.anim.set_rate(rate);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        super::compose::written_group(
            "ChangeSpeed",
            std::iter::once(&*self.anim),
            self.told,
            |fields| fields.put("speeds", &self.speeds),
        )
    }
}

/// Short for [`ChangeSpeed::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played"]
#[track_caller]
pub fn ChangeSpeed(
    anim: impl Animation + 'static,
    speeds: impl IntoIterator<Item = (f32, f32)>,
) -> ChangeSpeed {
    ChangeSpeed::new(anim, speeds)
}
