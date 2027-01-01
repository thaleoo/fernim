use crate::error::RenderError;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// A rendered frame: 8-bit sRGB RGBA, straight alpha, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, R G B A per pixel.
    pub rgba: Vec<u8>,
}

impl Image {
    /// Writes the image as an RGBA PNG tagged sRGB, creating missing parent
    /// directories.
    ///
    /// ```no_run
    /// use fernim_render::Image;
    /// use std::path::Path;
    ///
    /// let img = Image { width: 1, height: 1, rgba: vec![255, 0, 0, 255] };
    /// img.save_png(Path::new("out/red.png"))?;
    /// # Ok::<(), fernim_render::RenderError>(())
    /// ```
    pub fn save_png(&self, path: &Path) -> Result<(), RenderError> {
        let expected = self.width as usize * self.height as usize * 4;
        if self.rgba.len() != expected {
            return Err(RenderError::Png(format!(
                "{}x{} image needs {expected} bytes, has {}",
                self.width,
                self.height,
                self.rgba.len()
            )));
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(io(parent))?;
        }
        let mut out = BufWriter::new(File::create(path).map_err(io(path))?);
        let png_err = |e| match e {
            png::EncodingError::IoError(source) => RenderError::Io {
                path: path.to_path_buf(),
                source,
            },
            e => RenderError::Png(e.to_string()),
        };
        let mut enc = png::Encoder::new(&mut out, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = enc.write_header().map_err(png_err)?;
        writer.write_image_data(&self.rgba).map_err(png_err)?;
        writer.finish().map_err(png_err)?;
        out.flush().map_err(io(path))
    }
}

/// Maps an I/O error on `path` into [`RenderError::Io`].
fn io(path: &Path) -> impl FnOnce(std::io::Error) -> RenderError + '_ {
    move |source| RenderError::Io {
        path: path.to_path_buf(),
        source,
    }
}
