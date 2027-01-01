//! What most scenes repeat, ready made and with the same look: titles, captions, changing the
//! words of a title and numbered steps.
//!
//! ```
//! use fernim::prelude::*;
//! use fernim::recipes::*;
//!
//! fn derivative(sc: &mut Scene) {
//!     sc.set_theme(Theme().color(WHITE).accent(YELLOW)); // optional
//!
//!     let title = Title("The derivative").on(sc);
//!     sc.play(Write(title));
//!
//!     let axes = Axes().y_range(0.0..=9.0, 3.0).size(9.0, 4.4).numbers().on(sc);
//!     let curve = axes.plot(|x| x * x).domain(-3.0..=3.0);
//!     let caption = Caption("A parabola", axes);
//!     sc.play((Create(axes), Create(curve), FadeIn(caption)));
//!
//!     sc.play(title.retitle("The tangent line")); // the same variable
//!     sc.play(Clear().keep(title)); // all but the title
//!
//!     let steps = Steps(["Take two points", "Bring them closer", "Look at the slope"]).on(sc);
//!     sc.play(steps.step(1));
//!     sc.play(steps.step(2));
//! }
//! # derivative(&mut Scene::new(SceneConfig::default()));
//! ```
//!
//! Nothing moves away from a title: the `size` of the axes leaves room for it.
//!
//! They are not in the prelude because their names are very common, and need the `text`
//! feature.
//!
//! [`struct@Title`], [`struct@Subtitle`] and [`struct@Caption`] describe a
//! [`struct@Text`] that takes the font, the color and the size of the
//! [theme](struct@Theme) of the scene, and its place, when it is added. What is added is a
//! `Text` like any other. For something that they do not have, write a `Text` and look at
//! [`Scene::theme`]. [`struct@Steps`] does the same with several texts, which are one item, a
//! [`StepList`].
//!
//! They wrap, and move if they have to, to stay between the sides of the frame of the video. A
//! word or a formula that does not fit in a line makes the whole text smaller.

mod caption;
mod steps;
mod subtitles;
mod title;

pub use caption::Caption;
pub use fernim_core::anim::Clear;
pub use fernim_core::scene::Theme;
pub use steps::{Step, StepList, Steps, StepsExt};
pub use subtitles::Subtitles;
pub use title::{Retitle, RetitleExt, Subtitle, Title};

use fernim_core::prelude::*;
use fernim_text::{Align, Text};

mod sealed {
    /// Only `Handle<Text>` and `Handle<StepList>` implement the traits of the recipes.
    pub trait Sealed {}
}

/// The least width for the lines of a text, in units of the scene.
const NARROWEST: f32 = 1.0;

/// The settings that a recipe does not take from the theme.
#[derive(Clone, Debug, Default)]
struct Own {
    color: Option<Color>,
    font: Option<String>,
    font_size: Option<f32>,
}

/// The settings of a recipe with an `own: Own`.
macro_rules! own_settings {
    ($name:ident) => {
        impl $name {
            /// Sets the color, instead of that of the theme.
            #[track_caller]
            pub fn color(mut self, color: impl fernim_core::item::IntoColor) -> Self {
                self.own.color = Some(fernim_core::item::IntoColor::into_color(color));
                self
            }

            /// Sets the font family, instead of that of the theme.
            pub fn font(mut self, family: &str) -> Self {
                self.own.font = Some(family.to_owned());
                self
            }

            /// Sets the font size, instead of that of the theme.
            pub fn font_size(mut self, size: f32) -> Self {
                self.own.font_size = Some(size);
                self
            }
        }
    };
}
use own_settings;

impl Own {
    /// The text of `src`. What this does not set is that of `theme`, with this `color` and
    /// `size`. Its lines break at `width`, but a word can be wider.
    fn text(
        &self,
        src: &str,
        theme: &Theme,
        (color, size): (Color, f32),
        align: Align,
        width: f32,
    ) -> Text {
        let text = Text(src)
            .color(self.color.unwrap_or(color))
            .font_size(self.font_size.unwrap_or(size))
            .align(align)
            .wrap(width);
        match self.font.as_ref().or(theme.font.as_ref()) {
            Some(font) => text.font(font),
            None => text,
        }
    }

    /// The [text](Self::text) of `src`, where `place` takes it, and `width` wide at most.
    fn set(
        &self,
        src: String,
        theme: &Theme,
        look: (Color, f32),
        align: Align,
        width: f32,
        place: impl Fn(&mut Text),
    ) -> Text {
        let text = |src: &str| {
            let mut t = self.text(src, theme, look, align, width);
            // the ends of the letters may stick out a little of a line that fits
            let fit = width / t.root().width();
            if fit < 0.99 {
                t = t.scale(fit);
            }
            place(&mut t);
            t
        };
        let t = text(&src);
        if t.root().bounding_box().is_some() {
            return t;
        }
        // without a box it has no place, so it takes that of some letter
        text("x").reworded(src)
    }
}

/// The room that a text has between the sides of the frame.
struct Room {
    /// How wide its lines can be.
    width: f32,
    /// How far from the middle of the frame it can be. Infinite if it does not matter.
    most: f32,
}

impl Room {
    /// That of the whole frame, `margin` away from its sides.
    fn whole(frame: FrameRect, margin: f32) -> Self {
        let most = (frame.width() / 2.0 - margin).max(NARROWEST / 2.0);
        Self {
            width: 2.0 * most,
            most,
        }
    }

    /// The one for something that stays where it is put, whatever the sides of the frame are:
    /// it is only as wide as the frame at most.
    fn anywhere(frame: FrameRect, margin: f32) -> Self {
        Self {
            most: f32::INFINITY,
            ..Self::whole(frame, margin)
        }
    }

    /// That of a text next to the point `near`, with its left end, its middle or its right
    /// end, as `align` says, at `x`. It is not less than `least`, if the frame has that, so
    /// it may have to be [moved](Self::keep). Next to something out of the frame it can be
    /// [anywhere](Self::anywhere).
    fn at(frame: FrameRect, margin: f32, near: Vec3, align: Align, x: f32, least: f32) -> Self {
        let whole = Self::whole(frame, margin);
        let edge = frame.corner(UR) + 1e-4;
        if near.x.abs() > edge.x || near.y.abs() > edge.y {
            return Self::anywhere(frame, margin);
        }
        let room = match align {
            Align::Left => whole.most - x,
            Align::Right => whole.most + x,
            _ => 2.0 * (whole.most - x.abs()),
        };
        Self {
            width: room.max(least).min(whole.width),
            ..whole
        }
    }

    /// Moves `item` to a side, just enough to be in the room.
    fn keep(&self, item: &VItem) -> Vec3 {
        RIGHT * back(item.left().x, item.right().x, self.most)
    }
}

/// How much to move what goes from `low` to `high` for it to be between `-most` and `most`.
fn back(low: f32, high: f32, most: f32) -> f32 {
    (-most - low).max(0.0) + (most - high).min(0.0)
}

/// Whether the camera of `scene` sees its frame where the default one does.
fn is_camera_at_start(scene: &Scene) -> bool {
    let (camera, frame) = (scene.get(scene.camera()), scene.frame());
    [UL, UR, DL].iter().all(|corner| {
        let corner = frame.corner(*corner);
        let seen = camera.project(corner);
        seen.is_some_and(|p| p.truncate().distance(corner.truncate()) < 1e-3)
    })
}

/// `1`, `0` or `-1` for each axis. What is almost `0` is `0`, as in [`FrameRect::corner`].
fn signs(direction: Vec3) -> Vec3 {
    let sign = |v: f32| if v.abs() > 1e-6 { v.signum() } else { 0.0 };
    Vec3::from_array(direction.to_array().map(sign))
}

/// The side on which a text that is towards `x` has to stay when its words change, if it
/// has something there.
fn side(x: f32) -> Align {
    match x {
        x if x < 0.0 => Align::Left,
        x if x > 0.0 => Align::Right,
        _ => Align::Center,
    }
}

/// Moves `text` by `v`. It remembers that, so that a file has the text and not its points.
fn shift(text: &mut Text, v: Vec3) {
    *text = text.clone().shift(v);
}

/// The top of the capitals of the first line of `text`, and the baseline of the last one.
fn caps(text: &Text) -> (f32, f32) {
    let lines = text.baselines();
    let y = |line: Option<&Vec3>| line.map_or_else(|| text.root().bottom().y, |p| p.y);
    (y(lines.first()) + text.cap_height(), y(lines.last()))
}

/// Moves `text` up or down until the capitals of its first line are below `y`. It goes lower
/// if something, such as a formula, would be more than `over` above `y`.
fn hang(text: &mut Text, y: f32, over: f32) {
    let (top, _) = caps(text);
    let excess = (text.root().top().y - top - over.max(0.0)).max(0.0);
    shift(text, UP * (y - top - excess));
}

/// Moves `text` up or down until its last line stands on `y`. It goes higher if something
/// would be more than `under` below `y`.
fn stand(text: &mut Text, y: f32, under: f32) {
    let (_, line) = caps(text);
    let excess = (line - text.root().bottom().y - under.max(0.0)).max(0.0);
    shift(text, UP * (y - line + excess));
}

/// Lets a file have what the recipes make.
#[cfg(feature = "files")]
pub(crate) fn register(registry: &mut fernim_core::file::Registry) {
    use serde::Deserialize;
    registry.object::<steps::StepListData>();
    registry.library_animation::<steps::Step>(|v| {
        steps::Step::deserialize(v)
            .map(fernim_core::anim::Animation::boxed)
            .map_err(|e| e.to_string())
    });
    registry.library_animation::<title::Retitle>(|v| {
        title::Retitle::deserialize(v)
            .map(fernim_core::anim::Animation::boxed)
            .map_err(|e| e.to_string())
    });
}
