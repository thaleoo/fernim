//! The convex outline of some points of the frame.

use glam::DVec2;

/// The corners of the smallest convex figure that has some points, counterclockwise.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hull(Vec<DVec2>);

/// Twice the area of a triangle, positive if it goes counterclockwise.
fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

impl Hull {
    /// The points must be finite.
    pub fn new(mut points: Vec<DVec2>) -> Self {
        // most of many points are well inside those farthest to each corner of the frame,
        // and need not be sorted
        let ways = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(DVec2::from);
        let farthest = ways.map(|way| {
            let ahead = |a: &&DVec2, b: &&DVec2| way.dot(**a).total_cmp(&way.dot(**b));
            points.iter().max_by(ahead).copied().unwrap_or_default()
        });
        points.retain(|p| sides(&farthest).any(|[a, b]| turn(a, b, *p) <= 0.0));
        points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        points.dedup();
        if points.len() < 3 {
            return Self(points);
        }
        // from left to right below, and back above
        let mut corners: Vec<DVec2> = Vec::new();
        let mut go = |points: &mut dyn Iterator<Item = &DVec2>| {
            let start = corners.len();
            for p in points {
                while let [.., a, b] = corners[start..]
                    && turn(a, b, *p) <= 0.0
                {
                    corners.pop();
                }
                corners.push(*p);
            }
            corners.pop(); // the other way starts there
        };
        go(&mut points.iter());
        go(&mut points.iter().rev());
        Self(corners)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The point nearest to `p` of what the hull has in common with the box from `lo` to
    /// `hi`: `p` itself, to the last bit, if it is in both. `None` if there is nothing.
    pub fn nearest(&self, p: DVec2, [lo, hi]: [DVec2; 2]) -> Option<DVec2> {
        let in_box = p.cmpge(lo).all() && p.cmple(hi).all();
        if in_box && self.0.len() > 2 && sides(&self.0).all(|[a, b]| turn(a, b, p) >= 0.0) {
            return Some(p);
        }
        let mut left = self.0.clone();
        for (normal, limit) in [
            (DVec2::X, lo.x),
            (DVec2::NEG_X, -hi.x),
            (DVec2::Y, lo.y),
            (DVec2::NEG_Y, -hi.y),
        ] {
            left = cut(&left, normal, limit);
        }
        let near = sides(&left).map(|[a, b]| {
            let along = b - a;
            // a side may have no length
            let t = (p - a).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
            a + along * t.clamp(0.0, 1.0)
        });
        near.min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
    }
}

/// Each corner with the next one.
fn sides(corners: &[DVec2]) -> impl Iterator<Item = [DVec2; 2]> {
    let next = corners.iter().cycle().skip(1);
    corners.iter().zip(next).map(|(a, b)| [*a, *b])
}

/// What a convex figure has where `normal · p >= limit`.
fn cut(corners: &[DVec2], normal: DVec2, limit: f64) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(corners.len() + 1);
    for [a, b] in sides(corners) {
        let [from, to] = [a, b].map(|p| normal.dot(p) - limit);
        if from >= 0.0 {
            out.push(a);
        }
        if (from >= 0.0) != (to >= 0.0) {
            out.push(a.lerp(b, from / (from - to)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec2;

    const ALL: [DVec2; 2] = [DVec2::NEG_INFINITY, DVec2::INFINITY];

    #[test]
    fn has_only_the_corners() {
        let mut points = Vec::new();
        for x in 0..=4 {
            for y in 0..=2 {
                points.extend([dvec2(f64::from(x), f64::from(y)); 2]);
            }
        }
        let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)];
        let hull = Hull::new(points);
        assert_eq!(hull, Hull(corners.map(|(x, y)| dvec2(x, y)).to_vec()));
        assert!(Hull::new(Vec::new()).is_empty());

        // no point is out of it, and each corner is needed
        let points: Vec<DVec2> = (0..500)
            .map(|i| f64::from(i) * 2.4)
            .map(|a| dvec2(3.0 * a.cos(), a.sin()) * (a * 0.7).sin())
            .collect();
        let Hull(corners) = Hull::new(points.clone());
        let out = |[a, b]: [DVec2; 2]| points.iter().any(|p| turn(a, b, *p) < -1e-12);
        assert!(corners.len() > 10 && !sides(&corners).any(out));
        assert!(corners.iter().all(|c| points.contains(c)));
    }

    #[test]
    fn finds_the_nearest_point() {
        let square = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)];
        let hull = Hull::new(square.map(|(x, y)| dvec2(x, y)).to_vec());
        let p = dvec2(0.1, 1.7);
        assert_eq!(hull.nearest(p, ALL), Some(p));
        assert_eq!(hull.nearest(dvec2(3.0, 1.0), ALL), Some(dvec2(2.0, 1.0)));
        assert_eq!(hull.nearest(dvec2(3.0, 5.0), ALL), Some(dvec2(2.0, 2.0)));
        // the box takes the nearest one away
        let within = [dvec2(1.0, 1.5), dvec2(4.0, 3.0)];
        let got = hull.nearest(dvec2(3.0, 1.0), within).unwrap();
        assert!(got.distance(dvec2(2.0, 1.5)) < 1e-12, "{got}");
        assert_eq!(hull.nearest(p, [dvec2(2.1, 0.0), dvec2(3.0, 1.0)]), None);
    }

    #[test]
    fn a_line_and_a_point_have_a_nearest_point() {
        let line = Hull::new([0.0, 1.0, 2.0].map(|x| dvec2(x, x)).to_vec());
        let got = line.nearest(dvec2(3.0, 3.5), ALL).unwrap();
        assert!(got.distance(dvec2(2.0, 2.0)) < 1e-12, "{got}");
        let got = line.nearest(dvec2(1.0, 0.0), ALL).unwrap();
        assert!(got.distance(dvec2(0.5, 0.5)) < 1e-12, "{got}");
        let point = Hull::new(vec![dvec2(1.0, 2.0); 3]);
        assert_eq!(point.nearest(DVec2::ZERO, ALL), Some(dvec2(1.0, 2.0)));
        assert_eq!(point.nearest(DVec2::ZERO, [DVec2::ZERO; 2]), None);
    }
}
