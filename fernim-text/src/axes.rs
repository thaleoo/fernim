//! Numbers and labels for [`Axes`], [`Axes3D`], [`NumberLine`], [`PolarPlane`] and
//! [`ComplexPlane`].

use crate::decimal::DecimalNumber;
use crate::item::Tex;
use fernim_core::coords::{Axes, Axes3D, ComplexPlane, NumberLine, PolarPlane};
use fernim_core::item::{VItem, Visual};
use glam::Vec3;
use std::collections::HashMap;
use std::sync::Mutex;

/// Font size of the numbers, in points.
const NUMBER_SIZE: f32 = 24.0;
/// Font size of the labels, in points.
const LABEL_SIZE: f32 = 36.0;

/// The name of [`number`] in a file.
pub(crate) const NUMBERS: &str = "DecimalNumber";

/// The name of [`imaginary`] in a file.
pub(crate) const IMAGINARY: &str = "ImaginaryNumber";
/// The name of [`angle`] in a file.
pub(crate) const ANGLES: &str = "Angle";

#[track_caller]
fn check_size(pt: f32) {
    assert!(
        pt.is_finite() && pt > 0.0,
        "fernim: the size of the numbers must be positive and finite, got {pt}"
    );
}

/// The function for `numbers_with`. It runs for every number in every frame
/// of a range change, and a [`DecimalNumber`] does not run Typst.
#[track_caller]
pub(crate) fn number(pt: f32) -> impl Fn(f64, usize) -> VItem + Send + Sync + 'static {
    check_size(pt);
    move |value, decimals| {
        let n = DecimalNumber::new(value).decimals(decimals);
        n.font_size(pt).root().clone()
    }
}

/// As [`number`], for those of an imaginary axis: `i`, `2i`, `−0.5i`.
#[track_caller]
pub(crate) fn imaginary(pt: f32) -> impl Fn(f64, usize) -> VItem + Send + Sync + 'static {
    let real = number(pt);
    // One for each number of decimals, which has its `i` already: that takes Typst.
    let known: Mutex<HashMap<usize, DecimalNumber>> = Mutex::default();
    move |value, decimals| {
        if value == 0.0 {
            return real(value, decimals);
        }
        // each is whole at every moment, so a poisoned lock is usable
        let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
        let n = known.entry(decimals).or_insert_with(|| {
            let n = DecimalNumber::new(1.0).decimals(decimals).unit("$i$");
            n.font_size(pt)
        });
        let mut n = n.clone();
        n.set_value(value);
        let mut v = n.root().clone();
        if decimals == 0 && value.abs() == 1.0 {
            // `i` and not `1i`
            let one = v.children.remove(v.children.len() - 2);
            let i = v.children.last_mut().expect("the unit");
            i.shift((one.left() - i.left()) * Vec3::X);
        }
        v
    }
}

/// The function for the angles of a [`PolarPlane`]: that of the ray `k` of `n`, in multiples
/// of π.
#[track_caller]
pub(crate) fn angle(pt: f32) -> impl Fn(f64, usize) -> VItem + Send + Sync + 'static {
    check_size(pt);
    move |k, n| {
        let tex = Tex::new(angle_source(k as usize, n)).font_size(pt);
        tex.try_build().expect("a fraction of pi").into()
    }
}

/// `k / n` of a turn as a fraction of π in lowest terms.
fn angle_source(k: usize, n: usize) -> String {
    let divisor = |mut a: usize, mut b: usize| {
        while b > 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let by = divisor(2 * k, n);
    let above = match 2 * k / by {
        0 => return "0".into(),
        1 => "pi".into(),
        m => format!("{m} pi"),
    };
    match n / by {
        1 => above,
        below => format!("({above})/{below}"),
    }
}

#[track_caller]
fn label(src: &str) -> VItem {
    match Tex::new(src).font_size(LABEL_SIZE).try_build() {
        Ok(tex) => tex.into(),
        Err(e) => panic!("fernim: cannot typeset the label {src:?}: {e}"),
    }
}

/// Numbers and labels for [`Axes`](struct@Axes).
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::AxesTextExt;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().y_range(0.0..=9.0, 3.0).numbers().labels("x", "f(x)"));
/// sc.play(axes.part(&[1, 2]).anim().color(YELLOW)); // the numbers of x
/// sc.play(axes.part(&[2, 4]).anim().color(BLUE)); // f(x)
/// sc.play(axes.anim().x_range(0.0..=1.0, 0.25)); // 0.25, 0.50...
/// ```
pub trait AxesTextExt: Sized {
    /// Writes a number at each tick, at 24 pt: below the x axis and to the
    /// left of the y axis, with the decimals that the step needs. The 0 is
    /// left out if the axes cross there.
    ///
    /// The numbers are those of a [`DecimalNumber`], with commas every three
    /// digits. For another format use
    /// [`numbers_with`](Axes::numbers_with):
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::DecimalNumber;
    ///
    /// // years, without commas
    /// let axes = Axes().x_range(1990.0..=2020.0, 10.0).numbers_with(|v, decimals| {
    ///     let n = DecimalNumber(v).decimals(decimals).font_size(24.0);
    ///     n.group_with_commas(false).into()
    /// });
    /// assert_eq!(axes.root().children[1].children[2].children[0].children.len(), 4);
    /// ```
    ///
    /// If both axes are [logarithmic](Axes::x_log), `numbers_with` can write the powers:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::Tex;
    ///
    /// // 10^0, 10^3, 10^6 and 10^9
    /// let axes = Axes().x_log().y_log().x_range(1.0..=1e9, 3.0).numbers_with(|v, _| {
    ///     Tex(format!("10^({})", v.log10().round())).font_size(24.0).into()
    /// });
    /// assert_eq!(axes.root().children[1].children[2].children.len(), 4);
    /// ```
    ///
    /// At the default size of the axes, if the y axis is at the left side its
    /// numbers fit in the frame up to about 0.85 wide: `10,000` does and
    /// `−1,000` does not. Narrower axes leave more room.
    ///
    /// To show axes with numbers, [`Write`](struct@fernim_core::anim::Write) looks
    /// better than [`Create`](struct@fernim_core::anim::Create), which fills the
    /// digits while they are half drawn.
    fn numbers(self) -> Self;

    /// Like [`numbers`](Self::numbers), with this font size in points.
    ///
    /// # Panics
    ///
    /// If `pt` is not positive and finite.
    fn numbers_sized(self, pt: f32) -> Self;

    /// Writes `src` to the right of the x axis, as a [`Tex`] at 36 pt. For anything else there is
    /// `x_label_with`, which takes an item.
    ///
    /// # Panics
    ///
    /// If `src` does not compile, with Typst's message and the source.
    fn x_label(self, src: &str) -> Self;

    /// Writes `src` above the y axis, as a [`Tex`] at 36 pt. For anything else there is
    /// `y_label_with`, which takes an item.
    ///
    /// # Panics
    ///
    /// If `src` does not compile, with Typst's message and the source.
    fn y_label(self, src: &str) -> Self;

    /// Writes `x` to the right of the x axis and `y` above the y axis, as
    /// [`Tex`] at 36 pt. An empty one draws nothing. For another size, or for
    /// [`Text`](struct@crate::Text), use [`x_label_with`](Axes::x_label_with) and
    /// [`y_label_with`](Axes::y_label_with), which say how much room there is.
    ///
    /// # Panics
    ///
    /// If a source does not compile, with Typst's message and the source.
    fn labels(self, x: &str, y: &str) -> Self;
}

impl AxesTextExt for Axes {
    fn numbers(self) -> Self {
        self.numbers_sized(NUMBER_SIZE)
    }

    #[track_caller]
    fn numbers_sized(self, pt: f32) -> Self {
        self.numbers_styled(NUMBERS, pt, number(pt))
    }

    #[track_caller]
    fn x_label(self, src: &str) -> Self {
        self.x_label_with(label(src))
    }

    #[track_caller]
    fn y_label(self, src: &str) -> Self {
        self.y_label_with(label(src))
    }

    #[track_caller]
    fn labels(self, x: &str, y: &str) -> Self {
        self.x_label(x).y_label(y)
    }
}

/// Numbers and labels for [`Axes3D`](struct@Axes3D). All of them face the camera.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::Axes3DTextExt;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes3D().numbers().labels("x", "y", "f(x, y)"));
/// sc.play(axes.part(&[2, 2]).anim().color(YELLOW)); // the numbers of z
/// ```
pub trait Axes3DTextExt: Sized {
    /// Writes a number at each tick, at 24 pt, as [`AxesTextExt::numbers`] does: as they are
    /// seen, below the x and y axes and to the left of the z axis.
    fn numbers(self) -> Self;

    /// Like [`numbers`](Self::numbers), with this font size in points.
    ///
    /// # Panics
    ///
    /// If `pt` is not positive and finite.
    fn numbers_sized(self, pt: f32) -> Self;

    /// Writes `src` past the end of the x axis, as a [`Tex`] at 36 pt. For anything else there is
    /// `x_label_with`, which takes an item.
    ///
    /// # Panics
    ///
    /// If `src` does not compile, with Typst's message and the source.
    fn x_label(self, src: &str) -> Self;

    /// Writes `src` past the end of the y axis, as a [`Tex`] at 36 pt. For anything else there is
    /// `y_label_with`, which takes an item.
    ///
    /// # Panics
    ///
    /// If `src` does not compile, with Typst's message and the source.
    fn y_label(self, src: &str) -> Self;

    /// Writes `src` past the end of the z axis, as a [`Tex`] at 36 pt. For anything else there is
    /// `z_label_with`, which takes an item.
    ///
    /// # Panics
    ///
    /// If `src` does not compile, with Typst's message and the source.
    fn z_label(self, src: &str) -> Self;

    /// Writes `x`, `y` and `z` past the ends of their axes, as [`Tex`] at 36 pt. An empty one
    /// draws nothing. For anything else there is [`x_label_with`](Axes3D::x_label_with) and the like.
    ///
    /// # Panics
    ///
    /// If a source does not compile, with Typst's message and the source.
    fn labels(self, x: &str, y: &str, z: &str) -> Self;
}

impl Axes3DTextExt for Axes3D {
    fn numbers(self) -> Self {
        self.numbers_sized(NUMBER_SIZE)
    }

    #[track_caller]
    fn numbers_sized(self, pt: f32) -> Self {
        self.numbers_styled(NUMBERS, pt, number(pt))
    }

    #[track_caller]
    fn x_label(self, src: &str) -> Self {
        self.x_label_with(label(src))
    }

    #[track_caller]
    fn y_label(self, src: &str) -> Self {
        self.y_label_with(label(src))
    }

    #[track_caller]
    fn z_label(self, src: &str) -> Self {
        self.z_label_with(label(src))
    }

    #[track_caller]
    fn labels(self, x: &str, y: &str, z: &str) -> Self {
        self.x_label(x).y_label(y).z_label(z)
    }
}

/// Numbers and a label for [`NumberLine`](struct@NumberLine).
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::NumberLineTextExt;
///
/// let line = NumberLine().range(0.0..=1.0, 0.25).numbers().label("t");
/// assert_eq!(line.root().children[2].children.len(), 5);
/// ```
pub trait NumberLineTextExt: Sized {
    /// Writes a number below each tick, at 24 pt, as
    /// [`AxesTextExt::numbers`] does.
    fn numbers(self) -> Self;

    /// Like [`numbers`](Self::numbers), with this font size in points.
    ///
    /// # Panics
    ///
    /// If `pt` is not positive and finite.
    fn numbers_sized(self, pt: f32) -> Self;

    /// Writes `src` past the end of the line, as a [`Tex`] at 36 pt. For
    /// anything else use [`label_with`](NumberLine::label_with).
    ///
    /// # Panics
    ///
    /// If `src` does not compile, with Typst's message and the source.
    fn label(self, src: &str) -> Self;
}

impl NumberLineTextExt for NumberLine {
    fn numbers(self) -> Self {
        self.numbers_sized(NUMBER_SIZE)
    }

    #[track_caller]
    fn numbers_sized(self, pt: f32) -> Self {
        self.numbers_styled(NUMBERS, pt, number(pt))
    }

    #[track_caller]
    fn label(self, src: &str) -> Self {
        self.label_with(label(src))
    }
}

/// Numbers and labels for [`ComplexPlane`](struct@ComplexPlane).
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::ComplexPlaneTextExt;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let plane = sc.add(ComplexPlane().numbers());
/// sc.play(plane.part(&[2, 2]).anim().color(YELLOW)); // i, 2i, 3i...
/// ```
pub trait ComplexPlaneTextExt: Sized {
    /// Writes a number at each line of the grid, at 24 pt: `1`, `2`... below the real axis and
    /// `i`, `2i`... to the left of the imaginary one. The 0 is left out if the axes cross there.
    ///
    /// For another format use [`numbers_with`](ComplexPlane::numbers_with).
    fn numbers(self) -> Self;

    /// Like [`numbers`](Self::numbers), with this font size in points.
    ///
    /// # Panics
    ///
    /// If `pt` is not positive and finite.
    fn numbers_sized(self, pt: f32) -> Self;

    /// Writes `re` to the right of the real axis and `im` above the imaginary one, as [`Tex`] at
    /// 36 pt: `ComplexPlane().labels("Re", "Im")`. An empty one draws nothing. For anything else
    /// there are [`x_label_with`](ComplexPlane::x_label_with) and
    /// [`y_label_with`](ComplexPlane::y_label_with).
    ///
    /// # Panics
    ///
    /// If a source does not compile, with Typst's message and the source.
    fn labels(self, re: &str, im: &str) -> Self;
}

impl ComplexPlaneTextExt for ComplexPlane {
    fn numbers(self) -> Self {
        self.numbers_sized(NUMBER_SIZE)
    }

    #[track_caller]
    fn numbers_sized(self, pt: f32) -> Self {
        self.numbers_styled(pt, (NUMBERS, number(pt)), (IMAGINARY, imaginary(pt)))
    }

    #[track_caller]
    fn labels(self, re: &str, im: &str) -> Self {
        self.x_label_with(label(re)).y_label_with(label(im))
    }
}

/// Numbers for [`PolarPlane`](struct@PolarPlane).
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::PolarPlaneTextExt;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let plane = sc.add(PolarPlane().numbers());
/// sc.play(plane.angles().anim().color(YELLOW)); // 0, π/6, π/3...
/// ```
pub trait PolarPlaneTextExt: Sized {
    /// Writes the [`radii`](Self::radii) and the [`angles`](Self::angles), at 24 pt.
    fn numbers(self) -> Self;

    /// Like [`numbers`](Self::numbers), with this font size in points.
    ///
    /// # Panics
    ///
    /// If `pt` is not positive and finite.
    fn numbers_sized(self, pt: f32) -> Self;

    /// Writes the `r` of each circle below the axis, at 24 pt. For another format use
    /// [`radii_with`](PolarPlane::radii_with).
    fn radii(self) -> Self;

    /// Writes the angle of each ray around the plane, at 24 pt, in multiples of π. For another
    /// format use [`angles_with`](PolarPlane::angles_with):
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::Tex;
    ///
    /// let degrees = |k, n| Tex(format!("{} degree", 360 * k / n)).font_size(24.0).into();
    /// let plane = PolarPlane().rays(8).angles_with(degrees); // 0°, 45°, 90°...
    /// assert_eq!(plane.root().children[2].children.len(), 8);
    /// ```
    fn angles(self) -> Self;
}

impl PolarPlaneTextExt for PolarPlane {
    fn numbers(self) -> Self {
        self.numbers_sized(NUMBER_SIZE)
    }

    #[track_caller]
    fn numbers_sized(self, pt: f32) -> Self {
        let plane = self.radii_styled(NUMBERS, pt, number(pt));
        plane.angles_styled(ANGLES, pt, angle(pt))
    }

    fn radii(self) -> Self {
        self.radii_styled(NUMBERS, NUMBER_SIZE, number(NUMBER_SIZE))
    }

    fn angles(self) -> Self {
        self.angles_styled(ANGLES, NUMBER_SIZE, angle(NUMBER_SIZE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_in_lowest_terms() {
        let all = |n| (0..n).map(|k| angle_source(k, n)).collect::<Vec<_>>();
        assert_eq!(all(4), ["0", "(pi)/2", "pi", "(3 pi)/2"]);
        assert_eq!(all(3), ["0", "(2 pi)/3", "(4 pi)/3"]);
        assert_eq!(
            all(12)[1..6],
            ["(pi)/6", "(pi)/3", "(pi)/2", "(2 pi)/3", "(5 pi)/6"]
        );
        assert_eq!(all(1), ["0"]);
    }

    #[test]
    fn imaginary_numbers() {
        let pieces = |value, decimals| imaginary(24.0)(value, decimals).children.len();
        assert_eq!([1.0, -1.0, 2.0, -12.0].map(|v| pieces(v, 0)), [1, 2, 2, 4]);
        assert_eq!(pieces(0.0, 0), 1); // 0 and not 0i
        assert_eq!(pieces(1.0, 1), 4); // 1.0i, next to 0.5i
        let i = imaginary(24.0)(-1.0, 0);
        assert!(i.width() < imaginary(24.0)(-2.0, 0).width());
    }
}
