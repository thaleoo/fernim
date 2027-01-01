//! [`equilibria`]: where a field of the plane is zero.

use fernim_core::coords::Interval;

/// What is around an [`Equilibrium`], from how the field changes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// All goes into it without turning around.
    Sink,
    /// All goes out of it without turning around.
    Source,
    /// It comes along one line and goes away along another.
    Saddle,
    /// All goes into it in a spiral.
    SpiralSink,
    /// All goes out of it in a spiral.
    SpiralSource,
    /// All turns around it, as far as the first derivatives tell.
    Center,
    /// The first derivatives do not tell.
    Unknown,
}

impl Kind {
    /// Whether what is near stays near and ends up there.
    pub fn attracts(self) -> bool {
        matches!(self, Self::Sink | Self::SpiralSink)
    }
}

/// A place where a field is zero, so that what is there stays there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Equilibrium {
    /// Its coordinates.
    pub at: (f32, f32),
    /// What is around.
    pub kind: Kind,
}

/// The places where `f` is zero in a rectangle of the plane, from left to right and from below.
///
/// ```
/// use fernim_dynamics::{Kind, equilibria};
///
/// // a pendulum with friction, with its angle and its speed
/// let found = equilibria(|x, v| (v, -x.sin() - 0.3 * v), -4.0..=4.0, -2.0..=2.0);
/// let kinds: Vec<_> = found.iter().map(|e| e.kind).collect();
/// // at the bottom it stops, and at the top it falls
/// assert_eq!(kinds, [Kind::Saddle, Kind::SpiralSink, Kind::Saddle]);
/// ```
///
/// `f` is the same as in `axes.vector_field(f)`. It is looked for from 40 × 40 places, so two that
/// are closer than that may be taken for one, and one may be missed if the field is very uneven. If
/// the field is zero along a line, it gives some points of it.
pub fn equilibria(
    f: impl Fn(f32, f32) -> (f32, f32),
    x: impl Into<Interval>,
    y: impl Into<Interval>,
) -> Vec<Equilibrium> {
    const SIDE: usize = 40;
    let ordered = |i: Interval| (i.0.min(i.1), i.0.max(i.1));
    let (x, y) = (ordered(x.into()), ordered(y.into()));
    let size = ((x.1 - x.0).max(y.1 - y.0)).max(1e-6);
    let mut found: Vec<(f32, f32)> = Vec::new();
    for i in 0..=SIDE {
        for j in 0..=SIDE {
            let part = |(a, b): (f32, f32), k: usize| a + (b - a) * k as f32 / SIDE as f32;
            let Some(p) = zero(&f, (part(x, i), part(y, j)), size) else {
                continue;
            };
            let edge = size * 1e-4;
            let is_in = |p: f32, (a, b): (f32, f32)| (a - edge..=b + edge).contains(&p);
            let is_new = |q: &(f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) > size * 2e-3;
            if is_in(p.0, x) && is_in(p.1, y) && found.iter().all(is_new) {
                found.push(p);
            }
        }
    }
    // those on the same vertical are not told apart by how they were rounded
    let column = |x: f32| (x / (size * 1e-3)).round();
    found.sort_by(|p, q| {
        let columns = column(p.0).total_cmp(&column(q.0));
        columns.then(p.1.total_cmp(&q.1))
    });
    let with_kind = |at| Equilibrium {
        at,
        kind: kind(derivatives(&f, at, size)),
    };
    found.into_iter().map(with_kind).collect()
}

/// `[[df/dx, df/dy], [dg/dx, dg/dy]]` at `p`.
fn derivatives(f: &impl Fn(f32, f32) -> (f32, f32), p: (f32, f32), size: f32) -> [[f64; 2]; 2] {
    let h = (size * 1e-3).max(p.0.abs().max(p.1.abs()) * 1e-3);
    let ((a, b), (c, d)) = (f(p.0 + h, p.1), f(p.0 - h, p.1));
    let ((e, g), (i, j)) = (f(p.0, p.1 + h), f(p.0, p.1 - h));
    let part = |x: f32, y: f32| f64::from(x - y) / f64::from(2.0 * h);
    [[part(a, c), part(e, i)], [part(b, d), part(g, j)]]
}

/// The zero of `f` that the method of Newton finds from `p`.
fn zero(f: &impl Fn(f32, f32) -> (f32, f32), p: (f32, f32), size: f32) -> Option<(f32, f32)> {
    let mut p = p;
    for _ in 0..30 {
        let (u, v) = f(p.0, p.1);
        if u == 0.0 && v == 0.0 {
            return Some(p);
        }
        let [[a, b], [c, d]] = derivatives(f, p, size);
        let det = a * d - b * c;
        let (u, v) = (f64::from(u), f64::from(v));
        let step = ((b * v - d * u) / det, (c * u - a * v) / det);
        let length = step.0.hypot(step.1);
        if !length.is_finite() || length > f64::from(size) * 2.0 {
            return None;
        }
        p = (p.0 + step.0 as f32, p.1 + step.1 as f32);
        if length < f64::from(size) * 1e-6 {
            return Some(p);
        }
    }
    None
}

fn kind([[a, b], [c, d]]: [[f64; 2]; 2]) -> Kind {
    let (trace, det) = (a + d, a * d - b * c);
    let size = a.abs().max(b.abs()).max(c.abs()).max(d.abs());
    // how far from 0 the differences can tell
    let least = size * 1e-3;
    if det.is_nan() || det.abs() <= least * size {
        Kind::Unknown
    } else if det < 0.0 {
        Kind::Saddle
    } else if trace * trace - 4.0 * det >= 0.0 {
        if trace < 0.0 {
            Kind::Sink
        } else {
            Kind::Source
        }
    } else if trace.abs() <= least {
        Kind::Center
    } else if trace < 0.0 {
        Kind::SpiralSink
    } else {
        Kind::SpiralSource
    }
}
