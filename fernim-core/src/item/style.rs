//! How an item is painted: [`Paint`], [`Stroke`] and [`Fill`].

use super::{Picture, Point};
use crate::math::arc::ArcStep;
use crate::math::color::Color;
use crate::math::consts::{BLUE, TRANSPARENT, WHITE};
use glam::Vec3;
use std::cmp::Ordering;
use std::sync::Arc;

/// What a stroke or a fill is painted with.
///
/// A [`Color`] converts into a `Paint`, so every method that takes a paint
/// takes a color too. Colors are blended in sRGB without premultiplying them,
/// as [`Color::lerp`] and SVG do.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let sq = Square(1.0).fill(RED, 1.0).build();
/// assert_eq!(sq.fill.paint, Paint::Solid(RED));
/// assert_eq!(sq.fill.paint.color(), RED);
///
/// // from red on the left side to blue on the right one
/// let sq = Square(2.0)
///     .fill(Paint::gradient(LEFT, RIGHT, [RED, BLUE]), 1.0)
///     .shift(UP); // the gradient goes up too
/// assert_eq!(sq.fill.paint, Paint::gradient(UL, UR, [RED, BLUE]));
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Paint {
    /// The same color everywhere.
    Solid(Color),
    /// Colors that change from one point to another and are the same across
    /// that direction: each point takes the color of its place between the two
    /// ends. [`Paint::linear`] and [`Paint::gradient`] make it.
    ///
    /// The ends are points of the scene, like those of the item, and everything
    /// that moves the item moves them: `shift`, `rotate`, `apply_fn`, following
    /// some axes. Writing [`VItem::points`](super::VItem::points) directly does
    /// not.
    Linear {
        /// Where the position of a stop is `0`. Before it there is the color of
        /// the first stop.
        from: Vec3,
        /// Where it is `1`. After it there is the color of the last stop. If it
        /// is the same point as `from`, that color is everywhere.
        to: Vec3,
        /// Positions in `[0, 1]`, in order, and their colors. Two stops at the
        /// same position make a hard edge.
        stops: Arc<[(f32, Color)]>,
    },
    /// Colors along the stroke, at equal distances and blended in between.
    ///
    /// Every curve counts the same, whatever its length, over all the subpaths
    /// in order. The first color is at the start and the last one at the end,
    /// so a closed outline has no seam if they are the same. Half drawn by
    /// [`Create`](struct@crate::anim::Create), each color is already in its place.
    ///
    /// A fill uses only the first color, except those of a
    /// [mesh](super::Kind::Mesh) and of [dots](super::Kind::Dots): there each vertex or
    /// dot has its own, in order, and those that are left the last one.
    PerPoint(Arc<[Color]>),
    /// Colors along the stroke at some fractions of it, in order. A
    /// [`Paint::PerPoint`] is this while an animation has its stroke cut or
    /// made of other curves.
    #[doc(hidden)]
    Along(Arc<[(f32, Color)]>),
    /// An image on a surface. An [`ImageItem`](super::ImageItem) turns into it, so it goes where
    /// a paint does; only its pixels and its opacity count.
    ///
    /// Each vertex of the surface has its place in the image and takes it along: wherever the
    /// surface goes and however it bends, in a [`Transform`](struct@crate::anim::Transform) too,
    /// the image goes with it. The light is on it as on any color.
    ///
    /// On a [`Surface`](struct@super::Surface) the image goes from the first `u` to the last one,
    /// and stands on the first `v`. So on a [`Sphere`](struct@super::Sphere) a map of the world in
    /// which longitudes and latitudes are at equal distances is a globe, with the north at `OUT`.
    /// A [`Cylinder`](struct@super::Cylinder) and a [`Cone`](struct@super::Cone) have it around
    /// their side, and a [`Cube`](struct@super::Cube) on each face. For a mesh of your own, see
    /// [`MeshTopology::with_image_places`](super::MeshTopology::with_image_places).
    ///
    /// To anything else, as a stroke or a flat figure, it is the mean color of the image.
    ///
    /// ```
    /// use fernim_core::item::ImageError;
    /// use fernim_core::prelude::*;
    ///
    /// let pixels = Pixels::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255])?;
    /// let image = ImageItem::from_pixels(pixels);
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let ball = sc.add(Sphere(1.0).fill(image.clone(), 1.0));
    /// // the ball unrolls into a sheet, and the image with it
    /// let sheet = Surface(|u, v| Vec3::new(4.0 * u - 2.0, 2.0 * v - 1.0, 0.0));
    /// sc.play(Transform(ball, sheet.resolution(64, 32).fill(image, 1.0)));
    /// // from the image to a color
    /// sc.play(ball.anim().fill(BLUE, 1.0));
    /// # Ok::<(), ImageError>(())
    /// ```
    ///
    /// From a file, `ImageItem::open("earth.jpg")?`. To use the same image twice, clone the item:
    /// reading the file again makes other pixels.
    Image(Picture),
}

impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Self::Solid(c)
    }
}

/// What something can be painted with: a [`Paint`], a [`Color`] or the text of one, such as
/// `"#58c4dd"`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let square = Square(2.0).fill("#58c4dd", 0.5).stroke("#fff", 2.0).build();
/// assert_eq!(square.stroke.paint, Paint::from(WHITE));
/// ```
///
/// A text that is not a color panics, and the message has the line where it is written. For one
/// that comes from outside of the program there is [`Color::from_hex`].
///
/// ```should_panic
/// use fernim_core::prelude::*;
///
/// let dot = Dot(ORIGIN).color("#58c4d");
/// ```
pub trait IntoPaint {
    /// The paint.
    #[track_caller]
    fn into_paint(self) -> Paint;
}

impl<T: Into<Paint>> IntoPaint for T {
    fn into_paint(self) -> Paint {
        self.into()
    }
}

impl IntoPaint for &str {
    fn into_paint(self) -> Paint {
        self.into_color().into()
    }
}

/// A [`Color`], or the text of one, such as `"#58c4dd"`: see [`IntoPaint`].
pub trait IntoColor {
    /// The color.
    #[track_caller]
    fn into_color(self) -> Color;
}

impl IntoColor for Color {
    fn into_color(self) -> Color {
        self
    }
}

impl IntoColor for &str {
    fn into_color(self) -> Color {
        let Ok(color) = Color::from_hex(self) else {
            panic!(
                "fernim: {self:?} is not a color: it is written as \"#rgb\", \"#rrggbb\" or \
                 \"#rrggbbaa\""
            );
        };
        color
    }
}

/// The colors of a list. Unlike with `map`, a text that is not one panics where this is called.
#[track_caller]
pub(crate) fn into_colors(list: impl IntoIterator<Item: IntoColor>) -> Vec<Color> {
    let mut colors = Vec::new();
    for color in list {
        colors.push(color.into_color());
    }
    colors
}

/// So that a slice is a list of colors.
impl<T: IntoColor + Copy> IntoColor for &T {
    fn into_color(self) -> Color {
        (*self).into_color()
    }
}

/// Position of color `i` of `n` spread evenly over `[0, 1]`.
fn spread(i: usize, n: usize) -> f32 {
    if n < 2 {
        0.0
    } else {
        i as f32 / (n - 1) as f32
    }
}

/// Stops in order and in `[0, 1]`, without those that are nowhere.
fn clean(stops: impl IntoIterator<Item = (f32, Color)>) -> Vec<(f32, Color)> {
    let finite = stops.into_iter().filter(|s| s.0.is_finite());
    let mut stops: Vec<_> = finite.map(|(p, c)| (p.clamp(0.0, 1.0), c)).collect();
    stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    stops
}

/// The colors just before and just after `p`, which are the same except at a
/// hard edge.
fn around(stops: &[(f32, Color)], p: f32) -> [Color; 2] {
    let before = stops.partition_point(|s| s.0 < p);
    let after = stops.partition_point(|s| s.0 <= p);
    if before < after {
        return [stops[before].1, stops[after - 1].1];
    }
    let color = match (before.checked_sub(1).map(|i| stops[i]), stops.get(after)) {
        (Some(a), Some(b)) => a.1.lerp(b.1, (p - a.0) / (b.0 - a.0)),
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        (None, None) => TRANSPARENT,
    };
    [color; 2]
}

/// The gradient halfway, by `t`, between two: with the stops of both.
fn blend(a: &[(f32, Color)], b: &[(f32, Color)], t: f32) -> Arc<[(f32, Color)]> {
    let (a, b) = (clean(a.iter().copied()), clean(b.iter().copied()));
    let mut all = clean(a.iter().chain(&b).copied());
    all.dedup_by_key(|s| s.0);
    let mut stops = Vec::with_capacity(all.len());
    for (p, _) in all {
        let ([a0, a1], [b0, b1]) = (around(&a, p), around(&b, p));
        stops.push((p, a0.lerp(b0, t)));
        if (a0, b0) != (a1, b1) {
            stops.push((p, a1.lerp(b1, t)));
        }
    }
    stops.into()
}

/// The color at the fraction `s` of a stroke with `colors` along it.
fn along(colors: &[Color], s: f32) -> Color {
    let Some(last) = colors.len().checked_sub(1) else {
        return TRANSPARENT;
    };
    let x = s.clamp(0.0, 1.0) * last as f32;
    let i = (x as usize).min(last);
    let next = colors[(i + 1).min(last)];
    colors[i].lerp(next, x - i as f32)
}

/// `n` colors that look like `colors` along a stroke.
fn resample(colors: &[Color], n: usize) -> Vec<Color> {
    if colors.len() == n {
        return colors.to_vec();
    }
    (0..n).map(|i| along(colors, spread(i, n))).collect()
}

impl Paint {
    /// A gradient from the point `from` to the point `to`, with colors at some
    /// positions between them: `0` is `from` and `1` is `to`.
    ///
    /// The stops are put in order and taken to `[0, 1]`, and those with a
    /// position that is not finite are left out. Without any it is transparent. A point
    /// can be `(x, y)`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let flag = Paint::linear(UP, DOWN, [(0.5, WHITE), (0.5, RED)]);
    /// let sq = Square(2.0).fill(flag, 1.0).build();
    /// assert!(sq.has_fill());
    /// assert!(!Paint::linear(UP, DOWN, []).is_visible());
    /// ```
    pub fn linear(
        from: impl Into<Point>,
        to: impl Into<Point>,
        stops: impl IntoIterator<Item = (f32, Color)>,
    ) -> Self {
        let stops = clean(stops);
        if stops.is_empty() {
            return Self::Solid(TRANSPARENT);
        }
        Self::Linear {
            from: from.into().0,
            to: to.into().0,
            stops: stops.into(),
        }
    }

    /// A gradient from the point `from` to the point `to` through `colors`, at
    /// equal distances. A point can be `(x, y)`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let paint = Paint::gradient(LEFT, RIGHT, [RED, GREEN, BLUE]);
    /// let same = Paint::linear(LEFT, RIGHT, [(0.0, RED), (0.5, GREEN), (1.0, BLUE)]);
    /// assert_eq!(paint, same);
    /// ```
    #[track_caller]
    pub fn gradient(
        from: impl Into<Point>,
        to: impl Into<Point>,
        colors: impl IntoIterator<Item: IntoColor>,
    ) -> Self {
        let colors = into_colors(colors);
        let stops = colors.iter().enumerate();
        Self::linear(from, to, stops.map(|(i, c)| (spread(i, colors.len()), *c)))
    }

    /// Colors along a stroke: see [`Paint::PerPoint`]. Without any it is
    /// transparent.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes();
    /// let slope = (0..=50).map(|i| if i % 2 == 0 { RED } else { BLUE });
    /// let curve: VItem = axes.plot(f32::sin).stroke(Paint::per_point(slope), 6.0).into();
    /// assert!(curve.has_stroke());
    /// ```
    #[track_caller]
    pub fn per_point(colors: impl IntoIterator<Item: IntoColor>) -> Self {
        let colors: Arc<[Color]> = into_colors(colors).into();
        if colors.is_empty() {
            return Self::Solid(TRANSPARENT);
        }
        Self::PerPoint(colors)
    }

    /// The color of a solid paint, and the first one of any other.
    pub fn color(&self) -> Color {
        self.colors().next().unwrap_or(TRANSPARENT)
    }

    /// Whether any of it has an alpha greater than `0`.
    pub fn is_visible(&self) -> bool {
        match self {
            Self::Image(picture) => picture.max_alpha() > 0.0,
            _ => self.colors().any(|c| c.3 > 0.0),
        }
    }

    /// Whether something is seen through some of it that is visible.
    pub(crate) fn is_translucent(&self) -> bool {
        self.is_visible() && self.colors().any(|c| c.3 < 1.0)
    }

    /// Multiplies the alpha by `k`. The result is not clamped.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut paint = Paint::from(WHITE);
    /// paint.scale_alpha(0.5);
    /// assert_eq!(paint.color(), Color(1.0, 1.0, 1.0, 0.5));
    /// ```
    pub fn scale_alpha(&mut self, k: f32) {
        *self = self.map_colors(|c| Color(c.0, c.1, c.2, c.3 * k));
    }

    /// Linear interpolation, as in [`Color::lerp`]: exact at `0` and `1`, and
    /// `t` is not clamped.
    ///
    /// Two linear gradients move their ends and blend the color at each
    /// position. A solid paint counts as a gradient of one color. Of two lists
    /// of colors along a stroke, the shorter one is made as long as the other.
    /// A linear gradient turns into such a list through the mean color of both.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mid = Paint::from(BLACK).lerp(&WHITE.into(), 0.5);
    /// assert_eq!(mid, Paint::Solid(Color(0.5, 0.5, 0.5, 1.0)));
    ///
    /// let mid = Paint::from(BLACK).lerp(&Paint::gradient(LEFT, RIGHT, [BLACK, WHITE]), 0.5);
    /// assert_eq!(mid, Paint::gradient(LEFT, RIGHT, [BLACK, Color(0.5, 0.5, 0.5, 1.0)]));
    /// ```
    pub fn lerp(&self, other: &Paint, t: f32) -> Paint {
        self.lerp_arc(other, ArcStep::new(0.0, t))
    }

    /// Like [`lerp`](Self::lerp), but the ends of two linear gradients move as `step`
    /// says.
    pub(crate) fn lerp_arc(&self, other: &Paint, step: ArcStep) -> Paint {
        let t = step.t;
        match (self, other) {
            (Self::Solid(a), Self::Solid(b)) => Self::Solid(a.lerp(*b, t)),
            _ if t == 0.0 => self.clone(),
            _ if t == 1.0 => other.clone(),
            (Self::Image(_), _) | (_, Self::Image(_)) => {
                Self::Image(Picture::between(self, other, step))
            }
            (Self::Solid(a), _) => other.map_colors(|b| a.lerp(b, t)),
            (_, Self::Solid(b)) => self.map_colors(|a| a.lerp(*b, t)),
            (
                Self::Linear { from, to, stops },
                Self::Linear {
                    from: from2,
                    to: to2,
                    stops: stops2,
                },
            ) => Self::Linear {
                from: step.between(*from, *from2),
                to: step.between(*to, *to2),
                stops: blend(stops, stops2, t),
            },
            (Self::Along(_), Self::Along(_) | Self::PerPoint(_))
            | (Self::PerPoint(_), Self::Along(_)) => {
                Self::Along(blend(&self.stops(), &other.stops(), t))
            }
            (Self::PerPoint(a), Self::PerPoint(b)) => {
                let n = a.len().max(b.len());
                let pairs = resample(a, n).into_iter().zip(resample(b, n));
                Self::PerPoint(pairs.map(|(a, b)| a.lerp(b, t)).collect())
            }
            _ => {
                let mean = Self::Solid(self.mean().lerp(other.mean(), 0.5));
                if t < 0.5 {
                    self.lerp(&mean, 2.0 * t)
                } else {
                    mean.lerp(other, 2.0 * t - 1.0)
                }
            }
        }
    }

    /// All its colors, in order.
    pub(crate) fn colors(&self) -> impl Iterator<Item = Color> {
        // one of the three is not empty
        let (solid, stops, points): (_, &[(f32, Color)], &[Color]) = match self {
            Self::Solid(c) => (Some(*c), &[], &[]),
            Self::Linear { stops, .. } | Self::Along(stops) => (None, stops, &[]),
            Self::PerPoint(colors) => (None, &[], colors),
            Self::Image(picture) => (Some(picture.mean()), &[], &[]),
        };
        let stops = stops.iter().map(|s| s.1);
        solid.into_iter().chain(stops).chain(points.iter().copied())
    }

    /// The same paint with `f` applied to its colors. Of an image, only what `f` does to the
    /// alpha counts.
    pub(crate) fn map_colors(&self, f: impl Fn(Color) -> Color) -> Paint {
        self.map_colors_with(&f)
    }

    // not generic over how `f` is borrowed, as it goes into the paint that a picture has
    pub(super) fn map_colors_with(&self, f: &dyn Fn(Color) -> Color) -> Paint {
        match self {
            Self::Solid(c) => Self::Solid(f(*c)),
            Self::Linear { from, to, stops } => Self::Linear {
                from: *from,
                to: *to,
                stops: stops.iter().map(|(p, c)| (*p, f(*c))).collect(),
            },
            Self::PerPoint(colors) => Self::PerPoint(colors.iter().map(|c| f(*c)).collect()),
            Self::Along(stops) => Self::Along(stops.iter().map(|(p, c)| (*p, f(*c))).collect()),
            Self::Image(picture) => Self::Image(picture.map_colors(f)),
        }
    }

    /// The alpha of its most opaque color.
    pub(crate) fn max_alpha(&self) -> f32 {
        let of = |colors: &mut dyn Iterator<Item = f32>| colors.fold(0.0, f32::max);
        match self {
            Self::Solid(c) => c.3,
            Self::Linear { stops, .. } => of(&mut stops.iter().map(|(_, c)| c.3)),
            Self::PerPoint(colors) => of(&mut colors.iter().map(|c| c.3)),
            Self::Along(stops) => of(&mut stops.iter().map(|(_, c)| c.3)),
            Self::Image(picture) => picture.max_alpha(),
        }
    }

    /// How many colors a list of them has, one for each point.
    pub(crate) fn point_colors(&self) -> usize {
        match self {
            Self::PerPoint(colors) => colors.len(),
            Self::Image(picture) => picture.color().map_or(0, |(rest, _)| rest.point_colors()),
            _ => 0,
        }
    }

    /// The same paint for `count` points, if it is a list of colors, one for each: the
    /// last one is repeated for those that are missing.
    pub(crate) fn for_points(&self, count: usize) -> Paint {
        match self {
            Self::PerPoint(colors) if !colors.is_empty() && colors.len() < count => {
                let last = colors[colors.len() - 1];
                let all = colors.iter().copied().chain(std::iter::repeat(last));
                Self::PerPoint(all.take(count).collect())
            }
            Self::Image(picture) => Self::Image(picture.map_rest(|rest| rest.for_points(count))),
            _ => self.clone(),
        }
    }

    /// Its colors and where they are, in order.
    fn stops(&self) -> Vec<(f32, Color)> {
        match self {
            Self::Solid(c) => vec![(0.0, *c)],
            Self::Linear { stops, .. } | Self::Along(stops) => clean(stops.iter().copied()),
            Self::PerPoint(colors) => {
                let n = colors.len();
                let stops = colors.iter().enumerate();
                stops.map(|(i, c)| (spread(i, n), *c)).collect()
            }
            Self::Image(picture) => vec![(0.0, picture.mean())],
        }
    }

    /// Mean color between its ends.
    fn mean(&self) -> Color {
        let stops = self.stops();
        let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
            return TRANSPARENT;
        };
        let (start, end) = ((0.0, first.1), (1.0, last.1));
        let inside = std::iter::once(start).chain(stops.iter().copied());
        let next = stops.iter().copied().chain([end]);
        let sum = inside.zip(next).fold([0.0; 4], |sum, (a, b)| {
            let (width, mid) = (b.0 - a.0, a.1.lerp(b.1, 0.5).to_array());
            std::array::from_fn(|i| sum[i] + width * mid[i])
        });
        Color(sum[0], sum[1], sum[2], sum[3])
    }

    /// What a region is filled with.
    pub(crate) fn of_region(&self) -> Paint {
        match self {
            Self::PerPoint(_) | Self::Along(_) | Self::Image(_) => Self::Solid(self.color()),
            _ => self.clone(),
        }
    }

    /// Moves the ends of a linear gradient.
    pub(crate) fn move_ends(&mut self, f: &impl Fn(Vec3) -> Vec3) {
        self.move_ends_with(f);
    }

    fn move_ends_with(&mut self, f: &dyn Fn(Vec3) -> Vec3) {
        match self {
            Self::Linear { from, to, .. } => {
                *from = f(*from);
                *to = f(*to);
            }
            Self::Image(picture) => {
                *picture = picture.map_rest(|rest| {
                    let mut rest = rest.clone();
                    rest.move_ends_with(f);
                    rest
                });
            }
            _ => {}
        }
    }

    /// Whether it has colors along the stroke.
    pub(crate) fn is_along_stroke(&self) -> bool {
        matches!(self, Self::PerPoint(_) | Self::Along(_))
    }

    /// The same colors between the ends of `other`, if both are linear.
    pub(crate) fn between_ends_of(&self, other: &Paint) -> Paint {
        let mut paint = self.clone();
        if let (Self::Linear { from, to, .. }, Self::Linear { from: a, to: b, .. }) =
            (&mut paint, other)
        {
            (*from, *to) = (*a, *b);
        }
        paint
    }

    /// If it is a gradient, the color of each one of `points`, for them to keep it wherever they
    /// go.
    pub(crate) fn at_points(&self, points: &[Vec3]) -> Paint {
        let Self::Linear { from, to, stops } = self else {
            return self.clone();
        };
        let way = *to - *from;
        Self::per_point(points.iter().map(|p| {
            let done = (*p - *from).dot(way) / way.length_squared();
            around(stops, if done.is_finite() { done } else { 1.0 })[1]
        }))
    }

    /// Whether both are linear, between the same ends.
    pub(crate) fn has_ends_of(&self, other: &Paint) -> bool {
        let ends = |p: &Paint| match p {
            Self::Linear { from, to, .. } => Some((*from, *to)),
            _ => None,
        };
        ends(self).is_some() && ends(self) == ends(other)
    }

    /// The same with its most opaque color at `opacity` and the rest in proportion. One that is
    /// transparent has `opacity` everywhere.
    pub(crate) fn with_opacity(&self, opacity: f32) -> Paint {
        let most = self.max_alpha();
        self.map_colors(|Color(r, g, b, alpha)| {
            let part = if most > 0.0 { alpha / most } else { 1.0 };
            Color(r, g, b, opacity * part)
        })
    }

    /// The colors that a stroke along `points`, four for each curve, has with this paint, with
    /// the opacity that goes along it through `opacities`: at some fractions of the stroke, in
    /// order, from `0` to `1`.
    #[doc(hidden)]
    pub fn with_opacity_along(&self, opacities: &[(f32, f32)], points: &[Vec3]) -> Paint {
        /// Into how many parts the stroke is divided if it has several colors.
        const PARTS: usize = 128;
        let curves = points.len() / 4;
        let color = |s: f32| match self {
            Self::Solid(c) => *c,
            Self::PerPoint(colors) => along(colors, s),
            Self::Image(picture) => picture.mean(),
            Self::Along(stops) => around(stops, s)[1],
            Self::Linear { from, to, stops } => {
                let at = s * curves as f32;
                let i = (at as usize).min(curves.saturating_sub(1));
                let curve = points.get(4 * i..4 * i + 4);
                let p = curve.map_or(*from, |c| c[0].lerp(c[3], at - i as f32));
                let way = *to - *from;
                let done = (p - *from).dot(way) / way.length_squared();
                around(stops, if done.is_finite() { done } else { 1.0 })[1]
            }
        };
        let mut at: Vec<f32> = opacities.iter().map(|o| o.0).collect();
        if !matches!(self, Self::Solid(_)) {
            at.extend((1..PARTS).map(|i| spread(i, PARTS + 1)));
            at.sort_by(f32::total_cmp);
            at.dedup();
        }
        let mut next = 1;
        let stops = at.into_iter().map(|s| {
            while next + 1 < opacities.len() && opacities[next].0 < s {
                next += 1;
            }
            let (a, b) = (opacities[next - 1], opacities[next]);
            let Color(red, green, blue, alpha) = color(s);
            let opacity = a.1 + (b.1 - a.1) * ((s - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            (s, Color(red, green, blue, alpha * opacity))
        });
        Self::Along(stops.collect())
    }

    /// Keeps the colors along a stroke of `count` curves where they were when it
    /// is made of other curves. `curves` tells from
    /// where to where each of the new ones goes in the old stroke, counted in
    /// curves from its start.
    pub(crate) fn respread(&mut self, count: usize, curves: &[(f32, f32)]) {
        if !self.is_along_stroke() {
            return;
        }
        let whole = |(i, c): (usize, &(f32, f32))| *c == (i as f32, (i + 1) as f32);
        let same = curves.len() == count && curves.iter().enumerate().all(whole);
        let stops = self.stops();
        if same || stops.len() < 2 || count == 0 || curves.is_empty() {
            return;
        }
        let new_count = curves.len() as f32;
        let mut out: Vec<(f32, Color)> = Vec::with_capacity(curves.len() + stops.len());
        let mut put = |stop| {
            if out.last() != Some(&stop) {
                out.push(stop);
            }
        };
        // The colors of each curve, those of its ends included: where the next
        // one was somewhere else there is a hard edge.
        for (i, (a, b)) in curves.iter().enumerate() {
            let (i, a, b) = (i as f32, a / count as f32, b / count as f32);
            let ([before, first], [last, _]) = (around(&stops, a), around(&stops, b));
            put((i / new_count, if a < b { first } else { before }));
            let inside = stops.partition_point(|s| s.0 <= a)..stops.partition_point(|s| s.0 < b);
            for (p, c) in stops.get(inside).unwrap_or_default() {
                put(((i + (p - a) / (b - a)) / new_count, *c));
            }
            put(((i + 1.0) / new_count, last));
        }
        *self = Self::Along(out.into());
    }
}

/// Shape of the two ends of an open stroke. A closed one has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cap {
    /// A half circle around the end.
    #[default]
    Round,
    /// Cut straight at the end.
    Butt,
    /// Cut straight, half the stroke width past the end.
    Square,
}

/// Shape of a stroke where two segments meet at an angle. The inside of a
/// curve is always smooth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Join {
    /// A circular arc around the corner.
    #[default]
    Round,
    /// The outer sides go on until they meet in a point. If that is farther
    /// from the corner than 4 times half the stroke width, which happens below
    /// some 29 degrees, it is cut as in [`Join::Bevel`]. It is the default limit
    /// of SVG too.
    Miter,
    /// The corner is cut straight.
    Bevel,
}

/// How the outline of an item is drawn.
///
/// An item that is being interpolated has the target's `cap` and `join` from
/// the first frame on.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut line = Line(LEFT, RIGHT).stroke(BLUE, 2.0).build();
/// assert_eq!(line.stroke, Stroke::new(BLUE, 2.0));
/// line.stroke.width = 6.0;
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Stroke {
    /// What it is painted with.
    pub paint: Paint,
    /// Width in pixels of a frame 1080 pixels high.
    pub width: f32,
    /// Shape of the ends (default [`Cap::Round`]).
    pub cap: Cap,
    /// Shape of the corners (default [`Join::Round`]).
    pub join: Join,
}

impl Stroke {
    /// A stroke with round ends and corners.
    #[track_caller]
    pub fn new(paint: impl IntoPaint, width: f32) -> Self {
        Self {
            paint: paint.into_paint(),
            width,
            cap: Cap::default(),
            join: Join::default(),
        }
    }

    /// The stroke at `step`, with the cap and join of `other` unless it is the start. Its
    /// width does not go below zero, although `step` goes beyond the ends.
    pub(crate) fn lerp(&self, other: &Stroke, step: ArcStep) -> Stroke {
        let t = step.t;
        let discrete = if t == 0.0 { self } else { other };
        Stroke {
            paint: self.paint.lerp_arc(&other.paint, step),
            width: (self.width + (other.width - self.width) * t).max(0.0),
            cap: discrete.cap,
            join: discrete.join,
        }
    }
}

/// The backdrop at `step`. One that is missing is the other one, transparent.
pub(crate) fn lerp_backdrop(
    a: &Option<Stroke>,
    b: &Option<Stroke>,
    step: ArcStep,
) -> Option<Stroke> {
    let clear = |s: &Stroke| {
        let mut s = s.clone();
        s.paint = s.paint.map_colors(|c| Color(c.0, c.1, c.2, 0.0));
        s
    };
    match (a, b) {
        _ if step.t == 0.0 => a.clone(),
        _ if step.t == 1.0 => b.clone(),
        (None, None) => None,
        (Some(a), Some(b)) => Some(a.lerp(b, step)),
        (None, Some(b)) => Some(clear(b).lerp(b, step)),
        (Some(a), None) => Some(a.lerp(&clear(a), step)),
    }
}

/// The methods of a builder for the details of its outline: `$stroke` is where
/// it keeps the [`Stroke`], and `$backdrop` the `Option<Stroke>` behind.
macro_rules! outline_setters {
    ($($stroke:ident).+, $($backdrop:ident).+) => {
        /// Sets the width of the stroke, and leaves its paint.
        pub fn stroke_width(mut self, width: f32) -> Self {
            self.$($stroke).+.width = width;
            self
        }

        /// Sets the shape of the ends of the stroke (default
        /// [`Cap::Round`](crate::item::Cap::Round)).
        pub fn cap(mut self, cap: $crate::item::Cap) -> Self {
            self.$($stroke).+.cap = cap;
            self
        }

        /// Sets the shape of the corners of the stroke (default
        /// [`Join::Round`](crate::item::Join::Round)).
        pub fn join(mut self, join: $crate::item::Join) -> Self {
            self.$($stroke).+.join = join;
            self
        }

        /// Puts an outline of this paint and width behind the item: see
        /// [`VItem::backdrop`](crate::item::VItem#structfield.backdrop).
        #[track_caller]
        pub fn backdrop(mut self, paint: impl $crate::item::IntoPaint, width: f32) -> Self {
            let paint = $crate::item::IntoPaint::into_paint(paint);
            self.$($backdrop).+ = Some($crate::item::Stroke::new(paint, width));
            self
        }
    };
}
pub(crate) use outline_setters;

/// The method `color` of a builder, and `fill_opacity` if it has a fill: `$stroke` and
/// `$fill` are where it keeps the [`Stroke`] and the [`Fill`].
macro_rules! color_setters {
    ($($stroke:ident).+) => {
        /// Sets the paint of the stroke, and leaves its width.
        #[track_caller]
        pub fn color(mut self, paint: impl $crate::item::IntoPaint) -> Self {
            self.$($stroke).+.paint = $crate::item::IntoPaint::into_paint(paint);
            self
        }
    };
    ($($stroke:ident).+, $($fill:ident).+) => {
        /// Sets the paint of the stroke and of the fill, and leaves the width of the one and
        /// the opacity of the other. So what has no fill stays without it, until
        /// [`fill_opacity`](Self::fill_opacity).
        #[track_caller]
        pub fn color(mut self, paint: impl $crate::item::IntoPaint) -> Self {
            let paint = $crate::item::IntoPaint::into_paint(paint);
            self.$($stroke).+.paint = paint.clone();
            self.$($fill).+.paint = paint;
            self
        }

        /// Sets the opacity of the fill, and leaves its paint. If it has none yet, it takes
        /// that of the stroke.
        pub fn fill_opacity(mut self, opacity: f32) -> Self {
            if self.$($fill).+.paint.max_alpha() == 0.0 {
                self.$($fill).+.paint = self.$($stroke).+.paint.clone();
            }
            self.$($fill).+.opacity = opacity;
            self
        }
    };
}
pub(crate) use color_setters;

impl Default for Stroke {
    /// White, of width 4.
    fn default() -> Self {
        Self::new(WHITE, 4.0)
    }
}

/// How overlapping or nested contours of one item decide what is filled.
///
/// Under [`FillRule::NonZero`] a nested contour cuts a hole only if it runs
/// against the outer one, as in fonts and in [`Annulus`](struct@crate::item::Annulus).
/// SVG paths keep the rule of their `fill-rule` attribute. An item that is
/// being interpolated has the target's rule from the first frame on.
///
/// ```
/// use fernim_core::prelude::*;
///
/// assert_eq!(FillRule::default(), FillRule::NonZero);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    /// A point is inside if the contours wind around it a nonzero number of
    /// times, so same-direction overlaps stay filled.
    #[default]
    NonZero,
    /// A point is inside if a ray from it crosses an odd number of contours,
    /// so overlaps and nested contours cut holes.
    EvenOdd,
}

/// How the inside of an item is drawn.
///
/// The effective alpha is that of the paint times `opacity`: the fill is
/// invisible if either is `0`. Renderers multiply both.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let sq = Square(1.0).fill(BLUE, 0.5).build();
/// assert_eq!(sq.fill, Fill::new(BLUE, 0.5));
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Fill {
    /// What it is painted with.
    pub paint: Paint,
    /// Opacity in `[0, 1]`, which multiplies the alpha of the paint.
    ///
    /// Fades scale this field, not the paint.
    pub opacity: f32,
    /// Rule that decides which regions of the contours are filled.
    pub rule: FillRule,
    /// How much a surface shines where it gives back a light as a mirror would: from `0`, as
    /// paper, to `1`, as something polished. Only that of a [mesh](super::Kind::Mesh) does
    /// something.
    pub shine: f32,
}

impl Fill {
    /// A fill with the default [`FillRule`].
    #[track_caller]
    pub fn new(paint: impl IntoPaint, opacity: f32) -> Self {
        Self {
            paint: paint.into_paint(),
            opacity,
            rule: FillRule::default(),
            shine: 0.0,
        }
    }

    /// That of a mesh, unless it is told otherwise.
    pub(crate) fn of_mesh() -> Self {
        Self::new(BLUE, 1.0)
    }
}

impl Default for Fill {
    /// Transparent, with opacity 0.
    fn default() -> Self {
        Self::new(TRANSPARENT, 0.0)
    }
}
