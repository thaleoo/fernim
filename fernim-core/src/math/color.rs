//! RGBA colors, constructors, conversions and gradients.

/// Error returned by [`Color::from_hex`] for malformed hex strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorParseError;

impl std::fmt::Display for ColorParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid hex color: expected #rgb, #rrggbb or #rrggbbaa")
    }
}

impl std::error::Error for ColorParseError {}

/// An RGBA color with `f32` components in `[0.0, 1.0]`.
///
/// ```
/// use fernim_core::math::color::Color;
///
/// assert_eq!(Color::new(0.1, 0.2, 0.3, 0.4).to_array(), [0.1, 0.2, 0.3, 0.4]);
/// ```
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    /// Creates a new color from RGBA components.
    pub fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self(r, g, b, a)
    }

    /// Parses `#rgb`, `#rrggbb` or `#rrggbbaa` (the leading `#` is optional).
    ///
    /// ```
    /// use fernim_core::math::color::Color;
    ///
    /// assert_eq!(Color::from_hex("#ff0000").unwrap(), Color(1.0, 0.0, 0.0, 1.0));
    /// assert_eq!(Color::from_hex("0f0").unwrap(), Color(0.0, 1.0, 0.0, 1.0));
    /// assert!(Color::from_hex("#12345").is_err());
    /// ```
    pub fn from_hex(hex: &str) -> Result<Self, ColorParseError> {
        let digits = hex.strip_prefix('#').unwrap_or(hex);
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(ColorParseError);
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map(|v| v as f32 / 255.0);
        let nibble =
            |i: usize| u8::from_str_radix(&digits[i..i + 1], 16).map(|v| (v * 17) as f32 / 255.0);
        let parsed = match digits.len() {
            3 => (nibble(0), nibble(1), nibble(2), Ok(1.0)),
            6 => (byte(0), byte(2), byte(4), Ok(1.0)),
            8 => (byte(0), byte(2), byte(4), byte(6)),
            _ => return Err(ColorParseError),
        };
        match parsed {
            (Ok(r), Ok(g), Ok(b), Ok(a)) => Ok(Self(r, g, b, a)),
            _ => Err(ColorParseError),
        }
    }

    /// Creates a color from HSV (Hue, Saturation, Value) format.
    ///
    /// # Parameters
    /// - `h` (Hue) should be in degrees `[0, 360]`.
    /// - `s` (Saturation) and `v` (Value) should be in `[0, 1]`.
    ///
    /// # Notes
    /// If `h` is out of bounds, it will be wrapped into `[0, 360)`.
    /// If `s` or `v` are out of bounds, they will be clamped to `[0, 1]`.
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);

        let c = v * s;
        let hp = h / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let m = v - c;

        let (r, g, b) = {
            let i = hp as i32;
            match i % 6 {
                0 => (c, x, 0.0),
                1 => (x, c, 0.0),
                2 => (0.0, c, x),
                3 => (0.0, x, c),
                4 => (x, 0.0, c),
                5 => (c, 0.0, x),
                _ => unreachable!(),
            }
        };

        Self(r + m, g + m, b + m, 1.0)
    }

    /// Converts the `Color` struct to an array `[r, g, b, a]`.
    pub fn to_array(self) -> [f32; 4] {
        [self.0, self.1, self.2, self.3]
    }

    /// Converts to `(hue in degrees, saturation, lightness)`, with the hue from `0` to `360`.
    pub fn to_hsl(self) -> (f32, f32, f32) {
        let r = self.0;
        let g = self.1;
        let b = self.2;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let h = if delta == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };

        let l = (max + min) / 2.0;
        let s = if delta == 0.0 {
            0.0
        } else {
            delta / (1.0 - (2.0 * l - 1.0).abs())
        };

        (h, s, l)
    }

    /// Creates the `Color` from a HSL (Hue, Saturation, Lightness) format.
    ///
    /// # Parameters
    /// - `h` (Hue) represents the color type, measured in degrees `[0, 360]`
    /// - `s` (Saturation) represents the intensity of the color, from `[0, 1]` (gray, saturated)
    /// - `l` (Lightness) defines how light or dark the color appears, ranging from `[0, 1]` (black, white)
    /// # Notes
    /// If `h` is out of bounds, it will be wrapped into `[0, 360)`.
    /// If `s` or `l` are out of bounds, they will be clamped to `[0, 1]`.
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);

        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = l - c / 2.0;

        let (r, g, b) = match (h / 60.0).floor() as i32 % 6 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        Self(r + m, g + m, b + m, 1.0)
    }
}

impl Color {
    /// Creates an opaque color from RGB components (usable in `const` context).
    ///
    /// ```
    /// use fernim_core::math::color::Color;
    ///
    /// const SKY: Color = Color::rgb(0.5, 0.7, 1.0);
    /// assert_eq!(SKY.3, 1.0);
    /// ```
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self(r, g, b, 1.0)
    }

    /// Linear interpolation in RGBA. Exact at `t = 0.0` and `t = 1.0`.
    ///
    /// ```
    /// use fernim_core::math::color::Color;
    /// use fernim_core::math::consts::{BLACK, WHITE};
    ///
    /// let mid = BLACK.lerp(WHITE, 0.5);
    /// assert_eq!(mid, Color(0.5, 0.5, 0.5, 1.0));
    /// ```
    pub fn lerp(self, other: Color, t: f32) -> Color {
        let u = 1.0 - t;
        Color(
            self.0 * u + other.0 * t,
            self.1 * u + other.1 * t,
            self.2 * u + other.2 * t,
            self.3 * u + other.3 * t,
        )
    }
}

/// Returns `length_of_output` colors evenly spread along `reference_colors`.
///
/// The first and last outputs equal the first and last reference colors.
/// With `interp_by_hsl` the blend happens in HSL instead of RGB.
///
/// ```
/// use fernim_core::math::color::{color_gradient, Color};
/// use fernim_core::math::consts::{BLACK, WHITE};
///
/// let g = color_gradient(&[BLACK, WHITE], 3, false);
/// assert_eq!(g, vec![BLACK, Color(0.5, 0.5, 0.5, 1.0), WHITE]);
/// ```
pub fn color_gradient(
    reference_colors: &[Color],
    length_of_output: usize,
    interp_by_hsl: bool,
) -> Vec<Color> {
    if length_of_output == 0 || reference_colors.is_empty() {
        return vec![];
    }
    if reference_colors.len() == 1 {
        return vec![reference_colors[0]; length_of_output];
    }

    let n_ref = reference_colors.len();
    let last_ref = (n_ref - 1) as f32;
    (0..length_of_output)
        .map(|k| {
            // The last point is pinned to the end so it is exact.
            let (i, alpha) = if k + 1 == length_of_output {
                (n_ref - 2, 1.0)
            } else {
                let x = last_ref * k as f32 / (length_of_output - 1).max(1) as f32;
                (x.floor() as usize, x.fract())
            };
            interpolate_color(
                reference_colors[i],
                reference_colors[i + 1],
                alpha,
                interp_by_hsl,
            )
        })
        .collect()
}

fn interpolate_color(c1: Color, c2: Color, alpha: f32, interp_by_hsl: bool) -> Color {
    if interp_by_hsl {
        let (h1, s1, l1) = c1.to_hsl();
        let (h2, s2, l2) = c2.to_hsl();
        let h = h1 + ((h2 - h1 + 180.0).rem_euclid(360.0) - 180.0) * alpha;
        let s = s1 + (s2 - s1) * alpha;
        let l = l1 + (l2 - l1) * alpha;
        Color::from_hsl(h, s, l)
    } else {
        c1.lerp(c2, alpha)
    }
}
