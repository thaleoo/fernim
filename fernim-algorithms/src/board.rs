//! What all the structures have in common: cells with values, which are joined, and the shots that
//! an operation goes through, from which [`Change`] is drawn.

use crate::value::Value;
use fernim_core::anim::Animation;
use fernim_core::item::{
    Arrow, Circle, IntoItem, IntoPaint, Line, Paint, Rectangle, VItem, Visual,
};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, GREEN, RED, WHITE, YELLOW};
use fernim_core::math::rate::{Rate, linear, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use glam::{Vec2, Vec3};
use std::sync::Arc;

/// The children of the root.
pub(crate) const LINKS: usize = 0;
pub(crate) const CELLS: usize = 1;
/// What does not move with the cells, such as the walls of a stack.
pub(crate) const FRAME: usize = 2;
/// Only during a search: its three pointers.
const POINTERS: usize = 3;

/// The children of a cell.
const BOX: usize = 0;
const DOT: usize = 2;
const SLASH: usize = 3;

/// The size of the letters, for each unit that a cell is high.
const LETTERS: f32 = 44.0;

/// Why a cell stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    /// It is looked at.
    Looks,
    /// It is going to move or to go away.
    Moves,
    /// It is new, or what was looked for.
    Done,
    /// It is no longer of interest.
    Out,
}

/// The form of the cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// A circle with this radius, joined by lines.
    Circle(f32),
    /// A rectangle this wide and high.
    Box(Vec2),
    /// A rectangle whose last third has the arrow to the next one.
    Node(Vec2),
}

impl Form {
    pub(crate) fn size(self) -> Vec2 {
        match self {
            Self::Circle(r) => Vec2::splat(2.0 * r),
            Self::Box(size) | Self::Node(size) => size,
        }
    }

    /// How far the middle of the part with the dot is from that of the cell.
    fn dot(self) -> Vec2 {
        match self {
            Self::Node(size) => Vec2::new(size.x / 3.0, 0.0),
            _ => Vec2::ZERO,
        }
    }

    /// Where a line from `from` to the middle of a cell at `to` meets its edge.
    fn edge(self, from: Vec2, to: Vec2) -> Vec2 {
        let way = from - to;
        let long = way.length();
        if long < 1e-6 {
            return to;
        }
        let part = match self {
            Self::Circle(r) => r / long,
            Self::Box(size) | Self::Node(size) => {
                let half = size / 2.0;
                let along = |half: f32, way: f32| half / way.abs().max(1e-6);
                along(half.x, way.x).min(along(half.y, way.y))
            }
        };
        to + way * part.min(1.0)
    }
}

/// Where everything is at an instant, in units of the structure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    /// Where each cell is, if it is.
    pub at: Vec<Option<Vec2>>,
    /// Which one each cell is joined to.
    pub to: Vec<Option<usize>>,
    pub tints: Vec<(usize, Tint)>,
    /// Where the pointers of a search are: low, high and middle.
    pub pointers: [Option<Vec2>; 3],
}

impl Shot {
    fn tint(&self, i: usize) -> Option<Tint> {
        self.tints.iter().find(|t| t.0 == i).map(|t| t.1)
    }

    pub(crate) fn paint(&mut self, i: usize, tint: Tint) {
        self.tints.retain(|t| t.0 != i);
        self.tints.push((i, tint));
    }
}

/// The shots of an operation, one after another.
#[derive(Default)]
pub struct Film(Vec<Shot>);

impl Film {
    pub(crate) fn take(&mut self, board: &Board) {
        self.0.push(board.shot.clone());
    }
}

/// The cells of a structure. One that goes away leaves its place empty, so each one is always the
/// same child.
#[derive(Clone, Debug)]
pub struct Board {
    pub values: Vec<Value>,
    pub shot: Shot,
    pub form: Form,
    pub paint: Paint,
    /// Its marks are where the middle of the structure is, and the places one unit to the right and
    /// up from it.
    pub root: VItem,
}

impl Board {
    pub(crate) fn new(form: Form) -> Self {
        let mut root = VItem::group(vec![VItem::empty(); 3]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        Self {
            values: Vec::new(),
            shot: Shot::default(),
            form,
            paint: BLUE.into_paint(),
            root,
        }
    }

    /// One more cell, which is not anywhere yet.
    pub(crate) fn cell(&mut self, value: Value) -> usize {
        self.values.push(value);
        self.shot.at.push(None);
        self.shot.to.push(None);
        self.values.len() - 1
    }

    /// Draws all of it again, without what was changed in its parts, with its middle at `center`.
    pub(crate) fn draw(&mut self, center: Vec3) {
        let mut before = Self::new(self.form);
        before.paint = self.paint.clone();
        if self.root.marks.len() == 3 {
            // the same place, with nothing in it
            let parts = std::mem::take(&mut before.root.children);
            before.root.clone_from(&self.root);
            before.root.children = parts;
        }
        if let Some(frame) = self.root.children.get_mut(FRAME) {
            before.root.children[FRAME] = std::mem::take(frame);
        }
        self.settle(&before);
        let by = center - self.root.center();
        self.root.shift(by);
    }

    /// Draws what has changed since `before`.
    pub(crate) fn settle(&mut self, before: &Self) {
        self.shot.tints.clear();
        self.shot.pointers = [None; 3];
        let new = before.missing(self);
        self.root = before.frame(&new, &self.shot, &self.shot, 1.0, &[WHITE; 3]);
    }

    /// The cells that `after` has and this one has not, as they are drawn at the origin.
    fn missing(&self, after: &Self) -> Vec<VItem> {
        let values = after.values.iter().skip(self.values.len());
        values.map(|value| self.draw_cell(value)).collect()
    }

    fn draw_cell(&self, value: &Value) -> VItem {
        let size = self.form.size();
        let paint = |v: Rectangle| {
            let v = v.stroke(self.paint.clone(), 4.0);
            v.fill(self.paint.clone(), 0.2).into_item()
        };
        let mut label = VItem::from(fernim_text::Text::new(value.to_string()));
        // as high for all of them, and smaller if it does not fit
        label.scale_about(LETTERS / 48.0 * size.y, Vec3::ZERO);
        label.move_to(Vec3::ZERO);
        let width = match self.form {
            Form::Circle(_) => size.x * 0.72,
            Form::Box(_) => size.x * 0.8,
            Form::Node(_) => size.x * 0.54,
        };
        if label.width() > width {
            label.fit_width(width);
        }
        let parts = match self.form {
            Form::Circle(r) => {
                let circle = Circle::new(r).stroke(self.paint.clone(), 4.0);
                vec![circle.fill(self.paint.clone(), 0.2).build(), label]
            }
            Form::Box(size) => vec![paint(Rectangle::new(size.x, size.y)), label],
            Form::Node(size) => {
                let mut whole = paint(Rectangle::new(size.x, size.y));
                let x = size.x / 6.0;
                let [low, high] = [-0.5, 0.5].map(|y| Vec3::new(x, y * size.y, 0.0));
                let wall = Line::new(low, high).stroke(self.paint.clone(), 4.0);
                whole.add(wall.build());
                label.shift(Vec3::X * -x);
                let dot = Circle::new(0.09 * size.y).stroke(WHITE, 0.0);
                let mut dot = dot.fill(WHITE, 1.0).build();
                dot.shift(self.form.dot().extend(0.0));
                let far = Vec3::new(size.x / 2.0, size.y / 2.0, 0.0);
                let slash = Line::new(low, far).stroke(self.paint.clone(), 4.0);
                vec![whole, label, dot, slash.build()]
            }
        };
        VItem::group(parts)
    }

    /// How it is on the way from one shot to another, as it is drawn now, with the cells that are
    /// `new`.
    fn frame(
        &self,
        new: &[VItem],
        from: &Shot,
        to: &Shot,
        part: f32,
        colors: &[Color; 3],
    ) -> VItem {
        let mut root = self.root.clone();
        let Some(&[origin, right, up]) = self.root.marks.first_chunk() else {
            return root; // it has turned into something else
        };
        // what is new goes where the rest is among the items of the scene
        let z = root.z_index;
        let nothing = || {
            let mut v = VItem::empty();
            v.z_index = z;
            v
        };
        let (right, up) = (right - origin, up - origin);
        let out = right.cross(up);
        let out = out.normalize_or_zero() * right.length();
        let place = |p: Vec2| origin + right * p.x + up * p.y;
        let map = |p: Vec3| place(p.truncate()) + out * p.z;
        let get = |shot: &Shot, i: usize| shot.at.get(i).copied().flatten();
        // where each cell is, and how much there is of it
        let count = self.values.len() + new.len();
        let now: Vec<Option<(Vec2, f32)>> = (0..count)
            .map(|i| match (get(from, i), get(to, i)) {
                (Some(a), Some(b)) => Some((a.lerp(b, part), 1.0)),
                (None, Some(b)) => Some((b, part)),
                (Some(a), None) if part < 1.0 => Some((a, 1.0 - part)),
                _ => None,
            })
            .collect();
        let link = |shot: &Shot, i: usize| shot.to.get(i).copied().flatten();
        let mut cells = std::mem::take(&mut root.children[CELLS].children);
        cells.resize_with(count, nothing);
        for (i, cell) in cells.iter_mut().enumerate() {
            let Some((at, much)) = now[i] else {
                *cell = nothing();
                continue;
            };
            match get(&self.shot, i) {
                Some(was) => {
                    let by = place(at) - place(was);
                    if by != Vec3::ZERO {
                        cell.shift(by);
                    }
                }
                None => {
                    let k = i.checked_sub(self.values.len());
                    *cell = match k.and_then(|k| new.get(k)) {
                        Some(new) => new.clone(),
                        None => continue,
                    };
                    let size = 0.6 + 0.4 * much;
                    cell.map_points(&|p| map(p * size + at.extend(0.0)));
                    cell.z_index(z);
                }
            }
            let tints = [from, to].map(|shot| shot.tint(i));
            tinted(cell, tints, part, colors);
            if let Form::Node(_) = self.form {
                let is_joined = [from, to].map(|shot| f32::from(u8::from(link(shot, i).is_some())));
                let joined = is_joined[0] + (is_joined[1] - is_joined[0]) * part;
                if let Some(dot) = cell.children.get_mut(DOT) {
                    dot.fill.opacity = joined;
                }
                if let Some(slash) = cell.children.get_mut(SLASH) {
                    slash.opacity(1.0 - joined);
                }
            }
            if much < 1.0 {
                cell.scale_opacity(much);
            }
        }
        let mut links = std::mem::take(&mut root.children[LINKS].children);
        links.resize_with(count, nothing);
        for (i, drawn) in links.iter_mut().enumerate() {
            let old = std::mem::replace(drawn, nothing());
            let Some((at, much)) = now[i] else { continue };
            let end = |j: Option<usize>| j.and_then(|j| now[j]);
            let ends = [from, to].map(|shot| end(link(shot, i)));
            let start = at + self.form.dot();
            let (far, much) = match ends {
                [Some(a), Some(b)] => {
                    let to = self
                        .form
                        .edge(start, a.0)
                        .lerp(self.form.edge(start, b.0), part);
                    (to, much * (a.1 + (b.1 - a.1) * part))
                }
                // it grows, and goes back
                [None, Some(b)] => (start.lerp(self.form.edge(start, b.0), part), much * b.1),
                [Some(a), None] => (
                    start.lerp(self.form.edge(start, a.0), 1.0 - part),
                    much * a.1,
                ),
                [None, None] => continue,
            };
            let stroke = old.children.first().unwrap_or(&old).stroke.clone();
            let (paint, width) = if stroke.width > 0.0 {
                (stroke.paint, stroke.width)
            } else {
                (WHITE.into_paint(), 4.0)
            };
            let mut new = match self.form {
                Form::Circle(_) => {
                    let start = self.form.edge(far, at);
                    if (far - start).dot(far - at) <= 0.0 {
                        continue; // one is over the other
                    }
                    let line = Line::new(start.extend(0.0), far.extend(0.0));
                    line.stroke(paint, width).build()
                }
                _ => {
                    let tip = (start.distance(far) * 0.5).min(0.2);
                    let arrow = Arrow::new(start.extend(0.0), far.extend(0.0)).tip_size(tip, tip);
                    let arrow = arrow.color(paint.clone());
                    arrow.stroke(paint, width).build()
                }
            };
            new.map_points(&map);
            new.z_index(old.z_index);
            if much < 1.0 {
                new.scale_opacity(much);
            }
            *drawn = new;
        }
        root.children[CELLS].children = cells;
        root.children[LINKS].children = links;
        let pointers = [from.pointers, to.pointers];
        if pointers.iter().flatten().any(Option::is_some) && root.children.len() == POINTERS {
            let one = |k: usize| {
                let (at, much) = match pointers.map(|p| p[k]) {
                    [Some(a), Some(b)] => (a.lerp(b, part), 1.0),
                    [None, Some(b)] => (b, part),
                    [Some(a), None] => (a, 1.0 - part),
                    [None, None] => return VItem::empty(),
                };
                let mut v = pointer(k);
                v.map_points(&|p| map(p + at.extend(0.0)));
                v.scale_opacity(much);
                v.z_index(z);
                v
            };
            root.children.push(VItem::group((0..3).map(one).collect()));
        }
        root
    }
}

/// One of the pointers of a search, which points at the origin.
fn pointer(k: usize) -> VItem {
    let name = ["low", "high", "middle"][k];
    let up = if k == 2 { -1.0 } else { 1.0 };
    let mut label = VItem::from(fernim_text::Text::new(name).font_size(24.0));
    label.move_to(Vec3::new(0.0, -0.4 * up, 0.0));
    let tip = Arrow::new(Vec3::Y * -0.2 * up, Vec3::ZERO).tip_size(0.16, 0.2);
    VItem::group(vec![tip.build(), label])
}

/// Changes the colors of a cell on the way from one tint to another.
fn tinted(cell: &mut VItem, tints: [Option<Tint>; 2], part: f32, colors: &[Color; 3]) {
    if tints == [None, None] {
        return;
    }
    let much = |tint: Tint| match tints {
        [a, b] if a == b => f32::from(u8::from(a == Some(tint))),
        [a, _] if a == Some(tint) => 1.0 - part,
        [_, b] if b == Some(tint) => part,
        _ => 0.0,
    };
    for (tint, color) in [Tint::Looks, Tint::Moves, Tint::Done]
        .into_iter()
        .zip(colors)
    {
        let much = much(tint);
        if much == 0.0 {
            continue;
        }
        let color: Paint = color.into_paint();
        let lerp = |v: &mut VItem| v.stroke.paint = v.stroke.paint.lerp(&color, much);
        if let Some(slash) = cell.children.get_mut(SLASH) {
            lerp(slash);
        }
        let Some(own) = cell.children.get_mut(BOX) else {
            return;
        };
        own.fill.paint = own.fill.paint.lerp(&color, much);
        own.fill.opacity += (own.fill.opacity.max(0.5) - own.fill.opacity) * much;
        lerp(own);
        own.children.iter_mut().for_each(lerp);
    }
    let out = much(Tint::Out);
    if out > 0.0 {
        cell.scale_opacity(1.0 - 0.75 * out);
    }
}

/// Keeps [`Structure`] for the types of this crate.
pub(crate) mod sealed {
    use super::{Board, Film};

    pub trait Cells {
        fn board(&self) -> &Board;
        fn board_mut(&mut self) -> &mut Board;

        /// Does something to it, and draws how it ends.
        fn change<T>(&mut self, work: impl FnOnce(&mut Self, &mut Film) -> T) -> T
        where
            Self: Sized,
        {
            let before = self.board().clone();
            let out = work(self, &mut Film::default());
            self.board_mut().settle(&before);
            out
        }
    }
}
use sealed::Cells;

/// One of the structures of this crate: [`BinaryTree`](struct@crate::BinaryTree),
/// [`Stack`](struct@crate::Stack), [`Queue`](struct@crate::Queue),
/// [`LinkedList`](struct@crate::LinkedList) and [`Array`](struct@crate::Array).
///
/// It cannot be implemented outside this crate.
pub trait Structure: Visual + Clone + Cells {}

impl<S: Visual + Clone + Cells> Structure for S {}

type Work<S> = Arc<dyn Fn(&mut S, &mut Film) + Send + Sync>;

/// Something that is done to a [`Structure`], step by step. The methods of its handle give it, such
/// as [`stack.push(4)`](crate::StackHandleExt::push) and
/// [`tree.insert(4)`](crate::TreeHandleExt::insert).
///
/// What it looks at is yellow, what is new or was looked for is green, and what moves away is red.
/// Each step takes 0.6 s.
///
/// ```
/// use fernim_algorithms::{Stack, StackHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let stack = Stack([1, 2]).on(&mut sc);
/// sc.play(stack.push(3));
/// sc.play(stack.pop().each(0.3));
/// sc.play(Succession((stack.pop(), stack.push(5).duration(2.0))));
/// assert_eq!(sc.get(stack).values(), [1.into(), 5.into()]);
/// ```
///
/// How many steps there are is counted when it starts to be played. In a
/// [`Succession`](struct@fernim_core::anim::Succession) that is before what goes first in it is
/// done, so one that depends on that may be faster or slower than it says.
#[must_use = "it does nothing until it is played"]
pub struct Change<S: Structure> {
    target: Target<S>,
    work: Work<S>,
    shots: usize,
    pace: Pace,
    colors: [Color; 3],
}

impl<S: Structure> Clone for Change<S> {
    fn clone(&self) -> Self {
        Self {
            target: self.target.clone(),
            work: self.work.clone(),
            ..*self
        }
    }
}

/// How long it lasts: all of it, or each of its steps.
#[derive(Clone, Copy)]
pub(crate) enum Pace {
    All(f32),
    Each(f32),
}

impl<S: Structure> Change<S> {
    pub(crate) fn new(
        target: impl IntoTarget<Item = S>,
        work: impl Fn(&mut S, &mut Film) + Send + Sync + 'static,
    ) -> Self {
        Self {
            target: target.into_target(),
            work: Arc::new(work),
            shots: 0,
            pace: Pace::Each(0.6),
            colors: [YELLOW, RED, GREEN],
        }
    }

    /// Sets how long it takes, in seconds, however many steps there are.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.pace = Pace::All(seconds);
        self
    }

    /// Sets how long each step takes, in seconds (default `0.6`).
    pub fn each(mut self, seconds: f32) -> Self {
        self.pace = Pace::Each(seconds);
        self
    }

    /// Sets the colors of what it looks at, of what moves away, and of what is new or was looked for.
    pub fn colors(mut self, looks: Color, moves: Color, done: Color) -> Self {
        self.colors = [looks, moves, done];
        self
    }
}

/// What something does to a structure: how it is at the end, and its shots.
fn film<S: Structure>(start: &S, work: &Work<S>) -> (S, Vec<Shot>) {
    let mut end = start.clone();
    let mut film = Film::default();
    work(&mut end, &mut film);
    end.board_mut().settle(start.board());
    // the last one, without colors
    if film.0.last() != Some(&end.board().shot) {
        film.take(end.board());
    }
    let mut shots = film.0;
    if shots.len() == 1 && shots[0] == start.board().shot {
        shots.clear();
    }
    (end, shots)
}

impl<S: Structure> Animation for Change<S> {
    fn duration(&self) -> f32 {
        match self.pace {
            Pace::All(seconds) => seconds,
            Pace::Each(seconds) => seconds * self.shots as f32,
        }
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let h = scene.resolve(&self.target);
        self.shots = film(scene.get(h), &self.work).1.len();
        self.target = h.into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let (end, mut shots) = film(&start, &self.work);
        if shots.is_empty() {
            return;
        }
        shots.insert(0, start.board().shot.clone());
        let new = start.board().missing(end.board());
        let (colors, count) = (self.colors, shots.len() - 1);
        rec.animate(h, 0.0, self.duration(), Rate::new(linear), move |a: f32| {
            if a >= 1.0 {
                return end.clone();
            }
            let time = a.max(0.0) * count as f32;
            let i = (time as usize).min(count - 1);
            let mut out = start.clone();
            let part = smooth(time - i as f32);
            out.board_mut().root =
                (start.board()).frame(&new, &shots[i], &shots[i + 1], part, &colors);
            out
        });
    }
}

/// What all the structures are drawn by, and the setters of their cells.
macro_rules! structure {
    ($name:ident) => {
        impl fernim_core::item::Item for $name {
            fn render(&self, out: &mut fernim_core::item::RenderList) {
                out.push(&self.board.root);
            }
        }

        impl fernim_core::item::Visual for $name {
            fn root(&self) -> &fernim_core::item::VItem {
                &self.board.root
            }
            fn root_mut(&mut self) -> &mut fernim_core::item::VItem {
                &mut self.board.root
            }
        }

        impl crate::board::sealed::Cells for $name {
            fn board(&self) -> &crate::board::Board {
                &self.board
            }
            fn board_mut(&mut self) -> &mut crate::board::Board {
                &mut self.board
            }
        }

        impl $name {
            /// Sets the paint of the cells (default blue).
            pub fn paint(mut self, paint: impl fernim_core::item::IntoPaint) -> Self {
                self.board.paint = paint.into_paint();
                let center = self.board.root.center();
                self.board.draw(center);
                self
            }
        }
    };
}
pub(crate) use structure;
