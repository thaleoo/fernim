//! Algorithms, step by step, for [`fernim`](fernim_core) scenes.
//!
//! - [`Bars`](struct@Bars) has some numbers as bars, and [`Sort`](struct@Sort) puts them in order
//!   as one of the [`Sorting`] algorithms does.
//! - [`Maze`](struct@Maze) is one at random, and [`Flood`](struct@Flood) looks for the way through
//!   it.
//! - [`BinaryTree`](struct@BinaryTree), [`Stack`](struct@Stack), [`Queue`](struct@Queue) and
//!   [`LinkedList`](struct@LinkedList) are drawn while something is put in them or taken away:
//!   `sc.play(tree.insert(4))`.
//! - [`Array`](struct@Array) has some values in a row, to look for one of them by halves.
//! - [`Edges`] goes through the vertices of a
//!   [`Network`](struct@fernim_core::item::Network): in breadth, in depth, by the shortest way, or
//!   by the smallest tree.
//!
//! ```
//! use fernim_algorithms::{Bars, Sort, Sorting};
//! use fernim_core::prelude::*;
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let mut numbers: Vec<f32> = (1..=40).map(|x| x as f32).collect();
//! Random(3).shuffle(&mut numbers);
//! let bars = sc.add(Bars(numbers));
//! sc.play(Sort(bars, Sorting::Quick).duration(8.0));
//! assert!(sc.get(bars).is_sorted());
//! ```
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bars;
mod board;
mod graph;
mod maze;
mod rows;
mod sorting;
mod tree;
mod value;

pub use bars::{Bars, Sort};
pub use board::{Change, Structure};
pub use graph::{Edges, Walk};
pub use maze::{Flood, Maze};
pub use rows::{
    Array, ArrayHandleExt, LinkedList, ListHandleExt, Queue, QueueHandleExt, Stack, StackHandleExt,
};
pub use sorting::{Sorting, Step};
pub use tree::{BinaryTree, Order, TreeHandleExt};
pub use value::Value;
