//! What is left of outlines and lines on a sphere, when only a part of it is seen.

use crate::projection::Spot;
use glam::DVec3;
use std::f64::consts::TAU;

/// The part of a sphere around a point.
pub(crate) struct Cap {
    middle: DVec3,
    /// Two ways to the side of it.
    side: DVec3,
    up: DVec3,
    far: f64,
}

impl Cap {
    pub fn new((middle, far): (DVec3, f64)) -> Self {
        let side = middle.any_orthonormal_vector();
        Self {
            middle,
            side,
            up: middle.cross(side),
            far,
        }
    }

    /// How far inside a point is, as the cosine.
    fn inside(&self, p: DVec3) -> f64 {
        p.dot(self.middle) - self.far.cos()
    }

    pub fn has(&self, p: Spot) -> bool {
        self.inside(p.up()) >= 0.0
    }

    /// The angle around the middle.
    fn angle(&self, p: DVec3) -> f64 {
        p.dot(self.up).atan2(p.dot(self.side))
    }

    fn on_edge(&self, angle: f64) -> DVec3 {
        let (sin, cos) = angle.sin_cos();
        self.middle * self.far.cos() + (self.side * cos + self.up * sin) * self.far.sin()
    }

    /// Where a side that goes in or out crosses the edge.
    fn crossing(&self, p: DVec3, q: DVec3) -> DVec3 {
        let (a, b) = (self.inside(p), self.inside(q));
        let across = p.lerp(q, a / (a - b)).normalize();
        self.on_edge(self.angle(across))
    }

    /// The parts of a line that are seen. A closed one goes back to its first point.
    pub fn line(&self, points: &[Spot], is_closed: bool) -> Vec<Vec<Spot>> {
        let ups: Vec<DVec3> = points.iter().map(|p| p.up()).collect();
        let mut out: Vec<Vec<Spot>> = Vec::new();
        let mut now: Vec<Spot> = Vec::new();
        let count = points.len() + usize::from(is_closed);
        for i in 0..count {
            let i = i % points.len();
            let before = if i == 0 { points.len() - 1 } else { i - 1 };
            let is_first = now.is_empty() && out.is_empty() && i == 0;
            let (p, q) = (ups[before], ups[i]);
            let was = !is_first && self.inside(p) >= 0.0;
            let is = self.inside(q) >= 0.0;
            if !is_first && was != is {
                now.push(near(Spot::of(self.crossing(p, q)), points[i]));
            }
            if is {
                now.push(points[i]);
            } else if !now.is_empty() {
                out.push(std::mem::take(&mut now));
            }
        }
        if !now.is_empty() {
            out.push(now);
        }
        out
    }

    /// What is seen of the inside of an outline that goes counterclockwise.
    pub fn ring(&self, points: &[Spot]) -> Vec<Vec<Spot>> {
        let ups: Vec<DVec3> = points.iter().map(|p| p.up()).collect();
        let Some(start) = ups.iter().position(|p| self.inside(*p) < 0.0) else {
            return vec![points.to_vec()];
        };
        // each part from where it comes in to where it goes out
        let n = points.len();
        let mut parts: Vec<(f64, Vec<Spot>, f64)> = Vec::new();
        let mut now: Option<(f64, Vec<Spot>)> = None;
        for k in 1..=n {
            let (before, i) = ((start + k - 1) % n, (start + k) % n);
            let (p, q) = (ups[before], ups[i]);
            let (was, is) = (self.inside(p) >= 0.0, self.inside(q) >= 0.0);
            if was != is {
                let edge = self.crossing(p, q);
                let spot = near(Spot::of(edge), points[if is { i } else { before }]);
                if is {
                    now = Some((self.angle(edge), vec![spot]));
                } else if let Some((from, mut part)) = now.take() {
                    part.push(spot);
                    parts.push((from, part, self.angle(edge)));
                }
            }
            if let (true, Some((_, part))) = (is, &mut now) {
                part.push(points[i]);
            }
        }
        // from where one goes out, along the edge to where the next one comes in
        let mut out = Vec::new();
        let mut left: Vec<bool> = vec![true; parts.len()];
        while let Some(first) = left.iter().position(|l| *l) {
            let mut outline = Vec::new();
            let mut i = first;
            loop {
                left[i] = false;
                outline.extend_from_slice(&parts[i].1);
                let end = parts[i].2;
                let ahead = |k: usize| (parts[k].0 - end).rem_euclid(TAU);
                let open = (0..parts.len()).filter(|k| left[*k] || *k == first);
                let Some(next) = open.min_by(|a, b| ahead(*a).total_cmp(&ahead(*b))) else {
                    break;
                };
                let turn = ahead(next);
                let steps = (turn / 0.05).ceil() as usize;
                for s in 1..steps {
                    let edge = self.on_edge(end + turn * s as f64 / steps as f64);
                    let last = outline[outline.len() - 1];
                    outline.push(near(Spot::of(edge), last));
                }
                if next == first {
                    break;
                }
                i = next;
            }
            out.push(outline);
        }
        out
    }
}

/// The same place, on the side of the line from -180 to 180 degrees where the other one is.
fn near(mut p: Spot, to: Spot) -> Spot {
    if (p.lon - to.lon).abs() > TAU / 2.0 {
        p.lon += if p.lon < to.lon { TAU } else { -TAU };
        p.lon = p.lon.clamp(-TAU / 2.0, TAU / 2.0);
    }
    p
}

/// The points of a line, in parts that do not jump from one side of a flat map to the other.
pub(crate) fn cut(line: &[Spot]) -> Vec<Vec<Spot>> {
    let half = TAU / 2.0;
    let mut out = vec![Vec::new()];
    for (i, &p) in line.iter().enumerate() {
        if let Some(&q) = i.checked_sub(1).and_then(|i| line.get(i))
            && (p.lon - q.lon).abs() > half
        {
            // both ends, at the latitude where it crosses
            let side = half * q.lon.signum();
            let (before, after) = (side - q.lon, p.lon + side);
            let whole = before + after;
            let share = if whole.abs() < 1e-12 {
                0.5
            } else {
                before / whole
            };
            let lat = q.lat + (p.lat - q.lat) * share;
            if let Some(last) = out.last_mut() {
                last.push(Spot { lon: side, lat });
            }
            out.push(vec![Spot { lon: -side, lat }]);
        }
        if let Some(last) = out.last_mut() {
            last.push(p);
        }
    }
    out
}

/// The parts of an outline that may go past 180 degrees, each one inside of the map.
pub(crate) fn wrap(ring: &[Spot]) -> Vec<Vec<Spot>> {
    let half = TAU / 2.0;
    let mut out = Vec::new();
    for by in [-TAU, 0.0, TAU] {
        let moved = ring
            .iter()
            .map(|p| Spot {
                lon: p.lon + by,
                ..*p
            })
            .collect();
        let part = keep(keep(moved, 1.0, half), -1.0, half);
        if part.len() > 2 {
            out.push(part);
        }
    }
    out
}

/// What is left of an outline up to a longitude, on one side.
fn keep(ring: Vec<Spot>, side: f64, most: f64) -> Vec<Spot> {
    let mut out = Vec::with_capacity(ring.len());
    let past = |p: Spot| p.lon * side - most;
    for (i, &p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        if past(p) <= 0.0 {
            out.push(p);
        }
        if (past(p) <= 0.0) != (past(q) <= 0.0) {
            let t = past(p) / (past(p) - past(q));
            out.push(Spot {
                lon: side * most,
                lat: p.lat + (q.lat - p.lat) * t,
            });
        }
    }
    out
}
