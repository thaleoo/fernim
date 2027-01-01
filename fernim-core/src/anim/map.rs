//! [`LaggedStartMap`](struct@LaggedStartMap): the same animation for each child of a group.

use super::{Animation, LaggedStart};
use crate::item::{VItem, Visual};
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};

type Make = Box<dyn Fn(Target<VItem>) -> Box<dyn Animation>>;

/// The same animation for each child of a group, each one starting when the previous one is
/// `lag_ratio` done, as in [`LaggedStart`](struct@LaggedStart).
///
/// It takes the animation by its name, or a function of the child for one that has more to say:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dots = VItem::group(vec![Dot(ORIGIN).into(); 100]);
/// let dots = dots.arrange_in_grid(10, 0.2).on(&mut sc);
/// sc.play(LaggedStartMap(FadeIn, dots, 0.05)); // they appear one by one
/// let up = |dot: Target<VItem>| dot.anim().shift(UP).duration(0.5);
/// sc.play(LaggedStartMap(up, dots, 0.05));
/// ```
///
/// If the group is hidden when the `play` begins, each child stays so until its own animation
/// starts. The children are those that it has then, in order, and without any nothing happens.
/// Those of a formula are its [pieces](VItem::own_children).
#[must_use = "it does nothing until it is played"]
pub struct LaggedStartMap<T: Visual> {
    make: Make,
    group: Target<T>,
    lag: f32,
    told: Option<f32>,
    rate: Option<Rate>,
    /// Known when it is played.
    anims: LaggedStart,
}

impl<T: Visual> LaggedStartMap<T> {
    /// What `animation` gives for each child of `group`, each starting `lag_ratio` × the duration
    /// of the previous one after it.
    ///
    /// # Panics
    ///
    /// If `lag_ratio` is negative or not finite.
    #[track_caller]
    pub fn new<A: Animation + 'static>(
        animation: impl Fn(Target<VItem>) -> A + 'static,
        group: impl IntoTarget<Item = T>,
        lag_ratio: f32,
    ) -> Self {
        Self {
            make: Box::new(move |child| animation(child).boxed()),
            group: group.into_target(),
            lag: lag_ratio,
            told: None,
            rate: None,
            anims: nothing(lag_ratio),
        }
    }

    /// Sets how long the whole lasts, in seconds. The animations are stretched or shortened in
    /// proportion.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.told = Some(seconds);
        self
    }

    /// Sets the rate function of each animation.
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = Some(rate.into());
        self
    }
}

fn nothing(lag: f32) -> LaggedStart {
    LaggedStart::new(Vec::<Box<dyn Animation>>::new(), lag)
}

impl<T: Visual> Animation for LaggedStartMap<T> {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = Some(rate.clone());
    }

    fn duration(&self) -> f32 {
        self.told
            .unwrap_or_else(|| Animation::duration(&self.anims))
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let group = scene.resolve(&self.group);
        self.group = group.into_target();
        let root = scene.get(group).root();
        let first = root.children.len() - root.own_children().len();
        let children: Vec<_> = (first..root.children.len())
            .map(|i| scene.resolve(group.part(&[i])))
            .collect();
        if !scene.is_shown(group) {
            // the first animation shows the group, and the rest would be seen before theirs
            for child in &children {
                scene.aloud(|scene| scene.remove(child));
            }
        }
        let anims = children.into_iter().map(|h| (self.make)(h.into_target()));
        self.anims = LaggedStart::new(anims.collect::<Vec<_>>(), self.lag);
        if let Some(rate) = &self.rate {
            self.anims.set_rate(rate);
        }
        self.anims.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let anims = match self.told {
            Some(seconds) => self.anims.duration(seconds),
            None => self.anims,
        };
        Box::new(anims).record(rec);
    }

    /// With the animation of each child, because what makes them is a closure.
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        self.anims.written_in(self.told)
    }
}

crate::short::short! {
    LaggedStartMap [T: Visual, A: Animation + 'static] (
        animation: impl Fn(Target<VItem>) -> A + 'static,
        group: impl IntoTarget<Item = T>,
        lag_ratio: f32
    ) -> LaggedStartMap<T>;
}
