//! How each part is drawn.

use crate::circuit::{Kind, Part};
use fernim_core::item::{Circle, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{TAU, YELLOW};
use glam::{Vec2, Vec3};

/// The child of what shines with its glass, and the one of a switch with its lever.
pub(crate) const GLASS: usize = 1;
pub(crate) const LEVER: usize = 1;

/// How far up the lever of an open switch is, in radians.
pub(crate) const OPEN: f32 = 0.6;

/// A path with straight parts, some of them apart.
pub(crate) fn lines(paths: &[Vec<Vec2>], color: Color, width: f32) -> VItem {
    let mut all = VItem::empty();
    for path in paths {
        all.start_new_path(path[0].extend(0.0));
        for p in &path[1..] {
            all.add_line_to(p.extend(0.0));
        }
        all.finish_path();
    }
    all.stroke = Stroke::new(color, width);
    all
}

/// Where the currents of a transistor go: from its collector to its emitter, and from its base.
pub(crate) fn along_transistor(part: &Part) -> [Vec<Vec2>; 2] {
    let (a, b) = (Vec2::from(part.from), Vec2::from(part.to));
    let base = Vec2::from(part.base.unwrap_or(part.from));
    let (middle, along) = ((a + b) / 2.0, (b - a).normalize());
    let side = along.perp();
    let side = if (base - middle).dot(side) < 0.0 {
        -side
    } else {
        side
    };
    let size = (a.distance(b) * 0.3).min(0.4);
    let bar = middle + side * size * 0.75;
    let ends = [-along, along].map(|to| (bar + to * size * 0.35, middle + to * size * 0.9));
    let [(from_bar, collector), (to_bar, emitter)] = ends;
    [
        vec![a, collector, from_bar, to_bar, emitter, b],
        vec![base, bar, to_bar, emitter, b],
    ]
}

/// A part, with its first child the lines that are always there.
pub(crate) fn draw(part: &Part, color: Color, width: f32) -> VItem {
    let (a, b) = (Vec2::from(part.from), Vec2::from(part.to));
    let along = (b - a).normalize();
    let long = a.distance(b);
    // from the middle: along, and to its left
    let at = |x: f32, y: f32| (a + b) / 2.0 + along * x + along.perp() * y;
    let line = |points: &[(f32, f32)]| points.iter().map(|(x, y)| at(*x, *y)).collect::<Vec<_>>();
    let end = long / 2.0;
    // what the symbol takes of each half, if there is that much
    let fits = |half: f32| half.min(end * 0.9);
    let leads = |half: f32| {
        vec![
            line(&[(-end, 0.0), (-half, 0.0)]),
            line(&[(half, 0.0), (end, 0.0)]),
        ]
    };
    let with = |mut paths: Vec<Vec<Vec2>>, more: Vec<Vec<Vec2>>| {
        paths.extend(more);
        vec![lines(&paths, color, width)]
    };
    VItem::group(match part.kind {
        Kind::Wire => vec![lines(&[line(&[(-end, 0.0), (end, 0.0)])], color, width)],
        Kind::Battery(volts) => {
            let half = fits(0.09);
            // the long one is the positive end
            let sign = if volts < 0.0 { -1.0 } else { 1.0 };
            let long = line(&[(half * sign, -0.36), (half * sign, 0.36)]);
            let mut all = with(leads(half), vec![long]);
            let short = line(&[(-half * sign, -0.17), (-half * sign, 0.17)]);
            all.push(lines(&[short], color, width * 2.0));
            all
        }
        Kind::Resistor(_) => {
            let half = fits(0.5);
            let mut zigzag = vec![(-half, 0.0)];
            for i in 0..6 {
                let x = -half + half * (i as f32 + 0.5) / 3.0;
                zigzag.push((x, if i % 2 == 0 { 0.18 } else { -0.18 }));
            }
            zigzag.push((half, 0.0));
            let mut whole = vec![(-end, 0.0)];
            whole.extend(zigzag);
            whole.push((end, 0.0));
            vec![lines(&[line(&whole)], color, width)]
        }
        Kind::Capacitor(_) => {
            let half = fits(0.1);
            let plates = [-half, half].map(|x| line(&[(x, -0.32), (x, 0.32)]));
            with(leads(half), plates.into())
        }
        Kind::Inductor(_) => {
            let half = fits(0.56);
            let radius = half / 4.0;
            let mut whole = vec![(-end, 0.0)];
            for turn in 0..4 {
                let center = -half + radius * (2 * turn + 1) as f32;
                for i in 0..=16 {
                    let (sin, cos) = (TAU / 2.0 * (1.0 - i as f32 / 16.0)).sin_cos();
                    whole.push((center + radius * cos, radius * 1.3 * sin));
                }
            }
            whole.push((end, 0.0));
            vec![lines(&[line(&whole)], color, width)]
        }
        Kind::Alternating { .. } => {
            let r = fits(0.36);
            let mut ring = Circle::new(r).stroke(color, width).build();
            ring.shift(at(0.0, 0.0).extend(0.0));
            // it is always seen as a wave from left to right
            let center = (a + b) / 2.0;
            let wave = (0..=24).map(|i| {
                let x = i as f32 / 12.0 - 1.0;
                center + Vec2::new(x * r * 0.62, r * 0.36 * (x * TAU / 2.0).sin())
            });
            let mut all = with(leads(r), Vec::new());
            all.extend([ring, lines(&[wave.collect()], color, width * 0.8)]);
            all
        }
        Kind::Diode | Kind::Led(_) => {
            let half = fits(0.22);
            let paint = match part.kind {
                Kind::Led(light) => light,
                _ => color,
            };
            let mut body = VItem::empty();
            let corners = [(-half, half * 1.1), (half, 0.0), (-half, -half * 1.1)];
            let corners = corners.map(|(x, y)| at(x, y).extend(0.0));
            body.start_new_path(corners[0]);
            body.add_line_to(corners[1]);
            body.add_line_to(corners[2]);
            body.close_path(corners[0]);
            body.fill(paint, 0.0);
            body.stroke = Stroke::new(color, width);
            let bar = line(&[(half, -half * 1.1), (half, half * 1.1)]);
            let mut all = vec![
                lines(&leads(half), color, width),
                body,
                lines(&[bar], color, width),
            ];
            if matches!(part.kind, Kind::Led(_)) {
                // two small arrows, for the light that goes out
                let arrows = [-0.06, 0.12].map(|x| {
                    let (from, to) = (at(x, half + 0.1), at(x + 0.16, half + 0.3));
                    let back = (from - to).normalize() * 0.09;
                    let sides = [0.6, -0.6].map(|a| to + Vec2::from_angle(a).rotate(back));
                    [vec![from, to], vec![sides[0], to, sides[1]]]
                });
                all.push(lines(&arrows.concat(), color, width * 0.7));
            }
            all
        }
        Kind::Transistor { is_pnp, .. } => {
            let [through, base] = along_transistor(part);
            let size = through[1].distance(through[2]);
            let bar = base[1];
            let up = (a - b).normalize() * size;
            let mut ring = Circle::new(size * 1.25).stroke(color, width * 0.75).build();
            ring.shift(((a + b) / 2.0).lerp(bar, 0.45).extend(0.0));
            // the arrow says where the current goes
            let (inner, outer) = (base[2], base[3]);
            let (tail, tip) = if is_pnp {
                (outer, inner.lerp(outer, 0.3))
            } else {
                (inner, inner.lerp(outer, 0.75))
            };
            let along = (tip - tail).normalize();
            let wide = size * 0.36;
            let mut arrow = VItem::empty();
            let side = along.perp() * wide * 0.5;
            let foot = tip - along * wide;
            arrow.start_new_path(tip.extend(0.0));
            arrow.add_line_to((foot + side).extend(0.0));
            arrow.add_line_to((foot - side).extend(0.0));
            arrow.close_path(tip.extend(0.0));
            arrow.fill(color, 1.0);
            let thick = lines(
                &[vec![bar + up * 0.75, bar - up * 0.75]],
                color,
                width * 1.75,
            );
            let ends = [
                vec![through[0], through[1], through[2]],
                vec![base[2], base[3], base[4]],
                vec![base[0], bar],
            ];
            vec![lines(&ends, color, width), thick, arrow, ring]
        }
        Kind::Lamp(_) => {
            let r = fits(0.32);
            let side = r / 2.0_f32.sqrt();
            let mut glass = Circle::new(r)
                .fill(YELLOW, 0.0)
                .stroke(color, width)
                .build();
            glass.shift(at(0.0, 0.0).extend(0.0));
            let cross = vec![
                line(&[(-side, -side), (side, side)]),
                line(&[(-side, side), (side, -side)]),
            ];
            vec![
                lines(&leads(r), color, width),
                glass,
                lines(&cross, color, width),
            ]
        }
        Kind::Switch(is_closed) => {
            let half = fits(0.4);
            let mut lever = lines(&[line(&[(-half, 0.0), (half, 0.0)])], color, width);
            if !is_closed {
                lever.rotate_about(OPEN, at(-half, 0.0).extend(0.0));
            }
            let dots = [-half, half].map(|x| {
                let paint = color.into_paint();
                let dot = Circle::new(0.06)
                    .fill(paint.clone(), 1.0)
                    .stroke(paint, 0.0);
                let mut dot = dot.build();
                dot.shift(at(x, 0.0).extend(0.0));
                dot
            });
            let mut all = vec![lines(&leads(half), color, width), lever];
            all.extend(dots);
            all
        }
    })
}

/// Where the lever of a switch is joined, in the scene, from the line of its leads.
pub(crate) fn hinge(switch: &VItem) -> Option<Vec3> {
    switch.children.first()?.points.get(3).copied()
}
