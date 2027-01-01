//! [`ImageItem`]: an image as an item, and what may go wrong when it is read.

use super::surface::into_vitem;
use super::{Fill, Kind, PictureLayer, Pixels, Stroke, VItem};
use crate::math::consts::{TRANSPARENT, WHITE};
use crate::scene::FRAME_HEIGHT;
use glam::Vec3;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// The size in pixels of the frame in which a pixel of an image is one of the output.
const FRAME: [f32; 2] = [1920.0, 1080.0];

/// An image, centered at the origin.
///
/// Unless it is told otherwise, one of its pixels is one of a frame of 1920 by 1080. If
/// it does not fit in that frame, it is made smaller until it does.
///
/// It is an item like any other: it moves, turns, goes with some axes and can be
/// [fixed](super::ItemExt::fixed) on the screen. Its points are its corners: the
/// upper left one, the upper right, the lower right and the lower left. The opacity is
/// that of its [fill](VItem#structfield.fill), and the rest of the style, such as the
/// color, the stroke or the backdrop, does nothing.
///
/// [`Create`](struct@crate::anim::Create) fades it in. A [`Transform`](struct@crate::anim::Transform)
/// moves the corners if both items share the same [`Pixels`], and otherwise fades one
/// out and the other in. To use an image twice, clone it or share its pixels: reading
/// the file again makes others.
///
/// To put it on a surface, fill the surface with it: see [`Paint::Image`](super::Paint::Image).
///
/// In an output of 1920 by 1080, an image of that density is seen exactly as it is if its
/// pixels are on those of the output. One with an odd number of them on a side, at the
/// center of the frame, is half a pixel off.
///
/// ```
/// use fernim_core::item::ImageError;
/// use fernim_core::prelude::*;
///
/// let pixels = Pixels::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255])?;
/// let image = ImageItem::from_pixels(pixels).width(4.0).opacity(0.5);
/// let mut sc = Scene::new(SceneConfig::default());
/// let image = sc.add(image);
/// assert_eq!(sc.get(image).height(), 2.0);
/// sc.play(image.anim().shift(UP));
/// # Ok::<(), ImageError>(())
/// ```
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct ImageItem {
    pixels: Arc<Pixels>,
    width: Option<f32>,
    height: Option<f32>,
    opacity: f32,
    /// The file that the pixels come from, for what is saved.
    #[cfg(all(feature = "images", feature = "files"))]
    path: Option<crate::file::FilePath>,
}

impl ImageItem {
    /// Reads the PNG or JPEG file at `path`. Which of the two it is depends on what the
    /// file has, and not on its name.
    ///
    /// The orientation that cameras and phones write (EXIF) is applied. Grays, palettes,
    /// 16 bits per channel and CMYK are converted. Color profiles are ignored: all the
    /// colors are taken as sRGB.
    ///
    /// Only exists with the `images` feature, which is on by default in `fernim`.
    ///
    /// Returns [`ImageError::Read`] if the file cannot be read, [`ImageError::Decode`] if
    /// it is damaged, incomplete or something else, and [`ImageError::TooLarge`] if it has
    /// more than 8192 pixels on a side. Damage in the middle of a JPEG is not always
    /// noticed, and then it may give a spoiled picture without an error.
    ///
    /// ```no_run
    /// use fernim_core::item::ImageError;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let photo = sc.add_hidden(ImageItem::open("photo.jpg")?.height(5.0));
    /// sc.play(FadeIn(photo));
    /// # Ok::<(), ImageError>(())
    /// ```
    #[cfg(feature = "images")]
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, ImageError> {
        let pixels = file::read(path.as_ref())?;
        #[allow(unused_mut)]
        let mut image = Self::from_pixels(pixels);
        #[cfg(feature = "files")]
        {
            image.path = Some(crate::file::FilePath::new(path.as_ref()));
        }
        Ok(image)
    }

    /// Creates an image with these pixels, which may be shared with others in an [`Arc`].
    pub fn from_pixels(pixels: impl Into<Arc<Pixels>>) -> Self {
        Self {
            pixels: pixels.into(),
            width: None,
            height: None,
            opacity: 1.0,
            #[cfg(all(feature = "images", feature = "files"))]
            path: None,
        }
    }

    /// The one in the file at `path`, with the pixels that others from it have already.
    #[cfg(all(feature = "images", feature = "files"))]
    pub(crate) fn of_file(path: crate::file::FilePath) -> Result<Self, ImageError> {
        let pixels = crate::file::pixels_of(&path, || file::read(path.real()).map(Arc::new))?;
        let mut image = Self::from_pixels(pixels);
        image.path = Some(path);
        Ok(image)
    }

    /// Only the pixels and the opacity, for a [`Paint`](super::Paint).
    pub(super) fn into_layer(self) -> PictureLayer {
        let layer = PictureLayer::new(self.pixels, self.opacity);
        #[cfg(all(feature = "images", feature = "files"))]
        let layer = layer.with_path(self.path);
        layer
    }

    /// Sets the width, in units of the scene. The height keeps the proportions, unless it
    /// is set too.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets the height, in units of the scene. The width keeps the proportions, unless it
    /// is set too.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Sets the opacity, in `[0, 1]`, which multiplies that of each pixel.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        let [w, h] = [self.pixels.width(), self.pixels.height()].map(|side| side as f32);
        let (width, height) = match (self.width, self.height) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, width * (h / w)),
            (None, Some(height)) => (height * (w / h), height),
            (None, None) => {
                let fit = (FRAME[0] / w).min(FRAME[1] / h).min(1.0);
                let px = FRAME_HEIGHT / FRAME[1];
                (w * fit * px, h * fit * px)
            }
        };
        let corner = |x: f32, y: f32| Vec3::new(x * width, y * height, 0.0);
        VItem {
            kind: Kind::Image(self.pixels),
            points: vec![
                corner(-0.5, 0.5),
                corner(0.5, 0.5),
                corner(0.5, -0.5),
                corner(-0.5, -0.5),
            ],
            stroke: Stroke::new(TRANSPARENT, 0.0),
            fill: Fill::new(WHITE, self.opacity),
            ..VItem::empty()
        }
    }
}

#[cfg(not(all(feature = "images", feature = "files")))]
into_vitem!(ImageItem);
#[cfg(all(feature = "images", feature = "files"))]
into_vitem!(saved: ImageItem);

/// An image in the file of a scene: where it is, and not its pixels.
#[cfg(all(feature = "images", feature = "files"))]
mod saved {
    use super::*;
    use crate::file::{FilePath, Object};
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ImageData {
        path: FilePath,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f32>,
        opacity: f32,
    }

    impl Serialize for ImageItem {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let path = self.path.clone();
            let path =
                path.ok_or_else(|| ser::Error::custom("its pixels do not come from a file"))?;
            crate::file::note_pixels(&path, &self.pixels);
            ImageData {
                path,
                width: self.width,
                height: self.height,
                opacity: self.opacity,
            }
            .serialize(s)
        }
    }

    impl<'de> Deserialize<'de> for ImageItem {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let d = ImageData::deserialize(d)?;
            let mut image = Self::of_file(d.path).map_err(de::Error::custom)?;
            (image.width, image.height, image.opacity) = (d.width, d.height, d.opacity);
            Ok(image)
        }
    }

    impl Object for ImageItem {
        const NAME: &'static str = "ImageItem";
        type Item = VItem;
        fn draw(&self) -> VItem {
            self.clone().build()
        }
    }
}

/// Why there is no image. The message has the path of the file, if there is one.
///
/// ```
/// use fernim_core::item::ImageError;
/// use fernim_core::prelude::*;
///
/// let error = Pixels::from_rgba(2, 2, vec![0; 3]).unwrap_err();
/// assert!(matches!(error, ImageError::BadSize));
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum ImageError {
    /// The file cannot be read.
    Read {
        /// Which file.
        path: PathBuf,
        /// Why not.
        source: std::io::Error,
    },
    /// The file is not a PNG or a JPEG, or it is damaged.
    Decode {
        /// Which file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// It has too many pixels on a side.
    TooLarge {
        /// Which file, if they come from one.
        path: Option<PathBuf>,
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
        /// The most that a side can have.
        max: u32,
    },
    /// The bytes are not 4 for each pixel, or there are no pixels.
    BadSize,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, .. } => write!(f, "cannot read image file {}", path.display()),
            Self::Decode { path, message } => {
                write!(f, "cannot decode image file {}: {message}", path.display())
            }
            Self::TooLarge {
                path,
                width,
                height,
                max,
            } => {
                match path {
                    Some(path) => write!(f, "image file {}", path.display())?,
                    None => f.write_str("an image")?,
                }
                write!(
                    f,
                    " has {width}x{height} pixels: each side can have up to {max}"
                )
            }
            Self::BadSize => {
                f.write_str("an image needs 4 bytes for each pixel, and at least one pixel")
            }
        }
    }
}

impl std::error::Error for ImageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Reading files.
#[cfg(feature = "images")]
mod file {
    use super::{ImageError, Pixels};
    use crate::item::kind::MAX_SIDE;
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
    use std::fs::File;
    use std::io::{Cursor, Read};
    use std::path::Path;

    /// The most bytes that a file can have, and that its decoder can take. It is what the
    /// largest image needs with 16 bits per channel.
    const MAX_BYTES: u64 = 512 << 20;

    pub(super) fn read(path: &Path) -> Result<Pixels, ImageError> {
        let unread = |source| ImageError::Read {
            path: path.to_path_buf(),
            source,
        };
        let wrong = |message: String| ImageError::Decode {
            path: path.to_path_buf(),
            message: message.trim_end().to_string(),
        };
        let fits = |(width, height): (u32, u32)| {
            if width.max(height) <= MAX_SIDE {
                return Ok(());
            }
            Err(ImageError::TooLarge {
                path: Some(path.to_path_buf()),
                width,
                height,
                max: MAX_SIDE,
            })
        };

        let mut bytes = Vec::new();
        let file = File::open(path).map_err(unread)?;
        let mut file = file.take(MAX_BYTES + 1);
        file.read_to_end(&mut bytes).map_err(unread)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(wrong(format!("it has more than {MAX_BYTES} bytes")));
        }
        let reader = ImageReader::new(Cursor::new(&bytes[..]));
        let mut reader = reader.with_guessed_format().map_err(unread)?;
        match reader.format() {
            // its decoder takes memory for a row before it tells the size
            Some(ImageFormat::Png) => png_size(&bytes).map_or(Ok(()), fits)?,
            Some(ImageFormat::Jpeg) if !has_end(&bytes) => {
                return Err(wrong("it is incomplete".into()));
            }
            Some(ImageFormat::Jpeg) => {}
            _ => return Err(wrong("it is not a PNG or a JPEG".into())),
        }
        let mut limits = Limits::default();
        limits.max_alloc = Some(MAX_BYTES);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(|e| wrong(e.to_string()))?;
        fits(decoder.dimensions())?;
        let orientation = decoder.orientation().map_err(|e| wrong(e.to_string()))?;
        let image = DynamicImage::from_decoder(decoder);
        let mut image = image.map_err(|e| wrong(e.to_string()))?;
        image.apply_orientation(orientation);
        let image = image.into_rgba8();
        let (width, height) = image.dimensions();
        Pixels::from_rgba(width, height, image.into_raw())
    }

    /// The size that the header of a PNG tells.
    fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
        // after the signature, and the length and the name of the first chunk
        let side = |at: usize| {
            let side = bytes.get(at..at + 4)?;
            Some(u32::from_be_bytes(side.try_into().ok()?))
        };
        Some((side(16)?, side(20)?))
    }

    /// Whether a JPEG gets to its end. The decoder fills with gray what is missing.
    fn has_end(bytes: &[u8]) -> bool {
        // each marker is a byte 0xff and another that is not 0 or 0xff
        let is_marker = |w: &[u8]| w[0] == 0xff && !matches!(w[1], 0x00 | 0xff);
        let mut at = 2;
        while let Some(rest) = bytes.get(at..) {
            let Some(next) = rest.windows(2).position(is_marker) else {
                return false;
            };
            at += next + 2;
            match bytes[at - 1] {
                0xd9 => return true,
                // without anything else
                0x01 | 0xd0..=0xd8 => {}
                _ => {
                    // with its length, and what it has may look like a marker
                    let Some(length) = bytes.get(at..at + 2) else {
                        return false;
                    };
                    at += usize::from(u16::from_be_bytes([length[0], length[1]]));
                }
            }
        }
        false
    }
}

/// The image of the PNG or JPEG file at `path`: [`ImageItem::open`], for a file that has to be there.
///
/// ```no_run
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.play(FadeIn(Image("photo.jpg").height(5.0)));
/// ```
///
/// Only exists with the `images` feature, which is on by default in `fernim`.
///
/// # Panics
///
/// If it cannot be read, with the path and the line that asks for it. To do something else then,
/// use [`ImageItem::open`].
#[cfg(feature = "images")]
#[allow(non_snake_case)]
#[track_caller]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Image(path: impl AsRef<std::path::Path>) -> ImageItem {
    let path = path.as_ref();
    match ImageItem::open(path) {
        Ok(image) => image,
        Err(e) => panic!("fernim: no image from {}: {e}", path.display()),
    }
}
