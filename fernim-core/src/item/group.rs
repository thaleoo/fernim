//! Grouping: [`Group`], the [`vgroup!`](crate::vgroup) macro and child arrangement.

use super::VItem;
use glam::Vec3;

/// Builds a [`VItem`] with no points whose children are `VItem::from(x)` of each argument.
///
/// The arguments lose their own type: a formula, a number or an SVG becomes a
/// plain `VItem`, without `select`, `value` or `select_id`. Axes and number
/// lines lose their coordinates.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let g = vgroup![Circle(1.0), Square(1.0)].arrange(RIGHT, 0.1).shift(UP);
/// assert_eq!(g.children.len(), 2);
/// ```
#[macro_export]
macro_rules! vgroup {
    ($($x:expr),* $(,)?) => {
        $crate::item::VItem::group(vec![$($crate::item::VItem::from($x)),*])
    };
}

/// Several items as one, a [`VItem`] whose children they are: those of a tuple of 2 to 12, of a list
/// or of an iterator.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let pair = Group((Circle(1.0), Square(1.0))).arrange(RIGHT, 0.1);
/// assert_eq!(pair.children.len(), 2);
///
/// // as many as there are
/// let row = Group((1..=5).map(|i| Circle(0.1 * i as f32))).arrange(RIGHT, 0.2);
/// assert_eq!(row.children.len(), 5);
/// ```
///
/// As in [`vgroup!`](crate::vgroup), the items lose their own type: a formula, a number or an SVG
/// becomes a plain [`VItem`], and axes lose their coordinates.
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Group<By>(items: impl Members<By>) -> VItem {
    VItem::group(items.members())
}

/// What [`Group`] takes: a tuple of 2 to 12 items, or whatever gives them one by one, as an array, a
/// `Vec` or an iterator.
///
/// `By` tells both apart, and is never written. It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "expected the items of a group, found `{Self}`",
    label = "expected a tuple of 2 to 12, an array, a `Vec` or an iterator of items that are not in \
             the scene yet"
)]
pub trait Members<By>: sealed::Sealed<By> {
    /// All of them, in order.
    #[doc(hidden)]
    fn members(self) -> Vec<VItem>;
}

mod sealed {
    pub trait Sealed<By> {}

    /// The items are those of a tuple.
    pub struct Tuple;
    /// The items are given one by one.
    pub struct Each;
}

impl<I: IntoIterator<Item: Into<VItem>>> sealed::Sealed<sealed::Each> for I {}
impl<I: IntoIterator<Item: Into<VItem>>> Members<sealed::Each> for I {
    fn members(self) -> Vec<VItem> {
        self.into_iter().map(Into::into).collect()
    }
}

macro_rules! tuple_members {
    ($($name:ident),+) => {
        impl<$($name: Into<VItem>),+> sealed::Sealed<sealed::Tuple> for ($($name,)+) {}
        impl<$($name: Into<VItem>),+> Members<sealed::Tuple> for ($($name,)+) {
            fn members(self) -> Vec<VItem> {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                vec![$($name.into()),+]
            }
        }
    };
}
crate::short::tuples!(tuple_members);

impl VItem {
    /// Lines up the children along `dir`, leaving `buff` between consecutive
    /// bounding boxes. The group keeps its center. Does nothing for fewer than
    /// two children or a zero `dir`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let g = vgroup![Square(1.0), Square(1.0)].arrange(DOWN, 0.5);
    /// let gap = g.children[0].bottom().y - g.children[1].top().y;
    /// assert!((gap - 0.5).abs() < 1e-4);
    /// ```
    pub fn arrange(&mut self, dir: Vec3, buff: f32) -> &mut Self {
        let first = self.stand_ins();
        if self.children.len() < first + 2 || dir.length() < 1e-6 {
            return self;
        }
        let dir = dir.normalize();
        let (center, pull) = (self.center(), self.edge_pull(Vec3::ZERO));
        for i in first + 1..self.children.len() {
            let exit = self.children[i - 1].edge(dir);
            let entry = self.children[i].edge(-dir);
            let by = self.children[i - 1].edge_pull(dir) - self.children[i].edge_pull(-dir);
            self.children[i].shift(exit + dir * buff - entry).pulled(by);
        }
        let (moved, moved_pull) = (self.center(), self.edge_pull(Vec3::ZERO));
        self.shift(center - moved).pulled(pull - moved_pull)
    }
}
