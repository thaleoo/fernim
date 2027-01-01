//! DNA, inheritance, trees of life and plants for [`fernim`](fernim_core) scenes.
//!
//! - [`Dna`](struct@Dna) is a double helix with the bases that it is given, which
//!   [`Wind`](struct@Wind) winds, unwinds and turns.
//! - [`Strand`](struct@Strand) is a row of bases with their letters, and [`transcribe`] and
//!   [`translate`] go from DNA to RNA and to a protein.
//! - [`Punnett`](struct@Punnett) is the square with what the children of two parents may be.
//! - [`Phylogeny`](struct@Phylogeny) is a tree of species, from its text in the Newick format.
//! - [`Plant`](struct@Plant) grows from a few rules: an L-system.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_bio::{Dna, Wind, transcribe, translate};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let gene = "ATGGCTTGGTAA";
//! let dna = sc.add(Dna(gene).ladder());
//! sc.play(Wind(dna, 1.0));
//! assert_eq!(transcribe(gene), "AUGGCUUGGUAA");
//! let protein: Vec<_> = translate(gene).iter().map(|a| a.name()).collect();
//! assert_eq!(protein, ["methionine", "alanine", "tryptophan"]);
//! ```
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod dna;
mod genes;
mod phylogeny;
mod plant;
mod punnett;
mod strand;

pub use dna::{Dna, Wind};
pub use genes::{Acid, complement, transcribe, translate};
pub use phylogeny::{Phylogeny, PhylogenyHandleExt};
pub use plant::Plant;
pub use punnett::Punnett;
pub use strand::Strand;

use fernim_core::item::VItem;
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, GREEN, ORANGE, RED, YELLOW};

/// The color of a base: A green, T red, U orange, G yellow and C blue.
fn base_color(base: char) -> Color {
    match base {
        'A' => GREEN,
        'T' => RED,
        'U' => ORANGE,
        'G' => YELLOW,
        _ => BLUE,
    }
}

/// Upright letters.
fn label(text: &str, size: f32, color: Color) -> VItem {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    let tex = fernim_text::Tex::new(format!("\"{text}\""));
    tex.font_size(size).color(color).into()
}
