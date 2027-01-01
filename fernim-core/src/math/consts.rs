//! Constants: directions, colors and angle units.
#![allow(clippy::approx_constant)] // palette values are not math constants

use crate::math::color::Color;
use glam::Vec3;
pub use std::f32::consts::{PI, TAU};

// Geometry: Directions | Alignment

/// The origin (X, Y, Z) = (0.0, 0.0, 0.0).
pub const ORIGIN: Vec3 = Vec3::ZERO;
/// One step in the positive X direction.
pub const RIGHT: Vec3 = Vec3::X;
/// One step in the negative X direction.
pub const LEFT: Vec3 = Vec3::NEG_X;
/// One step in the positive Y direction.
pub const UP: Vec3 = Vec3::Y;
/// One step in the negative Y direction.
pub const DOWN: Vec3 = Vec3::NEG_Y;
/// One step in the positive Z direction.
pub const OUT: Vec3 = Vec3::Z;
/// One step in the negative Z direction.
pub const IN: Vec3 = Vec3::NEG_Z;

/// Unit vector along the X axis.
pub const X_AXIS: Vec3 = Vec3::new(1.0, 0.0, 0.0);
/// Unit vector along the Y axis.
pub const Y_AXIS: Vec3 = Vec3::new(0.0, 1.0, 0.0);
/// Unit vector along the Z axis.
pub const Z_AXIS: Vec3 = Vec3::new(0.0, 0.0, 1.0);

// Diagonals
/// One step up plus one step left.
pub const UL: Vec3 = Vec3::new(-1.0, 1.0, 0.0);
/// One step up plus one step right.
pub const UR: Vec3 = Vec3::new(1.0, 1.0, 0.0);
/// One step down plus one step left.
pub const DL: Vec3 = Vec3::new(-1.0, -1.0, 0.0);
/// One step down plus one step right.
pub const DR: Vec3 = Vec3::new(1.0, -1.0, 0.0);

// Colors: five of each, from `_A`, the lightest, to `_E`, the darkest. The one without a letter is
// the third.
/// Opaque white.
pub const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);
/// Opaque black.
pub const BLACK: Color = Color::rgb(0.0, 0.0, 0.0);
/// The background of a scene, unless told otherwise.
pub const BACKGROUND: Color = Color::rgb(0.118, 0.118, 0.118);
/// No color: invisible.
pub const TRANSPARENT: Color = Color(0.0, 0.0, 0.0, 0.0);

/// Blue. From light to dark: `BLUE_A`, `BLUE_B`, `BLUE`, `BLUE_D` and `BLUE_E`.
pub const BLUE: Color = Color::rgb(0.345, 0.553, 0.953);
/// The lightest blue.
pub const BLUE_A: Color = Color::rgb(0.549, 0.773, 0.859);
/// Light blue.
pub const BLUE_B: Color = Color::rgb(0.341, 0.584, 0.820);
/// Dark blue.
pub const BLUE_D: Color = Color::rgb(0.153, 0.278, 0.518);
/// The darkest blue.
pub const BLUE_E: Color = Color::rgb(0.118, 0.208, 0.369);

/// Teal. From light to dark: `TEAL_A`, `TEAL_B`, `TEAL`, `TEAL_D` and `TEAL_E`.
pub const TEAL: Color = Color::rgb(0.173, 0.714, 0.671);
/// The lightest teal.
pub const TEAL_A: Color = Color::rgb(0.678, 0.918, 0.875);
/// Light teal.
pub const TEAL_B: Color = Color::rgb(0.424, 0.820, 0.773);
/// Dark teal.
pub const TEAL_D: Color = Color::rgb(0.102, 0.447, 0.420);
/// The darkest teal.
pub const TEAL_E: Color = Color::rgb(0.067, 0.294, 0.278);

/// Green. From light to dark: `GREEN_A`, `GREEN_B`, `GREEN`, `GREEN_D` and `GREEN_E`.
pub const GREEN: Color = Color::rgb(0.267, 0.831, 0.267);
/// The lightest green.
pub const GREEN_A: Color = Color::rgb(0.659, 0.886, 0.753);
/// Light green.
pub const GREEN_B: Color = Color::rgb(0.404, 0.761, 0.557);
/// Dark green.
pub const GREEN_D: Color = Color::rgb(0.141, 0.451, 0.318);
/// The darkest green.
pub const GREEN_E: Color = Color::rgb(0.098, 0.306, 0.220);

/// Yellow. From light to dark: `YELLOW_A`, `YELLOW_B`, `YELLOW`, `YELLOW_D` and `YELLOW_E`.
pub const YELLOW: Color = Color::rgb(1.0, 0.894, 0.259);
/// The lightest yellow.
pub const YELLOW_A: Color = Color::rgb(1.0, 0.965, 0.714);
/// Light yellow.
pub const YELLOW_B: Color = Color::rgb(1.0, 0.933, 0.486);
/// Dark yellow.
pub const YELLOW_D: Color = Color::rgb(0.780, 0.671, 0.118);
/// The darkest yellow.
pub const YELLOW_E: Color = Color::rgb(0.541, 0.459, 0.078);

/// Orange. From light to dark: `ORANGE_A`, `ORANGE_B`, `ORANGE`, `ORANGE_D` and `ORANGE_E`.
pub const ORANGE: Color = Color::rgb(1.0, 0.596, 0.0);
/// The lightest orange.
pub const ORANGE_A: Color = Color::rgb(0.988, 0.788, 0.588);
/// Light orange.
pub const ORANGE_B: Color = Color::rgb(0.996, 0.694, 0.302);
/// Dark orange.
pub const ORANGE_D: Color = Color::rgb(0.722, 0.400, 0.024);
/// The darkest orange.
pub const ORANGE_E: Color = Color::rgb(0.478, 0.263, 0.016);

/// Red. From light to dark: `RED_A`, `RED_B`, `RED`, `RED_D` and `RED_E`.
pub const RED: Color = Color::rgb(0.941, 0.267, 0.267);
/// The lightest red.
pub const RED_A: Color = Color::rgb(0.969, 0.624, 0.627);
/// Light red.
pub const RED_B: Color = Color::rgb(0.945, 0.404, 0.396);
/// Dark red.
pub const RED_D: Color = Color::rgb(0.580, 0.149, 0.153);
/// The darkest red.
pub const RED_E: Color = Color::rgb(0.396, 0.110, 0.114);

/// Maroon. From light to dark: `MAROON_A`, `MAROON_B`, `MAROON`, `MAROON_D` and `MAROON_E`.
pub const MAROON: Color = Color::rgb(0.647, 0.275, 0.325);
/// The lightest maroon.
pub const MAROON_A: Color = Color::rgb(0.804, 0.471, 0.502);
/// Light maroon.
pub const MAROON_B: Color = Color::rgb(0.725, 0.373, 0.416);
/// Dark maroon.
pub const MAROON_D: Color = Color::rgb(0.463, 0.176, 0.224);
/// The darkest maroon.
pub const MAROON_E: Color = Color::rgb(0.310, 0.114, 0.149);

/// Pink. From light to dark: `PINK_A`, `PINK_B`, `PINK`, `PINK_D` and `PINK_E`.
pub const PINK: Color = Color::rgb(0.910, 0.459, 0.631);
/// The lightest pink.
pub const PINK_A: Color = Color::rgb(0.976, 0.773, 0.851);
/// Light pink.
pub const PINK_B: Color = Color::rgb(0.945, 0.616, 0.745);
/// Dark pink.
pub const PINK_D: Color = Color::rgb(0.627, 0.235, 0.392);
/// The darkest pink.
pub const PINK_E: Color = Color::rgb(0.424, 0.157, 0.263);

/// Purple. From light to dark: `PURPLE_A`, `PURPLE_B`, `PURPLE`, `PURPLE_D` and `PURPLE_E`.
pub const PURPLE: Color = Color::rgb(0.580, 0.404, 0.741);
/// The lightest purple.
pub const PURPLE_A: Color = Color::rgb(0.749, 0.580, 0.820);
/// Light purple.
pub const PURPLE_B: Color = Color::rgb(0.663, 0.490, 0.780);
/// Dark purple.
pub const PURPLE_D: Color = Color::rgb(0.380, 0.173, 0.439);
/// The darkest purple.
pub const PURPLE_E: Color = Color::rgb(0.255, 0.114, 0.302);

/// Gray. From light to dark: `GRAY_A`, `GRAY_B`, `GRAY`, `GRAY_D` and `GRAY_E`.
pub const GRAY: Color = Color::rgb(0.525, 0.525, 0.525);
/// The lightest gray.
pub const GRAY_A: Color = Color::rgb(0.850, 0.850, 0.850);
/// Light gray.
pub const GRAY_B: Color = Color::rgb(0.700, 0.700, 0.700);
/// Dark gray.
pub const GRAY_D: Color = Color::rgb(0.330, 0.330, 0.330);
/// The darkest gray.
pub const GRAY_E: Color = Color::rgb(0.210, 0.210, 0.210);

// Degrees
/// One degree in radians; multiply to convert degrees to radians.
pub const DEGREES: f32 = TAU / 360.0;
