//! The [`Element`]s.

use fernim_core::math::color::Color;
use std::fmt;

/// The symbol, the name and the mass of each one. The mass of those that have no stable isotope is
/// that of the one that lasts longest.
const ELEMENTS: [(&str, &str, f64); 118] = [
    ("H", "Hydrogen", 1.008),
    ("He", "Helium", 4.0026),
    ("Li", "Lithium", 6.94),
    ("Be", "Beryllium", 9.0122),
    ("B", "Boron", 10.81),
    ("C", "Carbon", 12.011),
    ("N", "Nitrogen", 14.007),
    ("O", "Oxygen", 15.999),
    ("F", "Fluorine", 18.998),
    ("Ne", "Neon", 20.18),
    ("Na", "Sodium", 22.99),
    ("Mg", "Magnesium", 24.305),
    ("Al", "Aluminium", 26.982),
    ("Si", "Silicon", 28.085),
    ("P", "Phosphorus", 30.974),
    ("S", "Sulfur", 32.06),
    ("Cl", "Chlorine", 35.45),
    ("Ar", "Argon", 39.95),
    ("K", "Potassium", 39.098),
    ("Ca", "Calcium", 40.078),
    ("Sc", "Scandium", 44.956),
    ("Ti", "Titanium", 47.867),
    ("V", "Vanadium", 50.942),
    ("Cr", "Chromium", 51.996),
    ("Mn", "Manganese", 54.938),
    ("Fe", "Iron", 55.845),
    ("Co", "Cobalt", 58.933),
    ("Ni", "Nickel", 58.693),
    ("Cu", "Copper", 63.546),
    ("Zn", "Zinc", 65.38),
    ("Ga", "Gallium", 69.723),
    ("Ge", "Germanium", 72.63),
    ("As", "Arsenic", 74.922),
    ("Se", "Selenium", 78.971),
    ("Br", "Bromine", 79.904),
    ("Kr", "Krypton", 83.798),
    ("Rb", "Rubidium", 85.468),
    ("Sr", "Strontium", 87.62),
    ("Y", "Yttrium", 88.906),
    ("Zr", "Zirconium", 91.224),
    ("Nb", "Niobium", 92.906),
    ("Mo", "Molybdenum", 95.95),
    ("Tc", "Technetium", 97.0),
    ("Ru", "Ruthenium", 101.07),
    ("Rh", "Rhodium", 102.91),
    ("Pd", "Palladium", 106.42),
    ("Ag", "Silver", 107.87),
    ("Cd", "Cadmium", 112.41),
    ("In", "Indium", 114.82),
    ("Sn", "Tin", 118.71),
    ("Sb", "Antimony", 121.76),
    ("Te", "Tellurium", 127.6),
    ("I", "Iodine", 126.9),
    ("Xe", "Xenon", 131.29),
    ("Cs", "Caesium", 132.91),
    ("Ba", "Barium", 137.33),
    ("La", "Lanthanum", 138.91),
    ("Ce", "Cerium", 140.12),
    ("Pr", "Praseodymium", 140.91),
    ("Nd", "Neodymium", 144.24),
    ("Pm", "Promethium", 145.0),
    ("Sm", "Samarium", 150.36),
    ("Eu", "Europium", 151.96),
    ("Gd", "Gadolinium", 157.25),
    ("Tb", "Terbium", 158.93),
    ("Dy", "Dysprosium", 162.5),
    ("Ho", "Holmium", 164.93),
    ("Er", "Erbium", 167.26),
    ("Tm", "Thulium", 168.93),
    ("Yb", "Ytterbium", 173.05),
    ("Lu", "Lutetium", 174.97),
    ("Hf", "Hafnium", 178.49),
    ("Ta", "Tantalum", 180.95),
    ("W", "Tungsten", 183.84),
    ("Re", "Rhenium", 186.21),
    ("Os", "Osmium", 190.23),
    ("Ir", "Iridium", 192.22),
    ("Pt", "Platinum", 195.08),
    ("Au", "Gold", 196.97),
    ("Hg", "Mercury", 200.59),
    ("Tl", "Thallium", 204.38),
    ("Pb", "Lead", 207.2),
    ("Bi", "Bismuth", 208.98),
    ("Po", "Polonium", 209.0),
    ("At", "Astatine", 210.0),
    ("Rn", "Radon", 222.0),
    ("Fr", "Francium", 223.0),
    ("Ra", "Radium", 226.0),
    ("Ac", "Actinium", 227.0),
    ("Th", "Thorium", 232.04),
    ("Pa", "Protactinium", 231.04),
    ("U", "Uranium", 238.03),
    ("Np", "Neptunium", 237.0),
    ("Pu", "Plutonium", 244.0),
    ("Am", "Americium", 243.0),
    ("Cm", "Curium", 247.0),
    ("Bk", "Berkelium", 247.0),
    ("Cf", "Californium", 251.0),
    ("Es", "Einsteinium", 252.0),
    ("Fm", "Fermium", 257.0),
    ("Md", "Mendelevium", 258.0),
    ("No", "Nobelium", 259.0),
    ("Lr", "Lawrencium", 262.0),
    ("Rf", "Rutherfordium", 267.0),
    ("Db", "Dubnium", 268.0),
    ("Sg", "Seaborgium", 269.0),
    ("Bh", "Bohrium", 270.0),
    ("Hs", "Hassium", 269.0),
    ("Mt", "Meitnerium", 277.0),
    ("Ds", "Darmstadtium", 281.0),
    ("Rg", "Roentgenium", 282.0),
    ("Cn", "Copernicium", 285.0),
    ("Nh", "Nihonium", 286.0),
    ("Fl", "Flerovium", 290.0),
    ("Mc", "Moscovium", 290.0),
    ("Lv", "Livermorium", 293.0),
    ("Ts", "Tennessine", 294.0),
    ("Og", "Oganesson", 294.0),
];

/// The last element of each row of the table.
const ENDS: [usize; 7] = [2, 10, 18, 36, 54, 86, 118];

/// The order in which the shells and their parts are filled: the shell and how many fit.
const ORDER: [(usize, usize); 19] = [
    (1, 2),
    (2, 2),
    (2, 6),
    (3, 2),
    (3, 6),
    (4, 2),
    (3, 10),
    (4, 6),
    (5, 2),
    (4, 10),
    (5, 6),
    (6, 2),
    (4, 14),
    (5, 10),
    (6, 6),
    (7, 2),
    (5, 14),
    (6, 10),
    (7, 6),
];

/// Those that move electrons to another part, with how many are in each shell.
const EXCEPTIONS: [(usize, &[usize]); 20] = [
    (24, &[2, 8, 13, 1]),
    (29, &[2, 8, 18, 1]),
    (41, &[2, 8, 18, 12, 1]),
    (42, &[2, 8, 18, 13, 1]),
    (44, &[2, 8, 18, 15, 1]),
    (45, &[2, 8, 18, 16, 1]),
    (46, &[2, 8, 18, 18]),
    (47, &[2, 8, 18, 18, 1]),
    (57, &[2, 8, 18, 18, 9, 2]),
    (58, &[2, 8, 18, 19, 9, 2]),
    (64, &[2, 8, 18, 25, 9, 2]),
    (78, &[2, 8, 18, 32, 17, 1]),
    (79, &[2, 8, 18, 32, 18, 1]),
    (89, &[2, 8, 18, 32, 18, 9, 2]),
    (90, &[2, 8, 18, 32, 18, 10, 2]),
    (91, &[2, 8, 18, 32, 20, 9, 2]),
    (92, &[2, 8, 18, 32, 21, 9, 2]),
    (93, &[2, 8, 18, 32, 22, 9, 2]),
    (96, &[2, 8, 18, 32, 25, 9, 2]),
    (103, &[2, 8, 18, 32, 32, 8, 3]),
];

/// A chemical element.
///
/// ```
/// use fernim_chemistry::Element;
///
/// let iron = Element::new("Fe");
/// assert_eq!((iron.number(), iron.name()), (26, "Iron"));
/// assert_eq!((iron.period(), iron.group()), (4, Some(8)));
/// assert_eq!(iron.shells(), [2, 8, 14, 2]);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Element(u8);

/// The kinds of elements, as the table is usually painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// Lithium and those below it.
    Alkali,
    /// Beryllium and those below it.
    AlkalineEarth,
    /// From lanthanum to lutetium.
    Lanthanide,
    /// From actinium to lawrencium.
    Actinide,
    /// Those of the groups from 3 to 12.
    Transition,
    /// The other metals, such as aluminium.
    PostTransition,
    /// Between metals and those that are not, such as silicon.
    Metalloid,
    /// Hydrogen, carbon and others that are not metals.
    Nonmetal,
    /// Fluorine and those below it.
    Halogen,
    /// Helium and those below it.
    NobleGas,
}

impl Element {
    /// The one with this symbol, such as `"Fe"`.
    ///
    /// # Panics
    ///
    /// If there is none. [`find`](Self::find) gives `None` instead.
    #[track_caller]
    pub fn new(symbol: &str) -> Self {
        match Self::find(symbol) {
            Some(element) => element,
            None => panic!("fernim: there is no element `{symbol}`"),
        }
    }

    /// The one with this symbol, if there is one.
    pub fn find(symbol: &str) -> Option<Self> {
        let i = ELEMENTS.iter().position(|e| e.0 == symbol)?;
        Some(Self(i as u8 + 1))
    }

    /// All of them, from hydrogen on.
    pub fn all() -> impl Iterator<Item = Self> {
        (1..=ELEMENTS.len() as u8).map(Self)
    }

    /// How many protons it has.
    pub fn number(self) -> usize {
        self.0.into()
    }

    /// Its symbol.
    pub fn symbol(self) -> &'static str {
        ELEMENTS[self.number() - 1].0
    }

    /// Its name, in English.
    pub fn name(self) -> &'static str {
        ELEMENTS[self.number() - 1].1
    }

    /// The mass of a mole, in grams. If it has no stable isotope, that of the one that lasts longest.
    pub fn mass(self) -> f64 {
        ELEMENTS[self.number() - 1].2
    }

    /// Its row in the table, from 1 to 7.
    pub fn period(self) -> usize {
        ENDS.partition_point(|end| *end < self.number()) + 1
    }

    /// Its column in the table, from 1 to 18. `None` for those that go apart, from lanthanum to
    /// ytterbium and from actinium to nobelium.
    pub fn group(self) -> Option<usize> {
        let period = self.period();
        let before = if period == 1 { 0 } else { ENDS[period - 2] };
        let (place, size) = (self.number() - before, ENDS[period - 1] - before);
        match (place, size) {
            (1, _) => Some(1),
            (2, 2) => Some(18),
            (2, _) => Some(2),
            (_, 32) if place < 17 => None,
            _ => Some(18 + place - size),
        }
    }

    /// What kind of element it is.
    pub fn family(self) -> Family {
        match self.number() {
            1 | 6..=8 | 15 | 16 | 34 => Family::Nonmetal,
            5 | 14 | 32 | 33 | 51 | 52 => Family::Metalloid,
            9 | 17 | 35 | 53 | 85 | 117 => Family::Halogen,
            57..=71 => Family::Lanthanide,
            89..=103 => Family::Actinide,
            _ => match self.group() {
                Some(1) => Family::Alkali,
                Some(2) => Family::AlkalineEarth,
                Some(18) => Family::NobleGas,
                Some(3..=12) => Family::Transition,
                _ => Family::PostTransition,
            },
        }
    }

    /// How many electrons there are in each shell, from the inside.
    pub fn shells(self) -> Vec<usize> {
        if let Some((_, shells)) = EXCEPTIONS.iter().find(|e| e.0 == self.number()) {
            return shells.to_vec();
        }
        let mut shells = vec![0; 7];
        let mut left = self.number();
        for (shell, room) in ORDER {
            let count = left.min(room);
            shells[shell - 1] += count;
            left -= count;
        }
        shells.retain(|count| *count > 0);
        shells
    }

    /// The radius of its atoms where they are joined to others, in ångströms: a single bond is as long
    /// as the radii of both. For those after curium, which are not known, it is 1.7.
    pub fn radius(self) -> f32 {
        f32::from(RADII.get(self.number() - 1).copied().unwrap_or(170)) / 100.0
    }

    /// How near to it the atoms of other molecules come, in ångströms: the radius of van der Waals.
    /// For those in which it was not measured, it is 0.6 more than [`radius`](Self::radius).
    pub fn reach(self) -> f32 {
        let known = REACHES.iter().find(|r| r.0 == self.symbol());
        known.map_or(self.radius() + 0.6, |r| r.1)
    }

    /// The color of its atoms in models: white for hydrogen, red for oxygen and so on. That of
    /// carbon is a gray that is seen on black.
    pub fn color(self) -> Color {
        let [r, g, b] = match self.symbol() {
            "H" => [0.95, 0.95, 0.95],
            "C" => [0.62, 0.62, 0.62],
            "N" => [0.32, 0.47, 1.0],
            "O" => [1.0, 0.25, 0.22],
            "F" | "Cl" => [0.3, 0.85, 0.35],
            "Br" => [0.75, 0.3, 0.2],
            "I" => [0.65, 0.3, 0.8],
            "P" => [1.0, 0.55, 0.1],
            "S" => [1.0, 0.85, 0.2],
            "B" => [1.0, 0.7, 0.65],
            _ => match self.family() {
                Family::Alkali => [0.6, 0.35, 0.9],
                Family::AlkalineEarth => [0.25, 0.65, 0.3],
                Family::NobleGas => [0.3, 0.85, 0.9],
                _ => [0.85, 0.6, 0.45],
            },
        };
        Color(r, g, b, 1.0)
    }
}

/// The radius of each element in a single bond, in hundredths of an ångström, as Cordero and others
/// found them in 2008 from the crystals that are known. Those of iron, manganese and cobalt are of low
/// spin, and that of carbon is of four bonds.
#[rustfmt::skip]
const RADII: [u16; 96] = [
    31, 28, 128, 96, 84, 76, 71, 66, 57, 58, 166, 141, 121, 111, 107, 105, 102, 106, 203, 176,
    170, 160, 153, 139, 139, 132, 126, 124, 132, 122, 122, 120, 119, 120, 120, 116, 220, 195, 190, 175,
    164, 154, 147, 146, 142, 139, 145, 144, 142, 139, 139, 138, 139, 140, 244, 215, 207, 204, 203, 201,
    199, 198, 198, 196, 194, 192, 192, 189, 190, 187, 187, 175, 170, 162, 151, 144, 141, 136, 136, 132,
    145, 146, 148, 140, 150, 150, 260, 221, 215, 206, 200, 196, 190, 187, 180, 169,
];

/// The radii of van der Waals of Bondi (1964), with that of hydrogen of Rowland and Taylor (1996).
#[rustfmt::skip]
const REACHES: [(&str, f32); 38] = [
    ("H", 1.1), ("He", 1.4), ("Li", 1.82), ("C", 1.7), ("N", 1.55), ("O", 1.52), ("F", 1.47),
    ("Ne", 1.54), ("Na", 2.27), ("Mg", 1.73), ("Si", 2.1), ("P", 1.8), ("S", 1.8), ("Cl", 1.75),
    ("Ar", 1.88), ("K", 2.75), ("Ni", 1.63), ("Cu", 1.4), ("Zn", 1.39), ("Ga", 1.87), ("As", 1.85),
    ("Se", 1.9), ("Br", 1.85), ("Kr", 2.02), ("Pd", 1.63), ("Ag", 1.72), ("Cd", 1.58), ("In", 1.93),
    ("Sn", 2.17), ("Te", 2.06), ("I", 1.98), ("Xe", 2.16), ("Pt", 1.75), ("Au", 1.66), ("Hg", 1.55),
    ("Tl", 1.96), ("Pb", 2.02), ("U", 1.86),
];

impl fmt::Debug for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}
