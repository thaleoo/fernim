//! Where the atoms of a molecule go on the plane, with bonds of length 1.

use crate::smiles::{Bond, BondKind};
use glam::Vec2;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

/// The other ends of the bonds of each atom, with their number.
pub(crate) fn neighbors(count: usize, bonds: &[Bond]) -> Vec<Vec<(usize, usize)>> {
    let mut all = vec![Vec::new(); count];
    for (k, bond) in bonds.iter().enumerate() {
        let [a, b] = bond.atoms;
        all[a].push((b, k));
        all[b].push((a, k));
    }
    all
}

/// The smallest rings, each one with its atoms in order.
pub(crate) fn rings(count: usize, bonds: &[Bond]) -> Vec<Vec<usize>> {
    let near = neighbors(count, bonds);
    // the shortest way back to each bond without it
    let mut all: Vec<Vec<usize>> = Vec::new();
    for (k, bond) in bonds.iter().enumerate() {
        let [from, to] = bond.atoms;
        let mut before = vec![usize::MAX; count];
        before[from] = from;
        let mut queue = VecDeque::from([from]);
        while let Some(i) = queue.pop_front() {
            for &(j, other) in &near[i] {
                if other != k && before[j] == usize::MAX {
                    before[j] = i;
                    queue.push_back(j);
                }
            }
        }
        if before[to] == usize::MAX {
            continue;
        }
        let mut ring = vec![to];
        while ring[ring.len() - 1] != from {
            ring.push(before[ring[ring.len() - 1]]);
        }
        all.push(ring);
    }
    all.sort_by_key(Vec::len);
    // those that are not made with smaller ones
    let bits = |ring: &[usize]| {
        let mut set = vec![false; bonds.len()];
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if let Some((_, k)) = near[*a].iter().find(|(j, _)| *j == b) {
                set[*k] = true;
            }
        }
        set
    };
    let mut base: Vec<(usize, Vec<bool>)> = Vec::new();
    all.retain(|ring| {
        let mut set = bits(ring);
        for (first, other) in &base {
            if set[*first] {
                set.iter_mut().zip(other).for_each(|(a, b)| *a ^= b);
            }
        }
        match set.iter().position(|b| *b) {
            Some(first) => {
                base.push((first, set));
                true
            }
            None => false,
        }
    });
    all
}

/// The ring with its first two atoms at `a` and `b`, on the left of the way from one to the other.
fn polygon(n: usize, a: Vec2, b: Vec2) -> Vec<Vec2> {
    let mut points = vec![a, b];
    let mut step = b - a;
    for _ in 2..n {
        step = Vec2::from_angle(TAU / n as f32).rotate(step);
        points.push(points[points.len() - 1] + step);
    }
    points
}

/// The place of each atom.
pub(crate) fn places(count: usize, bonds: &[Bond]) -> Vec<Vec2> {
    let near = neighbors(count, bonds);
    let rings = rings(count, bonds);
    let mut at: Vec<Option<Vec2>> = vec![None; count];
    let mut right = 0.0;
    for start in 0..count {
        if at[start].is_some() {
            continue;
        }
        // from where there are more rings, so that what hangs from them does not get in their way
        let of = |i: usize| rings.iter().filter(|ring| ring.contains(&i)).count();
        let start = (joined(start, &near).into_iter())
            .max_by_key(|i| (of(*i), std::cmp::Reverse(*i)))
            .unwrap_or(start);
        // each part of what is not joined goes after the one before
        let mut piece: Vec<Option<Vec2>> = vec![None; count];
        one_piece(start, bonds, &near, &rings, &mut piece);
        let all = || piece.iter().flatten();
        let left = all().fold(f32::MAX, |x, p| x.min(p.x));
        let middle = all().map(|p| p.y).sum::<f32>() / all().count() as f32;
        let shift = Vec2::new(right - left, -middle);
        for (to, from) in at.iter_mut().zip(&piece) {
            if let Some(p) = from {
                *to = Some(*p + shift);
            }
        }
        right += all().fold(f32::MIN, |x, p| x.max(p.x)) - left + 1.5;
    }
    let at: Vec<Vec2> = at.into_iter().map(Option::unwrap_or_default).collect();
    let middle = at.iter().sum::<Vec2>() / count.max(1) as f32;
    at.into_iter().map(|p| p - middle).collect()
}

/// All that can be reached from an atom.
fn joined(start: usize, near: &[Vec<(usize, usize)>]) -> Vec<usize> {
    let mut all = vec![start];
    let mut i = 0;
    while let Some(&atom) = all.get(i) {
        for (other, _) in &near[atom] {
            if !all.contains(other) {
                all.push(*other);
            }
        }
        i += 1;
    }
    all
}

fn one_piece(
    start: usize,
    bonds: &[Bond],
    near: &[Vec<(usize, usize)>],
    rings: &[Vec<usize>],
    at: &mut [Option<Vec2>],
) {
    at[start] = Some(Vec2::ZERO);
    let mut queue = VecDeque::from([start]);
    let mut done = vec![false; rings.len()];
    place_rings(
        start,
        Vec2::from_angle(-PI / 6.0),
        rings,
        &mut done,
        at,
        &mut queue,
    );
    while let Some(i) = queue.pop_front() {
        let here = at[i].unwrap_or_default();
        let angle = |j: usize| at[j].map(|p| (p - here).to_angle());
        let mut taken: Vec<f32> = near[i].iter().filter_map(|n| angle(n.0)).collect();
        let left: Vec<usize> = near[i]
            .iter()
            .map(|n| n.0)
            .filter(|j| at[*j].is_none())
            .collect();
        if left.is_empty() {
            continue;
        }
        taken.sort_by(f32::total_cmp);
        let kinds = near[i].iter().map(|n| bonds[n.1].kind);
        let double = kinds.clone().filter(|k| *k == BondKind::Double).count();
        let is_straight =
            near[i].len() == 2 && (double == 2 || kinds.clone().any(|k| k == BondKind::Triple));
        let mut options: Vec<Vec<f32>> = Vec::new();
        match taken[..] {
            [] if left.len() == 1 => options.push(vec![PI / 6.0]),
            [] if left.len() == 2 && is_straight => options.push(vec![0.0, PI]),
            [] if left.len() == 2 => options.push(vec![-5.0 * PI / 6.0, -PI / 6.0]),
            [] => {
                let step = TAU / left.len() as f32;
                options.push(
                    (0..left.len())
                        .map(|k| PI / 2.0 + step * k as f32)
                        .collect(),
                );
            }
            [from] if left.len() == 1 && is_straight => options.push(vec![from + PI]),
            [from] if left.len() == 1 => {
                options.extend([from + TAU / 3.0, from - TAU / 3.0].map(|a| vec![a]));
            }
            _ => {
                // in the widest gap
                let gaps = (0..taken.len()).map(|k| {
                    let next = if k + 1 < taken.len() {
                        taken[k + 1]
                    } else {
                        taken[0] + TAU
                    };
                    (taken[k], next - taken[k])
                });
                let widest = gaps.fold((0.0, 0.0), |a, b| if b.1 > a.1 + 1e-3 { b } else { a });
                let step = widest.1 / (left.len() + 1) as f32;
                options.push(
                    (1..=left.len())
                        .map(|k| widest.0 + step * k as f32)
                        .collect(),
                );
            }
        }
        // the one that is farthest from the rest
        let room = |angles: &Vec<f32>| {
            let ends = angles.iter().map(|a| here + Vec2::from_angle(*a));
            let far = |p: Vec2| {
                at.iter()
                    .flatten()
                    .map(|q| 1.0 / (p.distance_squared(*q) + 0.01))
                    .sum::<f32>()
            };
            ends.map(far).sum::<f32>()
        };
        let mut best = options.swap_remove(0);
        for other in options {
            if room(&other) < room(&best) - 1e-3 {
                best = other;
            }
        }
        for (j, angle) in left.into_iter().zip(best) {
            let out = Vec2::from_angle(angle);
            at[j] = Some(here + out);
            queue.push_back(j);
            place_rings(j, out, rings, &mut done, at, &mut queue);
        }
    }
}

/// Places the rings that `i` is in, and those that share atoms with them, away from where it was
/// reached.
fn place_rings(
    i: usize,
    out: Vec2,
    rings: &[Vec<usize>],
    done: &mut [bool],
    at: &mut [Option<Vec2>],
    queue: &mut VecDeque<usize>,
) {
    let mut next: VecDeque<(usize, usize, Vec2)> = VecDeque::new();
    if let Some(k) = (0..rings.len()).find(|k| !done[*k] && rings[*k].contains(&i)) {
        next.push_back((k, i, out));
    }
    while let Some((k, from, out)) = next.pop_front() {
        if std::mem::replace(&mut done[k], true) {
            continue;
        }
        let ring = &rings[k];
        let n = ring.len();
        // an edge that is already there, or only the atom
        let edge = (0..n).find(|&e| at[ring[e]].is_some() && at[ring[(e + 1) % n]].is_some());
        let (first, points) = match edge {
            Some(e) => {
                let ends = [ring[e], ring[(e + 1) % n]].map(|j| at[j].unwrap_or_default());
                let one = polygon(n, ends[0], ends[1]);
                // the side where there is nothing yet
                let across = (ends[1] - ends[0]).perp().normalize_or_zero();
                let mirror = |p: Vec2| p - 2.0 * (p - ends[0]).dot(across) * across;
                let other: Vec<Vec2> = one.iter().map(|p| mirror(*p)).collect();
                let crowd = |points: &[Vec2]| {
                    let near = |p: &Vec2| {
                        at.iter()
                            .flatten()
                            .map(|q| 1.0 / (p.distance_squared(*q) + 0.01))
                            .sum::<f32>()
                    };
                    points[2..].iter().map(near).sum::<f32>()
                };
                (
                    e,
                    if crowd(&one) <= crowd(&other) {
                        one
                    } else {
                        other
                    },
                )
            }
            None => {
                let e = ring.iter().position(|j| *j == from).unwrap_or(0);
                let here = at[from].unwrap_or_default();
                let inside = PI * (1.0 - 2.0 / n as f32);
                let step = Vec2::from_angle(-inside / 2.0).rotate(out);
                (e, polygon(n, here, here + step))
            }
        };
        for (step, p) in points.into_iter().enumerate() {
            let j = ring[(first + step) % n];
            if at[j].is_none() {
                at[j] = Some(p);
                queue.push_back(j);
            }
        }
        if !queue.contains(&from) {
            queue.push_back(from);
        }
        let middle = ring.iter().filter_map(|j| at[*j]).sum::<Vec2>() / n as f32;
        // those that share an edge before those that share only an atom
        let mut others: Vec<(usize, usize, usize)> = (0..rings.len())
            .filter(|o| !done[*o])
            .filter_map(|o| {
                let mut shared = rings[o].iter().filter(|j| ring.contains(j));
                let one = *shared.next()?;
                Some((shared.count(), o, one))
            })
            .collect();
        others.sort_by_key(|o| std::cmp::Reverse(o.0));
        for (_, o, one) in others {
            let out = (at[one].unwrap_or_default() - middle).normalize_or_zero();
            next.push_back((o, one, out));
        }
    }
}
