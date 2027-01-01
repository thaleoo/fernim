//! [`FrameRect`]: the edges and the corners of the frame of the video.

use super::{Scene, SceneConfig};
use glam::Vec3;

/// How high the frame is in units of the scene, whatever the proportion of the video. How wide
/// it is depends on the video: see [`Scene::frame`].
pub const FRAME_HEIGHT: f32 = 8.0;
/// How wide it is in a video of 16:9.
pub(crate) const FRAME_WIDTH: f32 = FRAME_HEIGHT * 16.0 / 9.0;

/// The frame of the video, in units of the scene: centered on the origin and 8 units high,
/// and as wide as the proportion of the video asks for. [`Scene::frame`] gives it.
///
/// It is what the default camera sees. Moving the camera does not change it, so what is
/// [fixed](crate::item::ItemExt::fixed) on the screen always goes by it.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig { width: 1080, height: 1920, ..Default::default() });
/// let frame = sc.frame();
/// assert_eq!((frame.width(), frame.height()), (4.5, 8.0));
/// sc.add(Line(frame.left(), frame.right()));
/// sc.add(Line(frame.corner(DL), frame.corner(UR)));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct FrameRect {
    width: f32,
    height: f32,
}

impl FrameRect {
    /// That of a video of 16:9, whatever the video is.
    pub(crate) const FROM_CONSTS: Self = Self {
        width: FRAME_WIDTH,
        height: FRAME_HEIGHT,
    };

    /// How wide it is: 8 times the width of the video over its height.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// How high it is, which is always 8.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// The middle of the left side.
    pub fn left(&self) -> Vec3 {
        self.corner(Vec3::NEG_X)
    }

    /// The middle of the right side.
    pub fn right(&self) -> Vec3 {
        self.corner(Vec3::X)
    }

    /// The middle of the top side.
    pub fn top(&self) -> Vec3 {
        self.corner(Vec3::Y)
    }

    /// The middle of the bottom side.
    pub fn bottom(&self) -> Vec3 {
        self.corner(Vec3::NEG_Y)
    }

    /// The corner towards `direction`, such as [`UL`](crate::math::consts::UL). Only the
    /// signs of its `x` and its `y` count. If one of them is `0`, or nearer to it than
    /// `1e-6`, it is the middle of the side that the other one says.
    pub fn corner(&self, direction: Vec3) -> Vec3 {
        let sign = |v: f32| if v.abs() > 1e-6 { v.signum() } else { 0.0 };
        let (x, y) = (sign(direction.x), sign(direction.y));
        Vec3::new(x * self.width / 2.0, y * self.height / 2.0, 0.0)
    }
}

impl SceneConfig {
    /// The frame of a video of this size: see [`FrameRect`].
    pub fn frame(&self) -> FrameRect {
        let aspect = self.width.max(1) as f32 / self.height.max(1) as f32;
        FrameRect {
            width: FRAME_HEIGHT * aspect,
            height: FRAME_HEIGHT,
        }
    }
}

impl Scene {
    /// The frame of the video, for placing things at its edges whatever its proportion: see
    /// [`FrameRect`] and [`ItemExt::to_edge_of`](crate::item::ItemExt::to_edge_of).
    pub fn frame(&self) -> FrameRect {
        self.config().frame()
    }
}
