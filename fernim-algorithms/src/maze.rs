//! [`struct@Maze`] and [`struct@Flood`].

use fernim_core::anim::Animation;
use fernim_core::item::{IntoPaint, Square, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, GREEN, WHITE, YELLOW};
use fernim_core::math::random::Random;
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::Vec3;
use std::collections::VecDeque;

/// The children of the root.
const FLOOR: usize = 0;
const WALLS: usize = 1;
const WAY: usize = 2;

/// A maze at random, with one way only between any two of its cells.
///
/// ```
/// use fernim_algorithms::{Flood, Maze};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let maze = sc.add_hidden(Maze(16, 9, 5)); // 16 columns, 9 rows, and the seed
/// sc.play(FadeIn(maze));
/// sc.play(Flood(maze).duration(6.0)); // from a corner to the other one
/// assert_eq!(sc.get(maze).way((0, 0), (15, 8)).len(), sc.get(maze).way((15, 8), (0, 0)).len());
/// ```
///
/// Cells are a column and a row, from 0 on, from the upper left corner. It is as large as fits in 12
/// by 7 units.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Maze {
    columns: usize,
    rows: usize,
    /// For each cell, whether it is open to the right and down.
    open: Vec<[bool; 2]>,
    /// Its marks are its upper left corner, and the places one cell to the right and one down.
    root: VItem,
}

impl Maze {
    /// A maze of `columns` by `rows`, always the same one for the same `seed`.
    ///
    /// # Panics
    ///
    /// If it has no cells, or more than 100 000.
    #[track_caller]
    pub fn new(columns: usize, rows: usize, seed: u64) -> Self {
        let count = columns.saturating_mul(rows);
        assert!(
            (1..=100_000).contains(&count),
            "fernim: a maze has from 1 to 100000 cells, not {columns} by {rows}"
        );
        let mut maze = Self {
            columns,
            rows,
            open: vec![[false; 2]; count],
            root: VItem::empty(),
        };
        maze.dig(&mut Random::new(seed));
        maze.draw();
        maze
    }

    /// Goes from cell to cell while there is a new one, and then back to where there is.
    fn dig(&mut self, random: &mut Random) {
        let mut seen = vec![false; self.open.len()];
        seen[0] = true;
        let mut path = vec![0];
        while let Some(&here) = path.last() {
            let around: Vec<usize> = self.around(here).filter(|c| !seen[*c]).collect();
            if around.is_empty() {
                path.pop();
                continue;
            }
            let next = *random.pick(&around);
            seen[next] = true;
            self.open[here.min(next)][usize::from(here.abs_diff(next) != 1 || self.columns == 1)] =
                true;
            path.push(next);
        }
    }

    /// The cells on the four sides.
    fn around(&self, cell: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, columns) = (cell % self.columns, self.columns);
        let sides = [
            (x + 1 < columns).then_some(cell + 1),
            (cell + columns < self.open.len()).then_some(cell + columns),
            (x > 0).then(|| cell - 1),
            (cell >= columns).then(|| cell - columns),
        ];
        sides.into_iter().flatten()
    }

    /// The cells that can be reached from one in a step.
    fn next_to(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        let is_open = move |other: &usize| {
            let down = usize::from(cell.abs_diff(*other) != 1 || self.columns == 1);
            self.open[cell.min(*other)][down]
        };
        self.around(cell).filter(is_open)
    }

    fn index(&self, (column, row): (usize, usize)) -> Option<usize> {
        (column < self.columns && row < self.rows).then_some(row * self.columns + column)
    }

    /// How many steps there are from a cell to each one of them, by rows.
    ///
    /// # Panics
    ///
    /// If the cell is out of the maze.
    #[track_caller]
    pub fn steps_from(&self, cell: (usize, usize)) -> Vec<usize> {
        let from = self.checked(cell);
        let mut steps = vec![usize::MAX; self.open.len()];
        steps[from] = 0;
        let mut queue = VecDeque::from([from]);
        while let Some(here) = queue.pop_front() {
            for next in self.next_to(here) {
                if steps[next] == usize::MAX {
                    steps[next] = steps[here] + 1;
                    queue.push_back(next);
                }
            }
        }
        steps
    }

    #[track_caller]
    fn checked(&self, cell: (usize, usize)) -> usize {
        let (columns, rows) = (self.columns, self.rows);
        let index = self.index(cell);
        index.unwrap_or_else(|| {
            panic!("fernim: there is no cell {cell:?} in a maze of {columns} by {rows}")
        })
    }

    /// The cells of the way between two of them, with both.
    ///
    /// # Panics
    ///
    /// If one is out of the maze.
    #[track_caller]
    pub fn way(&self, from: (usize, usize), to: (usize, usize)) -> Vec<(usize, usize)> {
        let steps = self.steps_from(to);
        let mut here = self.checked(from);
        let mut way = vec![from];
        while steps[here] > 0 {
            let next = self.next_to(here).find(|c| steps[*c] < steps[here]);
            here = next.expect("there is a way to every cell");
            way.push((here % self.columns, here / self.columns));
        }
        way
    }

    /// The middle of a cell, as the maze is now.
    ///
    /// # Panics
    ///
    /// If it is out of the maze.
    #[track_caller]
    pub fn center_of(&self, cell: (usize, usize)) -> Vec3 {
        self.checked(cell);
        self.place(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5)
    }

    /// The paint of the walls (default white) and how wide they are, in pixels at 1080p (default 4).
    pub fn walls(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.root.children[WALLS].stroke = Stroke::new(paint, width);
        self
    }

    fn place(&self, x: f32, y: f32) -> Vec3 {
        let Some(&[corner, right, down]) = self.root.marks.first_chunk() else {
            return Vec3::ZERO; // it has turned into something else
        };
        corner + (right - corner) * x + (down - corner) * y
    }

    fn draw(&mut self) {
        let (w, h) = (self.columns as f32, self.rows as f32);
        let side = (12.0 / w).min(7.0 / h);
        let corner = Vec3::new(-w, h, 0.0) * side / 2.0;
        self.root.marks = vec![corner, corner + Vec3::X * side, corner - Vec3::Y * side];
        let mut walls = VItem::empty();
        let mut wall = |from: (usize, usize), to: (usize, usize)| {
            let [p, q] = [from, to].map(|(x, y)| self.place(x as f32, y as f32));
            walls.start_new_path(p).add_line_to(q).finish_path();
        };
        // each one as long as it goes
        for y in 0..=self.rows {
            let is_wall =
                |x: usize| y == 0 || y == self.rows || !self.open[(y - 1) * self.columns + x][1];
            for (from, to) in runs(self.columns, is_wall) {
                wall((from, y), (to, y));
            }
        }
        for x in 0..=self.columns {
            let is_wall =
                |y: usize| x == 0 || x == self.columns || !self.open[y * self.columns + x - 1][0];
            for (from, to) in runs(self.rows, is_wall) {
                wall((x, from), (x, to));
            }
        }
        walls.stroke = Stroke::new(WHITE, 4.0);
        self.root.children = vec![VItem::group(Vec::new()), walls, VItem::empty()];
    }
}

/// Where what is true starts and ends.
fn runs(count: usize, is: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for i in (0..count).filter(|i| is(*i)) {
        match all.last_mut() {
            Some(last) if last.1 == i => last.1 = i + 1,
            _ => all.push((i, i + 1)),
        }
    }
    all
}

/// Fills a [`Maze`](struct@Maze) from a cell, as water would, until another one is reached, and then
/// draws the way between them (6 s). It is how a search in breadth goes.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Flood {
    target: Target<Maze>,
    from: (usize, usize),
    to: Option<(usize, usize)>,
    colors: [Color; 3],
    duration: f32,
}

impl Flood {
    /// From the upper left corner to the lower right one.
    pub fn new(maze: impl IntoTarget<Item = Maze>) -> Self {
        Self {
            target: maze.into_target(),
            from: (0, 0),
            to: None,
            colors: [BLUE, GREEN, YELLOW],
            duration: 6.0,
        }
    }

    /// Sets the cells where it starts and ends, each one with its column and its row.
    pub fn between(mut self, from: (usize, usize), to: (usize, usize)) -> Self {
        (self.from, self.to) = (from, Some(to));
        self
    }

    /// Sets the colors of what is near, of what is far, and of the way.
    pub fn colors(mut self, near: Color, far: Color, way: Color) -> Self {
        self.colors = [near, far, way];
        self
    }

    /// Sets how long it takes, in seconds (default `6.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

/// The part of the animation until the end is reached. The rest is for the way.
const PART: f32 = 0.8;

impl Animation for Flood {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let mut start = rec.state(h).clone();
        let to = self.to.unwrap_or((start.columns - 1, start.rows - 1));
        let steps = start.steps_from(self.from);
        let far = steps[start.checked(to)].max(1);
        let way: Vec<Vec3> = start
            .way(self.from, to)
            .iter()
            .map(|c| start.center_of(*c))
            .collect();
        if start.root.children.len() != 3 {
            return; // it has turned into something else
        }
        start.root.children[FLOOR] = VItem::group(Vec::new());
        start.root.children[WAY] = VItem::empty();
        // each cell with when it is reached, the first ones first
        let [near, last, line] = self.colors;
        let right = start.place(1.0, 0.0) - start.place(0.0, 0.0);
        let mut cells: Vec<(usize, VItem)> = Vec::new();
        for (i, step) in steps.iter().enumerate().filter(|(_, step)| **step <= far) {
            let color = near.lerp(last, *step as f32 / far as f32);
            let square = Square::new(right.length() * 1.01).fill(color, 0.75);
            let mut square = square.stroke(color, 0.0).build();
            square.rotate(right.y.atan2(right.x));
            square.move_to(start.center_of((i % start.columns, i / start.columns)));
            cells.push((*step, square));
        }
        cells.sort_by_key(|c| c.0);
        let width = start.root.children[WALLS].stroke.width * 2.0;
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let wet = a / PART * (far + 1) as f32;
            let floor = cells.iter().take_while(|c| (c.0 as f32) < wet);
            out.root.children[FLOOR] = VItem::group(floor.map(|c| c.1.clone()).collect());
            let done = ((a - PART) / (1.0 - PART)).clamp(0.0, 1.0) * (way.len() - 1) as f32;
            if done > 0.0 {
                let whole = (done as usize).min(way.len() - 1);
                let mut points = way[..=whole].to_vec();
                if let Some(next) = way.get(whole + 1) {
                    points.push(way[whole].lerp(*next, done - whole as f32));
                }
                let mut path = VItem::empty();
                path.start_new_path(points[0]);
                path.add_points_as_corners(&points[1..]).finish_path();
                path.stroke = Stroke::new(line, width);
                out.root.children[WAY] = path;
            }
            out
        });
    }
}

/// [`Maze::new`] without `::new`: a maze of `columns` by `rows`, as `seed` says.
#[allow(non_snake_case)]
#[track_caller]
pub fn Maze(columns: usize, rows: usize, seed: u64) -> Maze {
    Maze::new(columns, rows, seed)
}

/// [`Flood::new`] without `::new`: from the upper left corner to the lower right one.
#[allow(non_snake_case)]
pub fn Flood(maze: impl IntoTarget<Item = Maze>) -> Flood {
    Flood::new(maze)
}
