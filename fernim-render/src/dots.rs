//! Clouds of dots as a camera sees them.

use crate::draw_list::{Command, DrawList};
use crate::project::{Lens, MIN_W};
use crate::shade::{Shade, finite_paint, linear_color};
use crate::view::View;
use fernim_core::item::{Kind, Paint, VItem};
use fernim_core::scene::FRAME_HEIGHT;
use glam::Vec3;

/// How far in front of its place each dot is, in radii. A disc on a surface has the depth
/// of its center, but the surface is nearer at one side of it. With this it is whole up to
/// a slope of 2, which is a surface seen at 27 degrees.
const RAISE: f64 = 2.0;

/// A dot with this radius already covers any frame.
const MAX_PX: f32 = 1e6;

/// The least radius with which a light is drawn. With less, what a pixel gets would depend on where
/// the middle of the light falls in it.
const MIN_GLOW_PX: f32 = 2.0;

/// A dot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DotInstance {
    /// Where its center is for the GPU, not divided by `w`.
    pub clip: [f32; 4],
    /// Premultiplied linear light. With a gradient, only the alpha matters.
    pub color: [f32; 4],
    /// Half the size of the square around it, where the frame goes from -1 to 1.
    pub reach: [f32; 2],
    /// Its radius and half the side of the square, in pixels.
    pub size: [f32; 2],
    /// See [`Vertex`](crate::tess::Vertex), like the next one.
    pub t: f32,
    pub stops: [u32; 2],
    /// How much of its light is in the middle, or `0` for an even disc.
    pub glow: f32,
}

impl DotInstance {
    /// Size in bytes of one as written by `DrawList::write_dot_bytes`: center 16, color
    /// 16, reach 8, size 8, t 4, stops 8, glow 4.
    pub const STRIDE: usize = 64;

    /// What the GPU gets, in the order of its fields.
    pub fn words(&self) -> [u32; Self::STRIDE / 4] {
        let f = f32::to_bits;
        let Self {
            clip: [x, y, z, w],
            color: [r, g, b, a],
            reach: [across, up],
            size: [radius, half],
            t,
            stops: [first, count],
            glow,
        } = *self;
        [
            f(x),
            f(y),
            f(z),
            f(w),
            f(r),
            f(g),
            f(b),
            f(a),
            f(across),
            f(up),
            f(radius),
            f(half),
            f(t),
            first,
            count,
            f(glow),
        ]
    }
}

/// Whether some of the dots of `item`, which are of this radius, can be drawn.
pub(crate) fn draws(item: &VItem, radius: f32) -> bool {
    radius.is_finite()
        && radius > 0.0
        && item.has_fill()
        && item.fill.opacity.is_finite()
        && finite_paint(&item.fill.paint)
        && item.points.iter().any(|p| p.is_finite())
}

/// Whether the light of `item` can be drawn.
pub(crate) fn draws_glow(item: &VItem, factor: f32) -> bool {
    factor.is_finite()
        && item.has_fill()
        && item.fill.opacity.is_finite()
        && finite_paint(&item.fill.paint)
        && glow_radius(item).is_some()
}

/// How far the light of `item` goes in the scene, if it is one and goes somewhere. It is always
/// round: if it is stretched, it is as large as between its sides.
pub(crate) fn glow_radius(item: &VItem) -> Option<f64> {
    let (Kind::Glow { .. }, [center, ends @ ..]) = (&item.kind, &item.points[..]) else {
        return None;
    };
    let ends: &[Vec3; 6] = ends.try_into().ok()?;
    let squares = ends.map(|p| p.as_dvec3().distance_squared(center.as_dvec3()));
    let radius = (squares.iter().sum::<f64>() / 6.0).sqrt();
    (radius.is_finite() && radius > 0.0).then_some(radius)
}

/// Whether something of what is this large around `clip` is between the limits of the view.
fn is_seen(clip: [f32; 4], reach: [f32; 2], [lo, hi]: [[f32; 2]; 2]) -> bool {
    let w = clip[3];
    // `false` for what is not a number too
    let in_view = |i: usize| clip[i] >= w * (lo[i] - reach[i]) && clip[i] <= w * (hi[i] + reach[i]);
    f64::from(w) >= MIN_W && clip.iter().all(|v| v.is_finite()) && in_view(0) && in_view(1)
}

/// Sorts dots by their depth, which goes toward the camera, and by their index those that
/// are at the same one, to within `step`. In a plane that is faced the depths only differ in
/// some rounding, and with that order the dots would go over each other by turns while
/// something moves.
fn sort<T>(dots: &mut [(f64, usize, T)], step: f64) {
    dots.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut start = 0;
    while let Some((first, ..)) = dots.get(start) {
        // from the first one, and not from the one before: in a plane that is seen from a
        // side each may be very near the next
        let rest = dots[start + 1..].iter();
        let end = start + 1 + rest.take_while(|dot| dot.0 - first < step).count();
        dots[start..end].sort_unstable_by_key(|dot| dot.1);
        start = end;
    }
}

impl DrawList {
    /// Appends the dots of `item`, which can be drawn, as seen through `lens`: from the
    /// farthest to the nearest, and those at the same depth in the order they have.
    pub(crate) fn append_dots(&mut self, item: &VItem, radius: f32, lens: &Lens, view: &View) {
        let px = (radius * (view.height as f32 / 1080.0)).min(MAX_PX);
        // the smooth edge adds this to the square of the radius, as far as light goes
        const EDGE: f32 = 1.0 / 12.0;
        let area = px * px - EDGE;
        // the smallest one that has a pixel of width, and is darker instead of smaller
        let part = (px * px / (0.25 + EDGE)).min(1.0);
        let px = area.max(0.25).sqrt();
        let half = px + 0.5;
        let reach = [view.width, view.height].map(|side| 2.0 * half / side as f32);
        let raise = RAISE * f64::from(radius * FRAME_HEIGHT / 1080.0);

        let paint = &item.fill.paint;
        let alpha = item.fill.opacity.clamp(0.0, 1.0) * part;
        let stops_before = self.stops.len();
        let shade = Shade::fill(paint, lens.gradient(paint), alpha, &mut self.stops);
        let of_each = match paint {
            Paint::PerPoint(colors) => colors.last().map(|last| (&colors[..], *last)),
            _ => None,
        };

        let [lo, hi] = lens.limits(view);
        let mut dots: Vec<(f64, usize, DotInstance)> = Vec::with_capacity(item.points.len());
        let mut largest = 0.0_f32;
        for (i, p) in item.points.iter().enumerate() {
            let q = lens.place(*p);
            let clip = lens.clip(q, -raise, view);
            if !is_seen(clip, reach, [lo, hi]) {
                continue;
            }
            let (color, t, stops) = match of_each {
                Some((own, last)) => {
                    let c = *own.get(i).unwrap_or(&last);
                    (linear_color(c, c.3.clamp(0.0, 1.0) * alpha), 0.0, [0; 2])
                }
                None => shade.at(q, 0.0),
            };
            let dot = DotInstance {
                clip,
                color,
                reach,
                size: [px, half],
                t,
                stops,
                glow: 0.0,
            };
            dots.push((q.z, i, dot));
            largest = largest.max(p.abs().max_element());
        }
        if dots.is_empty() {
            self.stops.truncate(stops_before);
            return;
        }
        sort(&mut dots, lens.rounding(largest));
        self.draw_dots(dots.into_iter().map(|(.., dot)| dot));
    }

    /// Appends the light of `item`, which can be drawn, as seen through `lens`.
    pub(crate) fn append_glow(&mut self, item: &VItem, factor: f32, lens: &Lens, view: &View) {
        let Some(radius) = glow_radius(item) else {
            return;
        };
        let q = lens.place(item.points[0]);
        let w = lens.clip(q, 0.0, view)[3];
        if f64::from(w) < MIN_W {
            return;
        }
        // in frame units, as it is seen there
        let radius = radius * lens.scale() / f64::from(w);
        let px = (radius as f32 * view.height as f32 / FRAME_HEIGHT).min(MAX_PX);
        // one that is smaller is darker instead, so that it does not come and go among the pixels
        let part = (px / MIN_GLOW_PX).min(1.0).powi(2);
        let px = px.max(MIN_GLOW_PX);
        let half = px + 0.5;
        let reach = [view.width, view.height].map(|side| 2.0 * half / side as f32);
        let clip = lens.clip(q, -radius, view);
        if !is_seen(clip, reach, lens.limits(view)) {
            return;
        }
        let paint = &item.fill.paint;
        let alpha = item.fill.opacity.clamp(0.0, 1.0) * part;
        let shade = Shade::fill(paint, lens.gradient(paint), alpha, &mut self.stops);
        let (color, t, stops) = shade.at(q, 0.0);
        self.draw_dots([DotInstance {
            clip,
            color,
            reach,
            size: [px, half],
            t,
            stops,
            glow: factor.max(0.0),
        }]);
    }

    /// Draws these dots, in this order.
    fn draw_dots(&mut self, dots: impl IntoIterator<Item = DotInstance>) {
        let start = self.dots.len() as u32;
        self.dots.extend(dots);
        let end = self.dots.len() as u32;
        if let Some(Command::Dots(range)) = self.commands.last_mut() {
            range.end = end;
        } else {
            self.commands.push(Command::Dots(start..end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::prelude::*;

    /// Which of these points are drawn, in that order, seen from `theta` and `phi`, in
    /// degrees, and the camera.
    fn drawn(points: &[Vec3], theta: f32, phi: f32, fov: f32) -> (Vec<usize>, Camera) {
        drawn_by(points, |c| {
            (c.theta, c.phi, c.fov) = (theta * DEGREES, phi * DEGREES, fov * DEGREES);
        })
    }

    /// The same for the camera that `aim` leaves.
    fn drawn_by(points: &[Vec3], aim: impl FnOnce(&mut Camera)) -> (Vec<usize>, Camera) {
        let mut sc = Scene::new(SceneConfig::default());
        // each has its index as its red
        let colors = (0..points.len()).map(|i| Color::rgb(i as f32 / 4096.0, 0.0, 0.0));
        let dots = Dots::new(points.iter().copied()).fill(Paint::per_point(colors), 1.0);
        sc.add(dots);
        let cam = sc.camera();
        sc.set(cam, aim);
        let frame = sc.finish().frame_at(0.0).unwrap();
        let view = View {
            width: 1920,
            height: 1080,
        };
        let list = DrawList::build(&frame, &view);
        let index = |d: &DotInstance| {
            let red = crate::tess::linear_to_srgb(d.color[0]);
            (red * 4096.0).round() as usize
        };
        (list.dots.iter().map(index).collect(), frame.camera)
    }

    #[test]
    fn dots_on_a_wall_that_is_faced_keep_their_order() {
        let place = |i: usize| Vec3::new((i * 37 % 200) as f32 / 40.0 - 2.5, 0.7, i as f32 / 70.0);
        let wall: Vec<Vec3> = (0..200).map(place).collect();
        let in_order: Vec<usize> = (0..200).collect();
        for fov in [0.0, 40.0] {
            assert_eq!(drawn(&wall, 0.0, 90.0, fov).0, in_order, "{fov}");
        }
    }

    #[test]
    fn dots_that_turn_in_a_plane_that_is_faced_do_not_swap() {
        for (theta, phi) in [(0.0, 90.0), (35.0, 60.0), (-110.0, 75.0), (20.0, 133.0)] {
            let turn = drawn(&[ORIGIN], theta, phi, 0.0).1.rotation();
            for step in 0..60 {
                let points: Vec<Vec3> = (0..30)
                    .map(|i| {
                        let a = step as f32 * 0.05 + i as f32;
                        turn * Vec3::new(a.cos(), a.sin(), 0.0) * 2.0
                    })
                    .collect();
                let (order, _) = drawn(&points, theta, phi, 0.0);
                assert!(order.is_sorted(), "{theta}, {phi}, {step}: {order:?}");
            }
        }
    }

    #[test]
    fn dots_far_from_the_origin_do_not_swap_in_a_zoom() {
        for (theta, phi) in [(0.0, 90.0), (35.0, 60.0), (-110.0, 75.0), (20.0, 133.0)] {
            for focus in [Vec3::new(20.0, 0.0, 0.0), Vec3::new(12.0, -20.0, 7.0)] {
                for height in [0.5, 0.05, 40.0] {
                    let aim = |c: &mut Camera| {
                        (c.theta, c.phi) = (theta * DEGREES, phi * DEGREES);
                        (c.focus, c.height) = (focus, height);
                    };
                    let turn = drawn_by(&[focus], aim).1.rotation();
                    for step in 0..60 {
                        let points: Vec<Vec3> = (0..30)
                            .map(|i| {
                                let a = step as f32 * 0.05 + i as f32;
                                let at = turn * Vec3::new(a.cos(), a.sin(), 0.0);
                                focus + at * height * 0.4
                            })
                            .collect();
                        let (order, _) = drawn_by(&points, aim);
                        assert_eq!(order.len(), 30);
                        assert!(order.is_sorted(), "{focus}, {height}, {step}: {order:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn dots_do_not_flicker_when_the_camera_starts_to_tilt() {
        let mut seed = 1_u64;
        let mut random = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 40) as f32 / (1 << 24) as f32
        };
        let points: Vec<Vec3> = (0..3000)
            .map(|_| Vec3::new(random(), random(), 0.0) * 4.0 - Vec3::new(2.0, 2.0, 0.0))
            .collect();
        let near = |a: usize, b: usize| points[a].distance(points[b]) < 0.06;
        let pairs: Vec<(usize, usize)> = (0..3000)
            .flat_map(|b| (0..b).map(move |a| (a, b)))
            .filter(|(a, b)| near(*a, *b))
            .collect();
        let mut last: Option<Vec<bool>> = None;
        let mut swaps = vec![0; pairs.len()];
        for step in 0..60 {
            let (order, _) = drawn(&points, 0.0, step as f32 * 0.001, 0.0);
            let mut at = vec![0; 3000];
            order.iter().enumerate().for_each(|(k, i)| at[*i] = k);
            let over: Vec<bool> = pairs.iter().map(|(a, b)| at[*a] < at[*b]).collect();
            if let Some(last) = last {
                let changed = last.iter().zip(&over).map(|(a, b)| u32::from(a != b));
                swaps.iter_mut().zip(changed).for_each(|(s, c)| *s += c);
            }
            last = Some(over);
        }
        // Most of them change once, from the order they have to that of their distance. Only
        // those that are almost at the same one go on for a while.
        let again = swaps.iter().filter(|s| **s > 1).count();
        assert!(again * 10 < pairs.len(), "{again} of {}", pairs.len());
        assert!(swaps.iter().all(|s| *s < 12), "{:?}", swaps.iter().max());
    }

    /// Each is almost at the depth of the next one, but not at that of those farther on.
    #[test]
    fn many_dots_that_go_away_little_by_little_are_sorted() {
        let points: Vec<Vec3> = (0..3000)
            .map(|i| Vec3::new(0.0, i as f32 / 1000.0, i as f32 * -4e-6))
            .collect();
        let (order, _) = drawn(&points, 0.0, 0.0, 0.0);
        assert_eq!(order.len(), 3000);
        // the farthest one of those that were not drawn yet
        let mut farthest = f32::INFINITY;
        for i in order.iter().rev() {
            assert!(points[*i].z < farthest + 1.1e-5, "{i}");
            farthest = farthest.min(points[*i].z);
        }
        assert!(order[0] > 2990 && order[2999] < 10);
    }
}
