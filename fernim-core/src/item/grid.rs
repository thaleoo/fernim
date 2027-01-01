//! Children in rows and columns.

use super::VItem;
use crate::math::consts::{DOWN, ORIGIN, RIGHT};

impl VItem {
    /// Puts the children in a grid of `columns` columns, in rows from the upper left corner,
    /// with `buff` between them. The group keeps its center.
    ///
    /// All the cells are as large as the widest child and the tallest one, and each child is
    /// in the middle of its own. The last row may have fewer. With `0` columns it does nothing.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let squares = VItem::group(vec![Square(1.0).into(); 6]);
    /// let squares = squares.arrange_in_grid(3, 0.5);
    /// assert!((squares.width() - 4.0).abs() < 1e-5);
    /// assert!((squares.height() - 2.5).abs() < 1e-5);
    /// ```
    pub fn arrange_in_grid(&mut self, columns: usize, buff: f32) -> &mut Self {
        let first = self.stand_ins();
        let children = &self.children[first..];
        if columns == 0 || children.is_empty() {
            return self;
        }
        let largest = |size: fn(&VItem) -> f32| children.iter().map(size).fold(0.0, f32::max);
        let across = RIGHT * (largest(VItem::width) + buff);
        let down = DOWN * (largest(VItem::height) + buff);
        let (center, pull) = (self.center(), self.edge_pull(ORIGIN));
        for (i, child) in self.children[first..].iter_mut().enumerate() {
            child.move_to(across * (i % columns) as f32 + down * (i / columns) as f32);
        }
        let moved = self.center();
        self.shift(center - moved).pulled(pull)
    }
}
