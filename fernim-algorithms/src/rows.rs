//! [`struct@Stack`], [`struct@Queue`], [`struct@LinkedList`] and [`struct@Array`]: values in a row.

use crate::board::sealed::Cells;
use crate::board::{Board, CELLS, Change, FRAME, Film, Form, LINKS, Tint, structure};
use crate::value::Value;
use fernim_core::item::{Line, Polyline, VItem};
use fernim_core::math::consts::{GRAY, WHITE};
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use glam::{Vec2, Vec3};

/// How far apart the cells of a stack and of a queue are.
const GAP: f32 = 0.1;

/// Whether both numbers of a size can be one.
#[track_caller]
fn check_size(width: f32, height: f32) {
    assert!(
        width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite(),
        "fernim: the size of a cell must be positive and finite, got {width} and {height}"
    );
}

/// What the four of them have: the cells that there are, in order.
macro_rules! row {
    ($name:ident, $form:ident, $width:literal, $height:literal) => {
        structure!($name);

        impl $name {
            /// Sets how wide and how high each cell is.
            #[doc = concat!("By default it is ", stringify!($width), " by ", stringify!($height), ".")]
            ///
            /// # Panics
            ///
            /// If one is not positive and finite.
            #[track_caller]
            pub fn cell_size(mut self, width: f32, height: f32) -> Self {
                check_size(width, height);
                self.board.form = Form::$form(Vec2::new(width, height));
                self.drawn()
            }

            /// The values that there are, in order.
            pub fn values(&self) -> Vec<Value> {
                (self.cells.iter())
                    .map(|i| self.board.values[*i].clone())
                    .collect()
            }

            /// How many there are.
            pub fn len(&self) -> usize {
                self.cells.len()
            }

            /// Whether there are none.
            pub fn is_empty(&self) -> bool {
                self.cells.is_empty()
            }

            /// The number of the cell in a place, from 0 on, for the parts of its handle.
            pub fn cell_at(&self, place: usize) -> Option<usize> {
                self.cells.get(place).copied()
            }

            /// With these values, which are drawn by `drawn`.
            fn with(form: Form, values: impl IntoIterator<Item: Into<Value>>) -> (Board, Vec<usize>) {
                let mut board = Board::new(form);
                let cells = values.into_iter().map(|v| board.cell(v.into())).collect();
                (board, cells)
            }

            /// Puts each cell in its place.
            fn lay(&mut self) {
                self.board.shot.at.fill(None);
                for (place, i) in self.cells.iter().enumerate() {
                    self.board.shot.at[*i] = Some(self.place(place));
                }
                self.join();
            }

            /// Draws it all, with its middle where it was.
            fn drawn(mut self) -> Self {
                let center = self.board.root.center();
                self.lay();
                self.fence();
                self.board.draw(center);
                self
            }
        }
    };
}

/// The parts of the handle that the four of them have.
macro_rules! cells {
    ($name:ident) => {
        fn cell(self, i: usize) -> Target<VItem> {
            self.part(&[CELLS, i])
        }
    };
}

/// A stack: the last one that was put on it is the first one that is taken.
///
/// ```
/// use fernim_algorithms::{Stack, StackHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let stack = Stack(["a", "b"]).on(&mut sc);
/// sc.play(FadeIn(stack));
/// sc.play(stack.push("c"));
/// sc.play(stack.pop());
/// assert_eq!(sc.get(stack).top(), Some(&"b".into()));
/// ```
///
/// Its walls have room for five, or for as many as [`room`](Self::room) says. Each cell keeps its
/// number, from 0 on, in the order in which they were pushed.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Stack {
    board: Board,
    /// From the bottom to the top.
    cells: Vec<usize>,
    room: usize,
}

row!(Stack, Box, 1.6, 0.7);

impl Stack {
    /// One with `values`, from the bottom to the top.
    pub fn new(values: impl IntoIterator<Item: Into<Value>>) -> Self {
        let (board, cells) = Self::with(Form::Box(Vec2::new(1.6, 0.7)), values);
        let room = cells.len().max(5);
        let stack = Self { board, cells, room };
        stack.drawn()
    }

    /// Sets for how many cells the walls have room. More of them go over the walls.
    pub fn room(mut self, cells: usize) -> Self {
        self.room = cells;
        self.drawn()
    }

    /// The value on the top.
    pub fn top(&self) -> Option<&Value> {
        self.cells.last().map(|i| &self.board.values[*i])
    }

    /// Puts a value on the top.
    pub fn push(&mut self, value: impl Into<Value>) {
        let value = value.into();
        self.change(|stack, film| stack.push_in(&value, film));
    }

    /// Takes the value on the top.
    pub fn pop(&mut self) -> Option<Value> {
        self.change(Self::pop_in)
    }

    fn place(&self, place: usize) -> Vec2 {
        let size = self.board.form.size();
        Vec2::Y * (GAP + size.y / 2.0 + (size.y + GAP) * place as f32)
    }

    /// Over the walls, and over the top.
    fn over(&self) -> Vec2 {
        self.place(self.room.max(self.cells.len())) + Vec2::Y * GAP
    }

    fn join(&mut self) {}

    fn fence(&mut self) {
        let size = self.board.form.size();
        let x = size.x / 2.0 + GAP;
        let y = (size.y + GAP) * self.room as f32 + GAP;
        let corners = [(-x, y), (-x, 0.0), (x, 0.0), (x, y)];
        let walls = Polyline::new(corners.map(|(x, y)| Vec3::new(x, y, 0.0)));
        self.fence_of(walls.stroke(WHITE, 4.0).build());
    }

    fn push_in(&mut self, value: &Value, film: &mut Film) {
        let new = self.board.cell(value.clone());
        self.board.shot.at[new] = Some(self.over());
        self.board.shot.tints = vec![(new, Tint::Done)];
        film.take(&self.board);
        self.cells.push(new);
        self.lay();
        film.take(&self.board);
    }

    fn pop_in(&mut self, film: &mut Film) -> Option<Value> {
        let top = self.cells.pop()?;
        self.board.shot.tints = vec![(top, Tint::Moves)];
        self.board.shot.at[top] = Some(self.over());
        film.take(&self.board);
        self.lay();
        Some(self.board.values[top].clone())
    }
}

/// A queue: the first one that came is the first one that is taken.
///
/// ```
/// use fernim_algorithms::{Queue, QueueHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let queue = Queue([1, 2, 3]).on(&mut sc);
/// sc.play(queue.push(4)); // from the right
/// sc.play(queue.pop()); // from the left, and the others move on
/// assert_eq!(sc.get(queue).front(), Some(&2.into()));
/// ```
///
/// Its rails have room for five, or for as many as [`room`](Self::room) says. Each cell keeps its
/// number, from 0 on, in the order in which they came.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Queue {
    board: Board,
    /// From the first one, at the left.
    cells: Vec<usize>,
    room: usize,
}

row!(Queue, Box, 0.9, 0.9);

impl Queue {
    /// One with `values`, from the first one that is going to be taken.
    pub fn new(values: impl IntoIterator<Item: Into<Value>>) -> Self {
        let (board, cells) = Self::with(Form::Box(Vec2::new(0.9, 0.9)), values);
        let room = cells.len().max(5);
        let queue = Self { board, cells, room };
        queue.drawn()
    }

    /// Sets for how many cells the rails have room. More of them go past the rails.
    pub fn room(mut self, cells: usize) -> Self {
        self.room = cells;
        self.drawn()
    }

    /// The value that is taken next.
    pub fn front(&self) -> Option<&Value> {
        self.cells.first().map(|i| &self.board.values[*i])
    }

    /// Puts a value at the end.
    pub fn push(&mut self, value: impl Into<Value>) {
        let value = value.into();
        self.change(|queue, film| queue.push_in(&value, film));
    }

    /// Takes the value at the front.
    pub fn pop(&mut self) -> Option<Value> {
        self.change(Self::pop_in)
    }

    fn place(&self, place: usize) -> Vec2 {
        let size = self.board.form.size();
        Vec2::X * (GAP + size.x / 2.0 + (size.x + GAP) * place as f32)
    }

    fn join(&mut self) {}

    fn fence(&mut self) {
        let size = self.board.form.size();
        let (x, y) = ((size.x + GAP) * self.room as f32 + GAP, size.y / 2.0 + GAP);
        let rail = |y: f32| Line::new(Vec3::Y * y, Vec3::new(x, y, 0.0)).stroke(WHITE, 4.0);
        let rails = [y, -y].map(|y| rail(y).build());
        self.fence_of(VItem::group(rails.to_vec()));
    }

    fn push_in(&mut self, value: &Value, film: &mut Film) {
        let new = self.board.cell(value.clone());
        let past = self.place(self.room.max(self.cells.len()));
        self.board.shot.at[new] = Some(past + Vec2::X * 2.0 * GAP);
        self.board.shot.tints = vec![(new, Tint::Done)];
        film.take(&self.board);
        self.cells.push(new);
        self.lay();
        film.take(&self.board);
    }

    fn pop_in(&mut self, film: &mut Film) -> Option<Value> {
        let first = *self.cells.first()?;
        self.board.shot.tints = vec![(first, Tint::Moves)];
        let before = self.place(0) - Vec2::X * (self.board.form.size().x + 3.0 * GAP);
        self.board.shot.at[first] = Some(before);
        film.take(&self.board);
        self.cells.remove(0);
        self.lay();
        Some(self.board.values[first].clone())
    }
}

/// A linked list: each value has an arrow to the next one, and the last one has none.
///
/// ```
/// use fernim_algorithms::{LinkedList, ListHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let list = LinkedList([3, 7, 9]).on(&mut sc);
/// sc.play(Create(list));
/// sc.play(list.insert(1, 5)); // it goes from the first one to that place, and changes the arrows
/// sc.play(list.remove(2));
/// sc.play(list.find(9));
/// assert_eq!(sc.get(list).values(), [3, 5, 9].map(Into::into));
/// ```
///
/// Its middle stays where it is. Each cell keeps its number, from 0 on, in the order in which they
/// were given or inserted.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct LinkedList {
    board: Board,
    cells: Vec<usize>,
}

row!(LinkedList, Node, 1.35, 0.8);

impl LinkedList {
    /// One with `values`, in order.
    pub fn new(values: impl IntoIterator<Item: Into<Value>>) -> Self {
        let (board, cells) = Self::with(Form::Node(Vec2::new(1.35, 0.8)), values);
        Self { board, cells }.drawn()
    }

    /// Puts a value in a place, from 0 on, before the one that is there.
    ///
    /// # Panics
    ///
    /// If `place` is over how many there are.
    #[track_caller]
    pub fn insert(&mut self, place: usize, value: impl Into<Value>) {
        self.check(place, 1, "insert");
        let value = value.into();
        self.change(|list, film| list.insert_in(place, &value, film));
    }

    /// Removes the value in a place, from 0 on.
    ///
    /// # Panics
    ///
    /// If there is no such place.
    #[track_caller]
    pub fn remove(&mut self, place: usize) -> Value {
        self.check(place, 0, "remove");
        self.change(|list, film| list.remove_in(place, film))
    }

    /// The first place with this value.
    pub fn find(&self, value: impl Into<Value>) -> Option<usize> {
        let value = value.into();
        let is = |i: &usize| self.board.values[*i] == value;
        self.cells.iter().position(is)
    }

    fn place(&self, place: usize) -> Vec2 {
        self.place_of(place, self.cells.len())
    }

    /// The place in a list of so many.
    fn place_of(&self, place: usize, count: usize) -> Vec2 {
        let step = self.board.form.size().x + 0.65;
        Vec2::X * step * (place as f32 - (count.max(1) - 1) as f32 / 2.0)
    }

    fn join(&mut self) {
        self.board.shot.to.fill(None);
        for pair in self.cells.windows(2) {
            self.board.shot.to[pair[0]] = Some(pair[1]);
        }
    }

    fn fence(&mut self) {}

    /// Goes through the first cells, one after another.
    fn walk(&mut self, count: usize, film: &mut Film) {
        for i in self.cells.iter().take(count) {
            self.board.shot.tints = vec![(*i, Tint::Looks)];
            film.take(&self.board);
        }
    }

    /// Refuses a place that is not there, or one of the `more` after the last one.
    #[track_caller]
    fn check(&self, place: usize, more: usize, what: &str) {
        let count = self.cells.len();
        assert!(
            place < count + more,
            "fernim: there is no place {place} to {what} in a list of {count}"
        );
    }

    fn insert_in(&mut self, place: usize, value: &Value, film: &mut Film) {
        self.check(place, 1, "insert");
        let count = self.cells.len();
        self.walk(place, film);
        let new = self.board.cell(value.clone());
        // under its place, with the others already where they are going to be
        let after = |i: usize| i + usize::from(i >= place);
        for (i, cell) in self.cells.clone().into_iter().enumerate() {
            self.board.shot.at[cell] = Some(self.place_of(after(i), count + 1));
        }
        let down = if count == 0 { 0.0 } else { 1.5 };
        let under = Vec2::Y * down * self.board.form.size().y;
        self.board.shot.at[new] = Some(self.place_of(place, count + 1) - under);
        self.board.shot.paint(new, Tint::Done);
        film.take(&self.board);
        // first its own arrow, so that nothing is lost
        if let Some(next) = self.cells.get(place) {
            self.board.shot.to[new] = Some(*next);
            film.take(&self.board);
        }
        if let Some(before) = place.checked_sub(1) {
            self.board.shot.to[self.cells[before]] = Some(new);
            film.take(&self.board);
        }
        self.cells.insert(place, new);
        self.lay();
        self.board.shot.tints = vec![(new, Tint::Done)];
        film.take(&self.board);
    }

    fn remove_in(&mut self, place: usize, film: &mut Film) -> Value {
        self.check(place, 0, "remove");
        self.walk(place, film);
        let gone = self.cells[place];
        self.board.shot.paint(gone, Tint::Moves);
        film.take(&self.board);
        let down = Vec2::Y * 1.5 * self.board.form.size().y;
        self.board.shot.at[gone] = Some(self.place(place) - down);
        film.take(&self.board);
        if let Some(before) = place.checked_sub(1) {
            self.board.shot.to[self.cells[before]] = self.cells.get(place + 1).copied();
            film.take(&self.board);
        }
        self.cells.remove(place);
        self.board.shot.at[gone] = None;
        self.board.shot.to[gone] = None;
        film.take(&self.board);
        self.lay();
        self.board.values[gone].clone()
    }
}

/// Values next to each other, each one with its place, to look for one of them.
///
/// ```
/// use fernim_algorithms::{Array, ArrayHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let array = Array([2, 3, 5, 7, 11, 13, 17]).on(&mut sc);
/// sc.play(FadeIn(array));
/// sc.play(array.search(11)); // by halves
/// sc.play(array.find(5)); // one after another
///
/// // the least place, the greatest and the middle one, each time
/// let steps = sc.get(array).search_steps(11);
/// assert_eq!(steps, [(0, 6, 3), (4, 6, 5), (4, 4, 4)]);
/// ```
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Array {
    board: Board,
    cells: Vec<usize>,
    has_places: bool,
}

row!(Array, Box, 0.9, 0.9);

impl Array {
    /// One with `values`, in order.
    pub fn new(values: impl IntoIterator<Item: Into<Value>>) -> Self {
        let (board, cells) = Self::with(Form::Box(Vec2::new(0.9, 0.9)), values);
        let array = Self {
            board,
            cells,
            has_places: true,
        };
        array.drawn()
    }

    /// Takes away the number under each cell, which is its place from 0 on.
    pub fn no_places(mut self) -> Self {
        self.has_places = false;
        self.drawn()
    }

    /// The first place with this value.
    pub fn find(&self, value: impl Into<Value>) -> Option<usize> {
        let value = value.into();
        let is = |i: &usize| self.board.values[*i] == value;
        self.cells.iter().position(is)
    }

    /// What a search by halves looks at: the first place that is left, the last one, and the one in
    /// the middle, which is compared. The value is in the last middle one, or it is not there.
    ///
    /// # Panics
    ///
    /// If the values are not in order.
    #[track_caller]
    pub fn search_steps(&self, value: impl Into<Value>) -> Vec<(usize, usize, usize)> {
        let (value, values) = (value.into(), self.values());
        assert!(
            values.is_sorted(),
            "fernim: a search by halves needs the values in order"
        );
        let (mut low, mut end) = (0, values.len());
        let mut steps = Vec::new();
        while low < end {
            let middle = low + (end - 1 - low) / 2;
            steps.push((low, end - 1, middle));
            match value.cmp(&values[middle]) {
                std::cmp::Ordering::Equal => break,
                std::cmp::Ordering::Less => end = middle,
                std::cmp::Ordering::Greater => low = middle + 1,
            }
        }
        steps
    }

    fn place(&self, place: usize) -> Vec2 {
        let step = self.board.form.size().x;
        Vec2::X * step * (place as f32 - (self.cells.len().max(1) - 1) as f32 / 2.0)
    }

    fn join(&mut self) {}

    fn fence(&mut self) {
        let size = self.board.form.size();
        let places = (0..self.cells.len()).filter(|_| self.has_places);
        let number = |place: usize| {
            let mut v = VItem::from(fernim_text::Text::new(place.to_string()).color(GRAY));
            v.scale(0.52 * size.y);
            v.move_to(self.place(place).extend(0.0) - Vec3::Y * 0.78 * size.y);
            v
        };
        self.fence_of(VItem::group(places.map(number).collect()));
    }

    fn search_in(&mut self, value: &Value, film: &mut Film) {
        let steps = self.search_steps(value.clone());
        let size = self.board.form.size();
        let under = if self.has_places { 1.1 } else { 0.6 } * size.y;
        for (k, &(low, high, middle)) in steps.iter().enumerate() {
            // next to each other if they are in the same place
            let aside = if low == high { 0.32 * size.x } else { 0.0 };
            let low_at = self.place(low) - Vec2::new(aside, under);
            let high_at = self.place(high) - Vec2::new(-aside, under);
            let over = self.place(middle) + Vec2::Y * 0.6 * size.y;
            let shot = &mut self.board.shot;
            // where it is still, and then the one in the middle
            shot.tints = (self.cells.iter().enumerate())
                .filter(|(place, _)| *place < low || *place > high)
                .map(|(_, i)| (*i, Tint::Out))
                .collect();
            shot.pointers = [Some(low_at), Some(high_at), shot.pointers[2]];
            film.take(&self.board);
            self.board.shot.pointers[2] = Some(over);
            let is_it = self.board.values[self.cells[middle]] == *value;
            self.board.shot.paint(self.cells[middle], Tint::Looks);
            film.take(&self.board);
            if is_it {
                self.board.shot.paint(self.cells[middle], Tint::Done);
                film.take(&self.board);
            } else if k + 1 == steps.len() {
                // there is nothing left
                self.board.shot.tints = self.cells.iter().map(|i| (*i, Tint::Out)).collect();
                self.board.shot.pointers = [None; 3];
                film.take(&self.board);
            }
        }
    }

    fn find_in(&mut self, value: &Value, film: &mut Film) {
        for i in self.cells.clone() {
            self.board.shot.paint(i, Tint::Looks);
            film.take(&self.board);
            if self.board.values[i] == *value {
                self.board.shot.paint(i, Tint::Done);
                film.take(&self.board);
                return;
            }
            self.board.shot.paint(i, Tint::Out);
        }
        film.take(&self.board);
    }
}

macro_rules! fences {
    ($($name:ident)*) => {
        $(impl $name {
            /// Puts what does not move, drawn around the origin of the structure, where it is.
            fn fence_of(&mut self, mut v: VItem) {
                if let Some(&[origin, right, up]) = self.board.root.marks.first_chunk() {
                    let (right, up) = (right - origin, up - origin);
                    v.map_points(&|p| origin + right * p.x + up * p.y);
                }
                v.z_index(self.board.root.z_index);
                self.board.root.children[FRAME] = v;
            }
        })*
    };
}
fences!(Stack Queue Array);

/// What a [`Stack`](struct@Stack) of a scene does, and its parts.
pub trait StackHandleExt {
    /// Puts a value on the top, from above.
    fn push(self, value: impl Into<Value>) -> Change<Stack>;
    /// Takes the value on the top. It does nothing if there is none.
    fn pop(self) -> Change<Stack>;
    /// The drawing of a cell, from 0 on, in the order in which they were pushed.
    fn cell(self, i: usize) -> Target<VItem>;
}

impl StackHandleExt for Handle<Stack> {
    fn push(self, value: impl Into<Value>) -> Change<Stack> {
        let value = value.into();
        Change::new(self, move |stack: &mut Stack, film| {
            stack.push_in(&value, film);
        })
    }

    fn pop(self) -> Change<Stack> {
        Change::new(self, |stack: &mut Stack, film| {
            stack.pop_in(film);
        })
    }

    cells!(Stack);
}

/// What a [`Queue`](struct@Queue) of a scene does, and its parts.
pub trait QueueHandleExt {
    /// Puts a value at the end, from the right.
    fn push(self, value: impl Into<Value>) -> Change<Queue>;
    /// Takes the value at the front, and the others move on. It does nothing if there is none.
    fn pop(self) -> Change<Queue>;
    /// The drawing of a cell, from 0 on, in the order in which they came.
    fn cell(self, i: usize) -> Target<VItem>;
}

impl QueueHandleExt for Handle<Queue> {
    fn push(self, value: impl Into<Value>) -> Change<Queue> {
        let value = value.into();
        Change::new(self, move |queue: &mut Queue, film| {
            queue.push_in(&value, film);
        })
    }

    fn pop(self) -> Change<Queue> {
        Change::new(self, |queue: &mut Queue, film| {
            queue.pop_in(film);
        })
    }

    cells!(Queue);
}

/// What a [`LinkedList`](struct@LinkedList) of a scene does, and its parts.
pub trait ListHandleExt {
    /// Puts a value in a place, from 0 on: it goes through those before it, and then changes the
    /// arrows.
    ///
    /// When it is played, it panics if `place` is over how many there are.
    fn insert(self, place: usize, value: impl Into<Value>) -> Change<LinkedList>;
    /// Removes the value in a place, from 0 on, once the arrow of the one before goes past it.
    ///
    /// When it is played, it panics if there is no such place.
    fn remove(self, place: usize) -> Change<LinkedList>;
    /// Goes through the list until it finds a value. It is green if it is there.
    fn find(self, value: impl Into<Value>) -> Change<LinkedList>;
    /// The drawing of a cell, from 0 on, in the order in which they were given or inserted.
    fn cell(self, i: usize) -> Target<VItem>;
    /// The arrow that goes out of a cell.
    fn link(self, i: usize) -> Target<VItem>;
}

impl ListHandleExt for Handle<LinkedList> {
    fn insert(self, place: usize, value: impl Into<Value>) -> Change<LinkedList> {
        let value = value.into();
        Change::new(self, move |list: &mut LinkedList, film| {
            list.insert_in(place, &value, film);
        })
    }

    fn remove(self, place: usize) -> Change<LinkedList> {
        Change::new(self, move |list: &mut LinkedList, film| {
            list.remove_in(place, film);
        })
    }

    fn find(self, value: impl Into<Value>) -> Change<LinkedList> {
        let value = value.into();
        Change::new(self, move |list: &mut LinkedList, film| {
            let found = list.find(value.clone());
            list.walk(found.unwrap_or(list.len()), film);
            if let Some(found) = found {
                list.board.shot.tints = vec![(list.cells[found], Tint::Done)];
                film.take(&list.board);
            }
        })
    }

    cells!(LinkedList);

    fn link(self, i: usize) -> Target<VItem> {
        self.part(&[LINKS, i])
    }
}

/// What an [`Array`](struct@Array) of a scene does, and its parts.
pub trait ArrayHandleExt {
    /// Looks for a value by halves: each time it is compared with the one in the middle of what is
    /// left, and half of it is out. The values must be in order, or it panics when it is played.
    fn search(self, value: impl Into<Value>) -> Change<Array>;
    /// Looks for a value one after another.
    fn find(self, value: impl Into<Value>) -> Change<Array>;
    /// The drawing of a cell, from 0 on.
    fn cell(self, i: usize) -> Target<VItem>;
}

impl ArrayHandleExt for Handle<Array> {
    fn search(self, value: impl Into<Value>) -> Change<Array> {
        let value = value.into();
        Change::new(self, move |array: &mut Array, film| {
            array.search_in(&value, film);
        })
    }

    fn find(self, value: impl Into<Value>) -> Change<Array> {
        let value = value.into();
        Change::new(self, move |array: &mut Array, film| {
            array.find_in(&value, film);
        })
    }

    cells!(Array);
}

/// [`Stack::new`] without `::new`: one with `values`, from the bottom to the top.
#[allow(non_snake_case)]
pub fn Stack(values: impl IntoIterator<Item: Into<Value>>) -> Stack {
    Stack::new(values)
}

/// [`Queue::new`] without `::new`: one with `values`, from the first one that is going to be taken.
#[allow(non_snake_case)]
pub fn Queue(values: impl IntoIterator<Item: Into<Value>>) -> Queue {
    Queue::new(values)
}

/// [`LinkedList::new`] without `::new`: one with `values`, in order.
#[allow(non_snake_case)]
pub fn LinkedList(values: impl IntoIterator<Item: Into<Value>>) -> LinkedList {
    LinkedList::new(values)
}

/// [`Array::new`] without `::new`: one with `values`, in order.
#[allow(non_snake_case)]
pub fn Array(values: impl IntoIterator<Item: Into<Value>>) -> Array {
    Array::new(values)
}
