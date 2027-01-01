//! [`Kind`]: what the points of a [`VItem`](super::VItem) are.

use super::rod::RodCells;
use super::{ImageError, Lamp, Offscreen};
use crate::math::color::Color;
use crate::scene::Camera;
use glam::Vec3;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// What the points of a [`VItem`](super::VItem) are.
///
/// Whatever they are, they move, turn and stretch in the same way, and they
/// give the item its box and its center. What is about paths, such as
/// [`make_smooth`](super::VItem::make_smooth),
/// [`add_line_to`](super::VItem::add_line_to) or
/// [`point_from_proportion`](super::VItem::point_from_proportion), is only for
/// curves: it leaves any other kind as it is, and finds no path in it.
///
/// Between two kinds, a [`Transform`](struct@crate::anim::Transform) fades one out
/// and the other in; see [`align_vitems`](super::align_vitems).
///
/// ```
/// use fernim_core::item::Kind;
/// use fernim_core::prelude::*;
///
/// assert_eq!(VItem::from(Square(1.0)).kind, Kind::Curves);
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum Kind {
    /// Control points of cubic Bézier curves, four per curve.
    #[default]
    Curves,
    /// Vertices of triangles, which the topology says. The fill of the item paints
    /// them and the light of the scene shades them. They have no stroke and no
    /// backdrop.
    ///
    /// [`Surface`](struct@super::Surface) and [`Sphere`](struct@super::Sphere) make it, and
    /// [`VItem::mesh`](super::VItem::mesh) from triangles of your own. With a number
    /// of points that is not that of the topology nothing is drawn. A vertex that is
    /// not finite takes away only the triangles that have it, and does not count for
    /// the box of the item.
    Mesh(Arc<MeshTopology>),
    /// The four corners of an image: that of its first pixel, which is the upper left
    /// one, and then around it, by the upper right one. The opacity of the fill is that of
    /// the image, and the rest of the style does nothing.
    ///
    /// [`ImageItem`](super::ImageItem) makes it. The corners may go anywhere. If they are
    /// not a parallelogram, the image is seen as one in perspective would be. With another
    /// number of points, or one that is not finite, nothing is drawn.
    ///
    /// Two images are the same for a [`Transform`](struct@crate::anim::Transform) if they share
    /// their pixels, although others may be equal.
    Image(Arc<Pixels>),
    /// Centers of discs that face the camera, painted by the fill of the item. They have
    /// no stroke and no backdrop.
    ///
    /// [`Dots`](struct@super::Dots) makes it. A point that is not finite is not drawn, and does
    /// not count for the box of the item.
    Dots {
        /// Radius in pixels of a frame 1080 pixels high, whatever the camera. If it is not
        /// finite and greater than `0` there are no dots, and the item has no box.
        radius: f32,
    },
    /// A point of light, which is round and faces the camera. The fill paints it, and its opacity
    /// is that of the middle. It has no stroke and no backdrop.
    ///
    /// [`GlowDot`](struct@super::GlowDot) makes it. The first point is its center, and the other six
    /// are where its light ends, to both sides along each axis: so it is larger if it is scaled.
    /// With another number of points, or one that is not finite, nothing is drawn.
    Glow {
        /// How much of the light is in the middle, from `0`, where it is an even disc.
        factor: f32,
    },
    /// Where a light is, or which way it goes, and what it is like. The fill is its color, and
    /// how much of it there is. It draws nothing: it is on the [meshes](Kind::Mesh). It has no
    /// stroke and no backdrop.
    ///
    /// [`PointLight`](struct@super::PointLight), [`SpotLight`](struct@super::SpotLight),
    /// [`DirectionalLight`](struct@super::DirectionalLight) and
    /// [`AmbientLight`](struct@super::AmbientLight) make it. Only the place of the light counts
    /// for the box of the item, and not that where a spot points at.
    ///
    /// Two of them are the same for a [`Transform`](struct@crate::anim::Transform) if they are of
    /// the same class.
    Light(Lamp),
    /// The four corners of a rectangle on the screen in which the scene is seen by this
    /// camera, in the order of those of an image. What the camera looks at is in the middle,
    /// and its height is that of the rectangle.
    ///
    /// The fill is what is behind the scene in there, and its opacity is that of all that is
    /// seen inside. The stroke is drawn around, over it. There is no backdrop.
    ///
    /// Inside there is all the scene, whatever its [`z_index`](super::VItem#structfield.z_index),
    /// but nothing that is [fixed](super::Placement::Screen) on the screen, and so no other
    /// view. Strokes, dots and what faces the camera are as large as outside. A surface only
    /// hides what is on its side: that of the scene hides nothing inside, nor the other way
    /// around.
    ///
    /// [`VItem::view`](super::VItem::view) makes it. It is only drawn if it is fixed on the
    /// screen and its corners are four and finite. The sides of the rectangle are those of
    /// the screen: if it is turned, it is the box of its corners. Through a camera that makes
    /// no sense there are only the fill and the stroke. The same happens if some of the
    /// rectangle that is in the image is more than 1000 units away from its middle.
    ///
    /// While its fill is not opaque, the opaque surfaces inside are seen through, as when they
    /// fade on their own. In a [`Transform`](struct@crate::anim::Transform) between a view and
    /// something in the scene, one fades out and the other in, and they only meet on the way
    /// if the camera has not moved.
    #[non_exhaustive]
    View {
        /// What the scene is seen through.
        camera: Camera,
    },
    /// Other items, drawn apart and then put over the image by a shader. It has no points: it
    /// covers the image. The opacity of the fill is how much the shader does, from `0`, where
    /// the items are seen as they are. The rest of the style does nothing.
    ///
    /// [`FrameEffect`](struct@crate::scene::FrameEffect) makes it. It is only drawn if it is fixed
    /// on the screen.
    Offscreen(Arc<Offscreen>),
}

impl Kind {
    /// Its pixels, if it is an image.
    pub(crate) fn image(&self) -> Option<&Arc<Pixels>> {
        match self {
            Kind::Image(pixels) => Some(pixels),
            _ => None,
        }
    }

    /// Whether the points are those of curves.
    #[doc(hidden)]
    pub fn is_curves(&self) -> bool {
        match self {
            Kind::Curves => true,
            Kind::Mesh(_)
            | Kind::Image(_)
            | Kind::Dots { .. }
            | Kind::Glow { .. }
            | Kind::Light(_)
            | Kind::View { .. }
            | Kind::Offscreen(_) => false,
        }
    }

    /// Whether it may have a stroke.
    pub(crate) fn has_outline(&self) -> bool {
        match self {
            Kind::Curves | Kind::View { .. } => true,
            Kind::Mesh(_)
            | Kind::Image(_)
            | Kind::Dots { .. }
            | Kind::Glow { .. }
            | Kind::Light(_)
            | Kind::Offscreen(_) => false,
        }
    }

    /// Whether what its points draw is somewhere.
    pub(crate) fn has_size(&self) -> bool {
        match self {
            Kind::Light(lamp) => lamp.places() > 0,
            Kind::Curves
            | Kind::Mesh(_)
            | Kind::Image(_)
            | Kind::Glow { .. }
            | Kind::View { .. }
            | Kind::Offscreen(_) => true,
            Kind::Dots { radius } => radius.is_finite() && *radius > 0.0,
        }
    }

    /// Those of `points`, which it has, that say where what they draw is.
    pub(crate) fn places<'a>(&self, points: &'a [Vec3]) -> &'a [Vec3] {
        match self {
            Kind::Light(lamp) => &points[..lamp.places().min(points.len())],
            _ => points,
        }
    }

    /// Whether points of this kind can turn into as many of `other`, one by one.
    pub(crate) fn compatible(&self, other: &Kind) -> bool {
        match self {
            Kind::Curves => other.is_curves(),
            Kind::Mesh(own) => {
                matches!(other, Kind::Mesh(theirs) if own.has_triangles_of(theirs))
            }
            // this is asked in every frame: the pixels are not compared
            Kind::Image(own) => {
                matches!(other, Kind::Image(theirs) if Arc::ptr_eq(own, theirs))
            }
            Kind::Dots { .. } => matches!(other, Kind::Dots { .. }),
            Kind::Glow { .. } => matches!(other, Kind::Glow { .. }),
            Kind::Light(own) => matches!(other, Kind::Light(theirs) if own.is_like(theirs)),
            Kind::View { .. } => matches!(other, Kind::View { .. }),
            Kind::Offscreen(own) => {
                matches!(other, Kind::Offscreen(theirs) if Arc::ptr_eq(own, theirs))
            }
        }
    }
}

/// The most pixels that an image can have on a side.
pub(crate) const MAX_SIDE: u32 = 8192;

/// The pixels of an image: 8 bits per channel, sRGB, with alpha that is not
/// premultiplied. They never change, so many items and frames can share them.
///
/// ```
/// use fernim_core::item::ImageError;
/// use fernim_core::prelude::*;
///
/// // a checkerboard of 8 by 8
/// let color = |i: usize| if (i / 8 + i) % 2 == 0 { 255 } else { 60 };
/// let bytes = (0..64).flat_map(|i| [color(i), color(i), color(i), 255]);
/// let board = Pixels::from_rgba(8, 8, bytes.collect())?;
/// let board = ImageItem::from_pixels(board).height(4.0);
/// # let _ = board;
/// # Ok::<(), ImageError>(())
/// ```
#[derive(Clone)]
pub struct Pixels {
    width: u32,
    height: u32,
    rgba: Bytes,
    /// Known since it was needed.
    summary: OnceLock<Summary>,
}

type ReadBytes = Box<dyn FnOnce() -> Vec<u8> + Send>;

/// The bytes of an image, or what reads them the first time that they are needed.
enum Bytes {
    Here(Vec<u8>),
    Later {
        /// Until then.
        read: Mutex<Option<ReadBytes>>,
        bytes: OnceLock<Vec<u8>>,
    },
}

impl Clone for Bytes {
    fn clone(&self) -> Self {
        Bytes::Here(self.get().to_vec())
    }
}

impl Bytes {
    fn get(&self) -> &[u8] {
        match self {
            Bytes::Here(bytes) => bytes,
            Bytes::Later { read, bytes } => bytes.get_or_init(|| {
                let read = read.lock().unwrap_or_else(PoisonError::into_inner).take();
                read.map(|read| read()).unwrap_or_default()
            }),
        }
    }
}

/// What all the pixels of an image are.
#[derive(Clone, Copy)]
struct Summary {
    mean: Color,
    is_opaque: bool,
}

impl PartialEq for Pixels {
    /// Two that are [read later](Self::later) are the same only if they are one: they are not read
    /// for this.
    fn eq(&self, other: &Self) -> bool {
        match (&self.rgba, &other.rgba) {
            (Bytes::Here(own), Bytes::Here(theirs)) => {
                (self.width, self.height) == (other.width, other.height) && own == theirs
            }
            _ => std::ptr::eq(self, other),
        }
    }
}

impl Eq for Pixels {}

impl Pixels {
    /// The image with these bytes: red, green, blue and alpha of each pixel, by rows from
    /// the upper left corner.
    ///
    /// Returns [`ImageError::TooLarge`] if a side has more than 8192 pixels, and
    /// [`ImageError::BadSize`] if it has none or the bytes are not `width * height * 4`.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, ImageError> {
        if rgba.len() != Self::size(width, height)? {
            return Err(ImageError::BadSize);
        }
        Ok(Self {
            width,
            height,
            rgba: Bytes::Here(rgba),
            summary: OnceLock::new(),
        })
    }

    /// An image of this size whose bytes are what `read` gives, which is called when they are
    /// needed for the first time, on whatever thread that is: for one frame of many, of which
    /// not all are seen.
    ///
    /// Returns the errors of [`from_rgba`](Self::from_rgba) for the size. If `read` gives another
    /// number of bytes, it panics when they are read.
    #[doc(hidden)]
    pub fn later(
        width: u32,
        height: u32,
        read: impl FnOnce() -> Vec<u8> + Send + 'static,
    ) -> Result<Self, ImageError> {
        let size = Self::size(width, height)?;
        let read = move || {
            let bytes = read();
            assert_eq!(bytes.len(), size, "fernim: an image of another size");
            bytes
        };
        Ok(Self {
            width,
            height,
            rgba: Bytes::Later {
                read: Mutex::new(Some(Box::new(read))),
                bytes: OnceLock::new(),
            },
            summary: OnceLock::new(),
        })
    }

    /// How many bytes one of this size has.
    fn size(width: u32, height: u32) -> Result<usize, ImageError> {
        if width.max(height) > MAX_SIDE {
            return Err(ImageError::TooLarge {
                path: None,
                width,
                height,
                max: MAX_SIDE,
            });
        }
        // it fits: both are small
        let size = width as usize * height as usize * 4;
        (size > 0).then_some(size).ok_or(ImageError::BadSize)
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The bytes, in the order of [`from_rgba`](Self::from_rgba).
    pub fn rgba(&self) -> &[u8] {
        self.rgba.get()
    }

    /// The color at a place of the image, from `(0, 0)`, the upper left corner, to `(1, 1)`, the
    /// lower right one. Between the centers of four pixels it is a blend of them, and out of
    /// the image that of its nearest edge.
    ///
    /// ```
    /// use fernim_core::item::ImageError;
    /// use fernim_core::prelude::*;
    ///
    /// let pixels = Pixels::from_rgba(2, 1, vec![0, 0, 0, 255, 255, 255, 255, 255])?;
    /// assert_eq!(pixels.color_at(0.0, 0.5), BLACK);
    /// assert_eq!(pixels.color_at(0.5, 0.5), Color(0.5, 0.5, 0.5, 1.0));
    /// // the height of a terrain from a gray image
    /// let hills = Surface(move |x, y| Vec3::new(x, y, pixels.color_at(x, 1.0 - y).0));
    /// # let _ = hills;
    /// # Ok::<(), ImageError>(())
    /// ```
    pub fn color_at(&self, x: f32, y: f32) -> Color {
        // the pixels on both sides, and how near the second is
        let along = |at: f32, size: u32| {
            let last = (size - 1) as f32;
            let at = (at * size as f32 - 0.5).max(0.0).min(last);
            let first = at as usize;
            (first, (first + 1).min(last as usize), at.fract())
        };
        let ((x0, x1, s), (y0, y1, t)) = (along(x, self.width), along(y, self.height));
        let rgba = self.rgba();
        let pixel = |x: usize, y: usize| {
            let at = 4 * (y * self.width as usize + x);
            let [r, g, b, a] = std::array::from_fn(|i| f32::from(rgba[at + i]) / 255.0);
            Color(r, g, b, a)
        };
        let row = |y| pixel(x0, y).lerp(pixel(x1, y), s);
        row(y0).lerp(row(y1), t)
    }

    /// The mean color of what is seen of it.
    pub(crate) fn mean(&self) -> Color {
        self.summary().mean
    }

    /// Whether nothing is seen through it.
    pub(crate) fn is_opaque(&self) -> bool {
        self.summary().is_opaque
    }

    fn summary(&self) -> Summary {
        *self.summary.get_or_init(|| {
            let (mut sum, mut alphas) = ([0_u64; 3], 0_u64);
            for pixel in self.rgba().chunks_exact(4) {
                let alpha = u64::from(pixel[3]);
                for (sum, v) in sum.iter_mut().zip(pixel) {
                    *sum += u64::from(*v) * alpha;
                }
                alphas += alpha;
            }
            let of = |sum: u64, whole: u64| {
                if whole == 0 {
                    return 0.0;
                }
                (sum as f64 / whole as f64 / 255.0) as f32
            };
            let count = u64::from(self.width) * u64::from(self.height);
            let [r, g, b] = sum.map(|sum| of(sum, alphas));
            Summary {
                mean: Color(r, g, b, of(alphas, count)),
                is_opaque: alphas == 255 * count,
            }
        })
    }
}

impl fmt::Debug for Pixels {
    /// Only the size.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pixels({}x{})", self.width, self.height)
    }
}

/// Which vertices each triangle of a mesh has. It does not say where they are: those
/// are the points of the item, which may share a topology with others.
///
/// ```
/// use fernim_core::item::MeshError;
/// use fernim_core::item::MeshTopology;
/// use fernim_core::prelude::*;
///
/// // a pyramid without base
/// let sides = MeshTopology::new(4, vec![[0, 1, 3], [1, 2, 3], [2, 0, 3]])?;
/// let corners = vec![LEFT, RIGHT, UP, OUT];
/// let pyramid = VItem::mesh(corners, sides).fill(YELLOW, 1.0);
/// assert_eq!(pyramid.points.len(), 4);
/// assert!(MeshTopology::new(3, vec![[0, 1, 3]]).is_err());
/// # Ok::<(), MeshError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct MeshTopology {
    vertices: usize,
    triangles: Arc<[[u32; 3]]>,
    /// How many of them are drawn, from the first.
    shown: usize,
    joined: Arc<[Vec<u32>]>,
    /// Whether it has an inside, while what is joined stays so.
    closes: bool,
    /// The cells, if it is that of a line or an arrow with a body.
    rod: Option<RodCells>,
    /// Where each vertex is in an image that paints it.
    places: Option<Places>,
}

/// Where the vertices of a mesh are in an image, from its upper left corner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Places {
    /// The vertices are those of a grid, by rows. The image goes from its first column to the
    /// last one, and up from a row to another. All of them may be there again after the last.
    Grid {
        columns: usize,
        rows: usize,
        /// Which rows have the lower edge of the image and the upper one.
        ends: (usize, usize),
    },
    /// One for each.
    Each(Arc<[(f32, f32)]>),
}

impl Places {
    fn at(&self, vertex: usize) -> (f32, f32) {
        match self {
            Self::Grid {
                columns,
                rows,
                ends: (low, high),
            } => {
                let vertex = vertex % (columns * rows);
                let along =
                    |i: usize, size: usize| (i.min(size) as f64 / size.max(1) as f64) as f32;
                let up = along((vertex / columns).saturating_sub(*low), high - low);
                (along(vertex % columns, columns - 1), 1.0 - up)
            }
            Self::Each(places) => places[vertex],
        }
    }
}

/// Why some triangles are not a [`MeshTopology`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MeshError {
    /// A triangle has a vertex that does not exist.
    NoVertex {
        /// Which triangle, counting from `0`.
        triangle: usize,
        /// The vertex it has.
        index: u32,
        /// How many vertices there are.
        vertices: usize,
    },
    /// There is not one place in an image for each vertex.
    WrongPlaces {
        /// How many places there are.
        places: usize,
        /// How many vertices.
        vertices: usize,
    },
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshError::NoVertex {
                triangle,
                index,
                vertices,
            } => write!(
                f,
                "triangle {triangle} has the vertex {index}, but there are only {vertices}"
            ),
            MeshError::WrongPlaces { places, vertices } => write!(
                f,
                "{vertices} vertices need as many places in an image, and there are {places}"
            ),
        }
    }
}

impl std::error::Error for MeshError {}

impl MeshTopology {
    /// The topology of a mesh with this many vertices, where each triangle has the
    /// indices of three of them.
    ///
    /// The light is smooth across triangles that share a vertex, if they go around
    /// their vertices in the same direction. For a sharp edge, repeat its vertices.
    ///
    /// Returns [`MeshError::NoVertex`] if an index is not less than `vertices`.
    pub fn new(vertices: usize, triangles: Vec<[u32; 3]>) -> Result<Self, MeshError> {
        for (triangle, corners) in triangles.iter().enumerate() {
            if let Some(index) = corners.iter().find(|i| **i as usize >= vertices) {
                return Err(MeshError::NoVertex {
                    triangle,
                    index: *index,
                    vertices,
                });
            }
        }
        Ok(Self::joined_at(vertices, triangles, Vec::new()))
    }

    /// For triangles with good indices, where each list of `joined` has the vertices
    /// that are in one place.
    pub(crate) fn joined_at(
        vertices: usize,
        triangles: Vec<[u32; 3]>,
        joined: Vec<Vec<u32>>,
    ) -> Self {
        Self {
            vertices,
            shown: triangles.len(),
            triangles: triangles.into(),
            joined: joined.into(),
            closes: false,
            rod: None,
            places: None,
        }
    }

    /// The same with the place of each vertex in an image that [paints](super::Paint::Image)
    /// it, from `(0.0, 0.0)`, its upper left corner, to `(1.0, 1.0)`, the lower right one. A
    /// mesh without them takes the mean color of the image.
    ///
    /// Returns [`MeshError::WrongPlaces`] if there are not as many as vertices.
    ///
    /// ```
    /// use fernim_core::item::MeshTopology;
    /// use fernim_core::prelude::*;
    ///
    /// let triangle = MeshTopology::new(3, vec![[0, 1, 2]])?;
    /// let triangle = triangle.with_image_places(vec![(0.0, 1.0), (1.0, 1.0), (0.5, 0.0)])?;
    /// let pixels = Pixels::from_rgba(1, 2, vec![255, 0, 0, 255, 0, 0, 255, 255])?;
    /// let flag = VItem::mesh(vec![LEFT, RIGHT, UP], triangle);
    /// let flag = flag.fill(ImageItem::from_pixels(pixels), 1.0);
    /// assert!(flag.has_fill());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_image_places(self, places: Vec<(f32, f32)>) -> Result<Self, MeshError> {
        if places.len() != self.vertices {
            return Err(MeshError::WrongPlaces {
                places: places.len(),
                vertices: self.vertices,
            });
        }
        Ok(self.with_places(Places::Each(places.into())))
    }

    pub(crate) fn with_places(self, places: Places) -> Self {
        Self {
            places: Some(places),
            ..self
        }
    }

    /// Whether it says where its vertices are in an image.
    #[doc(hidden)]
    pub fn has_image_places(&self) -> bool {
        self.places.is_some()
    }

    /// Where a vertex is in an image, if it [says so](Self::has_image_places).
    #[doc(hidden)]
    pub fn image_place(&self, vertex: usize) -> Option<(f32, f32)> {
        self.places.as_ref().map(|places| places.at(vertex))
    }

    /// The same for one that goes around some inside, and has no edges.
    pub(crate) fn closed(self) -> Self {
        Self {
            closes: true,
            ..self
        }
    }

    /// Whether all of it goes around some inside, if the vertices that it says that are
    /// [joined](Self::joined) are in the same place. Only the solids and the surfaces know it.
    #[doc(hidden)]
    pub fn closes(&self) -> bool {
        self.closes && self.shown == self.triangles.len()
    }

    /// The same for a rod with these cells.
    pub(crate) fn of_a_rod(self, cells: RodCells) -> Self {
        Self {
            rod: Some(cells),
            ..self
        }
    }

    /// Whether it is that of a line or an arrow with a body: something thin, with nothing drawn
    /// on it.
    #[doc(hidden)]
    pub fn is_thin(&self) -> bool {
        self.rod.is_some()
    }

    /// The cells of the rod that has it, if it was made for one.
    pub(crate) fn rod(&self) -> Option<RodCells> {
        self.rod
    }

    /// How many vertices there are.
    pub fn vertices(&self) -> usize {
        self.vertices
    }

    /// The triangles that are drawn, which are all of them except in the middle of a
    /// [`Create`](struct@crate::anim::Create).
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles[..self.shown]
    }

    /// All the triangles: the light on those that are drawn does not depend on which
    /// they are.
    #[doc(hidden)]
    pub fn all_triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// The vertices that were in the same place when the mesh was made, a list for
    /// each place. The light is smooth across them.
    #[doc(hidden)]
    pub fn joined(&self) -> &[Vec<u32>] {
        &self.joined
    }

    /// The same with only the first triangles, this fraction of those that it has.
    pub(crate) fn part(&self, a: f32) -> Self {
        let shown = (f64::from(a) * self.shown as f64) as usize;
        Self {
            shown: shown.min(self.shown),
            ..self.clone()
        }
    }

    /// Whether the triangles are the same, so that the vertices of one can turn into
    /// those of the other. It does not matter which of them are joined: a sheet can
    /// roll into a tube.
    fn has_triangles_of(self: &Arc<Self>, other: &Arc<Self>) -> bool {
        Arc::ptr_eq(self, other)
            || self.vertices == other.vertices
                && (Arc::ptr_eq(&self.triangles, &other.triangles)
                    || self.triangles == other.triangles)
    }

    /// The one between two with the same triangles. If one of them has vertices that
    /// are joined, so they are all the way, or the light would jump at the start.
    ///
    /// If `other` has not the same ones joined, as when a tube unrolls into a sheet, the
    /// light on them still changes at once at the end, when they are no longer so.
    pub(crate) fn between(self: &Arc<Self>, other: &Arc<Self>, t: f32) -> Arc<Self> {
        if t != 0.0 && (t == 1.0 || self.joined.is_empty()) {
            other.clone()
        } else {
            self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::anim::partial_points;
    use crate::coords::CoordChange;
    use crate::item::{Kind, RenderList, align_vitems};
    use crate::prelude::*;
    use crate::scene::Recorder;

    const DOTS: Kind = Kind::Dots { radius: 5.0 };

    /// Two loose points and `n` more, which are not enough for a curve, around `at`. Two
    /// clouds only match if they have as many.
    fn cloud(n: usize, at: Vec3) -> VItem {
        let mut v = VItem::empty();
        v.kind = DOTS;
        v.points = vec![at + LEFT, at + RIGHT + UP];
        v.points.extend((0..n).map(|i| at + DOWN / (i + 1) as f32));
        v.root_mut().stroke(BLUE, 3.0).fill(RED, 0.8);
        v
    }

    fn square(at: Vec3) -> VItem {
        let mut v = VItem::from(Square::new(2.0).stroke(GREEN, 2.0).fill(YELLOW, 0.6));
        v.root_mut().backdrop(BLACK, 6.0).shift(at);
        v
    }

    /// What is seen of `v`, in drawing order.
    fn drawn(v: &VItem) -> Vec<VItem> {
        let mut out = RenderList::default();
        out.push(v);
        let seen = |v: &&VItem| !v.points.is_empty() && (v.has_stroke() || v.has_fill());
        out.items().iter().filter(seen).cloned().collect()
    }

    /// The opacity of the stroke and that of the fill.
    fn opacity(v: &VItem) -> (f32, f32) {
        (v.stroke.paint.color().3, v.fill.opacity)
    }

    fn scene() -> Scene {
        Scene::new(SceneConfig::default())
    }

    #[test]
    fn crossfade_of_different_kinds() {
        let dot = || VItem::from(Dot::new(UP * 3.0));
        let with_dot = |mut v: VItem| {
            v.add(dot());
            v
        };
        let mut above = cloud(1, RIGHT * 4.0);
        above.z_index = 3;
        let pairs = [
            (square(LEFT), cloud(1, RIGHT * 4.0)),
            (cloud(1, RIGHT * 4.0), square(LEFT)),
            (square(LEFT), above),
            (cloud(1, LEFT), cloud(2, RIGHT * 4.0)),
            (with_dot(square(LEFT)), with_dot(cloud(1, RIGHT * 4.0))),
            (
                VItem::group(vec![dot(), with_dot(cloud(1, UP))]),
                VItem::group(vec![dot(), with_dot(square(DOWN))]),
            ),
        ];
        for (a, b) in pairs {
            let (from, to) = align_vitems(&a, &b);
            assert_eq!(drawn(&from.interpolate(&to, 0.0)), drawn(&a));
            assert_eq!(drawn(&from.interpolate(&to, 1.0)), drawn(&b));
        }

        let (a, b) = (square(LEFT), cloud(1, RIGHT * 4.0));
        let (from, to) = align_vitems(&a, &b);
        let half = from.interpolate(&to, 0.5);
        assert!(half.points.is_empty());
        let [x, y] = half.children.as_slice() else {
            panic!("{} children", half.children.len());
        };
        assert_eq!((&x.kind, &y.kind), (&a.kind, &b.kind));
        assert_eq!((opacity(x), opacity(y)), ((0.5, 0.3), (0.5, 0.4)));
        let middle = (a.center() + b.center()) / 2.0;
        assert!((x.center() - middle).length() < 1e-5);
        assert!((y.center() - middle).length() < 1e-5);
        assert!((x.width() - a.width()).abs() < 1e-5);
    }

    #[test]
    fn points_of_the_same_kind_move_one_by_one() {
        let (a, mut b) = (cloud(1, LEFT), cloud(1, RIGHT));
        b.root_mut().rotate_about(1.0, ORIGIN);
        let (from, to) = align_vitems(&a, &b);
        assert_eq!((&from, &to), (&a, &b));
        let half = from.interpolate(&to, 0.5);
        assert_eq!(half.kind, DOTS);
        assert_eq!(half.points[2], a.points[2].lerp(b.points[2], 0.5));

        // unless there are more of them
        b.points.push(ORIGIN);
        let (from, to) = align_vitems(&a, &b);
        assert_eq!(from.children.len(), 2);
        assert_eq!(drawn(&from.interpolate(&to, 1.0)), drawn(&b));
    }

    #[test]
    fn without_aligning_it_jumps() {
        let mut a = cloud(1, LEFT);
        a.points.push(ORIGIN);
        let mut b = a.clone();
        b.kind = Kind::Curves;
        assert_eq!(a.interpolate(&b, 0.5), a);
        assert_eq!(a.interpolate(&b, 1.0), b);
    }

    /// What has no points appears where the group is.
    #[test]
    fn a_group_turns_into_another_kind() {
        let group = VItem::group(vec![square(LEFT * 3.0), square(LEFT)]);
        let b = cloud(1, RIGHT * 4.0);
        let (from, to) = align_vitems(&group, &b);
        assert_eq!(drawn(&from.interpolate(&to, 0.0)), drawn(&group));
        assert_eq!(drawn(&from.interpolate(&to, 1.0)), drawn(&b));
        assert!((from.children[1].center() - LEFT * 2.0).length() < 1e-5);

        let (from, _) = align_vitems(&VItem::empty(), &b);
        assert!((from.children[1].center() - b.center()).length() < 1e-5);
    }

    #[test]
    fn a_bad_item_does_not_move_the_other() {
        let mut bad = square(ORIGIN);
        bad.points[3] = Vec3::splat(f32::INFINITY);
        let (from, to) = align_vitems(&bad, &cloud(1, RIGHT));
        let half = from.interpolate(&to, 0.5);
        assert!(half.children[1].points.iter().all(|p| p.is_finite()));
    }

    #[test]
    fn path_operations_ignore_other_kinds() {
        let mut v = cloud(1, RIGHT);
        // as many as two curves, in two subpaths
        v.points.extend([UP, DOWN, LEFT, RIGHT, ORIGIN]);
        v.subpath_starts = vec![0, 4];
        let same = v.clone();
        assert!(v.curves().is_empty());
        assert!(v.subpath_ranges().is_empty());
        assert_eq!(v.point_from_proportion(0.5), ORIGIN);
        v.make_smooth();
        v.put_start_and_end_on(ORIGIN, UP * 5.0);
        v.start_new_path(UP)
            .add_line_to(DOWN)
            .add_cubic_bezier_curve_to(LEFT, RIGHT, UP)
            .add_points_as_corners(&[LEFT, UP])
            .close_path(ORIGIN)
            .finish_path();
        partial_points(&mut v, 0.3);
        assert_eq!(v, same);
        // and the rest does not
        v.root_mut().shift(UP);
        assert_eq!(v.points[0], same.points[0] + UP);
        assert!((v.center() - same.center() - UP).length() < 1e-5);
    }

    #[test]
    fn writing_fades_other_kinds_in() {
        let v = cloud(1, RIGHT);
        let g = VItem::group(vec![v.clone()]);
        let played = |play: &dyn Fn(&mut Scene, Handle<VItem>)| {
            let mut sc = scene();
            let h = sc.add(g.clone());
            play(&mut sc, h);
            sc.wait(1.0);
            let tl = sc.finish();
            [0.0, 0.25, 1.0].map(|t| tl.eval_item(h, t).map(|v| v.children[0].clone()))
        };
        let check = |[start, quarter, end]: [Option<VItem>; 3]| {
            assert_eq!(opacity(&start.unwrap()), (0.0, 0.0));
            let quarter = quarter.unwrap();
            assert_eq!(quarter.points, v.points);
            assert_eq!(quarter.stroke.width, v.stroke.width);
            assert_eq!(opacity(&quarter), (0.25, 0.8 * 0.25));
            assert_eq!(end.unwrap(), v);
        };
        check(played(&|sc, h| sc.play(Write::new(h).rate(linear))));
        check(played(&|sc, h| {
            sc.play(DrawBorderThenFill::new(h).rate(linear));
        }));
    }

    #[test]
    fn only_curves_have_a_backdrop() {
        let mut v = cloud(1, ORIGIN);
        v.root_mut().backdrop(BLACK, 8.0);
        let mut out = RenderList::default();
        out.push(&v);
        assert_eq!(out.items().len(), 1);
        assert_eq!(out.items()[0].kind, DOTS);
    }

    #[test]
    fn a_transform_ends_in_the_target() {
        let mut sc = scene();
        let a = sc.add(VItem::group(vec![square(LEFT)]));
        let mut target = cloud(1, RIGHT);
        target.add(square(UP));
        let b = sc.add_hidden(target.clone());
        sc.play(Transform::new(a, b));
        assert_eq!(sc.get(a), &target);
        sc.wait(1.0);
        let c = sc.add_hidden(square(DOWN));
        sc.play(Transform::new(a, c));
        assert_eq!(sc.get(a), &square(DOWN));
        let tl = sc.finish();
        assert_eq!(tl.eval_item(a, 0.5).unwrap().children.len(), 3);
        assert_eq!(tl.eval_item(a, 1.0).unwrap(), target);
        assert_eq!(tl.eval_item(a, 2.5).unwrap().children.len(), 3);
        assert_eq!(tl.eval_item(a, 3.0).unwrap(), square(DOWN));
    }

    /// What changes the parts of an item goes on with the same ones.
    #[test]
    fn parts_keep_their_place_while_kinds_change() {
        let mut sc = scene();
        let mut start = square(ORIGIN);
        start.add(square(LEFT * 3.0)).add(square(LEFT * 6.0));
        start.add(square(RIGHT * 3.0));
        let mut target = start.clone();
        target.kind = DOTS;
        let a = sc.add(start.clone());
        let b = sc.add_hidden(target);
        let (first, second) = (sc.resolve(a.part(&[0])), sc.resolve(a.part(&[1])));
        let both = sc.resolve(a.parts(&[&[2], &[0]]));
        let follower = sc.add(square(ORIGIN));
        sc.always(first, |v, _| {
            v.shift(UP * 2.0);
        });
        sc.always(both, |v, _| {
            v.children[0].root_mut().shift(DOWN * 2.0);
        });
        sc.always(follower, move |v, cx| {
            v.move_to(cx.get(first).center());
        });
        sc.remove(second);
        sc.play(Transform::new(a, b));
        let tl = sc.finish();
        let now = tl.eval_item(a, 0.5).unwrap();
        // the two contents, and the children
        assert_eq!(now.children.len(), 5);
        let near = |v: &VItem, p: Vec3| assert!((v.center() - p).length() < 1e-5);
        near(&now.children[0], ORIGIN);
        near(&now.children[1], ORIGIN);
        near(&now.children[2], LEFT * 3.0 + UP * 2.0);
        near(&now.children[4], RIGHT * 3.0 + DOWN * 2.0);
        assert_eq!(opacity(&now.children[3]), (0.0, 0.0));
        assert_eq!(opacity(&now.children[0]), (0.5, 0.3));
        near(&tl.eval_item(follower, 0.5).unwrap(), LEFT * 3.0 + UP * 2.0);
    }

    #[test]
    fn arrange_leaves_what_stands_for_points() {
        let row = |mut v: VItem| {
            v.add(square(ORIGIN)).add(square(ORIGIN));
            v
        };
        let (from, to) = align_vitems(&row(square(UP)), &row(cloud(1, UP)));
        let mut half = from.interpolate(&to, 0.5);
        let gap = |v: &VItem, i: usize| v.children[i + 1].center() - v.children[i].center();
        let before = gap(&half, 0);
        half.root_mut().arrange(RIGHT, 1.0);
        assert!((gap(&half, 0) - before).length() < 1e-5);
        assert!((gap(&half, 2) - RIGHT * 3.0).length() < 1e-5);
    }

    #[test]
    fn own_children_are_those_of_before() {
        let row = |mut v: VItem| {
            v.add(square(LEFT)).add(square(RIGHT));
            v
        };
        let a = row(square(UP));
        assert_eq!(a.own_children(), a.children);
        let (from, to) = align_vitems(&a, &row(cloud(1, UP)));
        let mut half = from.interpolate(&to, 0.5);
        assert_eq!(half.children.len(), 4);
        assert_eq!(half.own_children(), a.children);
        half.own_children_mut()[0].root_mut().shift(UP);
        assert_ne!(half.children[2], a.children[0]);
        assert_eq!(half.children[3], a.children[1]);
    }

    /// Nothing is turning into anything in what a scene is given or an animation
    /// leaves, so all the children count.
    #[test]
    fn at_rest_all_children_count() {
        struct Half(Handle<VItem>, VItem);
        impl Animation for Half {
            fn duration(&self) -> f32 {
                1.0
            }
            fn record(self: Box<Self>, rec: &mut Recorder) {
                let (from, to) = align_vitems(rec.state(self.0), &self.1);
                let eval = move |a: f32| from.interpolate(&to, a / 2.0);
                rec.animate(self.0, 0.0, 1.0, Rate::new(linear), eval);
            }
        }
        let mut start = square(ORIGIN);
        start.add(square(LEFT * 3.0));
        let half = {
            let (from, to) = align_vitems(&start, &cloud(1, RIGHT));
            from.interpolate(&to, 0.5)
        };
        let mut sc = scene();
        let added = sc.add(half.clone());
        let hidden = sc.add_hidden(half.clone());
        let played = sc.add(start.clone());
        sc.play(Half(played, cloud(1, RIGHT)));
        let set = sc.add(start.clone());
        let new = half.clone();
        sc.set(set, move |v| *v = new);
        let outer = sc.add(VItem::group(vec![start]));
        let inner = sc.resolve(outer.part(&[0]));
        sc.play(Half(inner, cloud(1, RIGHT)));
        for h in [added, hidden, played, set, inner] {
            assert_eq!(sc.get(h), &half); // it looks the same
            assert_eq!(sc.get(h).own_children().len(), 3);
            let first = sc.resolve(h.part(&[0]));
            assert_eq!(sc.get(first), &half.children[0]);
        }
        let now = sc.time();
        assert_eq!(sc.finish().eval_item(added, now).unwrap(), half);
    }

    #[test]
    fn a_list_of_colors_is_one_per_point_or_that_of_a_path() {
        let colors = Paint::per_point([TRANSPARENT, WHITE]);
        let (mut a, mut b) = (square(ORIGIN), cloud(1, ORIGIN));
        a.fill.paint = colors.clone();
        b.fill.paint = colors;
        assert!(!a.has_fill());
        assert!(b.has_fill());
    }

    #[test]
    fn only_paths_are_put_by_their_ends() {
        let v = cloud(1, RIGHT);
        let mut sc = scene();
        let h = sc.add(v.clone());
        sc.play(h.anim().put_start_on(UP * 3.0));
        assert_eq!(sc.get(h), &v);
        sc.play(h.anim().put_end_on(UP * 3.0));
        assert_eq!(sc.get(h), &v);
    }

    /// The group of several parts has no points of its own to turn into others.
    #[test]
    fn several_parts_turn_into_another_kind() {
        let mut sc = scene();
        let a = sc.add(VItem::group(vec![square(LEFT), square(UP), square(RIGHT)]));
        let both = sc.resolve(a.parts(&[&[0], &[2]]));
        let mut target = cloud(1, DOWN);
        target.add(square(LEFT)).add(square(RIGHT));
        let b = sc.add_hidden(target);
        let before = drawn(sc.get(a));
        sc.play(Transform::new(both, b));
        let tl = sc.finish();
        for t in [0.0, 0.5, 1.0] {
            assert_eq!(drawn(&tl.eval_item(a, t).unwrap()), before, "at {t}");
        }
    }

    #[test]
    fn a_graph_of_another_kind_is_only_stretched() {
        let map = |to: f32| Axes::new().x_range(0.0..=to, 1.0).coord_map();
        let mut sc = scene();
        let axes = sc.add(Axes::new().x_range(0.0..=6.0, 1.0));
        let graph = sc.add(axes.plot(f32::sin));
        let change = CoordChange::new(map(6.0), map(3.0));
        let mut again = sc.get(graph).clone();
        let mut stretched = again.clone();
        stretched.root_mut().kind = DOTS;
        let mut expected = stretched.root().clone();
        expected.apply_fn(&|p| change.apply(p));
        again.follow(&change);
        stretched.follow(&change);
        assert_eq!(stretched.root().points, expected.points);
        assert_ne!(again.root().points, expected.points);
    }

    #[test]
    fn a_line_of_another_kind_has_no_end_for_a_tip() {
        let mut a = NumberLine::new();
        let b = NumberLine::new().tip();
        let line = &mut a.root_mut().children[0];
        *line = cloud(1, ORIGIN);
        let half = a.interpolate(&b, 0.5);
        let tip = &half.root().children[3];
        assert!(tip.points.iter().all(|p| p.x > 5.0), "{:?}", tip.points);
    }

    /// While the grid, or all, is turning into something else, a new range does
    /// not draw lines in what stands for its points.
    #[test]
    fn a_range_does_not_change_what_stands_for_points() {
        let axes = || Axes::new().grid();
        for whole in [true, false] {
            let mut sc = scene();
            let h = sc.add(axes());
            let b = sc.add_hidden(cloud(1, ORIGIN));
            sc.always(h, |axes, cx| {
                axes.set_x_range(0.0..=4.0 + cx.t(), 1.0);
            });
            if whole {
                sc.play(Transform::new(h, b));
            } else {
                let grid = sc.resolve(h.part(&[0]));
                sc.play(Transform::new(grid, b));
            }
            let tl = sc.finish();
            let now = tl.eval_item(h, 0.5).unwrap();
            let node = if whole {
                now.root()
            } else {
                &now.root().children[0]
            };
            assert_eq!(node.children.len(), if whole { 5 } else { 4 });
            for v in &node.children[..2] {
                assert!(v.children.is_empty() && v.marks.is_empty());
            }
        }
    }
}
