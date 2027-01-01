//! The plane that some points are on, or the one nearest to them.

use glam::{DMat3, DVec3};

/// How some points lie in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Layout {
    /// All in the same place.
    Point,
    /// On the line with this direction, a unit vector.
    Line(DVec3),
    /// On the plane with this normal, a unit vector.
    Flat(DVec3),
    /// On no plane. The one with this normal is the nearest by least squares.
    Bent(DVec3),
}

/// The mean of some points and how they lie around it. The line or the plane of
/// the layout goes through the center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    pub center: DVec3,
    pub layout: Layout,
    /// How far they go from the center, and from the line through it with the
    /// farthest one.
    pub size: f64,
    pub width: f64,
}

/// Points nearer to a line or a plane than this fraction of their size are on it.
const FLAT: f64 = 1e-4;

/// The fit of `points`, or `None` if there are none. They must be finite, and are
/// right to within `error`: what is that near to a point, a line or a plane is on
/// it too.
pub(crate) fn fit(points: &[DVec3], error: f64) -> Option<Fit> {
    if points.is_empty() {
        return None;
    }
    let n = points.len() as f64;
    let center = points.iter().map(|p| *p / n).sum::<DVec3>();
    let farthest = |from: &dyn Fn(DVec3) -> DVec3| {
        points.iter().fold((0.0, DVec3::ZERO), |best, p| {
            let v = from(*p - center);
            let length = v.length();
            if length > best.0 { (length, v) } else { best }
        })
    };
    let (size, along) = farthest(&|v| v);
    let mut from_line = 0.0;
    let layout = if size <= error {
        Layout::Point
    } else {
        let tolerance = FLAT.max(error / size);
        let along = along / size;
        let (width, normal) = farthest(&|v| along.cross(v / size));
        from_line = width * size;
        if width <= tolerance {
            Layout::Line(along)
        } else {
            let normal = normal / width;
            let off = points.iter().map(|p| normal.dot((*p - center) / size));
            if off.fold(0.0, |m: f64, d| m.max(d.abs())) <= tolerance {
                Layout::Flat(normal)
            } else {
                let spread = points.iter().map(|p| (*p - center) / size);
                Layout::Bent(least_spread(spread, normal))
            }
        }
    };
    Some(Fit {
        center,
        layout,
        size,
        width: from_line,
    })
}

/// The direction in which `points`, measured from their mean, are spread the
/// least, starting the search at `guess`.
fn least_spread(points: impl Iterator<Item = DVec3>, guess: DVec3) -> DVec3 {
    let spread = points.fold(DMat3::ZERO, |m, p| {
        m + DMat3::from_cols(p * p.x, p * p.y, p * p.z)
    });
    let trace = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
    // so that there is always an inverse
    let inverse = (spread + DMat3::from_diagonal(DVec3::splat(1e-9 * trace))).inverse();
    (0..32).fold(guess, |v, _| (inverse * v).normalize_or(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DQuat, dvec3};

    fn ring(f: impl Fn(f64, f64) -> DVec3) -> Vec<DVec3> {
        let angles = (0..40).map(|i| f64::from(i) * std::f64::consts::TAU / 40.0);
        angles.map(|a| f(a.cos(), a.sin())).collect()
    }

    #[test]
    fn what_is_within_the_error_does_not_count() {
        let corner = [
            dvec3(1.0, 0.0, 0.0),
            dvec3(0.0, 0.1, 0.0),
            dvec3(0.0, 0.0, 0.01),
        ];
        let corner: Vec<_> = corner.into_iter().chain([DVec3::ZERO]).collect();
        let layout = |error| fit(&corner, error).unwrap().layout;
        assert!(matches!(layout(0.0), Layout::Bent(_)));
        assert!(matches!(layout(0.02), Layout::Flat(_)));
        assert!(matches!(layout(0.2), Layout::Line(_)));
        assert_eq!(layout(2.0), Layout::Point);
        let f = fit(&[DVec3::X, -DVec3::X, DVec3::Y * 0.5, -DVec3::Y * 0.5], 0.0).unwrap();
        assert_eq!((f.size, f.width), (1.0, 0.5));
    }

    #[test]
    fn tells_how_points_lie() {
        assert_eq!(fit(&[], 0.0), None);
        let at = dvec3(5.0, -2.0, 1.0);
        let same = fit(&[at; 4], 0.0).unwrap();
        assert_eq!((same.center, same.layout), (at, Layout::Point));

        let turn = DQuat::from_rotation_x(1.1) * DQuat::from_rotation_y(0.4);
        for size in [1e-12, 1.0, 1e30] {
            let place = |v: DVec3| (turn * v + at) * size;
            let line: Vec<_> = [-1.0, 0.5, 3.0].map(|x| place(DVec3::X * x)).into();
            let Layout::Line(d) = fit(&line, 0.0).unwrap().layout else {
                panic!("a line of size {size}");
            };
            assert!((d.dot(turn * DVec3::X).abs() - 1.0).abs() < 1e-12);

            let flat = ring(|x, y| place(dvec3(3.0 * x, 0.1 * y, 0.0)));
            let Layout::Flat(n) = fit(&flat, 0.0).unwrap().layout else {
                panic!("an ellipse of size {size}");
            };
            assert!((n.dot(turn * DVec3::Z).abs() - 1.0).abs() < 1e-12);

            // the edge of a saddle
            let saddle = ring(|x, y| place(dvec3(x, y, 0.2 * (x * x - y * y))));
            let Layout::Bent(n) = fit(&saddle, 0.0).unwrap().layout else {
                panic!("a saddle of size {size}");
            };
            assert!((n.dot(turn * DVec3::Z).abs() - 1.0).abs() < 1e-9);
        }
    }
}
