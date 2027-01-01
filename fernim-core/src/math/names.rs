//! Names written by hand: finding the one that was meant.

use super::consts::{DL, DOWN, DR, IN, LEFT, ORIGIN, OUT, RIGHT, UL, UP, UR};
use glam::Vec3;

/// The points and directions that have a name in the prelude.
pub(crate) const DIRECTIONS: &[(&str, Vec3)] = &[
    ("ORIGIN", ORIGIN),
    ("UP", UP),
    ("DOWN", DOWN),
    ("LEFT", LEFT),
    ("RIGHT", RIGHT),
    ("UL", UL),
    ("UR", UR),
    ("DL", DL),
    ("DR", DR),
    ("IN", IN),
    ("OUT", OUT),
];

/// The name of `known` that `typed` is most like, if it is like any.
pub(crate) fn closest<'a>(
    typed: &str,
    known: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let typed = typed.to_lowercase();
    // in a short name, two changes make any other
    let most = if typed.chars().count() > 3 { 2 } else { 1 };
    known
        .into_iter()
        .map(|name| (changes(&typed, name), name))
        .filter(|(n, name)| *n <= most && *n < name.chars().count())
        .min_by_key(|(n, _)| *n)
        .map(|(_, name)| name)
}

/// How many letters have to be added, removed or changed to go from `a` to `b`.
fn changes(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    // of the letters of `a` so far, to each beginning of `b`
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let swap = before + usize::from(x != *y);
            before = row[j + 1];
            row[j + 1] = swap.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_was_meant() {
        let known = ["sin", "sinh", "sqrt", "smooth", "x"];
        assert_eq!(closest("sqr", known), Some("sqrt"));
        assert_eq!(closest("SIN", known), Some("sin"));
        assert_eq!(closest("smoot", known), Some("smooth"));
        assert_eq!(closest("foo", known), None);
        assert_eq!(closest("t", known), None);
        assert_eq!(closest("", known), None);
    }

    #[test]
    fn counts_changes() {
        assert_eq!(changes("", "abc"), 3);
        assert_eq!(changes("kitten", "sitting"), 3);
        assert_eq!(changes("same", "same"), 0);
    }
}
