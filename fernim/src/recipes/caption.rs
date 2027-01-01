//! [`struct@Caption`]: a text next to a figure.

use super::{
    NARROWEST, Own, Room, caps, hang, is_camera_at_start, own_settings, shift, side, signs, stand,
};
use fernim_core::prelude::*;
use fernim_core::scene::{Edge, Near};
use fernim_text::Text;

/// The least width of the lines over or under a figure: that of a word of eight letters or so.
const NARROW: f32 = 1.5;

/// A small text under a figure, or on another [side](Self::side) of it.
///
/// The figure is anything that [`next_to`](ItemExt::next_to) takes: a handle, a part, a `&`
/// of an item, a point or coordinates such as `axes.at(2.0, 1.0)`. The caption is placed
/// once, where the figure is when it is added, and does not follow it.
///
/// Its color is the [muted](struct@super::Theme#structfield.muted) one of the
/// [theme](struct@super::Theme). Captions of figures at the same height are at the same height
/// too, whatever their letters are.
///
/// It stays between the sides of the frame. Near one of them it wraps, and is not centered
/// with the figure if that leaves too little room. At a side of the figure with less than one
/// unit of room, it goes over the figure: one as wide as the frame has no room at its sides.
/// A caption of something out of the frame stays next to it.
///
/// All this goes by the frame that the camera sees at the start. If the camera of the scene is
/// anywhere else when the caption is added, only a [`fixed`](Self::fixed) one looks at the sides
/// of the frame. Any other stays next to its figure, in lines as wide as the frame at most.
///
/// It is in the scene, so it moves with the camera as the figure does. For a figure that is
/// fixed on the screen there is [`fixed`](Self::fixed).
///
/// ```
/// use fernim::prelude::*;
/// use fernim::recipes::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = sc.add(Square(2.0));
/// sc.play(FadeIn(Caption("A square", square)));
/// sc.play(FadeIn(Caption("four sides", square).side(RIGHT).buff(0.5)));
/// ```
///
/// # Panics
///
/// When added, if the source does not compile or the font does not exist.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Caption {
    src: String,
    own: Own,
    near: Edge,
    side: Vec3,
    buff: f32,
    fixed: bool,
}

impl Caption {
    /// A caption of `near`, from Typst markup.
    pub fn new(src: impl Into<String>, near: impl Near) -> Self {
        Self {
            src: src.into(),
            own: Own::default(),
            near: near.edges(),
            side: DOWN,
            buff: 0.25,
            fixed: false,
        }
    }

    /// Puts it on the side of the figure towards `direction` (`DOWN` by default). Only the
    /// signs of `direction` count.
    ///
    /// Over a figure, a [`retitle`](super::RetitleExt::retitle) with more lines goes down over it,
    /// because the first line stays where it is.
    pub fn side(mut self, direction: Vec3) -> Self {
        self.side = direction;
        self
    }

    /// Sets how far it is from the figure (`0.25` by default). Under it, that is to the
    /// capital letters, and over it, to the baseline.
    pub fn buff(mut self, buff: f32) -> Self {
        self.buff = buff;
        self
    }

    /// Fixes it on the screen, for a figure that is: see [`Placement::Screen`].
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }
}

own_settings!(Caption);

impl Addable for Caption {
    type Item = Text;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Text> {
        let direction = signs(self.side);
        let edge = self.near.toward(scene, direction);
        let at = edge + direction * self.buff;
        let theme = scene.theme();
        // on the right of the figure, its left side is the one that stays
        let align = side(-direction.x);
        let is_beside = direction.y == 0.0;
        let least = if is_beside { NARROWEST } else { NARROW };
        let (frame, margin) = (scene.frame(), theme.margin);
        let room = if self.fixed || is_camera_at_start(scene) {
            Room::at(frame, margin, edge, align, at.x, least)
        } else {
            Room::anywhere(frame, margin)
        };
        let look = (theme.muted, theme.caption_size);
        let text = self.own.set(self.src, theme, look, align, room.width, |t| {
            let inner = t.root().edge(-direction);
            shift(t, (at - inner).with_y(0.0));
            shift(t, room.keep(t.root()));
            let over = self.buff / 2.0;
            if direction.y < 0.0 {
                hang(t, at.y, over);
            } else if direction.y > 0.0 {
                stand(t, at.y, over);
            } else {
                let (top, bottom) = caps(t);
                let middle = (top + bottom) / 2.0;
                shift(t, UP * (at.y - middle));
            }
        });
        let text = if self.fixed { text.fixed() } else { text };
        text.add_to(scene, visible)
    }
}

/// Short for [`Caption::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Caption(src: impl Into<String>, near: impl Near) -> Caption {
    Caption::new(src, near)
}
