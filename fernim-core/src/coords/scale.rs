//! [`Scale`]: how the numbers of an axis are spread along it.

/// Where each number of an axis is.
///
/// An axis is measured in steps of its own, its places: on a linear one, the place of a number is
/// the number, and on a logarithmic one, its logarithm. Whatever is even along the axis, as its
/// ticks or a zoom, is so in places.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Scale {
    #[default]
    Linear,
    /// Logarithmic, with this base.
    Log(f64),
}

impl Scale {
    /// # Panics
    ///
    /// If `base` is not finite or not greater than 1.
    #[track_caller]
    pub(crate) fn log(base: f32) -> Self {
        assert!(
            base.is_finite() && base > 1.0,
            "fernim: the base of a logarithmic axis must be finite and greater than 1, got {base}"
        );
        // the `f64` that was meant by `E`, and by `2.0`
        let e = std::f64::consts::E;
        Self::Log(if base == e as f32 {
            e
        } else {
            super::ticks::exact(base)
        })
    }

    /// Its base, if it is logarithmic.
    #[cfg(feature = "files")]
    pub(crate) fn base(self) -> Option<f32> {
        match self {
            Self::Linear => None,
            Self::Log(base) => Some(base as f32),
        }
    }

    pub(crate) fn is_log(self) -> bool {
        self != Self::Linear
    }

    /// The place of the number `x`. NaN if it has none, as 0 on a logarithmic axis.
    pub(crate) fn place(self, x: f64) -> f64 {
        match self {
            Self::Linear => x,
            _ if x.is_nan() || x <= 0.0 => f64::NAN,
            // these two are exact for the powers
            Self::Log(10.0) => x.log10(),
            Self::Log(2.0) => x.log2(),
            Self::Log(base) => x.ln() / base.ln(),
        }
    }

    /// The number at a place.
    pub(crate) fn number(self, place: f64) -> f64 {
        match self {
            Self::Linear => place,
            Self::Log(base) if place.fract() == 0.0 && place.abs() < 1100.0 => {
                let n = place.abs() as i32;
                // the inverse of a whole number is the nearest to it, and its powers are not
                if place < 0.0 {
                    base.powi(n).recip()
                } else {
                    base.powi(n)
                }
            }
            Self::Log(base) => base.powf(place),
        }
    }

    /// How fast the place changes with the number, at `x`.
    pub(crate) fn slope(self, x: f64) -> f64 {
        match self {
            Self::Linear => 1.0,
            Self::Log(base) => (x * base.ln()).recip(),
        }
    }

    /// The digits after the point to write the number at a place: all of it if they are few, or
    /// three figures. On a linear axis it depends on the step.
    pub(crate) fn decimals(self, place: f64) -> usize {
        let x = self.number(place);
        let short = |d: &usize| {
            let p = 10f64.powi(*d as i32);
            ((x * p).round() / p - x).abs() <= 1e-12 * x
        };
        let first = (-x.log10().floor()).max(0.0) as usize;
        let few = (0..=first + 5).find(short);
        few.unwrap_or((2.0 - x.log10().floor()).max(0.0) as usize)
    }

    /// The places of the numbers between two powers, from the first one: those of 2, 3... 9 with
    /// base 10. None if the base is not a whole number or there would be too many.
    pub(crate) fn between(self) -> Vec<f64> {
        match self {
            Self::Log(base) if base.fract() == 0.0 && base <= 20.0 => {
                (2..base as u32).map(|m| self.place(m.into())).collect()
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: Scale = Scale::Log(std::f64::consts::E);

    #[test]
    fn numbers_and_places() {
        for base in [2.0, std::f64::consts::E, 3.0, 10.0, 16.0] {
            let s = Scale::Log(base);
            for k in -30..=30 {
                let k = f64::from(k);
                assert!((s.place(s.number(k)) - k).abs() < 1e-12, "{base}^{k}");
                let x = s.number(k + 0.3);
                assert!(
                    (s.number(s.place(x)) / x - 1.0).abs() < 1e-12,
                    "{base}^{k}.3"
                );
            }
        }
        assert_eq!(Scale::Log(10.0).number(-3.0), 0.001);
        assert_eq!(Scale::Log(10.0).place(1000.0), 3.0);
        assert_eq!(Scale::Linear.place(-2.5), -2.5);
        assert_eq!(Scale::log(std::f32::consts::E), E);
    }

    #[test]
    fn what_has_no_logarithm_has_no_place() {
        for x in [0.0, -0.0, -1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(Scale::Log(10.0).place(x).is_nan(), "{x}");
        }
    }

    #[test]
    fn the_slope_is_that_of_the_place() {
        for (s, x) in [(Scale::Linear, -3.0), (Scale::Log(10.0), 0.02), (E, 400.0)] {
            let h = 1e-6 * f64::abs(x);
            let slope = (s.place(x + h) - s.place(x - h)) / (2.0 * h);
            assert!((slope / s.slope(x) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn the_decimals_that_a_power_needs() {
        let written = |s: Scale, k: f64| format!("{:.*}", s.decimals(k), s.number(k));
        let ten = Scale::Log(10.0);
        assert_eq!(
            [-3.0, -1.0, 0.0, 4.0].map(|k| written(ten, k)),
            ["0.001", "0.1", "1", "10000"]
        );
        let two = Scale::Log(2.0);
        assert_eq!(
            [-3.0, 0.0, 10.0].map(|k| written(two, k)),
            ["0.125", "1", "1024"]
        );
        assert_eq!(
            [-2.0, 0.0, 1.0, 3.0, 8.0].map(|k| written(E, k)),
            ["0.135", "1", "2.72", "20.1", "2981"]
        );
        assert_eq!(written(Scale::Log(3.0), -2.0), "0.111");
    }

    #[test]
    fn the_numbers_between_two_powers() {
        let nine = Scale::Log(10.0).between();
        assert_eq!(nine.len(), 8);
        assert!((nine[7] - 9f64.log10()).abs() < 1e-15);
        assert!(Scale::Log(2.0).between().is_empty() && E.between().is_empty());
    }
}
