//! [`Scene::next_slide`]: where each slide of a presentation starts.

use super::Scene;
use crate::timeline::{SlideEnd, SlideMark};
use std::fmt;

/// The slide that [`Scene::next_slide`] starts, to say something about it.
pub struct NextSlide<'a> {
    scene: &'a mut Scene,
}

impl fmt::Debug for NextSlide<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = self.scene.slides.last().map(|(_, mark)| mark);
        f.debug_tuple("NextSlide").field(&mark).finish()
    }
}

impl Scene {
    /// Starts a slide at the cursor. A presentation waits before it.
    ///
    /// It draws nothing, takes no time and does not change the video. What comes before the first
    /// one is a slide too, so a scene without this has one.
    ///
    /// What is said after it is about the slide that starts there:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let circle = Circle(1.0).on(&mut sc);
    /// sc.play(Create(circle));
    ///
    /// sc.next_slide().name("it turns").notes("How long is a turn?").looped();
    /// sc.play(circle.anim().rotate(TAU));
    ///
    /// let tl = sc.finish();
    /// assert_eq!(tl.slides().len(), 2);
    /// assert_eq!(tl.slides()[1].frames, 60..120);
    /// ```
    ///
    /// Two of them without time in between are one. If there is only a [`Scene::add`] between
    /// them, a [`Scene::wait`] makes it a slide.
    #[track_caller]
    pub fn next_slide(&mut self) -> NextSlide<'_> {
        self.at_line();
        self.put_slide(SlideMark::default());
        NextSlide { scene: self }
    }

    /// Starts a slide of which that is known.
    pub(crate) fn put_slide(&mut self, mark: SlideMark) {
        self.said_slide(&mark, true);
        self.slides.push((self.cursor, mark));
    }
}

impl NextSlide<'_> {
    fn with(self, change: impl FnOnce(&mut SlideMark)) -> Self {
        if let Some((_, mark)) = self.scene.slides.last_mut() {
            change(mark);
            let mark = mark.clone();
            self.scene.said_slide(&mark, false);
        }
        self
    }

    /// Gives it a name, for the one who presents and for [`Timeline::slides`].
    ///
    /// [`Timeline::slides`]: crate::timeline::Timeline::slides
    pub fn name(self, name: impl Into<String>) -> Self {
        self.with(|mark| mark.name = Some(name.into()))
    }

    /// What to remember while it is shown. Only the one who presents sees it.
    pub fn notes(self, text: impl Into<String>) -> Self {
        self.with(|mark| mark.notes = text.into())
    }

    /// It is shown again and again, until one goes on. It looks best if it ends as it starts. In
    /// the video it is once.
    pub fn looped(self) -> Self {
        self.with(|mark| mark.end = SlideEnd::Loop)
    }

    /// When it ends, the next one starts by itself.
    pub fn auto_next(self) -> Self {
        self.with(|mark| mark.end = SlideEnd::GoOn)
    }
}
