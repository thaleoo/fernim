//! The surface where a function of space has a value, made of triangles.

use glam::Vec3;
use std::collections::HashMap;

/// The points and the triangles of a surface.
pub(crate) type Mesh = (Vec<Vec3>, Vec<[u32; 3]>);

/// The surfaces where `f` is `least` and where it is `-least`, from its values in the corners of the
/// cubes that fill the box between `low` and `high`, with `cells` of them along its longest side.
///
/// Each cube is divided into six pyramids, which have no doubtful case, and the corners of the triangles
/// are taken to the surface.
pub(crate) fn level(
    f: &impl Fn(Vec3) -> f32,
    values: &[f32],
    least: f32,
    low: Vec3,
    high: Vec3,
    cells: usize,
) -> [Mesh; 2] {
    let size = high - low;
    let side = size.max_element() / cells as f32;
    let count = [0, 1, 2].map(|k| (size[k] / side).ceil() as usize + 1);
    [1.0, -1.0].map(|sign| {
        if least <= 0.0 {
            return Mesh::default();
        }
        let index = |i: [usize; 3]| i[0] + count[0] * (i[1] + count[1] * i[2]);
        let place = |i: usize| {
            let [x, y, z] = [
                i % count[0],
                i / count[0] % count[1],
                i / count[0] / count[1],
            ];
            low + Vec3::new(x as f32, y as f32, z as f32) * side
        };
        let over = |i: usize| values[i] * sign - least;
        let mut points: Vec<Vec3> = Vec::new();
        let mut of_edge: HashMap<(usize, usize), u32> = HashMap::new();
        let mut triangles = Vec::new();
        // where the edge between two corners crosses the surface
        let mut cross = |a: usize, b: usize| -> u32 {
            *of_edge.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (p, q) = (place(a), place(b));
                let (mut from, mut to) = (0.0_f32, 1.0_f32);
                let (mut at_from, mut at_to) = (over(a), over(b));
                let mut part = 0.5;
                // between both ends, by the line and by halves in turns
                for step in 0..8 {
                    part = if step % 2 == 0 {
                        from + (to - from) * at_from / (at_from - at_to)
                    } else {
                        (from + to) / 2.0
                    };
                    let here = f(p.lerp(q, part)) * sign - least;
                    if (here > 0.0) == (at_from > 0.0) {
                        (from, at_from) = (part, here);
                    } else {
                        (to, at_to) = (part, here);
                    }
                }
                points.push(p.lerp(q, part));
                points.len() as u32 - 1
            })
        };
        // the six ways to go from a corner of a cube to the opposite one along its edges
        const WAYS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [1, 2, 0],
            [2, 0, 1],
            [0, 2, 1],
            [1, 0, 2],
            [2, 1, 0],
        ];
        for z in 0..count[2] - 1 {
            for y in 0..count[1] - 1 {
                for x in 0..count[0] - 1 {
                    let first = index([x, y, z]);
                    let steps = [1, count[0], count[0] * count[1]];
                    let corner = |k: usize| {
                        first
                            + (0..3)
                                .filter(|d| k >> d & 1 == 1)
                                .map(|d| steps[d])
                                .sum::<usize>()
                    };
                    let inside = (0..8).filter(|k| over(corner(*k)) > 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    for (w, way) in WAYS.iter().enumerate() {
                        let mut corners = [first; 4];
                        for (k, d) in way.iter().enumerate() {
                            corners[k + 1] = corners[k] + steps[*d];
                        }
                        // the last three ways are the mirror images of the first ones
                        if w > 2 {
                            corners.swap(1, 2);
                        }
                        cut(corners, &over, &mut cross, &mut triangles);
                    }
                }
            }
        }
        (points, triangles)
    })
}

/// Adds the triangles of a pyramid, with their outside where the function is less.
fn cut(
    corners: [usize; 4],
    over: &impl Fn(usize) -> f32,
    cross: &mut impl FnMut(usize, usize) -> u32,
    triangles: &mut Vec<[u32; 3]>,
) {
    // those inside go first, and each change of places turns it into its mirror image
    let mut order = corners;
    let mut turned = false;
    let mut inside = 0;
    for k in 0..4 {
        if over(order[k]) > 0.0 {
            if k != inside {
                order.swap(k, inside);
                turned = !turned;
            }
            inside += 1;
        }
    }
    let [a, b, c, d] = order;
    let mut add = |mut corners: [u32; 3]| {
        if turned {
            corners.swap(1, 2);
        }
        let [p, q, r] = corners;
        if p != q && q != r && r != p {
            triangles.push(corners);
        }
    };
    match inside {
        1 => add([cross(a, b), cross(a, c), cross(a, d)]),
        2 => {
            let sides = [cross(a, c), cross(a, d), cross(b, d), cross(b, c)];
            add([sides[0], sides[1], sides[2]]);
            add([sides[0], sides[2], sides[3]]);
        }
        3 => add([cross(a, d), cross(b, d), cross(c, d)]),
        _ => {}
    }
}
