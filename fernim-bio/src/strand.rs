//! [`struct@Strand`].

use crate::genes::bases;
use crate::{base_color, label};
use fernim_core::item::{IntoPaint, RoundedRectangle, VItem};
use fernim_core::math::color::Color;
use fernim_macros::Visual;
use glam::Vec3;

/// A row of bases of DNA or RNA, each one a square with its letter.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_bio::{Strand, transcribe};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dna = Strand("ATGGCT").shift(UP).on(&mut sc);
/// let rna = Strand(&transcribe("ATGGCT")).on(&mut sc);
/// sc.play(FadeIn(dna));
/// sc.play(LaggedStartMap(FadeIn, rna, 0.2)); // base by base
/// sc.play(Indicate(dna.part(&[0]))); // the first one
/// ```
///
/// Its children are the bases, from left to right, and [`codon`](Self::codon) is where three of them are.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Strand {
    root: VItem,
}

impl Strand {
    /// A row with these bases. Spaces are left out.
    ///
    /// # Panics
    ///
    /// If there is something that is not a base.
    #[track_caller]
    pub fn new(text: &str) -> Self {
        let bases = bases(text);
        let middle = (bases.len() as f32 - 1.0) / 2.0;
        let tile = |(i, base): (usize, &char)| {
            let color = base_color(*base);
            let square = RoundedRectangle::new(0.6, 0.6, 0.1);
            let mut square = square
                .fill(color.into_paint(), 1.0)
                .stroke(color, 0.0)
                .build();
            let mut letter = label(&base.to_string(), 34.0, Color(0.08, 0.09, 0.11, 1.0));
            letter.move_to(Vec3::ZERO);
            square.children.push(letter);
            square.shift(Vec3::X * ((i as f32 - middle) * 0.68));
            square
        };
        Self {
            root: VItem::group(bases.iter().enumerate().map(tile).collect()),
        }
    }

    /// The middle of three bases, from the first ones on, 0.
    ///
    /// # Panics
    ///
    /// If there are not as many.
    #[track_caller]
    pub fn codon(&self, i: usize) -> Vec3 {
        let Some(three) = self.root.children.get(3 * i..3 * i + 3) else {
            let all = self.root.children.len() / 3;
            panic!("fernim: there is no codon {i} in a strand with {all}");
        };
        three[1].center()
    }
}

/// [`Strand::new`] without `::new`: a row with these bases.
#[allow(non_snake_case)]
#[track_caller]
pub fn Strand(bases: &str) -> Strand {
    Strand::new(bases)
}
