//! [`struct@Molecule3D`].

use crate::embed::{self, Whole};
use crate::files;
use crate::layout::neighbors;
use crate::molecule::{ATOMS, BONDS, MoleculeHandleExt, formula, mass};
use crate::smiles::{Atom, Bond, BondKind, MoleculeError, read};
use fernim_core::item::{Dot3D, Kept, Line3D, VItem};
use fernim_core::math::color::Color;
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::Vec3;
use std::path::Path;
use std::str::FromStr;

/// A molecule in space, with its atoms as balls and its bonds as rods.
///
/// ```
/// use fernim_chemistry::Molecule3D;
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.set_camera(Camera::default().orbit(0.0, 60.0 * DEGREES).fov(30.0 * DEGREES));
/// let water = Molecule3D("O");
/// assert_eq!((water.formula(), water.atoms().len()), ("H2O".into(), 3));
/// assert!((water.angle(1, 0, 2) / DEGREES - 104.5).abs() < 1.0);
/// let water = sc.add(water);
/// sc.play(water.anim().rotate_axis(TAU, OUT, ORIGIN).duration(4.0));
/// ```
///
/// # Where the atoms go
///
/// From [SMILES](struct@crate::Molecule), each atom has its pairs of electrons as far from each other
/// as they can be, and the bonds are as long as the [radii](crate::Element::radius) of their atoms,
/// less if they are double or triple. It is near to the real one, by some hundredths of an ångström
/// and some degrees, but it is not measured nor computed from its energy: what turns freely may be
/// turned in another way, and a metal has its bonds as four or more balls would be. The marks `@`,
/// `/` and `\` say which of two mirror images it is, and what is on the same side of a double bond.
/// Without them it is one of them.
///
/// The hydrogens are atoms too, after the others. What is not joined is not told apart, so each
/// molecule goes on its own.
///
/// Those of a file are where the file says: [`open`](Self::open), [`from_mol`](Self::from_mol),
/// [`from_pdb`](Self::from_pdb) and [`from_xyz`](Self::from_xyz).
#[derive(Clone, Debug, PartialEq, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Molecule3D {
    atoms: Vec<Atom>,
    bonds: Vec<Bond>,
    /// In ångströms, around the origin.
    at: Vec<Vec3>,
    unit: f32,
    look: Look,
    has_hydrogens: bool,
    root: VItem,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Balls,
    Sticks,
    Filled,
}

/// How large a ball is, of what the atom takes.
const BALL: f32 = 0.27;
/// The radius of a bond, of each line of a double one, and of a bond of sticks, in ångströms.
const RODS: [f32; 3] = [0.1, 0.07, 0.17];

impl Molecule3D {
    /// The one that `smiles` writes.
    ///
    /// # Panics
    ///
    /// If it is not a molecule. With `smiles.parse::<Molecule3D>()` that is an error instead.
    #[track_caller]
    pub fn new(smiles: &str) -> Self {
        match smiles.parse() {
            Ok(molecule) => molecule,
            Err(e) => panic!("fernim: {e}"),
        }
    }

    pub(crate) fn at(atoms: Vec<Atom>, bonds: Vec<Bond>, at: Vec<Vec3>) -> Self {
        let molecule = Self {
            atoms,
            bonds,
            at,
            unit: 0.8,
            look: Look::Balls,
            has_hydrogens: true,
            root: VItem::empty(),
        };
        molecule.drawn()
    }

    /// The one of a file, whose name ends in `.mol`, `.sdf`, `.pdb`, `.ent` or `.xyz`.
    ///
    /// Returns an error if it cannot be read, or if it is not a molecule.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, MoleculeError> {
        let path = path.as_ref();
        let error = |why: String| MoleculeError::of_file(path.display().to_string(), why);
        let end = path.extension().unwrap_or_default().to_string_lossy();
        let read = match &end.to_lowercase()[..] {
            "mol" | "sdf" => Self::from_mol,
            "pdb" | "ent" => Self::from_pdb,
            "xyz" => Self::from_xyz,
            _ => {
                return Err(error(
                    "its name must end in mol, sdf, pdb, ent or xyz".into(),
                ));
            }
        };
        let text = std::fs::read_to_string(path).map_err(|e| error(e.to_string()))?;
        read(&text).map_err(|e| error(e.to_string()))
    }

    /// The first molecule of a MOL or SDF file, of the version V2000, with the places and the bonds
    /// that it has. PubChem gives them with "3D Conformer".
    ///
    /// Returns an error with the line that is wrong.
    pub fn from_mol(text: &str) -> Result<Self, MoleculeError> {
        files::mol(text).map(|(atoms, bonds, at)| Self::at(atoms, bonds, at))
    }

    /// The first model of a PDB file, as those of the Protein Data Bank, without its waters.
    ///
    /// Such a file does not have most of the bonds: two atoms are joined if they are as near as a
    /// bond is long, and then the bond is single.
    ///
    /// Returns an error with the line that is wrong.
    pub fn from_pdb(text: &str) -> Result<Self, MoleculeError> {
        files::pdb(text).map(|(atoms, bonds, at)| Self::at(atoms, bonds, at))
    }

    /// The first molecule of an XYZ file: how many atoms there are, a line with anything, and a line
    /// for each atom with its symbol and its place in ångströms. Two atoms are joined if they are as
    /// near as a bond is long, and all the bonds are single.
    ///
    /// Returns an error with the line that is wrong.
    ///
    /// ```
    /// use fernim_chemistry::Molecule3D;
    ///
    /// let text = "3\nwater\nO 0.0 0.0 0.0\nH 0.96 0.0 0.0\nH -0.24 0.93 0.0\n";
    /// assert_eq!(Molecule3D::from_xyz(text)?.bonds().len(), 2);
    /// # Ok::<(), fernim_chemistry::MoleculeError>(())
    /// ```
    pub fn from_xyz(text: &str) -> Result<Self, MoleculeError> {
        files::xyz(text).map(|(atoms, bonds, at)| Self::at(atoms, bonds, at))
    }

    /// Sets how many units of the scene an ångström is (default `0.8`).
    pub fn unit(mut self, units: f32) -> Self {
        self.unit = units;
        self.drawn()
    }

    /// Draws each atom as large as it [is for others](crate::Element::reach), so that the bonds are
    /// not seen.
    pub fn space_filling(mut self) -> Self {
        self.look = Look::Filled;
        self.drawn()
    }

    /// Draws only the bonds, thicker. It is better for one with hundreds of atoms.
    pub fn sticks(mut self) -> Self {
        self.look = Look::Sticks;
        self.drawn()
    }

    /// Leaves the hydrogens out of the drawing, with their bonds.
    pub fn no_hydrogens(mut self) -> Self {
        self.has_hydrogens = false;
        self.drawn()
    }

    /// Its mirror image, with left and right swapped.
    ///
    /// ```
    /// use fernim_chemistry::Molecule3D;
    ///
    /// let one = Molecule3D("C[C@@H](C(=O)O)N"); // of the two of alanine, the one of proteins
    /// let other = one.clone().mirrored();
    /// assert_eq!(one.places()[0].x, -other.places()[0].x);
    /// assert_eq!(one.places()[0].z, other.places()[0].z);
    /// ```
    pub fn mirrored(mut self) -> Self {
        for p in &mut self.at {
            p.x = -p.x;
        }
        self.drawn()
    }

    /// Its atoms: those that are written, in order, and then their hydrogens.
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// Its bonds: those that are written, and then those of the hydrogens.
    pub fn bonds(&self) -> &[Bond] {
        &self.bonds
    }

    /// The bond between two atoms, if there is one.
    pub fn bond_between(&self, a: usize, b: usize) -> Option<usize> {
        crate::molecule::bond_between(&self.bonds, a, b)
    }

    /// Where each atom is, in ångströms, with the middle of all of them at the origin.
    pub fn places(&self) -> &[Vec3] {
        &self.at
    }

    /// How far two atoms are from each other, in ångströms.
    ///
    /// # Panics
    ///
    /// If one of them is not there.
    #[track_caller]
    pub fn distance(&self, a: usize, b: usize) -> f32 {
        self.at[a].distance(self.at[b])
    }

    /// The angle at the atom `b` between `a` and `c`, in radians.
    ///
    /// # Panics
    ///
    /// If one of them is not there.
    #[track_caller]
    pub fn angle(&self, a: usize, b: usize, c: usize) -> f32 {
        (self.at[a] - self.at[b]).angle_between(self.at[c] - self.at[b])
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
        let near = neighbors(self.atoms.len(), &self.bonds);
        let is_out = |i: usize| !self.has_hydrogens && self.atoms[i].element.symbol() == "H";
        // fewer cells for each one if there are many
        let cells = match self.atoms.len() {
            ..=150 => (32, 16),
            151..=800 => (20, 10),
            _ => (12, 6),
        };
        let color = |i: usize| self.atoms[i].element.color();
        let ball = |i: usize| -> VItem {
            let radius = match self.look {
                Look::Balls => BALL * self.atoms[i].element.reach(),
                Look::Sticks => RODS[2],
                Look::Filled => self.atoms[i].element.reach(),
            };
            if is_out(i) {
                return VItem::empty();
            }
            let ball = Dot3D::new(self.at[i] * self.unit).radius(radius * self.unit);
            let ball = ball.resolution(cells.0, cells.1).color(color(i));
            ball.shine(0.4).build()
        };
        let rod = |from: Vec3, to: Vec3, radius: f32, color: Color| -> VItem {
            let line = Line3D::new(from * self.unit, to * self.unit);
            let line = line.radius(radius * self.unit).color(color).shine(0.2);
            line.resolution(cells.1, 1).build()
        };
        let bond = |bond: &Bond| -> VItem {
            let [a, b] = bond.atoms;
            if is_out(a) || is_out(b) || self.look == Look::Filled {
                return VItem::empty();
            }
            let (from, to) = (self.at[a], self.at[b]);
            let along = (to - from).normalize_or_zero();
            // side by side on the plane of what is next to them
            let others = near[a].iter().chain(&near[b]).map(|n| n.0);
            let beside = others
                .filter(|i| *i != a && *i != b)
                .map(|i| (self.at[i] - from).reject_from_normalized(along))
                .max_by(|p, q| p.length().total_cmp(&q.length()));
            let beside = beside
                .filter(|p| p.length() > 0.2)
                .and_then(Vec3::try_normalize);
            let beside = beside.unwrap_or_else(|| along.any_orthonormal_vector());
            let (places, radius): (&[f32], f32) = match (bond.kind, self.look) {
                (BondKind::Single, Look::Sticks) => (&[0.0], RODS[2]),
                (BondKind::Double, Look::Sticks) => (&[-0.13, 0.13], RODS[0]),
                (BondKind::Triple, Look::Sticks) => (&[-0.18, 0.0, 0.18], RODS[1]),
                (BondKind::Single, _) => (&[0.0], RODS[0]),
                (BondKind::Double, _) => (&[-0.13, 0.13], RODS[1]),
                (BondKind::Triple, _) => (&[-0.18, 0.0, 0.18], RODS[1]),
            };
            // each half has the color of its atom
            let middle = (from + to) / 2.0;
            let halves = places.iter().flat_map(|by| {
                let by = beside * *by;
                [
                    rod(from + by, middle + by, radius, color(a)),
                    rod(middle + by, to + by, radius, color(b)),
                ]
            });
            VItem::group(halves.collect())
        };
        let bonds = self.bonds.iter().map(bond).collect();
        let atoms = (0..self.atoms.len()).map(ball).collect();
        let mut parts = vec![VItem::empty(), VItem::empty()];
        parts[BONDS] = VItem::group(bonds);
        parts[ATOMS] = VItem::group(atoms);
        self.root = Kept::redrawn(&self.root, VItem::group(parts));
        self
    }
}

impl FromStr for Molecule3D {
    type Err = MoleculeError;

    fn from_str(smiles: &str) -> Result<Self, MoleculeError> {
        let read = read(smiles)?;
        let (mut atoms, mut bonds) = (read.atoms, read.bonds);
        for i in 0..atoms.len() {
            for _ in 0..std::mem::take(&mut atoms[i].hydrogens) {
                bonds.push(Bond {
                    atoms: [i, atoms.len()],
                    kind: BondKind::Single,
                });
                atoms.push(Atom {
                    element: crate::Element::new("H"),
                    hydrogens: 0,
                    charge: 0,
                });
            }
        }
        let whole = Whole {
            atoms,
            bonds,
            hands: read.hands,
            sides: read.sides,
        };
        let at = embed::places(&whole);
        Ok(Self::at(whole.atoms, whole.bonds, at))
    }
}

impl MoleculeHandleExt for Handle<Molecule3D> {
    fn atom(self, i: usize) -> Target<VItem> {
        self.part(&[ATOMS, i])
    }
    fn bond(self, i: usize) -> Target<VItem> {
        self.part(&[BONDS, i])
    }
}

/// [`Molecule3D::new`] without `::new`: the one that `smiles` writes.
#[allow(non_snake_case)]
#[track_caller]
pub fn Molecule3D(smiles: &str) -> Molecule3D {
    Molecule3D::new(smiles)
}
