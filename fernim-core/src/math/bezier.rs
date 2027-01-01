//! Bézier curves: the cubic ones of what is drawn, evaluated, divided and made from lines and arcs.

use glam::Vec3;

/// Computes the binomial coefficient "n choose k".
/// It is 0 if `k > n`.
fn choose(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    if k == 0 || k == n {
        return 1;
    }
    let mut result: u64 = 1;
    for i in 0..k {
        result = result * (n - i) as u64 / (i + 1) as u64;
    }
    result as usize
}

/// Evals the Bézier's curve with arbitrary degree in t ∈ [0, 1].
///
/// Uses optimized paths for degrees 1 and 3 (cubic), and the general
/// Bernstein formula for any other degree.
///
/// # Panics
/// Panics if `points` is empty.
pub(crate) fn bezier(points: &[Vec3], t: f32) -> Vec3 {
    match points.len() {
        0 => panic!("bezier: points cannot be empty"),
        1 => points[0],
        2 => points[0].lerp(points[1], t),
        4 => {
            let mt = 1.0 - t;
            let mt2 = mt * mt;
            let mt3 = mt2 * mt;
            let t2 = t * t;
            let t3 = t2 * t;
            points[0] * mt3
                + points[1] * (3.0 * mt2 * t)
                + points[2] * (3.0 * mt * t2)
                + points[3] * t3
        }
        // arbitrary degree - Bernstein formula
        n => {
            let deg = n - 1;
            (0..n)
                .map(|k| {
                    let b =
                        choose(deg, k) as f32 * (1.0 - t).powi((deg - k) as i32) * t.powi(k as i32);
                    points[k] * b
                })
                .sum()
        }
    }
}

/// Splits a cubic Bézier curve at parameter `t` into two cubic Bézier curves.
///
/// Uses De Casteljau's algorithm. The two returned curves together trace
/// exactly the same path as the original.
pub(crate) fn subdivide_bezier(points: &[Vec3; 4], t: f32) -> ([Vec3; 4], [Vec3; 4]) {
    let [p0, p1, p2, p3] = *points;
    let mt = 1.0 - t;

    let q0 = p0;
    let q1 = p0 * mt + p1 * t;
    let q2 = p0 * mt * mt + p1 * 2.0 * mt * t + p2 * t * t;
    let q3 = bezier(points, t);

    let r0 = q3;
    let r1 = p1 * mt * mt + p2 * 2.0 * mt * t + p3 * t * t;
    let r2 = p2 * mt + p3 * t;
    let r3 = p3;

    ([q0, q1, q2, q3], [r0, r1, r2, r3])
}

/// Subdivides a cubic Bézier curve into `n_divisions` equal parametric parts.
///
/// Returns a flat `Vec` of `n_divisions * 4` points representing the subcurves.
/// If `n_divisions == 1`, returns the original points unchanged.
pub(crate) fn subdivide_bezier_n(points: &[Vec3; 4], n_divisions: usize) -> Vec<Vec3> {
    if n_divisions == 1 {
        return points.to_vec();
    }

    let mut result = Vec::with_capacity(n_divisions * 4);
    // Cut progressively: each iteration cuts the remaining curve at
    // t = 1/remaining to get a piece of equal parametric length
    let mut remaining = *points;

    for i in 0..n_divisions {
        let parts_left = (n_divisions - i) as f32;
        let t = 1.0 / parts_left;

        let arr = remaining;
        let (left, right) = subdivide_bezier(&arr, t);

        result.extend_from_slice(&left);
        remaining = right;
    }

    result
}

/// Remaps a sequence of cubic Bézier curves from `current_n` to `new_n` curves.
///
/// Redistributes the original curves by subdividing some of them, so the result
/// has exactly `new_n * 4` points. Useful for morphing animations where the source
/// and target shapes must have the same number of curves.
///
/// Requires `new_n >= current_n`.
///
/// # Panics
/// Panics if `curves.len() != current_n * 4`.
pub(crate) fn bezier_remap(curves: &[Vec3], current_n: usize, new_n: usize) -> Vec<Vec3> {
    assert!(
        curves.len() == current_n * 4,
        "curves.len() must be current_n * 4"
    );

    if current_n == new_n {
        return curves.to_vec();
    }

    // repeat_indices[i] = which original curve does the i-th new curve come from
    // Equivalent to: (np.arange(new_n) * current_n) // new_n in Python
    let repeat_indices: Vec<usize> = (0..new_n).map(|i| (i * current_n) / new_n).collect();

    // split_factors[j] = how many parts to split original curve j into
    let mut split_factors = vec![0usize; current_n];
    for &idx in &repeat_indices {
        split_factors[idx] += 1;
    }

    // Build the new curves by subdividing each original curve
    let mut result = Vec::with_capacity(new_n * 4);

    for (j, &sf) in split_factors.iter().enumerate() {
        if sf == 0 {
            continue;
        }
        let curve: [Vec3; 4] = curves[j * 4..(j + 1) * 4].try_into().unwrap();
        let subdivided = subdivide_bezier_n(&curve, sf);
        result.extend(subdivided);
    }

    result
}

/// An arc around the origin as `n` curves, from `start_angle` and `total_angle` radians long:
/// counter-clockwise if it is positive.
#[doc(hidden)]
pub fn arc_bezier_points(radius: f32, start_angle: f32, total_angle: f32, n: usize) -> Vec<Vec3> {
    let angle_per = total_angle / n as f32;
    let hf = |a: f32| (4.0 / 3.0) * (a / 4.0).tan();
    let mut pts = Vec::with_capacity(n * 4);
    for i in 0..n {
        let a0 = start_angle + i as f32 * angle_per;
        let a1 = a0 + angle_per;
        let h = radius * hf(angle_per);
        let p0 = Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.0);
        let p3 = Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.0);
        let t0 = Vec3::new(-a0.sin(), a0.cos(), 0.0) * h;
        let t1 = Vec3::new(-a1.sin(), a1.cos(), 0.0) * h;
        pts.extend_from_slice(&[p0, p0 + t0, p3 - t1, p3]);
    }
    pts
}

/// Converts a line segment into a cubic Bézier curve.
///
/// Places the two control points at 1/3 and 2/3 along the segment,
/// so the curve traces a straight line exactly.
#[doc(hidden)]
pub fn line_bezier(a: Vec3, b: Vec3) -> [Vec3; 4] {
    [a, a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b]
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVE: [Vec3; 4] = [
        Vec3::ZERO,
        Vec3::X,
        Vec3::new(2.0, 1.0, 0.0),
        Vec3::new(3.0, 0.0, 0.0),
    ];

    #[test]
    fn choose_counts() {
        let counts = [(0, 0), (4, 0), (4, 1), (4, 2), (4, 4), (5, 2), (3, 5)];
        assert_eq!(counts.map(|(n, k)| choose(n, k)), [1, 1, 4, 6, 1, 10, 0]);
    }

    #[test]
    fn a_curve_begins_and_ends_in_its_points() {
        assert_eq!([0.0, 1.0].map(|t| bezier(&CURVE, t)), [CURVE[0], CURVE[3]]);
        assert_eq!(bezier(&[Vec3::ZERO, Vec3::X], 0.5), Vec3::X * 0.5);
    }

    #[test]
    fn a_divided_curve_is_the_same() {
        let (l, r) = subdivide_bezier(&CURVE, 0.5);
        assert_eq!((l[0], l[3], r[3]), (CURVE[0], r[0], CURVE[3]));
        assert_eq!(l[3], bezier(&CURVE, 0.5));
        assert_eq!(subdivide_bezier_n(&CURVE, 1), CURVE);
        let three = subdivide_bezier_n(&CURVE, 3);
        assert_eq!(three.len(), 12);
        for (i, c) in three.chunks(4).enumerate() {
            let want = bezier(&CURVE, (i as f32 + 0.5) / 3.0);
            assert!((bezier(c, 0.5) - want).length() < 1e-5);
        }
        assert_eq!(bezier_remap(&CURVE, 1, 4).len(), 16);
    }

    #[test]
    fn lines_and_arcs_go_from_end_to_end() {
        let line = line_bezier(Vec3::ZERO, Vec3::X);
        assert_eq!(line, [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(|x| Vec3::X * x));
        let arc = arc_bezier_points(1.0, 0.0, std::f32::consts::FRAC_PI_2, 1);
        assert!((arc[0] - Vec3::X).length() < 1e-5 && (arc[3] - Vec3::Y).length() < 1e-5);
    }
}
