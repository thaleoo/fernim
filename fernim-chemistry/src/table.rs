//! [`struct@PeriodicTable`].

use crate::element::Family;
use crate::{Element, label};
use fernim_core::item::{Square, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::WHITE;
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::Vec3;

/// The table of the elements, with those from lanthanum and from actinium on below.
///
/// ```
/// use fernim_chemistry::{Element, Family, PeriodicTable, PeriodicTableHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let table = sc.add(PeriodicTable());
/// sc.play(Indicate(table.element("Fe")));
/// // all but the noble gases
/// let others = Element::all().filter(|e| e.family() != Family::NobleGas);
/// sc.play(others.map(|e| table.element(e.symbol()).anim().opacity(0.2)).collect::<Vec<_>>());
/// ```
///
/// Each element is a child, in the order of their numbers, with its square, its symbol and its
/// number.
#[derive(Clone, Debug, PartialEq, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct PeriodicTable {
    root: VItem,
}

impl Default for PeriodicTable {
    fn default() -> Self {
        Self::new()
    }
}

impl PeriodicTable {
    /// The table, 13 units wide.
    pub fn new() -> Self {
        let side = 13.0 / 18.0;
        let cell = |element: Element| {
            let row = element.period();
            let (column, row) = match element.group() {
                // the two rows below start under the third column
                None => (
                    element.number() - if row == 6 { 57 } else { 89 } + 3,
                    row as f32 + 2.4,
                ),
                Some(group) => (group, row as f32),
            };
            let at = Vec3::new(column as f32 - 9.5, 5.2 - row, 0.0) * side;
            let color = color(element.family());
            let square = Square::new(side * 0.93)
                .fill(color, 0.35)
                .stroke(color, 1.5)
                .build();
            let mut name = label(&format!("\"{element}\""), 20.0, WHITE);
            name.move_to(Vec3::new(0.0, -0.06, 0.0));
            let mut number = label(&element.number().to_string(), 9.0, WHITE);
            let corner = Vec3::new(-1.0, 1.0, 0.0) * side * 0.41;
            let edge = number.edge(Vec3::new(-1.0, 1.0, 0.0));
            number.shift(corner - edge);
            let mut all = VItem::group(vec![square, name, number]);
            all.shift(at);
            all
        };
        Self {
            root: VItem::group(Element::all().map(cell).collect()),
        }
    }
}

/// The color of a family in the table.
fn color(family: Family) -> Color {
    let [r, g, b] = match family {
        Family::Alkali => [0.95, 0.35, 0.35],
        Family::AlkalineEarth => [0.98, 0.65, 0.3],
        Family::Lanthanide => [0.95, 0.5, 0.8],
        Family::Actinide => [0.75, 0.45, 0.85],
        Family::Transition => [0.95, 0.85, 0.35],
        Family::PostTransition => [0.55, 0.65, 0.75],
        Family::Metalloid => [0.45, 0.75, 0.6],
        Family::Nonmetal => [0.45, 0.85, 0.4],
        Family::Halogen => [0.3, 0.8, 0.8],
        Family::NobleGas => [0.4, 0.55, 1.0],
    };
    Color(r, g, b, 1.0)
}

/// The parts of a [`PeriodicTable`](struct@PeriodicTable) in a scene.
pub trait PeriodicTableHandleExt {
    /// What is drawn of the element with this symbol.
    ///
    /// # Panics
    ///
    /// If there is no such element.
    fn element(self, symbol: &str) -> Target<VItem>;
}

impl PeriodicTableHandleExt for Handle<PeriodicTable> {
    #[track_caller]
    fn element(self, symbol: &str) -> Target<VItem> {
        self.part(&[Element::new(symbol).number() - 1])
    }
}

/// [`PeriodicTable::new`] without `::new`.
#[allow(non_snake_case)]
pub fn PeriodicTable() -> PeriodicTable {
    PeriodicTable::new()
}
