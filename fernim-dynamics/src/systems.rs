//! Known differential equations, for [`Orbit`](struct@crate::Orbit).
//!
//! ```
//! use fernim_dynamics::{Orbit, systems};
//!
//! let chaos = Orbit(systems::lorenz, [1.0, 1.0, 1.0], 30.0);
//! let cycle = Orbit(systems::van_der_pol(2.0), [0.1, 0.0], 30.0);
//! # let _ = (chaos, cycle);
//! ```

/// The equations of Lorenz with his numbers: σ = 10, ρ = 28 and β = 8/3.
pub fn lorenz(t: f64, x: [f64; 3]) -> [f64; 3] {
    lorenz_with(10.0, 28.0, 8.0 / 3.0)(t, x)
}

/// The equations of Lorenz: `x' = σ(y - x)`, `y' = x(ρ - z) - y`, `z' = xy - βz`.
pub fn lorenz_with(
    sigma: f64,
    rho: f64,
    beta: f64,
) -> impl Fn(f64, [f64; 3]) -> [f64; 3] + Copy + Send + Sync + 'static {
    move |_, [x, y, z]| [sigma * (y - x), x * (rho - z) - y, x * y - beta * z]
}

/// The equations of Rössler: `x' = -y - z`, `y' = x + ay`, `z' = b + z(x - c)`. With 0.2, 0.2 and
/// 5.7 they are chaotic.
pub fn rossler(
    a: f64,
    b: f64,
    c: f64,
) -> impl Fn(f64, [f64; 3]) -> [f64; 3] + Copy + Send + Sync + 'static {
    move |_, [x, y, z]| [-y - z, x + a * y, b + z * (x - c)]
}

/// The oscillator of van der Pol, `x'' = μ(1 - x²)x' - x`, with the coordinates `[x, x']`. From
/// anywhere it ends up in the same cycle.
pub fn van_der_pol(mu: f64) -> impl Fn(f64, [f64; 2]) -> [f64; 2] + Copy + Send + Sync + 'static {
    move |_, [x, v]| [v, mu * (1.0 - x * x) * v - x]
}

/// Prey and predators, `[x, y]`, of Lotka and Volterra: `x' = ax - bxy`, `y' = cxy - dy`.
pub fn lotka_volterra(
    a: f64,
    b: f64,
    c: f64,
    d: f64,
) -> impl Fn(f64, [f64; 2]) -> [f64; 2] + Copy + Send + Sync + 'static {
    move |_, [x, y]| [a * x - b * x * y, c * x * y - d * y]
}

/// An epidemic, `[healthy, ill, recovered]` as parts of all: `contagion` is how many each one that
/// is ill infects in a unit of time at the start, and `recovery` which part of them recovers.
pub fn epidemic(
    contagion: f64,
    recovery: f64,
) -> impl Fn(f64, [f64; 3]) -> [f64; 3] + Copy + Send + Sync + 'static {
    move |_, [healthy, ill, _]| {
        let (falls, heals) = (contagion * healthy * ill, recovery * ill);
        [-falls, falls - heals, heals]
    }
}

/// A weight on a spring, `x'' = -stiffness x - damping x'` for each unit of mass, with the
/// coordinates `[x, x']`.
pub fn spring(
    stiffness: f64,
    damping: f64,
) -> impl Fn(f64, [f64; 2]) -> [f64; 2] + Copy + Send + Sync + 'static {
    move |_, [x, v]| [v, -stiffness * x - damping * v]
}

/// Three bodies of mass 1 that attract each other in the plane, with G = 1: the places
/// `[x1, y1, x2, y2, x3, y3]` and then their speeds, in the same order.
///
/// [`FIGURE_EIGHT`] is where they start for all of them to go along the same eight.
pub fn three_bodies(_: f64, s: [f64; 12]) -> [f64; 12] {
    let mut out = [0.0; 12];
    out[..6].copy_from_slice(&s[6..]);
    for i in 0..3 {
        for j in (0..3).filter(|&j| j != i) {
            let (dx, dy) = (s[2 * j] - s[2 * i], s[2 * j + 1] - s[2 * i + 1]);
            let cube = (dx * dx + dy * dy).powf(1.5);
            out[6 + 2 * i] += dx / cube;
            out[7 + 2 * i] += dy / cube;
        }
    }
    out
}

/// The start of the orbit of [`three_bodies`] that Moore found, and Chenciner and Montgomery proved:
/// each one goes along the same eight, in 6.3259 units of time.
pub const FIGURE_EIGHT: [f64; 12] = [
    0.97000436,
    -0.24308753,
    -0.97000436,
    0.24308753,
    0.0,
    0.0,
    0.466203685,
    0.43236573,
    0.466203685,
    0.43236573,
    -0.93240737,
    -0.86473146,
];
