//! Molecules, atoms and reactions for [`fernim`](fernim_core) scenes.
//!
//! - [`Molecule`](struct@Molecule) draws one that is written as SMILES, `"CC(=O)O"`, with its rings
//!   and its double bonds.
//! - [`Molecule3D`](struct@Molecule3D) is one in space, from SMILES or from a file: MOL, SDF, PDB or XYZ.
//! - [`Orbital`](struct@Orbital) is where an electron is, `Orbital("3d_xy")`, or a mix of them.
//! - [`BohrAtom`](struct@BohrAtom) has the electrons of an element in their shells.
//! - [`PeriodicTable`](struct@PeriodicTable) has the 118 [`Element`]s, with their masses, shells and
//!   families.
//! - [`Reaction`] reads `"H2 + O2 -> H2O"`, balances it, and writes it for `Tex`.
//!
//! ```
//! use fernim_chemistry::{Molecule, MoleculeHandleExt, Reaction};
//! use fernim_core::prelude::*;
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let coffee = Molecule("CN1C=NC2=C1C(=O)N(C(=O)N2C)C");
//! assert_eq!(coffee.formula(), "C8H10N4O2");
//! let coffee = sc.add_hidden(coffee);
//! sc.play(Create(coffee));
//! sc.play(coffee.atom(1).anim().scale(1.5));
//!
//! let fire: Reaction = "C3H8 + O2 -> CO2 + H2O".parse()?;
//! let written = sc.add(fernim_text::Tex(fire.balanced()?.tex()));
//! # let _ = written;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bohr;
mod element;
mod embed;
mod files;
mod layout;
mod mesh;
mod molecule;
mod molecule3d;
mod orbital;
mod reaction;
mod smiles;
mod table;

pub use bohr::{BohrAtom, BohrHandleExt};
pub use element::{Element, Family};
pub use molecule::{Molecule, MoleculeHandleExt};
pub use molecule3d::Molecule3D;
pub use orbital::{Orbital, OrbitalError};
pub use reaction::{Formula, Reaction, ReactionError};
pub use smiles::{Atom, Bond, BondKind, MoleculeError};
pub use table::{PeriodicTable, PeriodicTableHandleExt};

use fernim_core::item::VItem;
use fernim_core::math::color::Color;

/// A text as it is drawn.
fn label(source: &str, size: f32, color: Color) -> VItem {
    fernim_text::Tex::new(source)
        .font_size(size)
        .color(color)
        .into()
}
