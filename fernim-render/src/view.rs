use fernim_core::scene::FRAME_HEIGHT;
use glam::Mat4;

/// Output size in pixels, and the size of the frame.
///
/// The frame is `FRAME_HEIGHT` units tall whatever the size in pixels, and its
/// width follows the aspect ratio. Its origin is at the image center and y
/// points up. With the default camera those are the coordinates of the scene;
/// [`Camera::project`](fernim_core::scene::Camera::project) gives them for any
/// other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl View {
    /// Frame width, in frame units: `FRAME_HEIGHT * width / height`.
    pub fn frame_width(&self) -> f32 {
        FRAME_HEIGHT * self.width as f32 / self.height as f32
    }

    /// Frame units covered by one pixel: `FRAME_HEIGHT / height`.
    pub fn px_size(&self) -> f32 {
        FRAME_HEIGHT / self.height as f32
    }

    /// Orthographic projection that maps the frame to clip space, with z in
    /// `-1000..1000`.
    pub(crate) fn view_proj(&self) -> Mat4 {
        let hw = self.frame_width() / 2.0;
        let hh = FRAME_HEIGHT / 2.0;
        Mat4::orthographic_rh(-hw, hw, -hh, hh, -1000.0, 1000.0)
    }

    /// Width in frame units of a stroke of `stroke_width` pixels at 1080 px of
    /// output height: `stroke_width * FRAME_HEIGHT / 1080`, whatever the camera.
    pub fn stroke_frame_width(&self, stroke_width: f32) -> f32 {
        stroke_width * FRAME_HEIGHT / 1080.0
    }
}
