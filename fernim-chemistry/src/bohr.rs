//! [`struct@BohrAtom`].

use crate::{Element, label};
use fernim_core::item::{Circle, VItem};
use fernim_core::math::consts::{BLACK, GRAY, TAU, WHITE, YELLOW};
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use fernim_macros::Visual;

/// The children of the root.
const NUCLEUS: usize = 0;
const SHELLS: usize = 1;
const ELECTRONS: usize = 2;

/// An atom with its electrons in circles around the nucleus, as Bohr drew them.
///
/// ```
/// use fernim_chemistry::{BohrAtom, BohrHandleExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sodium = sc.add(BohrAtom("Na"));
/// // the one of the outside goes away
/// sc.play(sodium.electron(2, 0).anim().shift(RIGHT * 2.0));
/// let turn = sodium.electrons(1).anim().rotate_about(TAU, ORIGIN);
/// sc.play(turn.duration(3.0).rate(linear));
/// ```
#[derive(Clone, Debug, PartialEq, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct BohrAtom {
    element: Element,
    root: VItem,
}

impl BohrAtom {
    /// That of the element with this symbol, with as many electrons as protons.
    ///
    /// # Panics
    ///
    /// If there is no such element.
    #[track_caller]
    pub fn new(symbol: &str) -> Self {
        let element = Element::new(symbol);
        Self::with(element, &element.shells())
    }

    /// An ion, with these electrons in each shell from the inside.
    ///
    /// # Panics
    ///
    /// If there is no such element.
    #[track_caller]
    pub fn ion(symbol: &str, shells: &[usize]) -> Self {
        Self::with(Element::new(symbol), shells)
    }

    fn with(element: Element, shells: &[usize]) -> Self {
        let nucleus = Circle::new(0.42)
            .fill(element.color(), 1.0)
            .stroke(WHITE, 0.0);
        let name = label(&format!("\"{element}\""), 34.0, BLACK);
        let mut circles = Vec::new();
        let mut electrons = Vec::new();
        for (i, count) in shells.iter().enumerate() {
            let radius = 0.95 + 0.45 * i as f32;
            circles.push(Circle::new(radius).stroke(GRAY, 2.0).build());
            // each shell starts a bit after the one before, so that they do not line up
            let start = TAU * (0.25 + 0.07 * i as f32);
            let one = |k: usize| {
                let angle = start - TAU * k as f32 / *count as f32;
                let mut dot = Circle::new(0.09)
                    .fill(YELLOW, 1.0)
                    .stroke(YELLOW, 0.0)
                    .build();
                dot.shift(glam::Vec2::from_angle(angle).extend(0.0) * radius);
                dot
            };
            electrons.push(VItem::group((0..*count).map(one).collect()));
        }
        let mut name = name;
        name.move_to(glam::Vec3::ZERO);
        let nucleus = VItem::group(vec![nucleus.build(), name]);
        let root = VItem::group(vec![
            nucleus,
            VItem::group(circles),
            VItem::group(electrons),
        ]);
        Self { element, root }
    }

    /// What element it is.
    pub fn element(&self) -> Element {
        self.element
    }
}

/// The parts of a [`BohrAtom`](struct@BohrAtom) in a scene. Shells go from the inside, from 0 on.
pub trait BohrHandleExt {
    /// The nucleus, with its symbol.
    fn nucleus(self) -> Target<VItem>;
    /// The circle of a shell.
    fn shell(self, i: usize) -> Target<VItem>;
    /// All the electrons of a shell.
    fn electrons(self, shell: usize) -> Target<VItem>;
    /// One electron of a shell, clockwise from the top.
    fn electron(self, shell: usize, i: usize) -> Target<VItem>;
}

impl BohrHandleExt for Handle<BohrAtom> {
    fn nucleus(self) -> Target<VItem> {
        self.part(&[NUCLEUS])
    }
    fn shell(self, i: usize) -> Target<VItem> {
        self.part(&[SHELLS, i])
    }
    fn electrons(self, shell: usize) -> Target<VItem> {
        self.part(&[ELECTRONS, shell])
    }
    fn electron(self, shell: usize, i: usize) -> Target<VItem> {
        self.part(&[ELECTRONS, shell, i])
    }
}

/// [`BohrAtom::new`] without `::new`: that of the element with this symbol.
#[allow(non_snake_case)]
#[track_caller]
pub fn BohrAtom(symbol: &str) -> BohrAtom {
    BohrAtom::new(symbol)
}
