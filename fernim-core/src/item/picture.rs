//! [`Picture`]: the images that paint a surface.

use super::{ImageItem, Paint, Pixels};
use crate::math::arc::ArcStep;
use crate::math::color::Color;
use crate::math::consts::TRANSPARENT;
use std::sync::Arc;

/// How many images a renderer can put at once on a surface.
const MOST: usize = 2;

/// An image on a surface, as [`Paint::Image`] has it.
///
/// It is made from an [`ImageItem`], of which only the pixels and the opacity count:
/// `ImageItem::open("earth.jpg")?.into()`. Halfway to another paint there may be two images, or
/// one and some color.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    layers: Arc<[PictureLayer]>,
    /// What there is besides them, and how much of the whole it is.
    color: Option<Arc<(Paint, f32)>>,
}

/// One of the images of a [`Picture`].
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct PictureLayer {
    pub pixels: Arc<Pixels>,
    /// How much of the whole it is.
    pub part: f32,
    /// What multiplies the alpha of its pixels.
    pub alpha: f32,
    /// The file that they come from, for what is saved.
    #[cfg(all(feature = "images", feature = "files"))]
    path: Option<crate::file::FilePath>,
}

impl PartialEq for PictureLayer {
    fn eq(&self, other: &Self) -> bool {
        (self.part, self.alpha) == (other.part, other.alpha) && self.pixels == other.pixels
    }
}

impl From<ImageItem> for Paint {
    /// The image without its size, for a surface: see [`Paint::Image`].
    fn from(image: ImageItem) -> Self {
        Self::Image(Picture {
            layers: [image.into_layer()].into(),
            color: None,
        })
    }
}

impl PictureLayer {
    pub(super) fn new(pixels: Arc<Pixels>, alpha: f32) -> Self {
        Self {
            pixels,
            part: 1.0,
            alpha,
            #[cfg(all(feature = "images", feature = "files"))]
            path: None,
        }
    }

    #[cfg(all(feature = "images", feature = "files"))]
    pub(super) fn with_path(self, path: Option<crate::file::FilePath>) -> Self {
        Self { path, ..self }
    }

    /// The same as this part of another whole.
    fn times(&self, k: f32) -> Self {
        Self {
            part: self.part * k,
            ..self.clone()
        }
    }
}

impl Picture {
    /// The images, one or two.
    #[doc(hidden)]
    pub fn layers(&self) -> &[PictureLayer] {
        &self.layers
    }

    /// What there is besides them, and how much of the whole it is.
    #[doc(hidden)]
    pub fn color(&self) -> Option<(&Paint, f32)> {
        self.color.as_deref().map(|(paint, part)| (paint, *part))
    }

    /// What each part has for its alpha, and how much of the whole it is.
    fn alphas(&self, of: impl Fn(&Paint) -> f32) -> impl Iterator<Item = (f32, f32)> {
        let layers = self.layers.iter().map(|l| (l.part, l.alpha));
        layers.chain(self.color().map(|(paint, part)| (part, of(paint))))
    }

    /// Whether nothing is seen through it, wherever it is.
    #[doc(hidden)]
    pub fn is_opaque(&self) -> bool {
        let is_solid = |paint: &Paint| paint.colors().all(|c| c.3 >= 1.0);
        self.layers
            .iter()
            .all(|l| l.alpha >= 1.0 && l.pixels.is_opaque())
            && self.color().is_none_or(|(paint, _)| is_solid(paint))
    }

    pub(crate) fn max_alpha(&self) -> f32 {
        let all = self.alphas(Paint::max_alpha);
        all.map(|(part, alpha)| part * alpha).sum()
    }

    /// The mean color of all of it.
    pub(super) fn mean(&self) -> Color {
        let layers = self.layers.iter().map(|l| {
            let Color(r, g, b, a) = l.pixels.mean();
            (Color(r, g, b, a * l.alpha), l.part)
        });
        let color = self.color().map(|(paint, part)| (paint.color(), part));
        let mut sum = [0.0; 4];
        for (Color(r, g, b, a), part) in layers.chain(color) {
            let amount = a * part;
            for (sum, v) in sum
                .iter_mut()
                .zip([r * amount, g * amount, b * amount, amount])
            {
                *sum += v;
            }
        }
        let [r, g, b, a] = sum;
        if a > 0.0 {
            Color(r / a, g / a, b / a, a)
        } else {
            TRANSPARENT
        }
    }

    /// The color of the first image at a place of it.
    pub(super) fn color_at(&self, (x, y): (f32, f32)) -> Color {
        let Some(image) = self.layers.first() else {
            return self.mean();
        };
        let Color(r, g, b, a) = image.pixels.color_at(x, y);
        Color(r, g, b, a * image.alpha)
    }

    /// The same with `f` applied to the alpha of each part. The colors of the images stay.
    pub(super) fn map_colors(&self, f: &dyn Fn(Color) -> Color) -> Self {
        let layers = self.layers.iter().map(|l| {
            let Color(r, g, b, _) = l.pixels.mean();
            PictureLayer {
                alpha: f(Color(r, g, b, l.alpha)).3,
                ..l.clone()
            }
        });
        Self {
            layers: layers.collect(),
            color: None,
        }
        .with_color(
            self.color()
                .map(|(paint, part)| (paint.map_colors_with(f), part)),
        )
    }

    fn with_color(self, color: Option<(Paint, f32)>) -> Self {
        Self {
            color: color.map(Arc::new),
            ..self
        }
    }

    /// The same with `f` applied to the paint that there is besides the images.
    pub(super) fn map_rest(&self, f: impl FnOnce(&Paint) -> Paint) -> Self {
        let color = self.color().map(|(paint, part)| (f(paint), part));
        self.clone().with_color(color)
    }

    /// Between two paints, of which one at least is an image, away from both ends.
    pub(super) fn between(from: &Paint, to: &Paint, step: ArcStep) -> Self {
        fn parts(paint: &Paint) -> (&[PictureLayer], Option<(&Paint, f32)>) {
            match paint {
                Paint::Image(own) => (&own.layers, own.color()),
                _ => (&[], Some((paint, 1.0))),
            }
        }
        let ((a, color_a), (b, color_b)) = (parts(from), parts(to));
        let t = step.t;
        let mut layers: Vec<PictureLayer> = Vec::with_capacity(a.len() + b.len());
        let all = (a.iter().map(|l| l.times(1.0 - t))).chain(b.iter().map(|l| l.times(t)));
        for next in all.filter(|l| l.part != 0.0) {
            match layers
                .iter_mut()
                .find(|l| Arc::ptr_eq(&l.pixels, &next.pixels))
            {
                Some(own) => {
                    let part = own.part + next.part;
                    let share = if part == 0.0 { 1.0 } else { next.part / part };
                    own.alpha += (next.alpha - own.alpha) * share;
                    own.part = part;
                }
                None => layers.push(next),
            }
        }
        layers.sort_by(|a, b| b.part.total_cmp(&a.part));
        while layers.len() > MOST {
            // what does not fit goes to the one that is seen the most
            layers[0].part += layers.pop().map_or(0.0, |l| l.part);
        }
        let color = match (color_a, color_b) {
            (Some((a, part_a)), Some((b, part_b))) => {
                let (part_a_whole, part_b_whole) = (part_a, part_b);
                let (part_a, part_b) = (part_a * (1.0 - t), part_b * t);
                let part = part_a + part_b;
                let share = if part == 0.0 { t } else { part_b / part };
                // all of both, or what each picture has of it
                let step = if part_a_whole == part_b_whole {
                    step
                } else {
                    ArcStep::new(0.0, share)
                };
                Some((a.lerp_arc(b, step), part))
            }
            (Some((a, part)), None) => Some((a.clone(), part * (1.0 - t))),
            (None, Some((b, part))) => Some((b.clone(), part * t)),
            (None, None) => None,
        };
        Self {
            layers: layers.into(),
            color: None,
        }
        .with_color(color.filter(|(_, part)| *part != 0.0))
    }
}

/// An image in the file of a scene: where it is, and not its pixels.
#[cfg(feature = "files")]
mod saved {
    use super::Picture;
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

    #[cfg(feature = "images")]
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PictureData {
        path: crate::file::FilePath,
        #[serde(default = "whole", skip_serializing_if = "is_whole")]
        opacity: f32,
    }

    #[cfg(feature = "images")]
    fn whole() -> f32 {
        1.0
    }

    #[cfg(feature = "images")]
    fn is_whole(opacity: &f32) -> bool {
        *opacity == 1.0
    }

    impl Serialize for Picture {
        #[cfg(feature = "images")]
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let ([image], None) = (&self.layers[..], &self.color) else {
                return Err(ser::Error::custom("it is halfway to another paint"));
            };
            let path = image.path.clone();
            let path =
                path.ok_or_else(|| ser::Error::custom("its pixels do not come from a file"))?;
            crate::file::note_pixels(&path, &image.pixels);
            let opacity = image.alpha;
            PictureData { path, opacity }.serialize(s)
        }

        #[cfg(not(feature = "images"))]
        fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(ser::Error::custom("its pixels do not come from a file"))
        }
    }

    impl<'de> Deserialize<'de> for Picture {
        #[cfg(feature = "images")]
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let PictureData { path, opacity } = PictureData::deserialize(d)?;
            let image = crate::item::ImageItem::of_file(path).map_err(de::Error::custom)?;
            Ok(Self {
                layers: [image.opacity(opacity).into_layer()].into(),
                color: None,
            })
        }

        #[cfg(not(feature = "images"))]
        fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            Err(de::Error::custom("it has an image, and cannot read files"))
        }
    }
}
