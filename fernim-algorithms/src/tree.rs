//! [`struct@BinaryTree`]: a binary search tree.

use crate::board::sealed::Cells;
use crate::board::{Board, CELLS, Change, Film, Form, LINKS, Tint, structure};
use crate::value::Value;
use fernim_core::item::VItem;
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use glam::Vec2;
use std::collections::VecDeque;

/// In which order the nodes of a [`BinaryTree`](struct@BinaryTree) are visited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    /// Each one before those under it.
    Pre,
    /// Those at its left, then itself, and then those at its right: from the least to the greatest.
    In,
    /// Each one after those under it.
    Post,
    /// Level by level from the top, each one from the left.
    Level,
}

/// A binary search tree: what is less than a node is at its left, and the rest at its right.
///
/// ```
/// use fernim_algorithms::{BinaryTree, Order, TreeHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let tree = BinaryTree([5, 2, 8, 1, 4]).on(&mut sc);
/// sc.play(Create(tree));
/// sc.play(tree.insert(3)); // it goes down from the top until it finds its place
/// sc.play(tree.remove(5));
/// sc.play(tree.visit(Order::In));
/// let left = sc.get(tree).values();
/// assert_eq!(left, [1, 2, 3, 4, 8].map(Into::into));
/// ```
///
/// With [`balanced`](Self::balanced) it turns some nodes after each change, so that it is never much
/// deeper than it has to be.
///
/// The root is always in the same place, and the rest hangs from it. Each node keeps its number, from
/// 0 on, in the order in which they were given or inserted.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct BinaryTree {
    board: Board,
    root: Option<usize>,
    /// The nodes under each one, at its left and at its right.
    under: Vec<[Option<usize>; 2]>,
    is_balanced: bool,
    gaps: Vec2,
}

impl BinaryTree {
    /// The tree in which `values` are inserted, one after another.
    pub fn new(values: impl IntoIterator<Item: Into<Value>>) -> Self {
        let mut tree = Self {
            board: Board::new(Form::Circle(0.4)),
            root: None,
            under: Vec::new(),
            is_balanced: false,
            gaps: Vec2::new(1.0, 1.15),
        };
        for value in values {
            tree.insert_in(&value.into(), &mut Film::default());
        }
        tree.drawn()
    }

    /// Keeps the two sides of each node almost as deep, as Adelson-Velsky and Landis did: when one is
    /// two levels deeper, the nodes turn. The nodes that there are go in again.
    pub fn balanced(mut self) -> Self {
        self.is_balanced = true;
        let values = std::mem::take(&mut self.board.values);
        (self.root, self.board.shot) = (None, Default::default());
        self.under.clear();
        for value in values {
            self.insert_in(&value, &mut Film::default());
        }
        self.drawn()
    }

    /// Sets the radius of the nodes (default `0.4`).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn radius(mut self, radius: f32) -> Self {
        assert!(
            radius > 0.0 && radius.is_finite(),
            "fernim: the radius of a node must be positive and finite, got {radius}"
        );
        self.board.form = Form::Circle(radius);
        self.drawn()
    }

    /// Sets how far apart the nodes are: those that are next to each other in a level, at least, and
    /// each level from the next one (default `1.0` and `1.15`).
    ///
    /// # Panics
    ///
    /// If one is not positive and finite.
    #[track_caller]
    pub fn gaps(mut self, across: f32, down: f32) -> Self {
        assert!(
            across > 0.0 && down > 0.0 && across.is_finite() && down.is_finite(),
            "fernim: the gaps of a tree must be positive and finite, got {across} and {down}"
        );
        self.gaps = Vec2::new(across, down);
        self.drawn()
    }

    /// Draws it all, with its middle where it was.
    fn drawn(mut self) -> Self {
        self.lay();
        let center = self.board.root.center();
        self.board.draw(center);
        self
    }

    /// The value of a node. Those that were removed still have it.
    pub fn value(&self, node: usize) -> Option<&Value> {
        self.board.values.get(node)
    }

    /// The values that there are, from the least to the greatest.
    pub fn values(&self) -> Vec<Value> {
        let value = |i: &usize| self.board.values[*i].clone();
        self.order(Order::In).iter().map(value).collect()
    }

    /// The nodes that there are, in an order.
    ///
    /// ```
    /// use fernim_algorithms::{BinaryTree, Order};
    ///
    /// let tree = BinaryTree([2, 1, 3]);
    /// assert_eq!(tree.order(Order::Pre), [0, 1, 2]);
    /// assert_eq!(tree.order(Order::Post), [1, 2, 0]);
    /// ```
    pub fn order(&self, order: Order) -> Vec<usize> {
        let mut out = Vec::new();
        if order == Order::Level {
            let mut queue = VecDeque::from_iter(self.root);
            while let Some(i) = queue.pop_front() {
                out.push(i);
                queue.extend(self.under[i].iter().flatten());
            }
            return out;
        }
        // what is left to do: a node with what is under it, or only itself
        let mut stack = Vec::from_iter(self.root.map(|i| (i, true)));
        while let Some((i, whole)) = stack.pop() {
            if !whole {
                out.push(i);
                continue;
            }
            let [left, right] = self.under[i].map(|side| side.map(|j| (j, true)));
            let own = Some((i, false));
            let parts = match order {
                Order::Pre => [own, left, right],
                Order::Post => [left, right, own],
                _ => [left, own, right],
            };
            stack.extend(parts.into_iter().rev().flatten());
        }
        out
    }

    /// The first node from the top with this value.
    pub fn find(&self, value: impl Into<Value>) -> Option<usize> {
        self.way(&value.into()).1
    }

    /// The nodes from the top to this one, with both, or to where it would be if there is none with
    /// this value.
    pub fn way_to(&self, value: impl Into<Value>) -> Vec<usize> {
        let (mut way, found) = self.way(&value.into());
        way.extend(found);
        way
    }

    /// The nodes that are looked at before one with `value`, and that one.
    fn way(&self, value: &Value) -> (Vec<usize>, Option<usize>) {
        let (mut way, mut next) = (Vec::new(), self.root);
        while let Some(i) = next {
            match value.cmp(&self.board.values[i]) {
                std::cmp::Ordering::Equal => return (way, Some(i)),
                side => next = self.under[i][usize::from(side.is_gt())],
            }
            way.push(i);
        }
        (way, None)
    }

    /// How many levels it has.
    pub fn levels(&self) -> usize {
        self.deep(self.root)
    }

    /// Inserts a value, and gives the number of its node. One that is already there goes in again, at
    /// the right of the other.
    pub fn insert(&mut self, value: impl Into<Value>) -> usize {
        let value = value.into();
        self.change(|tree, film| tree.insert_in(&value, film))
    }

    /// Removes the first node from the top with this value, and gives its number, if there is one. If
    /// it has two under it, the next one in order takes its place.
    pub fn remove(&mut self, value: impl Into<Value>) -> Option<usize> {
        let value = value.into();
        self.change(|tree, film| tree.remove_in(&value, film))
    }

    /// How many levels there are from a node on.
    fn deep(&self, top: Option<usize>) -> usize {
        let (mut level, mut deep) = (Vec::from_iter(top), 0);
        while !level.is_empty() {
            deep += 1;
            level = (level.iter().flat_map(|i| self.under[*i]).flatten()).collect();
        }
        deep
    }

    /// Finds where each node goes: those of a level are at least a gap apart, and each one is over the
    /// middle of those under it.
    fn lay(&mut self) {
        self.board.shot.at.fill(None);
        self.board.shot.to.fill(None);
        let Some(root) = self.root else { return };
        // how far each one is from the one over it, from below, with the edges of what is under it
        let mut edges: Vec<Vec<(f32, f32)>> = vec![Vec::new(); self.under.len()];
        let mut aside = vec![0.0; self.under.len()];
        for i in self.order(Order::Post) {
            let mut own = vec![(0.0_f32, 0.0_f32)];
            let sides = self.under[i].map(|side| side.map(|j| std::mem::take(&mut edges[j])));
            let shifts = match (&sides, self.under[i]) {
                ([Some(left), Some(right)], _) => {
                    let pairs = left.iter().zip(right);
                    let apart = pairs.map(|(a, b)| a.1 - b.0).fold(0.0, f32::max);
                    let half = (apart + self.gaps.x) / 2.0;
                    [-half, half]
                }
                _ => [-self.gaps.x / 2.0, self.gaps.x / 2.0],
            };
            for ((side, j), by) in sides.into_iter().zip(self.under[i]).zip(shifts) {
                let (Some(side), Some(j)) = (side, j) else {
                    continue;
                };
                aside[j] = by;
                for (k, (a, b)) in side.into_iter().enumerate() {
                    let edge = (a + by, b + by);
                    match own.get_mut(k + 1) {
                        Some(all) => *all = (all.0.min(edge.0), all.1.max(edge.1)),
                        None => own.push(edge),
                    }
                }
            }
            edges[i] = own;
        }
        self.board.shot.at[root] = Some(Vec2::ZERO);
        for i in self.order(Order::Pre) {
            let at = self.board.shot.at[i].unwrap_or_default();
            for j in self.under[i].into_iter().flatten() {
                self.board.shot.at[j] = Some(at + Vec2::new(aside[j], -self.gaps.y));
                self.board.shot.to[j] = Some(i);
            }
        }
    }

    /// Looks at some nodes, one after another.
    fn look(&mut self, way: &[usize], film: &mut Film) {
        for i in way {
            self.board.shot.tints.clear();
            self.board.shot.paint(*i, Tint::Looks);
            film.take(&self.board);
        }
    }

    fn insert_in(&mut self, value: &Value, film: &mut Film) -> usize {
        // to the right of those that are the same
        let (mut way, mut next) = (Vec::new(), self.root);
        while let Some(i) = next {
            way.push(i);
            next = self.under[i][usize::from(*value >= self.board.values[i])];
        }
        let new = self.board.cell(value.clone());
        self.under.push([None; 2]);
        if let Some(over) = way.last() {
            // it waits over the root while it is compared
            self.board.shot.at[new] = Some(Vec2::Y * self.gaps.y);
            for i in &way {
                self.board.shot.tints = vec![(new, Tint::Done), (*i, Tint::Looks)];
                film.take(&self.board);
            }
            let side = usize::from(*value >= self.board.values[*over]);
            self.under[*over][side] = Some(new);
        } else {
            self.root = Some(new);
        }
        self.lay();
        self.board.shot.tints = vec![(new, Tint::Done)];
        film.take(&self.board);
        self.balance(way, film);
        new
    }

    fn remove_in(&mut self, value: &Value, film: &mut Film) -> Option<usize> {
        let (mut way, found) = self.way(value);
        self.look(&way, film);
        let gone = found?;
        self.board.shot.tints = vec![(gone, Tint::Moves)];
        film.take(&self.board);
        let over = way.last().copied();
        let instead = match self.under[gone] {
            [left, None] => left,
            [None, right] => right,
            [Some(left), Some(right)] => {
                // the least one of those that are greater
                let (mut next, mut down) = (right, Vec::new());
                loop {
                    self.board.shot.tints = vec![(gone, Tint::Moves), (next, Tint::Looks)];
                    film.take(&self.board);
                    match self.under[next][0] {
                        Some(less) => down.push(std::mem::replace(&mut next, less)),
                        None => break,
                    }
                }
                way.push(next);
                if let Some(last) = down.last() {
                    self.under[*last][0] = self.under[next][1];
                    self.under[next][1] = Some(right);
                }
                self.under[next][0] = Some(left);
                way.extend(down);
                Some(next)
            }
        };
        self.under[gone] = [None; 2];
        self.put_under(over, gone, instead);
        self.lay();
        self.board.shot.tints.retain(|t| Some(t.0) == instead);
        film.take(&self.board);
        self.balance(way, film);
        Some(gone)
    }

    /// Puts another one, or none, where `old` was under `over`, which is `None` for the root.
    fn put_under(&mut self, over: Option<usize>, old: usize, new: Option<usize>) {
        match over {
            Some(over) => {
                let side = usize::from(self.under[over][1] == Some(old));
                self.under[over][side] = new;
            }
            None => self.root = new,
        }
    }

    /// Turns the nodes of `way`, from its end to the top, if one of their sides is two levels deeper.
    fn balance(&mut self, way: Vec<usize>, film: &mut Film) {
        if !self.is_balanced {
            return;
        }
        for k in (0..way.len()).rev() {
            let (top, over) = (way[k], k.checked_sub(1).map(|k| way[k]));
            let sides = self.under[top].map(|side| self.deep(side));
            if sides[0].abs_diff(sides[1]) < 2 {
                continue;
            }
            self.board.shot.tints = vec![(top, Tint::Moves)];
            film.take(&self.board);
            // the deeper side, and what is in the middle of the three
            let side = usize::from(sides[1] > sides[0]);
            let Some(child) = self.under[top][side] else {
                continue;
            };
            let inside = self.under[child].map(|side| self.deep(side));
            if inside[1 - side] > inside[side] {
                self.turn(Some(top), child, 1 - side);
                self.lay();
                film.take(&self.board);
            }
            self.turn(over, top, side);
            self.lay();
            film.take(&self.board);
        }
    }

    /// Puts what is under `top` at a side in its place, with `top` under it.
    fn turn(&mut self, over: Option<usize>, top: usize, side: usize) {
        let Some(up) = self.under[top][side] else {
            return;
        };
        self.under[top][side] = self.under[up][1 - side];
        self.under[up][1 - side] = Some(top);
        self.put_under(over, top, Some(up));
    }
}

structure!(BinaryTree);

/// What a [`BinaryTree`](struct@BinaryTree) of a scene does, and its parts.
pub trait TreeHandleExt {
    /// Inserts a value: it is compared with each node on its way down, and goes to its place.
    fn insert(self, value: impl Into<Value>) -> Change<BinaryTree>;
    /// Looks for a value and removes its node. If it has two under it, the next one in order takes its
    /// place.
    fn remove(self, value: impl Into<Value>) -> Change<BinaryTree>;
    /// Looks for a value from the top. It is green if it is there.
    fn find(self, value: impl Into<Value>) -> Change<BinaryTree>;
    /// Goes through all the nodes in an order.
    fn visit(self, order: Order) -> Change<BinaryTree>;
    /// The drawing of a node, from 0 on, in the order in which they were given or inserted:
    /// [`find`](BinaryTree::find) has the number of a value.
    fn node(self, i: usize) -> Target<VItem>;
    /// The line from a node to the one over it.
    fn branch(self, i: usize) -> Target<VItem>;
}

impl TreeHandleExt for Handle<BinaryTree> {
    fn insert(self, value: impl Into<Value>) -> Change<BinaryTree> {
        let value = value.into();
        Change::new(self, move |tree: &mut BinaryTree, film| {
            tree.insert_in(&value, film);
        })
    }

    fn remove(self, value: impl Into<Value>) -> Change<BinaryTree> {
        let value = value.into();
        Change::new(self, move |tree: &mut BinaryTree, film| {
            tree.remove_in(&value, film);
        })
    }

    fn find(self, value: impl Into<Value>) -> Change<BinaryTree> {
        let value = value.into();
        Change::new(self, move |tree: &mut BinaryTree, film| {
            let (way, found) = tree.way(&value);
            tree.look(&way, film);
            if let Some(found) = found {
                tree.board.shot.tints = vec![(found, Tint::Done)];
                film.take(&tree.board);
            }
        })
    }

    fn visit(self, order: Order) -> Change<BinaryTree> {
        Change::new(self, move |tree: &mut BinaryTree, film| {
            let mut last = None;
            for i in tree.order(order) {
                if let Some(last) = last.replace(i) {
                    tree.board.shot.paint(last, Tint::Done);
                }
                tree.board.shot.paint(i, Tint::Looks);
                film.take(&tree.board);
            }
            if let Some(last) = last {
                tree.board.shot.paint(last, Tint::Done);
                film.take(&tree.board);
            }
        })
    }

    fn node(self, i: usize) -> Target<VItem> {
        self.part(&[CELLS, i])
    }

    fn branch(self, i: usize) -> Target<VItem> {
        self.part(&[LINKS, i])
    }
}

/// [`BinaryTree::new`] without `::new`: the tree in which `values` are inserted, one after another.
#[allow(non_snake_case)]
pub fn BinaryTree(values: impl IntoIterator<Item: Into<Value>>) -> BinaryTree {
    BinaryTree::new(values)
}
