//! [`struct@GaltonBoard`]: balls that fall between pegs, and [`struct@DropBalls`], which lets them
//! fall.

use fernim_core::anim::Animation;
use fernim_core::item::{Circle, IntoPaint, Kept, Paint, Stroke, VItem};
use fernim_core::math::consts::{GRAY, YELLOW};
use fernim_core::math::random::Random;
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::Vec3;

/// The children of the root.
const BALLS: usize = 2;

/// A board with rows of pegs, over bins. Each ball goes to the left or to the right at each peg, so
/// how many there are in each bin is as a [`Binomial`](crate::Binomial) says.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::{DropBalls, GaltonBoard};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let board = GaltonBoard(8).on(&mut sc);
/// sc.play(FadeIn(board));
/// sc.play(DropBalls(board, 100, 7).duration(8.0)); // 100 balls, with the seed 7
/// assert_eq!(sc.get(board).counts().iter().sum::<usize>(), 100);
/// ```
///
/// It can be moved, turned and scaled as any item. Its parts are the pegs, the bins, and the balls
/// that have fallen, each one with a child for each of them.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct GaltonBoard {
    rows: usize,
    /// How many balls fit in a bin.
    fits: usize,
    chance: f32,
    ball: Paint,
    counts: Vec<usize>,
    /// Its marks are the lower left corner of the board, that place one unit of it to the right,
    /// and one up. A unit is what there is between two pegs.
    root: VItem,
}

impl GaltonBoard {
    /// A board with this many rows of pegs, and one more bin, 7 units high.
    ///
    /// # Panics
    ///
    /// If there are no rows.
    #[track_caller]
    pub fn new(rows: usize) -> Self {
        assert!(rows > 0, "fernim: a board needs some row of pegs");
        let mut board = Self {
            rows,
            fits: 40,
            chance: 0.5,
            ball: YELLOW.into_paint(),
            counts: vec![0; rows + 1],
            root: VItem::empty(),
        };
        board.draw(7.0);
        board
    }

    /// Sets how many balls fit in a bin, one over another (default `40`): the more of them, the
    /// smaller they are. More of them than that would go up among the pegs.
    ///
    /// # Panics
    ///
    /// If it is 0.
    #[track_caller]
    pub fn fits(mut self, balls: usize) -> Self {
        assert!(balls > 0, "fernim: some ball must fit in a bin");
        self.fits = balls;
        self
    }

    /// Sets how likely it is to go to the right at each peg (default `0.5`).
    ///
    /// # Panics
    ///
    /// If it is not from 0 to 1.
    #[track_caller]
    pub fn chance(mut self, right: f32) -> Self {
        assert!(
            (0.0..=1.0).contains(&right),
            "fernim: a probability goes from 0 to 1, got {right}"
        );
        self.chance = right;
        self
    }

    /// Sets the paint of the balls (default yellow).
    pub fn ball_color(mut self, paint: impl IntoPaint) -> Self {
        self.ball = paint.into_paint();
        self
    }

    /// Sets how high it is (default `7.0`).
    pub fn height(mut self, height: f32) -> Self {
        self.draw(height);
        self
    }

    /// How many balls there are in each bin, from the left.
    pub fn counts(&self) -> &[usize] {
        &self.counts
    }

    /// How high the bins are, and how high the balls start, in units of the board.
    fn heights(&self) -> (f32, f32) {
        let bins = 0.9 * self.rows as f32 + 1.0;
        (bins, bins + self.rows as f32 * ROW + 1.0)
    }

    /// The place of a point of the board.
    fn place(&self) -> Option<impl Fn(f32, f32) -> Vec3 + Copy + Send + Sync + 'static> {
        let &[corner, right, up] = self.root.marks.first_chunk()?;
        Some(move |x: f32, y: f32| corner + (right - corner) * x + (up - corner) * y)
    }

    fn draw(&mut self, height: f32) {
        let (bins, top) = self.heights();
        let unit = height / top;
        let width = (self.rows + 1) as f32;
        let corner = Vec3::new(-width / 2.0, -top / 2.0, 0.0) * unit;
        let old = std::mem::replace(&mut self.root, VItem::empty());
        self.root.marks = vec![corner, corner + Vec3::X * unit, corner + Vec3::Y * unit];
        let at = self.place().expect("they have just been set");
        let dot = |center: Vec3, radius: f32, paint: &Paint| ball(center, radius * unit, paint);
        let pegs = (0..self.rows).flat_map(|row| {
            let y = bins + (self.rows - row) as f32 * ROW;
            (0..=row).map(move |i| (width / 2.0 + i as f32 - row as f32 / 2.0, y))
        });
        let gray = GRAY.into_paint();
        let pegs = pegs.map(|(x, y)| dot(at(x, y), 0.09, &gray)).collect();
        let mut walls = VItem::empty();
        let mut line = |p: Vec3, q: Vec3| {
            walls.start_new_path(p).add_line_to(q).finish_path();
        };
        for i in 0..=self.rows + 1 {
            line(at(i as f32, 0.0), at(i as f32, bins));
        }
        line(at(0.0, 0.0), at(width, 0.0));
        walls.stroke = Stroke::new(GRAY, 2.0);
        let mut root = std::mem::replace(&mut self.root, VItem::empty());
        root.children = vec![VItem::group(pegs), walls, VItem::group(Vec::new())];
        self.root = Kept::redrawn(&old, root);
    }
}

/// How far apart the rows are.
const ROW: f32 = 0.9;

fn ball(center: Vec3, radius: f32, paint: &Paint) -> VItem {
    let circle = Circle::new(radius.max(1e-4)).fill(paint.clone(), 1.0);
    let mut circle = circle.stroke(paint.clone(), 0.0).build();
    circle.move_to(center);
    circle
}

/// Lets some balls fall through a [`GaltonBoard`](struct@GaltonBoard), one after another. More of
/// them later go over those that there are.
#[must_use = "it does nothing until it is played"]
pub struct DropBalls {
    target: Target<GaltonBoard>,
    balls: usize,
    random: Random,
    duration: f32,
}

impl DropBalls {
    /// Lets this many `balls` fall (10 s), each one as `seed` says: see
    /// [`Random`](struct@Random).
    pub fn new(board: impl IntoTarget<Item = GaltonBoard>, balls: usize, seed: u64) -> Self {
        Self {
            target: board.into_target(),
            balls,
            random: Random::new(seed),
            duration: 10.0,
        }
    }

    /// Sets how long all of them take, in seconds (default `10.0`). How fast each one falls goes
    /// with it.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

/// The way of a ball, in the coordinates of the board and in the time that it takes for a row.
struct Way {
    starts: f32,
    /// Where it is at the start, over each peg, and in its bin.
    x: Vec<f32>,
    bin: usize,
    /// Where it ends.
    height: f32,
}

impl Way {
    /// How long it takes, if the bins are this high.
    fn lasts(&self, bins: f32) -> f32 {
        let fall = (bins + BALL - self.height).max(0.0) / ROW;
        // when the last part of `at` gets there
        (self.x.len() - 1) as f32 + ((9.0 + 8.0 * fall).sqrt() - 3.0) / 4.0
    }

    /// Where it is, `t` after the start of the animation. `top` is the height of the first peg.
    fn at(&self, t: f32, top: f32) -> (f32, f32) {
        let t = t - self.starts;
        let rows = self.x.len() - 1;
        let row = t.floor() as usize;
        if row < rows {
            // a small hop from each peg to the next one
            let part = t - row as f32;
            let x = self.x[row] + (self.x[row + 1] - self.x[row]) * part;
            let y = top + ROW * (1.0 - row as f32) - ROW * part * (2.0 * part - 1.0);
            return (x, y + BALL);
        }
        let from = top + ROW * (1.0 - rows as f32) + BALL;
        let part = t - rows as f32;
        // it goes on with the speed that it has
        let y = from - ROW * part * (2.0 * part + 3.0);
        (self.x[rows], y.max(self.height))
    }
}

/// How far over a peg the middle of a ball is.
const BALL: f32 = 0.25;

impl Animation for DropBalls {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(mut self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let Some(place) = start.place() else {
            return; // it has turned into something else
        };
        let (bins, _) = start.heights();
        let top = bins + start.rows as f32 * ROW;
        let size = (bins - 0.3) / start.fits as f32;
        let radius = (size / 2.0).min(0.2);
        let (mut counts, width) = (start.counts.clone(), (start.rows + 1) as f32);
        let mut ways = Vec::with_capacity(self.balls);
        // with more than one of them in the air
        let apart = 1.0_f32.max(4.0 * start.rows as f32 / self.balls.max(1) as f32) * 0.5;
        for i in 0..self.balls {
            let mut bin = 0;
            let mut x = vec![width / 2.0, width / 2.0];
            for row in 1..=start.rows {
                bin += usize::from(self.random.chance(start.chance));
                x.push(width / 2.0 + bin as f32 - row as f32 / 2.0);
            }
            let height = size * counts[bin] as f32 + radius;
            counts[bin] += 1;
            ways.push(Way {
                starts: apart * i as f32,
                x,
                bin,
                height,
            });
        }
        let end = ways
            .iter()
            .map(|w| w.starts + w.lasts(bins))
            .fold(0.0, f32::max);
        // what is in the board already, and how large a ball is in the scene
        let unit = (place(1.0, 0.0) - place(0.0, 0.0)).length();
        let one = ball(Vec3::ZERO, radius * unit, &start.ball);
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let Some(balls) = out.root.children.get_mut(BALLS) else {
                return out;
            };
            for way in ways.iter().filter(|w| w.starts <= a * end) {
                let (x, mut y) = way.at(a * end, top);
                if a >= 1.0 {
                    y = way.height; // however the time was rounded
                }
                let mut ball = one.clone();
                ball.move_to(place(x, y));
                balls.children.push(ball);
                if y <= way.height {
                    out.counts[way.bin] += 1;
                }
            }
            out
        });
    }
}

/// [`GaltonBoard::new`] without `::new`: a board with this many rows of pegs.
#[allow(non_snake_case)]
#[track_caller]
pub fn GaltonBoard(rows: usize) -> GaltonBoard {
    GaltonBoard::new(rows)
}

/// [`DropBalls::new`] without `::new`: lets this many `balls` fall, each one as `seed` says.
#[allow(non_snake_case)]
pub fn DropBalls(board: impl IntoTarget<Item = GaltonBoard>, balls: usize, seed: u64) -> DropBalls {
    DropBalls::new(board, balls, seed)
}
