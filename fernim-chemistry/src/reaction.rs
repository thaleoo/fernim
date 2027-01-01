//! [`Formula`]s and [`Reaction`]s, and how they are balanced.

use crate::element::Element;
use std::fmt;
use std::str::FromStr;

/// How many atoms of each element there are in something, such as `Ca(OH)2` or `SO4^2-`.
///
/// ```
/// use fernim_chemistry::{Element, Formula};
///
/// let lime: Formula = "Ca(OH)2".parse()?;
/// assert_eq!(lime.count(Element::new("H")), 2);
/// assert!((lime.mass() - 74.09).abs() < 0.01);
/// assert_eq!(lime.tex(), r#""Ca"("OH")_2"#);
/// # Ok::<(), fernim_chemistry::ReactionError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formula {
    text: String,
    atoms: Vec<(Element, usize)>,
    charge: i32,
}

impl Formula {
    /// How many atoms of an element there are.
    pub fn count(&self, element: Element) -> usize {
        self.atoms
            .iter()
            .find(|a| a.0 == element)
            .map_or(0, |a| a.1)
    }

    /// Each element with how many atoms of it there are, in the order in which they are written.
    pub fn atoms(&self) -> &[(Element, usize)] {
        &self.atoms
    }

    /// Its charge, in electrons that it lacks.
    pub fn charge(&self) -> i32 {
        self.charge
    }

    /// The mass of a mole, in grams.
    pub fn mass(&self) -> f64 {
        self.atoms.iter().map(|(e, n)| e.mass() * *n as f64).sum()
    }

    /// What `Tex` takes to write it, with its numbers below and its charge above.
    pub fn tex(&self) -> String {
        let (body, charge) = self.text.split_once('^').unwrap_or((&self.text, ""));
        let mut out = String::new();
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            let mut run = |is: fn(&char) -> bool| -> String {
                let mut run = c.to_string();
                while let Some(next) = chars.next_if(is) {
                    run.push(next);
                }
                run
            };
            if c.is_ascii_digit() {
                out += &format!("_{}", run(char::is_ascii_digit));
            } else {
                // without spaces, as they would be seen
                out += &if c.is_ascii_alphabetic() {
                    format!("\"{}\"", run(char::is_ascii_alphabetic))
                } else {
                    c.to_string()
                };
            }
        }
        if !charge.is_empty() {
            out += &format!("^({})", charge.replace('-', "minus").replace('+', "plus"));
        }
        out
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// What is wrong with a formula or with a reaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactionError(String);

impl fmt::Display for ReactionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReactionError {}

impl FromStr for Formula {
    type Err = ReactionError;

    fn from_str(text: &str) -> Result<Self, ReactionError> {
        let text = text.trim();
        let error = |why: &str| ReactionError(format!("`{text}` is not a formula: {why}"));
        let (body, charge) = text.split_once('^').unwrap_or((text, ""));
        let mut groups: Vec<Vec<(Element, usize)>> = vec![Vec::new()];
        let chars: Vec<char> = body.chars().collect();
        let mut i = 0;
        let number = |i: &mut usize| -> Result<usize, ReactionError> {
            let start = *i;
            while chars.get(*i).is_some_and(char::is_ascii_digit) {
                *i += 1;
            }
            if start == *i {
                return Ok(1);
            }
            let digits: String = chars[start..*i].iter().collect();
            let number = digits.parse().ok().filter(|n| (1..=9999).contains(n));
            number.ok_or_else(|| error("a number goes from 1 to 9999"))
        };
        while i < chars.len() {
            let c = chars[i];
            i += 1;
            let part = match c {
                '(' => {
                    groups.push(Vec::new());
                    continue;
                }
                ')' if groups.len() > 1 => groups.pop().unwrap_or_default(),
                _ if c.is_ascii_uppercase() => {
                    let mut symbol = c.to_string();
                    if let Some(next) = chars.get(i).filter(|c| c.is_ascii_lowercase()) {
                        symbol.push(*next);
                        i += 1;
                    }
                    let element = Element::find(&symbol);
                    let element =
                        element.ok_or_else(|| error(&format!("there is no `{symbol}`")))?;
                    vec![(element, 1)]
                }
                _ => return Err(error(&format!("`{c}` is not expected"))),
            };
            let times = number(&mut i)?;
            let Some(group) = groups.last_mut() else {
                break;
            };
            for (element, count) in part {
                match group.iter_mut().find(|a| a.0 == element) {
                    Some(there) => there.1 += count * times,
                    None => group.push((element, count * times)),
                }
            }
        }
        let is_whole = groups.len() == 1;
        let atoms = groups.pop().filter(|_| is_whole);
        let atoms = atoms.ok_or_else(|| error("`(` without its `)`"))?;
        if atoms.is_empty() {
            return Err(error("it is empty"));
        }
        let size = charge.trim_end_matches(['+', '-']);
        let charge = match (charge.chars().last(), charge.len() - size.len()) {
            (None, _) if !text.contains('^') => 0,
            (Some(sign), 1) => {
                let size: i32 = if size.is_empty() {
                    1
                } else {
                    size.parse().unwrap_or(0)
                };
                if !(1..=9).contains(&size) {
                    return Err(error("a charge is as `2-` or `+`"));
                }
                if sign == '-' { -size } else { size }
            }
            _ => return Err(error("a charge is as `2-` or `+`")),
        };
        Ok(Self {
            text: text.into(),
            atoms,
            charge,
        })
    }
}

/// What reacts and what comes out, such as `C3H8 + O2 -> CO2 + H2O`.
///
/// ```
/// use fernim_chemistry::Reaction;
///
/// let fire: Reaction = "C3H8 + O2 -> CO2 + H2O".parse()?;
/// assert!(!fire.is_balanced());
/// assert_eq!(fire.balanced()?.to_string(), "C3H8 + 5 O2 -> 3 CO2 + 4 H2O");
/// # Ok::<(), fernim_chemistry::ReactionError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    /// What reacts, with how many of each.
    pub reagents: Vec<(usize, Formula)>,
    /// What comes out, with how many of each.
    pub products: Vec<(usize, Formula)>,
}

impl FromStr for Reaction {
    type Err = ReactionError;

    fn from_str(text: &str) -> Result<Self, ReactionError> {
        let sides = text.split_once("->");
        let sides = sides.ok_or_else(|| ReactionError(format!("`{text}` has no `->`")))?;
        let side = |side: &str| -> Result<Vec<(usize, Formula)>, ReactionError> {
            let one = |one: &str| {
                let one = one.trim();
                let start = one.trim_start_matches(|c: char| c.is_ascii_digit());
                let count = &one[..one.len() - start.len()];
                let count = if count.is_empty() {
                    Ok(1)
                } else {
                    count.parse()
                };
                let count = count.ok().filter(|n| (1..=9999).contains(n));
                let count = count
                    .ok_or_else(|| ReactionError(format!("`{one}`: how many go from 1 to 9999")))?;
                Ok((count, start.parse()?))
            };
            // the `+` of a charge has no space before it
            side.split(" + ").map(one).collect()
        };
        Ok(Self {
            reagents: side(sides.0)?,
            products: side(sides.1)?,
        })
    }
}

impl Reaction {
    /// Each formula with how many there are, and with a sign that is negative in the products.
    fn all(&self) -> impl Iterator<Item = (i128, &(usize, Formula))> {
        let reagents = self.reagents.iter().map(|r| (1, r));
        reagents.chain(self.products.iter().map(|p| (-1, p)))
    }

    /// What has to be the same on both sides: the atoms of each element, and the charge.
    fn rows(&self) -> Vec<Vec<i128>> {
        let mut elements: Vec<Element> = Vec::new();
        for (_, (_, formula)) in self.all() {
            for (element, _) in formula.atoms() {
                if !elements.contains(element) {
                    elements.push(*element);
                }
            }
        }
        let of = |count: &dyn Fn(&Formula) -> i128| -> Vec<i128> {
            self.all().map(|(sign, (_, f))| sign * count(f)).collect()
        };
        let mut rows: Vec<_> = elements
            .iter()
            .map(|e| of(&|f| f.count(*e) as i128))
            .collect();
        rows.push(of(&|f| f.charge().into()));
        rows
    }

    /// Whether there are as many atoms of each element on both sides, and the same charge.
    pub fn is_balanced(&self) -> bool {
        let counts: Vec<i128> = self.all().map(|(_, (n, _))| *n as i128).collect();
        let sum = |row: &Vec<i128>| -> i128 { row.iter().zip(&counts).map(|(a, n)| a * n).sum() };
        self.rows().iter().all(|row| sum(row) == 0)
    }

    /// The same with the smallest whole numbers that balance it.
    ///
    /// # Errors
    ///
    /// If nothing balances it, or if more than one proportion does, as when two reactions are
    /// written as one.
    pub fn balanced(&self) -> Result<Self, ReactionError> {
        let error = |why: &str| ReactionError(format!("`{self}` {why}"));
        let mut rows = self.rows();
        let width = self.reagents.len() + self.products.len();
        // each column with a row where it is the only one, but for those that are free
        let mut pivots: Vec<usize> = Vec::new();
        for column in 0..width {
            let top = pivots.len();
            let Some(at) = (top..rows.len()).find(|r| rows[*r][column] != 0) else {
                continue;
            };
            rows.swap(top, at);
            let pivot = rows[top].clone();
            for (r, row) in rows.iter_mut().enumerate() {
                let times = row[column];
                if r == top || times == 0 {
                    continue;
                }
                for (x, p) in row.iter_mut().zip(&pivot) {
                    let (a, b) = (x.checked_mul(pivot[column]), p.checked_mul(times));
                    let (Some(a), Some(b)) = (a, b) else {
                        return Err(error("has numbers that are too large"));
                    };
                    *x = a - b;
                }
                let common = row.iter().fold(0, |a, b| divisor(a, *b)).max(1);
                row.iter_mut().for_each(|x| *x /= common);
            }
            pivots.push(column);
        }
        let mut free = (0..width).filter(|c| !pivots.contains(c));
        let (Some(last), None) = (free.next(), free.next()) else {
            let why = if pivots.len() == width {
                "cannot be balanced"
            } else {
                "can be balanced in more than one way: it is more than one reaction"
            };
            return Err(error(why));
        };
        // the smallest whole number of the free one that makes the others whole
        let mut whole: i128 = 1;
        for (row, column) in rows.iter().zip(&pivots) {
            let below = row[*column].abs() / divisor(row[*column], row[last]).max(1);
            whole = whole / divisor(whole, below).max(1) * below;
        }
        let mut counts = vec![0; width];
        counts[last] = whole;
        for (row, column) in rows.iter().zip(&pivots) {
            counts[*column] = -row[last] * whole / row[*column];
        }
        if counts.iter().any(|n| !(1..=9999).contains(n)) {
            return Err(error("cannot be balanced"));
        }
        let mut counts = counts.into_iter().map(|n| n as usize);
        let mut with = |side: &[(usize, Formula)]| -> Vec<(usize, Formula)> {
            side.iter()
                .zip(&mut counts)
                .map(|((_, f), n)| (n, f.clone()))
                .collect()
        };
        let reagents = with(&self.reagents);
        Ok(Self {
            reagents,
            products: with(&self.products),
        })
    }

    /// What `Tex` takes to write it.
    ///
    /// ```
    /// use fernim_chemistry::Reaction;
    ///
    /// let water: Reaction = "2 H2 + O2 -> 2 H2O".parse()?;
    /// assert_eq!(water.tex(), r#"2 "H"_2 + "O"_2 -> 2 "H"_2"O""#);
    /// # Ok::<(), fernim_chemistry::ReactionError>(())
    /// ```
    pub fn tex(&self) -> String {
        self.written(Formula::tex)
    }

    fn written(&self, one: impl Fn(&Formula) -> String) -> String {
        let side = |side: &[(usize, Formula)]| -> String {
            let one = |(n, f): &(usize, Formula)| match n {
                1 => one(f),
                _ => format!("{n} {}", one(f)),
            };
            side.iter().map(one).collect::<Vec<_>>().join(" + ")
        };
        format!("{} -> {}", side(&self.reagents), side(&self.products))
    }
}

impl fmt::Display for Reaction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written(Formula::to_string))
    }
}

fn divisor(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { divisor(b, a % b) }
}
