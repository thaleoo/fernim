//! [`ComplexPlane`]: a [`NumberPlane`](fn@super::NumberPlane) whose points are complex numbers.

use super::*;
use crate::coords::{Curve, Interval};
#[cfg(feature = "files")]
use crate::file::{Description, NotSaved, Object, describe_as, describe_made};
use crate::math::complex::Complex;

/// The plane of the complex numbers: a [`NumberPlane`](fn@crate::coords::NumberPlane) that takes
/// and gives [`Complex`].
///
/// By default the real part goes from -8 to 8 and the imaginary one from -4 to 4, and a unit is
/// one of the scene. `fernim-text` gives it numbers: `1`, `2`... and `i`, `2i`...
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let plane = ComplexPlane().on(&mut sc);
/// let z = Complex::new(1.0, 2.0);
/// let dot = Dot(plane.at(z)).color(YELLOW).on(&mut sc);
/// sc.play((Create(plane), FadeIn(dot)));
/// sc.play(dot.anim().move_to(plane.at(z * Complex::I))); // a quarter of a turn
/// assert!((sc.get(dot).center() - Vec3::new(-2.0, 1.0, 0.0)).length() < 1e-4);
/// ```
///
/// While it is not moved, a function of a complex number can be done to it, and to anything
/// else, with [`apply_complex_fn`](crate::anim::AnimBuilder::apply_complex_fn), which takes the
/// points of the scene.
///
/// Its [parts](struct@Axes#parts) are those of [`Axes`](struct@Axes): the grid, the real axis and
/// the imaginary one. Its [ranges](struct@Axes#changing-the-ranges) change as theirs do.
#[derive(Clone, Debug)]
pub struct ComplexPlane {
    axes: Axes,
}

impl Default for ComplexPlane {
    fn default() -> Self {
        Self::new()
    }
}

/// The methods that are those of [`Axes`].
macro_rules! as_axes {
    ($($(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*);)+) => {
        impl ComplexPlane {$(
            $(#[$doc])*
            #[track_caller]
            pub fn $name(self, $($arg: $ty),*) -> Self {
                Self { axes: self.axes.$name($($arg),*) }
            }
        )+}
    };
}

as_axes! {
    /// Sets the first and last real part and the distance between lines, as [`Axes::x_range`].
    ///
    /// # Panics
    ///
    /// The same.
    x_range(range: impl Into<Interval>, step: f32);
    /// Sets the first and last imaginary part and the distance between lines, as
    /// [`Axes::y_range`].
    ///
    /// # Panics
    ///
    /// The same.
    y_range(range: impl Into<Interval>, step: f32);
    /// Sets the size of the box in the scene, whatever the ranges are.
    ///
    /// # Panics
    ///
    /// If a side is not positive and finite.
    size(width: f32, height: f32);
    /// Sets the paint and width of the axes (default white, 2).
    stroke(paint: impl IntoPaint, width: f32);
    /// Whether the axes have ticks (default no).
    ticks(show: bool);
    /// Whether the axes end in a tip (default no).
    tips(show: bool);
    /// Sets the paint and width of the grid (default a dark blue, 2).
    grid_stroke(paint: impl IntoPaint, width: f32);
    /// Draws `n` fainter lines between each two of the grid.
    ///
    /// # Panics
    ///
    /// If there are more than 99.
    faded_lines(n: usize);
    /// Leaves out these numbers of the real axis.
    exclude_x(numbers: impl IntoIterator<Item = f32>);
    /// Leaves out these numbers of the imaginary axis: `2.0` for `2i`.
    exclude_y(numbers: impl IntoIterator<Item = f32>);
    /// Puts `label` past the end of the real axis, as [`Axes::x_label_with`].
    x_label_with(label: impl Into<VItem>);
    /// Puts `label` past the end of the imaginary axis, as [`Axes::y_label_with`].
    y_label_with(label: impl Into<VItem>);
}

impl ComplexPlane {
    /// A blue grid from -8 to 8 and from -4i to 4i, with white axes.
    pub fn new() -> Self {
        Self {
            axes: Axes::number_plane(),
        }
    }

    /// Writes what `f` gives at each line of the grid. It is called with the number, which is
    /// real or imaginary, and the decimals that the step needs, as in [`Axes::numbers_with`].
    pub fn numbers_with(self, f: impl Fn(Complex, usize) -> VItem + Send + Sync + 'static) -> Self {
        let real = std::sync::Arc::new(f);
        let imaginary = real.clone();
        let axes = self.axes.with(|o| {
            let real = move |x: f64, d| real(Complex::new(x as f32, 0.0), d);
            let imaginary = move |y: f64, d| imaginary(Complex::new(0.0, y as f32), d);
            o.style.numbers = Some(NumberFn::new(real));
            o.y_numbers = Some(NumberFn::new(imaginary));
        });
        Self { axes }
    }

    /// The same for what a file knows by the names of `real` and `imaginary`.
    #[doc(hidden)]
    pub fn numbers_styled(
        self,
        font_size: f32,
        real: (
            &'static str,
            impl Fn(f64, usize) -> VItem + Send + Sync + 'static,
        ),
        imaginary: (
            &'static str,
            impl Fn(f64, usize) -> VItem + Send + Sync + 'static,
        ),
    ) -> Self {
        let axes = self.axes.with(|o| {
            o.style.numbers = Some(NumberFn::styled(real.0, font_size, real.1));
            o.y_numbers = Some(NumberFn::styled(imaginary.0, font_size, imaginary.1));
        });
        Self { axes }
    }

    /// Where `z` is now. It may be out of the ranges.
    pub fn c2p(&self, z: impl Into<Complex>) -> Vec3 {
        let z = z.into();
        self.axes.c2p(z.re, z.im)
    }

    /// The number at the point `p`. `None` if the plane has been squashed to a line.
    pub fn p2c(&self, p: Vec3) -> Option<Complex> {
        self.axes.p2c(p).map(|(re, im)| Complex::new(re, im))
    }

    /// Changes the real range and keeps everything else, as [`Axes::set_x_range`].
    ///
    /// # Panics
    ///
    /// The same.
    #[track_caller]
    pub fn set_x_range(&mut self, range: impl Into<Interval>, step: f32) {
        self.axes.set_x_range(range, step);
    }

    /// Changes the imaginary range and keeps everything else, as [`Axes::set_y_range`].
    ///
    /// # Panics
    ///
    /// The same.
    #[track_caller]
    pub fn set_y_range(&mut self, range: impl Into<Interval>, step: f32) {
        self.axes.set_y_range(range, step);
    }

    /// The curve of the numbers `f(t)`: see [`Curve`].
    ///
    /// It is drawn where the plane is now. To draw one that follows it, use its handle.
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn parametric(
        &self,
        f: impl Fn(f32) -> Complex + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Curve<CoordMap> {
        Curve::parametric(self.coord_map(), pair_of(f), t)
    }
}

fn pair_of(f: impl Fn(f32) -> Complex + Send + Sync) -> impl Fn(f32) -> (f32, f32) + Send + Sync {
    move |t| {
        let z = f(t);
        (z.re, z.im)
    }
}

impl Item for ComplexPlane {
    crate::anim::fields::mixed!();

    #[cfg(feature = "files")]
    fn coords(&self) -> Option<CoordMap> {
        Some(self.coord_map())
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.axes.place_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        self.axes.render(out);
    }

    crate::anim::fields::saved_visual!();

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        use crate::file::{args as arg, no_step};
        Ok(match name {
            "x_range" => {
                let (min, max, step) = arg(name, args)?;
                b.x_range(min..=max, step)
            }
            "y_range" => {
                let (min, max, step) = arg(name, args)?;
                b.y_range(min..=max, step)
            }
            _ => return Err(no_step(name)),
        })
    }
}

impl Visual for ComplexPlane {
    fn coordinate_marks(&self) -> usize {
        3
    }

    #[cfg(feature = "files")]
    fn describe(&self) -> Result<Description, NotSaved> {
        let root = self.root();
        describe_made(root).or_else(|_| describe_as(&ComplexPlaneData::of(self)?, root))
    }

    fn root(&self) -> &VItem {
        self.axes.root()
    }

    fn root_mut(&mut self) -> &mut VItem {
        self.axes.root_mut()
    }
}

impl CoordSystem for ComplexPlane {
    /// Its coordinates are the real and the imaginary part.
    fn coord_map(&self) -> CoordMap {
        self.axes.coord_map()
    }
}

impl From<ComplexPlane> for VItem {
    fn from(p: ComplexPlane) -> VItem {
        #[allow(unused_mut)]
        let mut v = p.root().clone();
        #[cfg(feature = "files")]
        if let Ok(data) = ComplexPlaneData::of(&p) {
            crate::file::remember_before(&mut v, data);
        }
        v
    }
}

impl Interpolate for ComplexPlane {
    /// As that of [`Axes`](struct@Axes).
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            axes: self.axes.interpolate(&other.axes, t),
        }
    }
}

impl AnimBuilder<ComplexPlane> {
    /// Animates the real range, as the `x_range` of the animation of [`Axes`](struct@Axes).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(ComplexPlane());
    /// sc.play(plane.anim().x_range(-16.0..=16.0, 2.0).y_range(-8.0..=8.0, 2.0));
    /// assert!((sc.get(plane).c2p(Complex::new(2.0, 6.0)) - Vec3::new(1.0, 3.0, 0.0)).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`Axes::x_range`].
    #[track_caller]
    pub fn x_range(self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        check_range(min, max, step);
        step!(self, x_range(min, max, step), {
            self.final_op("x_range", move |start, a, out| {
                let start = &start.axes.ranges.x;
                let to = Span::of(start.scale(), min, max, step);
                out.axes.ranges.x = start.blend(&to, a.into());
            })
            .draw_ranges()
        })
    }

    /// Animates the imaginary range, like [`x_range`](Self::x_range).
    ///
    /// # Panics
    ///
    /// Like [`Axes::y_range`].
    #[track_caller]
    pub fn y_range(self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        check_range(min, max, step);
        step!(self, y_range(min, max, step), {
            self.final_op("y_range", move |start, a, out| {
                let start = &start.axes.ranges.y;
                let to = Span::of(start.scale(), min, max, step);
                out.axes.ranges.y = start.blend(&to, a.into());
            })
            .draw_ranges()
        })
    }

    /// Draws once, after both ranges have changed.
    fn draw_ranges(self) -> Self {
        self.final_op("draw_ranges", |_, _, out| out.axes.draw_ranges())
    }
}

impl Handle<ComplexPlane> {
    /// The place of the number `z` in this plane, wherever it is when an animation or the scene
    /// uses the result; see [`CoordPoint`]. It can be a [`Complex`] or a real number.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(ComplexPlane());
    /// // the three cube roots of 1
    /// let roots = [0.0, 1.0, 2.0].map(|k| Complex::polar(1.0, k * TAU / 3.0));
    /// let dots = roots.map(|z| sc.add(Dot(plane.at(z))));
    /// sc.play(plane.anim().shift(RIGHT));
    /// assert!((sc.get(dots[0]).center() - RIGHT * 2.0).length() < 1e-4);
    /// ```
    pub fn at(self, z: impl Into<Complex>) -> CoordPoint {
        CoordPoint::new(self, z.into().into())
    }

    /// The curve of the numbers `f(t)`, which follows the plane: see [`Curve`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(ComplexPlane());
    /// // where the circle of radius 1.5 goes
    /// let circle = |t| Complex::polar(1.5, t);
    /// let image = plane.parametric(move |t| circle(t) * circle(t) + Complex::I, 0.0..=TAU);
    /// sc.play(Create(image.color(YELLOW)));
    /// ```
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn parametric(
        self,
        f: impl Fn(f32) -> Complex + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Curve<Self> {
        Curve::parametric(self, pair_of(f), t)
    }

    /// The real axis, with its numbers and its label, to animate it on its own.
    pub fn x_axis(self) -> Target<VItem> {
        self.part(&[AXES[0]])
    }

    /// The imaginary axis, like [`x_axis`](Self::x_axis).
    pub fn y_axis(self) -> Target<VItem> {
        self.part(&[AXES[1]])
    }
}

crate::short::short! {
    ComplexPlane () -> ComplexPlane;
}

/// The parameters of a [`ComplexPlane`], which are those of its axes.
#[cfg(feature = "files")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct ComplexPlaneData(AxesData);

#[cfg(feature = "files")]
impl ComplexPlaneData {
    fn of(p: &ComplexPlane) -> Result<Self, NotSaved> {
        AxesData::of(&p.axes).map(Self)
    }
}

#[cfg(feature = "files")]
impl Object for ComplexPlaneData {
    const NAME: &'static str = "ComplexPlane";
    type Item = ComplexPlane;

    fn draw(&self) -> ComplexPlane {
        ComplexPlane {
            axes: self.0.draw(),
        }
    }
}
