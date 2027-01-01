//! Where the atoms of a molecule go in space, in ångströms, from what is joined to what.
//!
//! Each bond is as long as the radii of its atoms, less if it is double, and the pairs of electrons of
//! each atom go as far from each other as they can. That gives how far apart are the atoms that are
//! one or two bonds away, which are springs, and the rest push each other. The springs settle in four
//! dimensions, where nothing is in the way, and then the fourth one is squeezed out.

use crate::layout::{neighbors, rings};
use crate::smiles::{Atom, Bond, BondKind, Hand};
use fernim_core::math::random::Random;
use glam::{Vec3, Vec4};
use std::collections::HashMap;

/// A molecule with all its hydrogens as atoms.
pub(crate) struct Whole {
    pub atoms: Vec<Atom>,
    pub bonds: Vec<Bond>,
    pub hands: Vec<Hand>,
    pub sides: Vec<(usize, usize, bool)>,
}

/// Two atoms that want to be this far apart.
struct Spring {
    ends: [usize; 2],
    length: f32,
    /// How hard it pulls.
    pull: f32,
}

/// The pairs of electrons around an atom, with an other atom or without.
#[derive(Clone, Copy, PartialEq)]
struct Pairs {
    all: usize,
    alone: usize,
}

/// The electrons in the outer shell, for the elements whose shape they tell.
fn outer(atom: &Atom) -> Option<i32> {
    match atom.element.group()? {
        group @ (1 | 2) => Some(group as i32),
        group @ 13..=18 if atom.element.number() > 2 => Some(group as i32 - 10),
        _ => None,
    }
}

type Near = Vec<Vec<(usize, usize)>>;

fn pairs(whole: &Whole, near: &Near, rings: &[Vec<usize>]) -> Vec<Pairs> {
    let has_double = |i: usize| {
        let mut of = near[i].iter().map(|n| whole.bonds[n.1].kind);
        of.any(|kind| kind != BondKind::Single)
    };
    let plain: Vec<Pairs> = (0..whole.atoms.len())
        .map(|i| {
            let atom = &whole.atoms[i];
            let orders = near[i].iter().map(|n| whole.bonds[n.1].kind.order() as i32);
            let left = outer(atom).map_or(0, |n| n - atom.charge - orders.sum::<i32>());
            let alone = (left.max(0) / 2) as usize;
            Pairs {
                all: near[i].len() + alone,
                alone,
            }
        })
        .collect();
    let flat = |i: usize| has_double(i) && plain[i].all == 3;
    plain
        .iter()
        .enumerate()
        .map(|(i, own)| {
            // the pair of a nitrogen next to a double bond takes part in it, and it is flat
            let in_flat_ring = || {
                let mut of = rings.iter().filter(|r| r.contains(&i) && r.len() < 7);
                of.any(|r| r.iter().all(|j| *j == i || flat(*j)))
            };
            let is_shared = match whole.atoms[i].element.symbol() {
                "N" => near[i].iter().any(|n| flat(n.0)) || in_flat_ring(),
                "O" | "S" => in_flat_ring(),
                _ => false,
            };
            if own.all == 4 && own.alone > 0 && is_shared {
                Pairs {
                    all: 3,
                    alone: own.alone - 1,
                }
            } else {
                *own
            }
        })
        .collect()
}

/// The angle between two bonds of an atom with these pairs, in degrees.
fn angle(atom: &Atom, pairs: Pairs, hydrogens: usize) -> f32 {
    let is_small = atom.element.period() < 3;
    match (pairs.all, pairs.alone) {
        (2, _) => 180.0,
        (3, 0) => 120.0,
        (3, _) => 118.0,
        // a pair without an atom takes more room, and in large atoms much more
        (4, 1) if is_small => 107.0,
        (4, 2) if is_small && hydrogens == 2 => 104.5,
        (4, 2) if is_small => 110.0,
        (4, 1 | 2) => 97.0,
        _ => 109.471,
    }
}

/// The places of five or more pairs around an atom.
fn sites(count: usize) -> Option<Vec<Vec3>> {
    let flat = |n: usize| {
        (0..n).map(move |k| {
            let (sin, cos) = (std::f32::consts::TAU * k as f32 / n as f32).sin_cos();
            Vec3::new(cos, sin, 0.0)
        })
    };
    // first those at the ends of the axis
    let axis = [Vec3::Z, -Vec3::Z];
    match count {
        5 => Some(axis.into_iter().chain(flat(3)).collect()),
        6 => Some(axis.into_iter().chain(flat(4)).collect()),
        7 => Some(axis.into_iter().chain(flat(5)).collect()),
        _ => None,
    }
}

/// How long a bond is.
fn length(whole: &Whole, bond: &Bond, is_even: bool) -> f32 {
    let [a, b] = bond.atoms.map(|i| whole.atoms[i].element.radius());
    let part = match bond.kind {
        // those of a ring in which the double bonds are shared by all are the same
        _ if is_even => 0.92,
        BondKind::Single => 1.0,
        BondKind::Double => 0.87,
        BondKind::Triple => 0.78,
    };
    (a + b) * part
}

/// The springs, and the groups of four atoms that are on a plane.
fn springs(
    whole: &Whole,
    near: &Near,
    rings: &[Vec<usize>],
    pairs: &[Pairs],
) -> (Vec<Spring>, Vec<[usize; 4]>) {
    let is_in = |ring: &Vec<usize>, a: usize, b: usize| {
        let place = |i: usize| ring.iter().position(|j| *j == i);
        let far = place(a).zip(place(b)).map(|(p, q)| p.abs_diff(q));
        far.is_some_and(|far| far == 1 || far + 1 == ring.len())
    };
    let is_double = |k: usize| whole.bonds[k].kind == BondKind::Double;
    let even: Vec<&Vec<usize>> = rings
        .iter()
        .filter(|ring| {
            let shares = |i: &usize| {
                let double = near[*i]
                    .iter()
                    .any(|n| is_double(n.1) && ring.contains(&n.0));
                double || pairs[*i].alone > 0
            };
            ring.len() < 7 && ring.iter().all(|i| pairs[*i].all == 3 && shares(i))
        })
        .collect();
    let lengths: Vec<f32> = whole
        .bonds
        .iter()
        .map(|bond| {
            let [a, b] = bond.atoms;
            length(whole, bond, even.iter().any(|ring| is_in(ring, a, b)))
        })
        .collect();
    let mut springs: Vec<Spring> = whole
        .bonds
        .iter()
        .zip(&lengths)
        .map(|(bond, length)| Spring {
            ends: bond.atoms,
            length: *length,
            pull: 1.0,
        })
        .collect();
    let mut across = |a: (usize, f32), b: (usize, f32), degrees: f32, pull: f32| {
        let cos = degrees.to_radians().cos();
        let length = (a.1 * a.1 + b.1 * b.1 - 2.0 * a.1 * b.1 * cos)
            .max(0.0)
            .sqrt();
        springs.push(Spring {
            ends: [a.0, b.0],
            length,
            pull,
        });
    };
    for (i, around) in near.iter().enumerate() {
        let ends: Vec<(usize, f32)> = around.iter().map(|n| (n.0, lengths[n.1])).collect();
        if let Some(sites) = sites(pairs[i].all) {
            // the pairs that are alone go where they have more room: in the plane if there are five,
            // and at the axis if there are six
            let alone = pairs[i].alone;
            let free: Vec<Vec3> = match pairs[i].all {
                5 => sites[..5 - alone.min(3)].to_vec(),
                6 if alone < 3 => sites[alone..].to_vec(),
                count => sites[..count - alone.min(count)].to_vec(),
            };
            // the smallest atoms go at the axis
            let mut order: Vec<usize> = (0..ends.len()).collect();
            let size = |k: &usize| {
                let element = whole.atoms[ends[*k].0].element;
                (element.symbol() == "H", (element.radius() * 100.0) as i32)
            };
            order.sort_by_key(size);
            for (p, a) in order.iter().enumerate() {
                for (q, b) in order.iter().enumerate().skip(p + 1) {
                    let (Some(from), Some(to)) = (free.get(p), free.get(q)) else {
                        continue;
                    };
                    let degrees = from.dot(*to).clamp(-1.0, 1.0).acos().to_degrees();
                    across(ends[*a], ends[*b], degrees, 1.0);
                }
            }
            continue;
        }
        let hydrogens = (ends.iter())
            .filter(|e| whole.atoms[e.0].element.symbol() == "H")
            .count();
        let ideal = angle(&whole.atoms[i], pairs[i], hydrogens);
        // in a small ring it is that of the ring
        let mut of_ring: Vec<((usize, usize), f32)> = Vec::new();
        for p in 0..ends.len() {
            for q in p + 1..ends.len() {
                let mut of = rings.iter();
                let ring = of.find(|r| is_in(r, i, ends[p].0) && is_in(r, i, ends[q].0));
                if let Some(ring) = ring.filter(|r| r.len() < 7) {
                    let inside = 180.0 - 360.0 / ring.len() as f32;
                    // one that is not flat is a little less
                    let inside = if pairs[i].all == 4 && ring.len() == 5 {
                        104.0
                    } else {
                        inside.min(ideal)
                    };
                    of_ring.push(((p, q), inside));
                }
            }
        }
        let rest = if pairs[i].all == 3 && ends.len() == 3 && !of_ring.is_empty() {
            let taken: f32 = of_ring.iter().map(|r| r.1).sum();
            (360.0 - taken) / (3 - of_ring.len()).max(1) as f32
        } else {
            ideal
        };
        let is_strained = of_ring.iter().any(|r| r.1 < 100.0);
        for p in 0..ends.len() {
            for q in p + 1..ends.len() {
                let ring = of_ring.iter().find(|r| r.0 == (p, q));
                let (degrees, pull) = match ring {
                    Some(ring) => (ring.1, 1.0),
                    None if is_strained && pairs[i].all == 4 => (116.0, 0.2),
                    None => (rest, 1.0),
                };
                across(ends[p], ends[q], degrees, pull);
            }
        }
    }
    let mut planes: Vec<[usize; 4]> = Vec::new();
    for (i, around) in near.iter().enumerate() {
        if let ([a, b, c], 3) = (&around[..], pairs[i].all) {
            planes.push([i, a.0, b.0, c.0]);
        }
    }
    for ring in rings {
        if ring.len() < 7 && ring.iter().all(|i| pairs[*i].all == 3) {
            let n = ring.len();
            planes.extend((0..n).map(|k| [0, 1, 2, 3].map(|by| ring[(k + by) % n])));
        }
    }
    // what is at both ends of a double bond is on the same plane
    for (k, bond) in whole.bonds.iter().enumerate() {
        let [a, b] = bond.atoms;
        let is_carbonyl = |c: usize| near[c].iter().any(|n| is_double(n.1));
        let is_amide = |n: usize, c: usize| {
            whole.atoms[n].element.symbol() == "N" && pairs[n].alone == 0 && is_carbonyl(c)
        };
        let is_stiff = is_double(k) || is_amide(a, b) || is_amide(b, a);
        let in_ring = rings.iter().any(|r| r.len() < 8 && is_in(r, a, b));
        if !is_stiff || in_ring || pairs[a].all != 3 || pairs[b].all != 3 {
            continue;
        }
        let others = |i: usize, not: usize| -> Vec<(usize, f32)> {
            let of = near[i].iter().filter(|n| n.0 != not);
            of.map(|n| (n.0, lengths[n.1])).collect()
        };
        let (at_a, at_b) = (others(a, b), others(b, a));
        // the first of each end are on the same side, or not
        let told = at_a.iter().enumerate().find_map(|(p, x)| {
            let side = |end: usize, other: usize| {
                let mut of = whole.sides.iter().filter(|s| (s.0, s.1) == (end, other));
                of.next().map(|s| s.2)
            };
            let up = side(a, x.0)?;
            let (q, other) = at_b
                .iter()
                .enumerate()
                .find_map(|(q, y)| Some((q, side(b, y.0)?)))?;
            Some((up == other) == (p == q))
        });
        // the largest ones apart, if it is not told
        let largest = |of: &[(usize, f32)]| {
            let size = |x: &(usize, f32)| (near[x.0].len(), whole.atoms[x.0].element.number());
            (0..of.len()).max_by_key(|p| size(&of[*p])).unwrap_or(0)
        };
        let same = told.unwrap_or(largest(&at_a) != largest(&at_b));
        for (p, x) in at_a.iter().enumerate() {
            for (q, y) in at_b.iter().enumerate() {
                let is_same = (p == q) == same;
                planes.push([a, b, x.0, y.0]);
                // on the plane, with the bond along the first axis
                let (sin, cos) = 60.0_f32.to_radians().sin_cos();
                let across = if is_same {
                    (x.1 - y.1) * sin
                } else {
                    (x.1 + y.1) * sin
                };
                let along = lengths[k] + (x.1 + y.1) * cos;
                springs.push(Spring {
                    ends: [x.0, y.0],
                    length: along.hypot(across),
                    pull: 0.5,
                });
            }
        }
    }
    (springs, planes)
}

/// How many bonds there are between any two atoms, up to 3, by rows.
fn apart(near: &Near) -> Vec<u8> {
    let n = near.len();
    let mut far = vec![4_u8; n * n];
    for start in 0..n {
        let mut level = vec![start];
        for step in 0..4 {
            let mut next = Vec::new();
            for i in level {
                let own = &mut far[start * n + i];
                if *own > step {
                    *own = step;
                    next.extend(near[i].iter().map(|n| n.0));
                }
            }
            level = next;
        }
    }
    far
}

/// The volume of the box of three sides.
fn volume([a, b, c]: [Vec3; 3]) -> f32 {
    a.cross(b).dot(c)
}

/// The place of each atom, around the origin, with the longest side of the molecule along the first
/// axis and the shortest one along the third.
pub(crate) fn places(whole: &Whole) -> Vec<Vec3> {
    let n = whole.atoms.len();
    let near = neighbors(n, &whole.bonds);
    let rings = rings(n, &whole.bonds);
    let pairs = pairs(whole, &near, &rings);
    let (springs, planes) = springs(whole, &near, &rings, &pairs);
    let far = apart(&near);
    // what is at both ends of a bond that turns is not in front of each other: it is a sixth of a turn
    // away at least
    let mut turned: HashMap<[usize; 2], f32> = HashMap::new();
    for bond in &whole.bonds {
        let [a, b] = bond.atoms;
        if pairs[a].all != 4 || pairs[b].all != 4 {
            continue;
        }
        let long = |i: usize, j: usize| {
            [i, j]
                .map(|k| whole.atoms[k].element.radius())
                .iter()
                .sum::<f32>()
        };
        // of an angle of 109.5 degrees, along the bond and away from it
        let (along, away) = (1.0 / 3.0, 0.9428);
        for x in near[a].iter().map(|n| n.0).filter(|x| *x != b) {
            for y in near[b].iter().map(|n| n.0).filter(|y| *y != a && *y != x) {
                let (p, q) = (long(a, x), long(b, y));
                let far = long(a, b) + (p + q) * along;
                let (p, q) = (p * away, q * away);
                let least = (far * far + p * p + q * q - p * q).sqrt();
                turned.insert([x.min(y), x.max(y)], least);
            }
        }
    }
    // how near two atoms that are not joined can be
    let mut pushes: Vec<([usize; 2], f32)> = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            if far[i * n + j] < 3 {
                continue;
            }
            let reach = whole.atoms[i].element.reach() + whole.atoms[j].element.reach();
            let part = if far[i * n + j] == 3 { 0.8 } else { 0.95 };
            let least = turned.get(&[i, j]).copied().unwrap_or(reach * part);
            pushes.push(([i, j], least));
        }
    }
    let mut hands: Vec<([usize; 4], f32)> = Vec::new();
    for hand in &whole.hands {
        let others: Vec<usize> = hand.around.iter().flatten().copied().collect();
        let mut hydrogens = (near[hand.center].iter().map(|n| n.0)).filter(|j| !others.contains(j));
        let around = hand.around.map(|end| end.or_else(|| hydrogens.next()));
        let [Some(_), Some(a), Some(b), Some(c)] = around else {
            continue;
        };
        hands.push((
            [hand.center, a, b, c],
            if hand.is_clockwise { 1.0 } else { -1.0 },
        ));
    }
    let force = Forces {
        springs: &springs,
        planes: &planes,
        pushes: &pushes,
        hands: &hands,
    };
    let mut random = Random::new(17);
    let mut best: Option<(f32, Vec<Vec4>)> = None;
    for _ in 0..8 {
        let mut at = force.start(n, &mut random);
        // everything loose, then without the fourth dimension, and at the end only in three
        force.settle(&mut at, 300, 0.1, 0.0);
        force.settle(&mut at, 300, 0.5, 0.2);
        force.settle(&mut at, 300, 1.0, 2.0);
        at.iter_mut().for_each(|p| p.w = 0.0);
        force.settle(&mut at, 500, 1.0, 2.0);
        let strain = force.strain(&at);
        let is_better = best.as_ref().is_none_or(|b| strain < b.0);
        if is_better {
            best = Some((strain, at));
        }
        if best.as_ref().is_some_and(|b| b.0 < 0.0002 * n as f32) {
            break;
        }
    }
    let at = best.map_or(Vec::new(), |b| b.1);
    lay_down(at.into_iter().map(Vec4::truncate).collect())
}

struct Forces<'a> {
    springs: &'a [Spring],
    planes: &'a [[usize; 4]],
    pushes: &'a [([usize; 2], f32)],
    hands: &'a [([usize; 4], f32)],
}

/// How hard two atoms that are not joined push each other when they are too near.
const PUSH: f32 = 0.25;
/// How hard all of them do, so that what can turn goes where there is more room.
const ROOM: f32 = 0.02;

impl Forces<'_> {
    fn start(&self, n: usize, random: &mut Random) -> Vec<Vec4> {
        let wide = 1.5 * (n as f32).cbrt();
        let mut one = || random.uniform(-wide..=wide);
        (0..n)
            .map(|_| Vec4::new(one(), one(), one(), one()))
            .collect()
    }

    /// Lets it go where the forces take it, with friction.
    fn settle(&self, at: &mut [Vec4], steps: usize, push: f32, flat: f32) {
        let mut speed = vec![Vec4::ZERO; at.len()];
        let mut force = vec![Vec4::ZERO; at.len()];
        for _ in 0..steps {
            force.fill(Vec4::ZERO);
            for spring in self.springs {
                let [i, j] = spring.ends;
                let way = at[j] - at[i];
                let long = way.length().max(1e-6);
                let by = way * (spring.pull * (long - spring.length) / long);
                force[i] += by;
                force[j] -= by;
            }
            for ([i, j], least) in self.pushes {
                let way = at[*j] - at[*i];
                let long = way.length().max(1e-3);
                let near = (least - long).max(0.0) * PUSH;
                let by = way * (push * (near + ROOM / (long * long)) / long);
                force[*i] -= by;
                force[*j] += by;
            }
            let planes = self.planes.iter().map(|atoms| (*atoms, None));
            let hands = self.hands.iter().map(|(atoms, sign)| (*atoms, Some(sign)));
            for (atoms, sign) in planes.chain(hands) {
                let [o, a, b, c] = atoms.map(|i| at[i].truncate());
                let (a, b, c) = (a - o, b - o, c - o);
                let now = volume([a, b, c]);
                // of three sides of 1.4 as they are around a carbon it is about 2
                let least = 1.2;
                let by = match sign {
                    None => -0.1 * now,
                    Some(sign) => 0.3 * sign * (least - sign * now).max(0.0),
                };
                if by != 0.0 {
                    let by = [b.cross(c), c.cross(a), a.cross(b)].map(|v| v * by);
                    for (i, by) in atoms[1..].iter().zip(by) {
                        force[*i] += by.extend(0.0);
                        force[atoms[0]] -= by.extend(0.0);
                    }
                }
            }
            for (i, p) in at.iter_mut().enumerate() {
                force[i].w -= flat * p.w;
                speed[i] = (speed[i] + force[i] * 0.15).clamp_length_max(0.5) * 0.9;
                *p += speed[i];
            }
        }
    }

    /// How far it is from what it should be.
    fn strain(&self, at: &[Vec4]) -> f32 {
        let springs = self.springs.iter().map(|s| {
            let long = at[s.ends[0]].distance(at[s.ends[1]]);
            s.pull * (long - s.length).powi(2)
        });
        let pushes = self.pushes.iter().map(|([i, j], least)| {
            let near = least - at[*i].distance(at[*j]);
            PUSH * near.max(0.0).powi(2)
        });
        let wrong = self.hands.iter().map(|(atoms, sign)| {
            let [o, a, b, c] = atoms.map(|i| at[i].truncate());
            if sign * volume([a - o, b - o, c - o]) > 0.0 {
                0.0
            } else {
                100.0
            }
        });
        let planes = self.planes.iter().map(|atoms| {
            let [o, a, b, c] = atoms.map(|i| at[i].truncate());
            0.1 * volume([a - o, b - o, c - o]).powi(2)
        });
        springs.chain(pushes).chain(planes).chain(wrong).sum()
    }
}

/// Turns it so that its longest side is along the first axis and its shortest one along the third,
/// with its middle at the origin.
pub(crate) fn lay_down(mut at: Vec<Vec3>) -> Vec<Vec3> {
    if at.is_empty() {
        return at;
    }
    let middle = at.iter().sum::<Vec3>() / at.len() as f32;
    at.iter_mut().for_each(|p| *p -= middle);
    let first = farthest(&at);
    let flat: Vec<Vec3> = at.iter().map(|p| p.reject_from_normalized(first)).collect();
    let second = farthest(&flat);
    let second = second.reject_from_normalized(first).try_normalize();
    let second = second.unwrap_or_else(|| first.any_orthonormal_vector());
    let third = first.cross(second);
    at.iter()
        .map(|p| Vec3::new(p.dot(first), p.dot(second), p.dot(third)))
        .collect()
}

/// The way along which some points around the origin are farthest from it, by squares.
fn farthest(at: &[Vec3]) -> Vec3 {
    // from the point that is the farthest, applied again and again
    let start = at
        .iter()
        .copied()
        .max_by(|p, q| p.length().total_cmp(&q.length()));
    let mut way = start.and_then(Vec3::try_normalize).unwrap_or(Vec3::X);
    for _ in 0..200 {
        let next: Vec3 = at.iter().map(|p| *p * p.dot(way)).sum();
        way = next.try_normalize().unwrap_or(way);
    }
    way
}
