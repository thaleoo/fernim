//! [`struct@RubikCube`] and [`struct@Twist`].

use crate::moves::{Face, IntoMoves, Layers, Move, Moves};
use fernim_core::anim::Animation;
use fernim_core::item::{Cube, Kept, Square, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::BLACK;
use fernim_core::math::rate::{Rate, linear, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::{Mat3, Vec3};
use std::f32::consts::FRAC_PI_2;

/// The colors of the faces, in the order of [`Face::ALL`].
const COLORS: [[u8; 3]; 6] = [
    [0xF5, 0xF5, 0xF5],
    [0xFF, 0xD5, 0x00],
    [0xFF, 0x58, 0x00],
    [0xC4, 0x1E, 0x3A],
    [0x00, 0x9E, 0x60],
    [0x00, 0x51, 0xBA],
];

/// A turn as whole numbers, by rows.
type Turn = [[i32; 3]; 3];

/// A small cube.
#[derive(Clone, Debug, PartialEq)]
struct Cubie {
    /// Where it is, twice as far from the middle as it is in cubies, so that it is a whole number.
    at: [i32; 3],
    /// Where it was when the cube was solved.
    home: [i32; 3],
    /// How it has turned since then.
    turn: Turn,
}

fn applied(turn: &Turn, v: [i32; 3]) -> [i32; 3] {
    turn.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

fn both(after: &Turn, before: &Turn) -> Turn {
    let part = |i: usize, j: usize| (0..3).map(|k| after[i][k] * before[k][j]).sum();
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| part(i, j)))
}

/// A quarter of a turn around an axis, counterclockwise as it is seen from its end.
fn quarter(axis: usize) -> Turn {
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut turn = [[0; 3]; 3];
    turn[axis][axis] = 1;
    turn[b][a] = 1;
    turn[a][b] = -1;
    turn
}

/// A cube of Rubik with as many small cubes on a side as it is told.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_rubik::{Face, RubikCube, Twist};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.set_camera(Camera::default().orbit(35.0 * DEGREES, 62.0 * DEGREES));
/// // as it is before the last step, and that step
/// let last = "R U R' U R U2 R'";
/// let cube = sc.add(RubikCube(3).before(last));
/// sc.play(Twist(cube, last));
/// assert!(sc.get(cube).is_solved());
/// assert_eq!(sc.get(cube).face(Face::Up).len(), 9);
/// ```
///
/// Up is [`OUT`](fernim_core::math::consts::OUT), the right is `RIGHT`, and the front looks `DOWN`,
/// so it is seen with the camera tilted, as any solid. White is up and green is at the front. It is 3
/// units wide unless [`side`](Self::side) says otherwise, and it can be moved, turned and scaled as
/// any item, also while it is twisted.
///
/// Each small cube is a child, with its stickers.
#[derive(Clone, Debug, PartialEq, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct RubikCube {
    size: usize,
    side: f32,
    cubies: Vec<Cubie>,
    colors: [Color; 6],
    /// Its marks are the middle, and the places as far from it as half of a small cube along each
    /// axis.
    root: VItem,
}

impl RubikCube {
    /// A solved cube with `size` small cubes on each side.
    ///
    /// # Panics
    ///
    /// If `size` is 0 or more than 20.
    #[track_caller]
    pub fn new(size: usize) -> Self {
        assert!(
            (1..=20).contains(&size),
            "fernim: a cube of Rubik has from 1 to 20 small cubes on a side, not {size}"
        );
        let last = size as i32 - 1;
        let places = || (0..size as i32).map(move |i| 2 * i - last);
        let all =
            places().flat_map(|x| places().flat_map(move |y| places().map(move |z| [x, y, z])));
        // those inside are never seen
        let seen = all.filter(|at| at.iter().any(|c| c.abs() == last));
        let cubies = seen.map(|at| Cubie {
            at,
            home: at,
            turn: [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        });
        let mut cube = Self {
            size,
            side: 3.0,
            cubies: cubies.collect(),
            colors: COLORS.map(|rgb| {
                let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
                Color(r, g, b, 1.0)
            }),
            root: VItem::empty(),
        };
        cube.draw();
        cube
    }

    /// Sets how long its side is (default `3.0`).
    pub fn side(mut self, length: f32) -> Self {
        self.side = length;
        self.draw();
        self
    }

    /// Sets the colors of the faces: up, down, left, right, front and back.
    pub fn colors(mut self, colors: [Color; 6]) -> Self {
        self.colors = colors;
        self.draw();
        self
    }

    /// The cube after some moves.
    ///
    /// # Panics
    ///
    /// If it is a text and something in it is not a move.
    #[track_caller]
    pub fn after(mut self, moves: impl IntoMoves) -> Self {
        for m in moves.into_moves().iter() {
            self.apply(m);
        }
        self
    }

    /// The cube that some moves solve, if it was solved.
    ///
    /// # Panics
    ///
    /// If it is a text and something in it is not a move.
    #[track_caller]
    pub fn before(self, moves: impl IntoMoves) -> Self {
        self.after(moves.into_moves().inverse())
    }

    fn draw(&mut self) {
        // half of a small cube
        let unit = self.side / (2 * self.size) as f32;
        let small = |cubie: &Cubie| {
            let at = Vec3::from(cubie.home.map(|c| c as f32)) * unit;
            let mut body = Cube::new(unit * 1.94).fill(BLACK, 1.0).shine(0.2).build();
            body.shift(at);
            let mut parts = vec![body];
            for (face, color) in Face::ALL.into_iter().zip(self.colors) {
                let (axis, way) = face.out();
                if cubie.home[axis] != way * (self.size as i32 - 1) {
                    continue;
                }
                let mut sticker = Cube::new(unit * 1.66).fill(color, 1.0).shine(0.3).build();
                sticker.stretch(0.03, axis);
                let mut out = [0.0; 3];
                out[axis] = way as f32 * unit * 0.965;
                sticker.shift(at + Vec3::from(out));
                parts.push(sticker);
            }
            // it is drawn where it was at the start, and it has turned since then
            let mut all = VItem::group(parts);
            let [a, b, c] = cubie.turn.map(|row| Vec3::from(row.map(|x| x as f32)));
            all.map_points(&|p| Vec3::new(a.dot(p), b.dot(p), c.dot(p)));
            all
        };
        let mut root = VItem::group(self.cubies.iter().map(small).collect());
        root.marks = vec![Vec3::ZERO, Vec3::X * unit, Vec3::Y * unit, Vec3::Z * unit];
        self.root = Kept::redrawn(&self.root, root);
    }

    /// Whether a move turns this cubie.
    fn turns(&self, m: Move, cubie: &Cubie) -> bool {
        let (axis, way) = m.face.out();
        let last = self.size as i32 - 1;
        // how many layers there are between it and the face
        let deep = (last - cubie.at[axis] * way) / 2;
        match m.layers {
            Layers::Outer(n) => deep < n as i32,
            Layers::Inner => deep > 0 && deep < last,
            Layers::All => true,
        }
    }

    /// Turns the drawing of what `m` moves by a part of the move.
    fn turn_drawing(&mut self, m: Move, part: f32) {
        let Some(&[center, x, y, z]) = self.root.marks.first_chunk() else {
            return; // it has turned into something else
        };
        let (axis, way) = m.face.out();
        let angle = -(m.quarters * way) as f32 * FRAC_PI_2 * part;
        let mut unit = Vec3::ZERO;
        unit[axis] = 1.0;
        // in the space of the cube, whatever has been done to it
        let space = Mat3::from_cols(x - center, y - center, z - center);
        let turn = space * Mat3::from_axis_angle(unit, angle) * space.inverse();
        if !turn.is_finite() {
            return;
        }
        let moving: Vec<bool> = self.cubies.iter().map(|c| self.turns(m, c)).collect();
        for (v, _) in self
            .root
            .children
            .iter_mut()
            .zip(moving)
            .filter(|(_, is)| *is)
        {
            v.map_points(&|p| center + turn * (p - center));
        }
    }

    /// Does a move.
    fn apply(&mut self, m: Move) {
        self.turn_drawing(m, 1.0);
        let (axis, way) = m.face.out();
        let one = quarter(axis);
        for _ in 0..(-(m.quarters * way)).rem_euclid(4) {
            let moving: Vec<bool> = self.cubies.iter().map(|c| self.turns(m, c)).collect();
            for (c, _) in self.cubies.iter_mut().zip(moving).filter(|(_, is)| *is) {
                c.at = applied(&one, c.at);
                c.turn = both(&one, &c.turn);
            }
        }
    }

    /// How many small cubes there are on a side.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The faces that the stickers of a face come from, by rows, as it is seen from outside. Up is
    /// seen from the front, and down too.
    pub fn face(&self, face: Face) -> Vec<Face> {
        let (axis, way) = face.out();
        let last = self.size as i32 - 1;
        // to the right and up, as it is seen
        let (right, up): ([i32; 3], [i32; 3]) = match face {
            Face::Up => ([1, 0, 0], [0, 1, 0]),
            Face::Down => ([1, 0, 0], [0, -1, 0]),
            Face::Front => ([1, 0, 0], [0, 0, 1]),
            Face::Back => ([-1, 0, 0], [0, 0, 1]),
            Face::Right => ([0, 1, 0], [0, 0, 1]),
            Face::Left => ([0, -1, 0], [0, 0, 1]),
        };
        let mut out = [0; 3];
        out[axis] = way;
        let mut stickers = Vec::with_capacity(self.size * self.size);
        for row in 0..self.size as i32 {
            for column in 0..self.size as i32 {
                let (u, v) = (2 * column - last, last - 2 * row);
                let at = [0, 1, 2].map(|i| out[i] * last + right[i] * u + up[i] * v);
                let cubie = self.cubies.iter().find(|c| c.at == at);
                let cubie = cubie.expect("there is one at each place");
                // which way that sticker looked at the start
                let was = |f: &&Face| {
                    let (axis, way) = f.out();
                    let mut one = [0; 3];
                    one[axis] = way;
                    applied(&cubie.turn, one) == out
                };
                stickers.push(*Face::ALL.iter().find(was).expect("one of the six"));
            }
        }
        stickers
    }

    /// Whether each face has only one color, however the whole cube is turned.
    pub fn is_solved(&self) -> bool {
        Face::ALL.iter().all(|&face| {
            let stickers = self.face(face);
            stickers.iter().all(|s| *s == stickers[0])
        })
    }

    /// The six faces flat, as a cross with each sticker `side` wide: the front in the middle, and
    /// the back at the right end. It is a group with a child for each face, in the order of
    /// [`Face::ALL`], with its stickers by rows.
    ///
    /// ```
    /// use fernim_rubik::RubikCube;
    ///
    /// let net = RubikCube(3).after("R U").net(0.4);
    /// assert_eq!(net.children.len(), 6);
    /// ```
    pub fn net(&self, side: f32) -> VItem {
        let n = self.size as f32;
        let faces = Face::ALL.map(|face| {
            let (column, row) = match face {
                Face::Up => (0.0, 1.0),
                Face::Down => (0.0, -1.0),
                Face::Left => (-1.0, 0.0),
                Face::Front => (0.0, 0.0),
                Face::Right => (1.0, 0.0),
                Face::Back => (2.0, 0.0),
            };
            let middle = Vec3::new(column - 0.5, row, 0.0) * (n + 0.25) * side;
            let sticker = |(i, from): (usize, Face)| {
                let color = self.colors[Face::ALL.iter().position(|f| *f == from).unwrap_or(0)];
                let (x, y) = ((i % self.size) as f32, (i / self.size) as f32);
                let at = Vec3::new(x - (n - 1.0) / 2.0, (n - 1.0) / 2.0 - y, 0.0);
                let square = Square::new(side * 0.94).fill(color, 1.0);
                let mut square = square.stroke(BLACK, 0.0).build();
                square.shift(middle + at * side);
                square
            };
            VItem::group(
                self.face(face)
                    .into_iter()
                    .enumerate()
                    .map(sticker)
                    .collect(),
            )
        });
        VItem::group(faces.into())
    }

    /// The child of the small cube that is now at a place, from 0 on, from the left, from the front
    /// and from below. `None` if it is out of the cube, or inside and not drawn.
    pub fn cubie_at(&self, x: usize, y: usize, z: usize) -> Option<usize> {
        let last = self.size as i32 - 1;
        let at = [x, y, z].map(|c| 2 * c as i32 - last);
        self.cubies.iter().position(|c| c.at == at)
    }
}

/// The parts of a [`RubikCube`](struct@RubikCube) in a scene.
pub trait RubikHandleExt {
    /// The small cube of a child, which [`cubie_at`](RubikCube::cubie_at) tells.
    fn cubie(self, child: usize) -> Target<VItem>;
}

impl RubikHandleExt for Handle<RubikCube> {
    fn cubie(self, child: usize) -> Target<VItem> {
        self.part(&[child])
    }
}

/// Does some moves on a [`RubikCube`](struct@RubikCube), one after another.
///
/// Each one takes 0.4 seconds, or what [`each`](Self::each) says, and half a turn takes half as much
/// again. [`turn_times`](Self::turn_times) has the instants when they start, for a sound.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Twist {
    target: Target<RubikCube>,
    moves: Moves,
    each: f32,
}

impl Twist {
    /// Does `moves` on `cube`: [`Moves`], or a text such as `"R U R' U'"`.
    ///
    /// # Panics
    ///
    /// If it is a text and something in it is not a move.
    #[track_caller]
    pub fn new(cube: impl IntoTarget<Item = RubikCube>, moves: impl IntoMoves) -> Self {
        Self {
            target: cube.into_target(),
            moves: moves.into_moves(),
            each: 0.4,
        }
    }

    /// Sets how long a quarter of a turn takes, in seconds (default `0.4`).
    pub fn each(mut self, seconds: f32) -> Self {
        self.each = seconds;
        self
    }

    /// Sets how long all of them take, in seconds.
    pub fn duration(mut self, seconds: f32) -> Self {
        let all: f32 = self.moves.iter().map(share).sum();
        self.each = if all > 0.0 { seconds / all } else { 0.0 };
        self
    }

    /// When each move starts, in seconds from the start of the animation.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_rubik::{RubikCube, Twist};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let cube = sc.add(RubikCube(3));
    /// let twist = Twist(cube, "R U2 F").each(0.5);
    /// assert_eq!(twist.turn_times(), [0.0, 0.5, 1.25]);
    /// sc.play(twist);
    /// ```
    pub fn turn_times(&self) -> Vec<f32> {
        let mut time = 0.0;
        let start = |m: Move| {
            let start = time;
            time += share(m) * self.each;
            start
        };
        self.moves.iter().map(start).collect()
    }
}

/// How long a move is, in quarters of a turn.
fn share(m: Move) -> f32 {
    if m.quarters == 2 { 1.5 } else { 1.0 }
}

impl Animation for Twist {
    fn duration(&self) -> f32 {
        self.moves.iter().map(share).sum::<f32>() * self.each
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let mut cube = rec.state(h).clone();
        let (starts, duration) = (self.turn_times(), self.duration());
        if self.moves.is_empty() {
            return;
        }
        // how it is before each move, and at the end
        let mut before = Vec::with_capacity(starts.len() + 1);
        for m in self.moves.iter() {
            before.push(cube.clone());
            cube.apply(m);
        }
        before.push(cube);
        let (moves, each) = (self.moves, self.each);
        rec.animate(h, 0.0, duration, Rate::new(linear), move |a: f32| {
            if a >= 1.0 {
                return before[moves.len()].clone();
            }
            let time = a * duration;
            let i = starts.partition_point(|s| *s <= time).max(1) - 1;
            let m = moves.0[i];
            let part = ((time - starts[i]) / (share(m) * each)).clamp(0.0, 1.0);
            let mut out = before[i].clone();
            out.turn_drawing(m, smooth(part));
            out
        });
    }
}

/// [`RubikCube::new`] without `::new`: a solved cube with `size` small cubes on each side.
#[allow(non_snake_case)]
#[track_caller]
pub fn RubikCube(size: usize) -> RubikCube {
    RubikCube::new(size)
}

/// [`Twist::new`] without `::new`: does `moves` on `cube`.
#[allow(non_snake_case)]
#[track_caller]
pub fn Twist(cube: impl IntoTarget<Item = RubikCube>, moves: impl IntoMoves) -> Twist {
    Twist::new(cube, moves)
}
