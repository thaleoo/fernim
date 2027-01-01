//! [`struct@Molecule`].

use crate::label;
use crate::layout::{neighbors, places, rings};
use crate::smiles::{Atom, Bond, BondKind, MoleculeError, read};
use fernim_core::item::{Kept, Line, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{DOWN, LEFT, RIGHT, UP, WHITE};
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::{Vec2, Vec3};
use std::str::FromStr;

/// The children of the root.
pub(crate) const BONDS: usize = 0;
pub(crate) const ATOMS: usize = 1;

/// The size of the letters, in points for each unit of a bond.
const LETTERS: f32 = 38.0;

/// A molecule on the plane, from how it is written as SMILES.
///
/// ```
/// use fernim_chemistry::Molecule;
///
/// let aspirin = Molecule("CC(=O)Oc1ccccc1C(=O)O");
/// assert_eq!(aspirin.formula(), "C9H8O4");
/// assert!((aspirin.mass() - 180.16).abs() < 0.01);
/// ```
///
/// In SMILES each letter is an atom, joined to the one before: `=` and `#` are double and triple
/// bonds, `()` a branch, and a number the start and the end of a ring. Those in lower case are in an
/// aromatic ring. Hydrogens are not written, and what is not usual goes in brackets, as `[Na+]` and
/// `[nH]`. The marks of which side something is on (`@`, `/` and `\`) are read, but not drawn:
/// [`Molecule3D`](struct@crate::Molecule3D) has them.
///
/// Carbons are corners without a letter, unless [`letters`](Self::letters) says otherwise. A large
/// ring that is joined to others in more than an edge may be drawn with some longer bonds.
#[derive(Clone, Debug, PartialEq, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Molecule {
    atoms: Vec<Atom>,
    bonds: Vec<Bond>,
    bond: f32,
    has_letters: bool,
    has_colors: bool,
    color: Color,
    root: VItem,
}

/// Which of `bonds` is between two atoms.
pub(crate) fn bond_between(bonds: &[Bond], a: usize, b: usize) -> Option<usize> {
    let is = |bond: &Bond| bond.atoms == [a, b] || bond.atoms == [b, a];
    bonds.iter().position(is)
}

impl Molecule {
    /// The one that `smiles` writes.
    ///
    /// # Panics
    ///
    /// If it is not a molecule. With `smiles.parse::<Molecule>()` that is an error instead.
    #[track_caller]
    pub fn new(smiles: &str) -> Self {
        match smiles.parse() {
            Ok(molecule) => molecule,
            Err(e) => panic!("fernim: {e}"),
        }
    }

    /// Sets how long the bonds are (default `1.0`). The letters go with them.
    pub fn bond_length(mut self, length: f32) -> Self {
        self.bond = length;
        self.drawn()
    }

    /// Also writes the carbons, with the hydrogens of each one.
    pub fn letters(mut self) -> Self {
        self.has_letters = true;
        self.drawn()
    }

    /// Paints each letter with the [color](crate::Element::color) of its element.
    pub fn colored(mut self) -> Self {
        self.has_colors = true;
        self.drawn()
    }

    /// Sets the color of the bonds, and of the letters if they are not [`colored`](Self::colored)
    /// (default white).
    pub fn ink(mut self, color: Color) -> Self {
        self.color = color;
        self.drawn()
    }

    /// Its atoms, in the order in which they are written.
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// Its bonds.
    pub fn bonds(&self) -> &[Bond] {
        &self.bonds
    }

    /// The bond between two atoms, if there is one.
    pub fn bond_between(&self, a: usize, b: usize) -> Option<usize> {
        crate::molecule::bond_between(&self.bonds, a, b)
    }

    /// The mass of a mole, in grams.
    pub fn mass(&self) -> f64 {
        mass(&self.atoms)
    }

    /// Its formula, with carbon and hydrogen first and the others in order, as `C2H6O`.
    pub fn formula(&self) -> String {
        formula(&self.atoms)
    }

    fn drawn(mut self) -> Self {
        let at = places(self.atoms.len(), &self.bonds);
        let near = neighbors(self.atoms.len(), &self.bonds);
        let atoms: Vec<VItem> = (0..self.atoms.len())
            .map(|i| self.letter(i, &near[i], &at))
            .collect();
        let rings = rings(self.atoms.len(), &self.bonds);
        let bonds = self.bonds.iter().map(|bond| {
            let [a, b] = bond.atoms;
            // towards the middle of the smallest ring that it is in
            let ring = rings.iter().find(|ring| {
                let place = |i: usize| ring.iter().position(|j| *j == i);
                let far = place(a).zip(place(b)).map(|(p, q)| p.abs_diff(q));
                far.is_some_and(|far| far == 1 || far + 1 == ring.len())
            });
            let inside = ring.map(|ring| {
                let middle = ring.iter().map(|j| at[*j]).sum::<Vec2>() / ring.len() as f32;
                let across = (at[b] - at[a]).perp();
                across * (middle - at[a]).dot(across).signum()
            });
            let gap = |i: usize| {
                if atoms[i].children.is_empty() {
                    0.0
                } else {
                    0.27
                }
            };
            self.lines(bond.kind, [at[a], at[b]], [gap(a), gap(b)], inside)
        });
        let bonds = bonds.collect();
        let root = VItem::group(vec![VItem::group(bonds), VItem::group(atoms)]);
        self.root = Kept::redrawn(&self.root, root);
        self
    }

    fn lines(
        &self,
        kind: BondKind,
        ends: [Vec2; 2],
        gaps: [f32; 2],
        inside: Option<Vec2>,
    ) -> VItem {
        let [a, b] = ends;
        let along = (b - a).normalize_or_zero();
        let across = along.perp();
        // each line: how far it is, and how much shorter at its ends
        let lines: Vec<(Vec2, f32)> = match (kind, inside) {
            (BondKind::Single, _) => vec![(Vec2::ZERO, 0.0)],
            (BondKind::Double, Some(inside)) => {
                vec![(Vec2::ZERO, 0.0), (inside.normalize_or_zero() * 0.16, 0.13)]
            }
            (BondKind::Double, None) => vec![(across * 0.075, 0.0), (across * -0.075, 0.0)],
            (BondKind::Triple, _) => {
                vec![
                    (Vec2::ZERO, 0.0),
                    (across * 0.14, 0.08),
                    (across * -0.14, 0.08),
                ]
            }
        };
        let one = |(off, short): (Vec2, f32)| -> VItem {
            let from = (a + along * gaps[0].max(short) + off) * self.bond;
            let to = (b - along * gaps[1].max(short) + off) * self.bond;
            let line = Line::new(from.extend(0.0), to.extend(0.0));
            line.stroke(self.color, 4.0 * self.bond.sqrt()).build()
        };
        VItem::group(lines.into_iter().map(one).collect())
    }

    /// The letters of an atom, which are none for most carbons.
    fn letter(&self, i: usize, near: &[(usize, usize)], at: &[Vec2]) -> VItem {
        let atom = self.atoms[i];
        let is_carbon = atom.element.symbol() == "C" && atom.charge == 0;
        if is_carbon && !self.has_letters && !near.is_empty() {
            return VItem::empty();
        }
        let color = if self.has_colors {
            atom.element.color()
        } else {
            self.color
        };
        let write = |source: &str| label(source, LETTERS * self.bond, color);
        let gap = 0.03 * self.bond;
        let mut letter = write(&format!("\"{}\"", atom.element));
        letter.move_to(Vec3::ZERO);
        let mut end = letter.clone();
        let mut parts = vec![letter];
        if atom.hydrogens > 0 {
            let mut hydrogens = write(&match atom.hydrogens {
                1 => "\"H\"".to_string(),
                n => format!("\"H\"_{n}"),
            });
            // on the side where there are no bonds: the right, the left, or else below or above
            let sides = [RIGHT, LEFT, DOWN, UP];
            let crowd = |side: Vec3| {
                let bonds = near.iter().map(|n| (at[n.0] - at[i]).normalize_or_zero());
                bonds.map(|b| b.dot(side.truncate())).fold(-1.0, f32::max)
            };
            let side = sides.into_iter().find(|s| crowd(*s) < 0.6).unwrap_or(RIGHT);
            hydrogens.next_to(&parts[0], side, gap);
            if side.y == 0.0 {
                hydrogens.align_to(&parts[0], UP);
            }
            if side == RIGHT {
                end = hydrogens.clone();
            }
            parts.push(hydrogens);
        }
        if atom.charge != 0 {
            let sign = if atom.charge > 0 { "plus" } else { "minus" };
            let mut charge = write(&match atom.charge.abs() {
                1 => format!("\"\"^{sign}"),
                n => format!("\"\"^({n} {sign})"),
            });
            charge.next_to(&end, RIGHT, gap);
            let up = end.top().y - charge.center().y;
            charge.shift(UP * up);
            parts.push(charge);
        }
        let mut all = VItem::group(parts);
        all.shift((at[i] * self.bond).extend(0.0));
        all
    }
}

pub(crate) fn mass(atoms: &[Atom]) -> f64 {
    let hydrogen = crate::Element::new("H").mass();
    let one = |a: &Atom| a.element.mass() + hydrogen * a.hydrogens as f64;
    atoms.iter().map(one).sum()
}

pub(crate) fn formula(atoms: &[Atom]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut add = |symbol: &'static str, n: usize| {
        match counts.iter_mut().find(|c| c.0 == symbol) {
            Some(there) => there.1 += n,
            None if n > 0 => counts.push((symbol, n)),
            None => {}
        };
    };
    for atom in atoms {
        add(atom.element.symbol(), 1);
        add("H", atom.hydrogens);
    }
    let has_carbon = counts.iter().any(|c| c.0 == "C");
    counts.sort_by_key(|c| match c.0 {
        "C" => (0, ""),
        "H" if has_carbon => (1, ""),
        other => (2, other),
    });
    let one = |(symbol, n): (&str, usize)| match n {
        1 => symbol.to_string(),
        _ => format!("{symbol}{n}"),
    };
    counts.into_iter().map(one).collect()
}

impl FromStr for Molecule {
    type Err = MoleculeError;

    fn from_str(smiles: &str) -> Result<Self, MoleculeError> {
        let read = read(smiles)?;
        let molecule = Self {
            atoms: read.atoms,
            bonds: read.bonds,
            bond: 1.0,
            has_letters: false,
            has_colors: false,
            color: WHITE,
            root: VItem::empty(),
        };
        Ok(molecule.drawn())
    }
}

/// The parts of a [`Molecule`](struct@Molecule), or of a [`Molecule3D`](struct@crate::Molecule3D),
/// in a scene.
pub trait MoleculeHandleExt {
    /// The letters of an atom, or its ball, from 0 on, in the order in which they are written. Most
    /// carbons have no letters.
    fn atom(self, i: usize) -> Target<VItem>;
    /// The lines or the rods of a bond, which [`bond_between`](Molecule::bond_between) tells.
    fn bond(self, i: usize) -> Target<VItem>;
}

impl MoleculeHandleExt for Handle<Molecule> {
    fn atom(self, i: usize) -> Target<VItem> {
        self.part(&[ATOMS, i])
    }
    fn bond(self, i: usize) -> Target<VItem> {
        self.part(&[BONDS, i])
    }
}

/// [`Molecule::new`] without `::new`: the one that `smiles` writes.
#[allow(non_snake_case)]
#[track_caller]
pub fn Molecule(smiles: &str) -> Molecule {
    Molecule::new(smiles)
}
