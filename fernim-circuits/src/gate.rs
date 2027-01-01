//! [`Gate`].

use fernim_core::item::{Circle, IntoItem, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLACK, DOWN, LEFT, RIGHT, UP, WHITE};
use glam::Vec3;

/// A logic gate. As an item it is its symbol, 1.4 units wide and with its inputs on the left.
///
/// ```
/// use fernim_circuits::Gate;
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let gate = Gate::Nand.shift(LEFT * 2.0).on(&mut sc);
/// sc.play(Create(gate));
/// assert!(Gate::Nand.of(true, false));
/// assert_eq!(Gate::Xor.table(), [false, true, true, false]);
/// ```
///
/// [`inputs`](Self::inputs) and [`output`](Self::output) are the points for its wires, before it is
/// moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gate {
    /// 1 if both inputs are 1.
    And,
    /// 1 if an input is 1, or both.
    Or,
    /// 1 if only one of the inputs is 1.
    Xor,
    /// 1 if an input is 0, or both.
    Nand,
    /// 1 if both inputs are 0.
    Nor,
    /// 1 if both inputs are the same.
    Xnor,
    /// 1 if its input is 0. It has only one.
    Not,
}

impl Gate {
    /// What it gives for these inputs.
    pub fn of(self, a: bool, b: bool) -> bool {
        match self {
            Self::And => a && b,
            Self::Or => a || b,
            Self::Xor => a != b,
            Self::Nand => !(a && b),
            Self::Nor => !(a || b),
            Self::Xnor => a == b,
            Self::Not => !a,
        }
    }

    /// What it gives for 00, 01, 10 and 11.
    pub fn table(self) -> [bool; 4] {
        [(false, false), (false, true), (true, false), (true, true)].map(|(a, b)| self.of(a, b))
    }

    /// Where its inputs end, on the left, from above. That of [`Not`](Self::Not) is only one, twice.
    pub fn inputs(self) -> [Vec3; 2] {
        let y = if self == Self::Not { 0.0 } else { 0.25 };
        [LEFT * 0.7 + UP * y, LEFT * 0.7 + DOWN * y]
    }

    /// Where its output ends, on the right.
    pub fn output(self) -> Vec3 {
        RIGHT * 0.7
    }

    /// Whether it gives the opposite of another one.
    fn is_opposite(self) -> bool {
        matches!(self, Self::Nand | Self::Nor | Self::Xnor | Self::Not)
    }
}

/// A gate without its wires.
pub(crate) struct Symbol {
    pub body: VItem,
    /// The line behind an XOR, or nothing.
    pub behind: VItem,
    /// The circle of those that give the opposite.
    pub ring: Option<VItem>,
    /// How far to the left its inputs go in, and to the right its output comes out.
    pub ends: [f32; 2],
}

impl Gate {
    pub(crate) fn symbol(self, color: Color, width: f32) -> Symbol {
        let mut body = VItem::empty();
        let p = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        // how far to the left the wires go in, and where the tip is
        let (deep, tip) = match self {
            Self::And | Self::Nand => {
                body.start_new_path(p(-0.42, 0.42));
                body.add_line_to(p(0.0, 0.42));
                // half of a circle in two curves
                let k = 0.42 * 0.552_284_8;
                body.add_cubic_bezier_curve_to(p(k, 0.42), p(0.42, k), p(0.42, 0.0));
                body.add_cubic_bezier_curve_to(p(0.42, -k), p(k, -0.42), p(0.0, -0.42));
                body.add_line_to(p(-0.42, -0.42));
                body.close_path(p(-0.42, 0.42));
                (-0.42, 0.42)
            }
            Self::Not => {
                body.start_new_path(p(-0.36, 0.36));
                body.add_line_to(p(0.3, 0.0));
                body.add_line_to(p(-0.36, -0.36));
                body.close_path(p(-0.36, 0.36));
                (-0.36, 0.3)
            }
            _ => {
                body.start_new_path(p(-0.46, 0.42));
                body.add_cubic_bezier_curve_to(p(0.0, 0.42), p(0.25, 0.3), p(0.42, 0.0));
                body.add_cubic_bezier_curve_to(p(0.25, -0.3), p(0.0, -0.42), p(-0.46, -0.42));
                body.add_cubic_bezier_curve_to(p(-0.28, -0.15), p(-0.28, 0.15), p(-0.46, 0.42));
                body.finish_path();
                (-0.35, 0.42)
            }
        };
        body.stroke = Stroke::new(color, width);
        let mut behind = VItem::empty();
        if matches!(self, Self::Xor | Self::Xnor) {
            behind.start_new_path(p(-0.56, 0.42));
            behind.add_cubic_bezier_curve_to(p(-0.38, 0.15), p(-0.38, -0.15), p(-0.56, -0.42));
            behind.finish_path();
        }
        behind.stroke = Stroke::new(color, width);
        let deep = if matches!(self, Self::Xor | Self::Xnor) {
            deep - 0.1
        } else {
            deep
        };
        let ring = self.is_opposite().then(|| {
            let ring = Circle::new(0.07).stroke(color, width).fill(BLACK, 0.0);
            let mut ring = ring.build();
            ring.shift(p(tip + 0.07, 0.0));
            ring
        });
        let from = if ring.is_some() { tip + 0.14 } else { tip };
        Symbol {
            body,
            behind,
            ring,
            ends: [deep, from],
        }
    }
}

impl IntoItem for Gate {
    type Item = VItem;

    /// Its children are its body, and then its wires, with the circle of those that give the opposite.
    fn into_item(self) -> VItem {
        let symbol = self.symbol(WHITE, 4.0);
        let [deep, from] = symbol.ends;
        let mut wires = symbol.behind;
        let inputs = self.inputs();
        for input in &inputs[..if self == Self::Not { 1 } else { 2 }] {
            wires.start_new_path(*input);
            wires
                .add_line_to(Vec3::new(deep, input.y, 0.0))
                .finish_path();
        }
        wires.start_new_path(Vec3::new(from, 0.0, 0.0));
        wires.add_line_to(self.output()).finish_path();
        let mut parts = vec![symbol.body, wires];
        parts.extend(symbol.ring);
        VItem::group(parts)
    }
}
