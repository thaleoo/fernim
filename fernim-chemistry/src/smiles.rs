//! Reading a molecule written as SMILES.
//!
//! What is in a file is in [`crate::files`].

use crate::element::Element;
use std::fmt;

/// How two atoms are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BondKind {
    /// One pair of electrons.
    Single,
    /// Two pairs.
    Double,
    /// Three pairs.
    Triple,
}

impl BondKind {
    pub(crate) fn order(self) -> usize {
        match self {
            Self::Single => 1,
            Self::Double => 2,
            Self::Triple => 3,
        }
    }
}

/// An atom of a molecule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Atom {
    /// What it is.
    pub element: Element,
    /// How many hydrogens it has that are not atoms of the molecule on their own.
    pub hydrogens: usize,
    /// Its charge, in electrons that it lacks.
    pub charge: i32,
}

/// A bond, between two atoms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bond {
    /// The atoms, from 0 on, in the order in which they are written.
    pub atoms: [usize; 2],
    /// How they are joined.
    pub kind: BondKind,
}

/// What is wrong with a molecule that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoleculeError {
    place: Place,
    why: String,
}

/// Where the mistake is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// At a character of this text.
    Smiles(String, usize),
    /// At a line of a file of this format, from 1 on.
    Line(&'static str, usize),
    /// The file itself.
    File(String),
}

impl MoleculeError {
    pub(crate) fn at_line(format: &'static str, line: usize, why: impl Into<String>) -> Self {
        Self {
            place: Place::Line(format, line),
            why: why.into(),
        }
    }

    pub(crate) fn of_file(path: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            place: Place::File(path.into()),
            why: why.into(),
        }
    }
}

impl fmt::Display for MoleculeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = &self.why;
        match &self.place {
            Place::Smiles(text, at) => {
                let at = at + 1;
                write!(
                    f,
                    "`{text}` is not a molecule in SMILES: {why}, at character {at}"
                )
            }
            Place::Line(format, line) => {
                write!(
                    f,
                    "that is not a molecule in {format}: {why}, at line {line}"
                )
            }
            Place::File(path) => write!(f, "the molecule of `{path}` was not read: {why}"),
        }
    }
}

impl std::error::Error for MoleculeError {}

/// An atom as it is read.
struct Read {
    atom: Atom,
    is_aromatic: bool,
    /// Whether its hydrogens are told, as in `[nH]`.
    is_told: bool,
    at: usize,
    /// Whether the others go around it clockwise from the first one, if it is told: `@@`.
    turn: Option<bool>,
}

/// A bond as it is read: `None` is one that is not written.
type Link = (usize, usize, Option<char>);

/// A molecule as it is read.
pub(crate) struct Smiles {
    pub atoms: Vec<Atom>,
    pub bonds: Vec<Bond>,
    pub hands: Vec<Hand>,
    /// For the end `a` of a double bond, another atom that is joined to it and whether that one is
    /// above: `(a, other, is_above)`. Two that are above, or below, are on the same side.
    pub sides: Vec<(usize, usize, bool)>,
}

/// Which way the four atoms around another one go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hand {
    pub center: usize,
    /// In the order in which they are written. `None` is a hydrogen that is not an atom on its own.
    pub around: [Option<usize>; 4],
    /// Whether the last three go clockwise as they are seen from the first one.
    pub is_clockwise: bool,
}

pub(crate) fn read(text: &str) -> Result<Smiles, MoleculeError> {
    let chars: Vec<char> = text.trim().chars().collect();
    let error = |at: usize, why: &str| MoleculeError {
        place: Place::Smiles(text.into(), at),
        why: why.into(),
    };
    // what each atom is joined to, in order: a ring that is not closed yet has its number
    let mut around: Vec<Vec<Around>> = Vec::new();
    let mut atoms: Vec<Read> = Vec::new();
    let mut links: Vec<Link> = Vec::new();
    let mut open: Vec<(usize, usize, Option<char>, usize)> = Vec::new();
    let (mut branches, mut last, mut bond) = (Vec::new(), None, None);
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        let c = chars[i];
        i += 1;
        match c {
            '(' => branches.push((
                last.ok_or_else(|| error(start, "nothing to branch from"))?,
                start,
            )),
            ')' => {
                last = Some(
                    branches
                        .pop()
                        .ok_or_else(|| error(start, "`)` without its `(`"))?
                        .0,
                )
            }
            '-' | '=' | '#' | ':' | '/' | '\\' => bond = Some(c),
            '.' => (last, bond) = (None, None),
            '0'..='9' | '%' => {
                let number: String = if c == '%' {
                    i += 2;
                    chars
                        .get(start + 1..i)
                        .ok_or_else(|| error(start, "`%` takes two digits"))?
                        .iter()
                        .collect()
                } else {
                    c.into()
                };
                let number: usize = number
                    .parse()
                    .map_err(|_| error(start, "`%` takes two digits"))?;
                let here = last.ok_or_else(|| error(start, "a ring starts at an atom"))?;
                match open.iter().position(|o| o.0 == number) {
                    Some(k) => {
                        let (_, there, first, _) = open.remove(k);
                        let twice = links
                            .iter()
                            .any(|l| [(l.0, l.1), (l.1, l.0)].contains(&(here, there)));
                        if here == there || twice {
                            return Err(error(start, "a ring needs three atoms"));
                        }
                        links.push((there, here, bond.or(first)));
                        for end in &mut around[there] {
                            if *end == Around::Ring(number) {
                                *end = Around::Atom(here);
                            }
                        }
                        around[here].push(Around::Atom(there));
                    }
                    None => {
                        open.push((number, here, bond, start));
                        around[here].push(Around::Ring(number));
                    }
                }
                bond = None;
            }
            _ => {
                let read = if c == '[' {
                    let end = chars[i..].iter().position(|c| *c == ']');
                    let end = i + end.ok_or_else(|| error(start, "`[` without its `]`"))?;
                    let inside = &chars[i..end];
                    i = end + 1;
                    bracket(inside, start).ok_or_else(|| error(start, "that is not an atom"))?
                } else {
                    let two: String = chars[start..(start + 2).min(chars.len())].iter().collect();
                    let (symbol, size) = match &two[..] {
                        "Cl" | "Br" => (two, 2),
                        _ => (c.to_string(), 1),
                    };
                    i = start + size;
                    let is_aromatic = "bcnops".contains(&symbol);
                    let plain = ["B", "C", "N", "O", "P", "S", "F", "Cl", "Br", "I"];
                    if !is_aromatic && !plain.contains(&&symbol[..]) {
                        return Err(error(start, "that is not an atom, or it goes in `[]`"));
                    }
                    let element = Element::find(
                        &symbol
                            .to_uppercase()
                            .replace("CL", "Cl")
                            .replace("BR", "Br"),
                    );
                    Read {
                        atom: Atom {
                            element: element.ok_or_else(|| error(start, "that is not an atom"))?,
                            hydrogens: 0,
                            charge: 0,
                        },
                        is_aromatic,
                        is_told: false,
                        at: start,
                        turn: None,
                    }
                };
                let here = atoms.len();
                let mut own = Vec::new();
                if let Some(there) = last {
                    links.push((there, here, bond));
                    around[there].push(Around::Atom(here));
                    own.push(Around::Atom(there));
                }
                own.extend((0..read.atom.hydrogens).map(|_| Around::Hydrogen));
                around.push(own);
                atoms.push(read);
                (last, bond) = (Some(here), None);
            }
        }
    }
    if let Some((_, at)) = branches.last() {
        return Err(error(*at, "`(` without its `)`"));
    }
    if let Some(ring) = open.first() {
        return Err(error(ring.3, "a ring that is not closed"));
    }
    if atoms.is_empty() {
        return Err(error(0, "there are no atoms"));
    }
    let hands = atoms.iter().zip(&around).enumerate();
    let hands = hands.filter_map(|(center, (atom, around))| {
        let around: [Around; 4] = around[..].try_into().ok()?;
        Some(Hand {
            center,
            around: around.map(|end| match end {
                Around::Atom(i) => Some(i),
                _ => None,
            }),
            is_clockwise: atom.turn?,
        })
    });
    let hands = hands.collect();
    let slanted = links.iter().filter_map(|&(a, b, sign)| {
        let up = match sign? {
            '/' => true,
            '\\' => false,
            _ => return None,
        };
        Some([(a, b, up), (b, a, !up)])
    });
    let sides = slanted.flatten().collect();
    let (atoms, bonds) = finish(atoms, &links).map_err(|at| {
        error(
            at,
            "the bonds of the ring cannot be single and double in turns",
        )
    })?;
    Ok(Smiles {
        atoms,
        bonds,
        hands,
        sides,
    })
}

/// What an atom is joined to, while it is read.
#[derive(Clone, Copy, PartialEq)]
enum Around {
    Atom(usize),
    /// One without an atom on its own.
    Hydrogen,
    /// The other end of the ring with this number.
    Ring(usize),
}

/// What is inside of `[]`.
fn bracket(inside: &[char], at: usize) -> Option<Read> {
    let text: String = inside.iter().collect();
    // the isotope is not drawn
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let mut chars = rest.chars();
    let first = chars.next()?;
    let long: String = rest.chars().take(2).collect();
    // selenium and arsenic may be in an aromatic ring too
    let long = match &long[..] {
        "se" => "Se".into(),
        "as" => "As".into(),
        _ if first.is_uppercase() => long,
        _ => String::new(),
    };
    let (element, size) = match Element::find(&long) {
        Some(element) if long.len() == 2 => (element, 2),
        _ => (Element::find(&first.to_uppercase().to_string())?, 1),
    };
    let rest = rest.get(size..)?;
    let marks = rest.len() - rest.trim_start_matches('@').len();
    let mut rest = &rest[marks..];
    let mut number = |sign: &[char]| -> Option<(usize, bool)> {
        let sign = rest.chars().next().filter(|c| sign.contains(c))?;
        let same = rest.len() - rest.trim_start_matches(sign).len();
        rest = &rest[same..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let count = rest[..digits].parse().unwrap_or(same);
        rest = &rest[digits..];
        Some((count, sign == '-'))
    };
    let hydrogens = number(&['H']).map_or(0, |n| n.0);
    let charge =
        number(&['+', '-']).map_or(0, |(n, minus)| if minus { -(n as i32) } else { n as i32 });
    if !rest.is_empty() || hydrogens > 9 || charge.abs() > 9 {
        return None;
    }
    Some(Read {
        atom: Atom {
            element,
            hydrogens,
            charge,
        },
        is_aromatic: first.is_lowercase(),
        is_told: true,
        at,
        turn: (marks > 0).then_some(marks > 1),
    })
}

/// Tells the double bonds of the aromatic rings and the hydrogens that are not written. The error
/// is where the atom is that has no other to be joined to twice.
fn finish(read: Vec<Read>, links: &[Link]) -> Result<(Vec<Atom>, Vec<Bond>), usize> {
    let mut bonds: Vec<Bond> = Vec::new();
    // those of the rings that may be double
    let mut maybe: Vec<Vec<(usize, usize)>> = vec![Vec::new(); read.len()];
    for (k, &(a, b, sign)) in links.iter().enumerate() {
        let kind = match sign {
            Some('=') => BondKind::Double,
            Some('#') => BondKind::Triple,
            _ => BondKind::Single,
        };
        if read[a].is_aromatic && read[b].is_aromatic && matches!(sign, None | Some(':')) {
            maybe[a].push((b, k));
            maybe[b].push((a, k));
        }
        bonds.push(Bond {
            atoms: [a, b],
            kind,
        });
    }
    let used = |bonds: &[Bond], i: usize| -> usize {
        let of = bonds.iter().filter(|b| b.atoms.contains(&i));
        of.map(|b| b.kind.order()).sum()
    };
    // those that have to be in a double bond of the ring
    let needs: Vec<bool> = (0..read.len())
        .map(|i| {
            let r = &read[i];
            let valence = match r.atom.element.symbol() {
                "C" => 4,
                "N" | "P" | "As" => 3 + r.atom.charge.max(0) as usize,
                "B" => 3,
                _ if r.atom.charge > 0 => 3,
                _ => return false,
            };
            r.is_aromatic && used(&bonds, i) + r.atom.hydrogens < valence
        })
        .collect();
    let mut pair: Vec<Option<(usize, usize)>> = vec![None; read.len()];
    for i in 0..read.len() {
        if needs[i]
            && pair[i].is_none()
            && !join(i, &needs, &maybe, &mut pair, &mut vec![false; read.len()])
        {
            return Err(read[i].at);
        }
    }
    for (_, k) in pair.iter().flatten() {
        bonds[*k].kind = BondKind::Double;
    }
    let atoms = read.iter().enumerate().map(|(i, r)| {
        let mut atom = r.atom;
        if !r.is_told {
            let used = used(&bonds, i);
            let valences: &[usize] = match atom.element.symbol() {
                "B" => &[3],
                "C" => &[4],
                "N" => &[3, 5],
                "P" => &[3, 5],
                "O" => &[2],
                "S" => &[2, 4, 6],
                _ => &[1],
            };
            let full = valences.iter().find(|v| **v >= used);
            atom.hydrogens = full.map_or(0, |v| v - used);
        }
        atom
    });
    Ok((atoms.collect(), bonds))
}

/// Pairs `i` with a neighbor that needs it too, and moves the other pairs if that is needed.
/// The rings of most molecules have an even number of atoms, for which this always finds them.
fn join(
    i: usize,
    needs: &[bool],
    maybe: &[Vec<(usize, usize)>],
    pair: &mut Vec<Option<(usize, usize)>>,
    seen: &mut Vec<bool>,
) -> bool {
    seen[i] = true;
    for &(j, k) in &maybe[i] {
        if !needs[j] || seen[j] {
            continue;
        }
        seen[j] = true;
        let is_free = match pair[j] {
            None => true,
            Some((other, _)) => join(other, needs, maybe, pair, seen),
        };
        if is_free {
            pair[i] = Some((j, k));
            pair[j] = Some((i, k));
            return true;
        }
    }
    false
}
