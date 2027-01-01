//! Reading a molecule from what is in a file, with the place of each atom.

use crate::element::Element;
use crate::smiles::{Atom, Bond, BondKind, MoleculeError};
use glam::Vec3;

type Read = Result<(Vec<Atom>, Vec<Bond>, Vec<Vec3>), MoleculeError>;

fn atom(symbol: &str) -> Option<Atom> {
    let mut letters = symbol.trim().chars();
    let first = letters.next()?.to_ascii_uppercase();
    let rest = letters.as_str().to_ascii_lowercase();
    let symbol = match &format!("{first}{rest}")[..] {
        // the heavy hydrogens
        "D" | "T" => "H".to_string(),
        other => other.to_string(),
    };
    Some(Atom {
        element: Element::find(&symbol)?,
        hydrogens: 0,
        charge: 0,
    })
}

/// Some columns of a line, from 0 on, without the spaces around.
fn columns(line: &str, from: usize, to: usize) -> &str {
    let end = to.min(line.len());
    line.get(from.min(end)..end).unwrap_or_default().trim()
}

fn place(parts: [&str; 3]) -> Option<Vec3> {
    let [x, y, z] = parts.map(|part| part.parse::<f32>().ok().filter(|x| x.is_finite()));
    Some(Vec3::new(x?, y?, z?))
}

/// With its middle at the origin.
fn centered(mut at: Vec<Vec3>) -> Vec<Vec3> {
    let middle = at.iter().sum::<Vec3>() / at.len().max(1) as f32;
    at.iter_mut().for_each(|p| *p -= middle);
    at
}

/// The bonds between atoms that are as near as a bond is long.
fn near(atoms: &[Atom], at: &[Vec3]) -> Vec<Bond> {
    let mut bonds = Vec::new();
    for i in 0..atoms.len() {
        for j in i + 1..atoms.len() {
            let [a, b] = [i, j].map(|k| atoms[k].element);
            let far = at[i].distance_squared(at[j]);
            let both_are_hydrogen = a.symbol() == "H" && b.symbol() == "H";
            let most = a.radius() + b.radius() + 0.35;
            // nearer than that they are two places of the same one
            if far > 0.16 && far < most * most && (!both_are_hydrogen || atoms.len() == 2) {
                bonds.push(Bond {
                    atoms: [i, j],
                    kind: BondKind::Single,
                });
            }
        }
    }
    bonds
}

pub(crate) fn mol(text: &str) -> Read {
    let error = |line: usize, why: &str| MoleculeError::at_line("MOL", line + 1, why);
    let lines: Vec<&str> = text.lines().collect();
    let counts = lines.get(3).copied().unwrap_or_default();
    if counts.contains("V3000") {
        return Err(error(3, "the version V3000 is not read, only V2000"));
    }
    let count = |from: usize| columns(counts, from, from + 3).parse::<usize>().ok();
    let (Some(many), Some(joined)) = (count(0), count(3)) else {
        return Err(error(
            3,
            "it should have how many atoms and bonds there are",
        ));
    };
    let (mut atoms, mut at) = (Vec::new(), Vec::new());
    for k in 4..4 + many {
        let line = lines.get(k).copied().unwrap_or_default();
        let part = |i: usize| columns(line, 10 * i, 10 * i + 10);
        let mut atom =
            atom(columns(line, 31, 34)).ok_or_else(|| error(k, "there is no such element"))?;
        // 1, 2 and 3 are positive, from the most, and 5, 6 and 7 negative
        atom.charge = match columns(line, 36, 39).parse::<i32>() {
            Ok(code @ (1..=3 | 5..=7)) => 4 - code,
            _ => 0,
        };
        at.push(place([part(0), part(1), part(2)]).ok_or_else(|| error(k, "that is not a place"))?);
        atoms.push(atom);
    }
    let mut bonds = Vec::new();
    for k in 4 + many..4 + many + joined {
        let line = lines.get(k).copied().unwrap_or_default();
        let number = |i: usize| {
            columns(line, 3 * i, 3 * i + 3)
                .parse::<usize>()
                .unwrap_or(0)
        };
        let ends = [number(0), number(1)];
        if ends.iter().any(|i| !(1..=many).contains(i)) || ends[0] == ends[1] {
            return Err(error(k, "that is not a bond between two of its atoms"));
        }
        let kind = match number(2) {
            1 => BondKind::Single,
            2 => BondKind::Double,
            3 => BondKind::Triple,
            4 => {
                let why = "its rings must have single and double bonds, and not aromatic ones";
                return Err(error(k, why));
            }
            _ => BondKind::Single,
        };
        bonds.push(Bond {
            atoms: ends.map(|i| i - 1),
            kind,
        });
    }
    // these say all the charges, and not those of the atoms
    let mut has_charges = false;
    for (k, line) in lines.iter().enumerate().skip(4 + many + joined) {
        if line.starts_with("M  END") {
            break;
        }
        let Some(rest) = line.strip_prefix("M  CHG") else {
            continue;
        };
        if !std::mem::replace(&mut has_charges, true) {
            atoms.iter_mut().for_each(|a: &mut Atom| a.charge = 0);
        }
        let numbers: Vec<i32> = rest
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        for pair in numbers.get(1..).unwrap_or_default().chunks(2) {
            let atom = usize::try_from(pair[0] - 1)
                .ok()
                .and_then(|i| atoms.get_mut(i));
            match (atom, pair.get(1)) {
                (Some(atom), Some(charge)) => atom.charge = *charge,
                _ => return Err(error(k, "that is not the charge of one of its atoms")),
            }
        }
    }
    if atoms.is_empty() {
        return Err(error(3, "there are no atoms"));
    }
    Ok((atoms, bonds, centered(at)))
}

pub(crate) fn pdb(text: &str) -> Read {
    let error = |line: usize, why: &str| MoleculeError::at_line("PDB", line + 1, why);
    let (mut atoms, mut at, mut names) = (Vec::new(), Vec::new(), Vec::new());
    let mut told: Vec<[usize; 2]> = Vec::new();
    let mut is_done = false;
    for (k, line) in text.lines().enumerate() {
        match columns(line, 0, 6) {
            "ENDMDL" => is_done = true,
            "ATOM" | "HETATM" if !is_done => {
                let is_water = ["HOH", "WAT", "DOD"].contains(&columns(line, 17, 20));
                // of an atom that is in two places, only the first one
                if is_water || !["", "A", "1"].contains(&columns(line, 16, 17)) {
                    continue;
                }
                // old files do not have the element, but it is at the start of the name
                let name = line.get(12..16).unwrap_or_default();
                let start = columns(name, 0, 2).trim_start_matches(|c: char| c.is_ascii_digit());
                let is_one_letter =
                    name.starts_with([' ', '1', '2', '3', '4']) || name.trim().len() == 4;
                let start: String = start
                    .chars()
                    .take(if is_one_letter { 1 } else { 2 })
                    .collect();
                let atom = atom(columns(line, 76, 78)).or_else(|| atom(&start));
                atoms.push(atom.ok_or_else(|| error(k, "there is no such element"))?);
                let part = |i: usize| columns(line, 30 + 8 * i, 38 + 8 * i);
                let place = place([part(0), part(1), part(2)]);
                at.push(place.ok_or_else(|| error(k, "that is not a place"))?);
                names.push(columns(line, 6, 11).to_string());
            }
            "CONECT" => {
                let index = |from: usize| {
                    let name = columns(line, from, from + 5);
                    names.iter().position(|n| n == name && !name.is_empty())
                };
                if let Some(first) = index(6) {
                    let others = [11, 16, 21, 26].into_iter().filter_map(index);
                    told.extend(others.map(|other| [first, other]));
                }
            }
            _ => {}
        }
    }
    if atoms.is_empty() {
        return Err(error(0, "there are no atoms"));
    }
    let mut bonds = near(&atoms, &at);
    for ends in told.iter().filter(|ends| ends[0] < ends[1]) {
        // one that is told twice is double
        let kind = match told.iter().filter(|other| *other == ends).count() {
            1 => BondKind::Single,
            2 => BondKind::Double,
            _ => BondKind::Triple,
        };
        match bonds.iter_mut().find(|b| b.atoms == *ends) {
            Some(bond) => bond.kind = kind,
            None => bonds.push(Bond { atoms: *ends, kind }),
        }
    }
    Ok((atoms, bonds, centered(at)))
}

pub(crate) fn xyz(text: &str) -> Read {
    let error = |line: usize, why: &str| MoleculeError::at_line("XYZ", line + 1, why);
    let lines: Vec<&str> = text.lines().collect();
    let count = lines
        .first()
        .and_then(|line| line.trim().parse::<usize>().ok());
    let count = count
        .filter(|n| *n > 0)
        .ok_or_else(|| error(0, "it should have how many atoms there are"))?;
    let (mut atoms, mut at) = (Vec::new(), Vec::new());
    for k in 2..2 + count {
        let line = lines.get(k).copied().unwrap_or_default();
        let parts: Vec<&str> = line.split_whitespace().take(4).collect();
        let [symbol, x, y, z] = parts[..] else {
            return Err(error(k, "it should have an element and three numbers"));
        };
        atoms.push(atom(symbol).ok_or_else(|| error(k, "there is no such element"))?);
        at.push(place([x, y, z]).ok_or_else(|| error(k, "that is not a place"))?);
    }
    let bonds = near(&atoms, &at);
    Ok((atoms, bonds, centered(at)))
}
