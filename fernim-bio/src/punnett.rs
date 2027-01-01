//! [`struct@Punnett`].

use crate::label;
use fernim_core::item::{Fill, IntoPaint, Rectangle, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::WHITE;
use fernim_macros::Visual;
use glam::Vec3;

/// The square with what the children of two parents may be.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_bio::Punnett;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = Punnett("Aa", "Aa");
/// assert_eq!(square.genotypes(), [("AA".into(), 1), ("Aa".into(), 2), ("aa".into(), 1)]);
/// assert_eq!(square.phenotypes(), [("A".into(), 3), ("a".into(), 1)]);
/// let square = square.on(&mut sc);
/// sc.play(FadeIn(square));
/// ```
///
/// Each gene is two letters, a capital for what shows even if there is only one of them, as many genes as
/// wanted: `"AaBb"`. What shows has its color. Its children are what each parent gives, first those above
/// and then those at the left, and then the squares, row by row.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Punnett {
    children: Vec<String>,
    root: VItem,
}

/// The color of each thing that shows.
const COLORS: [Color; 6] = [
    Color(0.42, 0.33, 0.72, 1.0),
    Color(0.80, 0.52, 0.72, 1.0),
    Color(0.25, 0.52, 0.72, 1.0),
    Color(0.35, 0.62, 0.45, 1.0),
    Color(0.80, 0.55, 0.28, 1.0),
    Color(0.72, 0.35, 0.33, 1.0),
];

impl Punnett {
    /// The square for a parent that is above, and one at the left.
    ///
    /// # Panics
    ///
    /// If they are not pairs of the same letters, with one to four genes.
    #[track_caller]
    pub fn new(above: &str, left: &str) -> Self {
        let [a, b] = [above, left].map(|p| p.chars().collect::<Vec<char>>());
        let is_pair = |p: &[char]| p.len() == 2 && lower(p[0]) == lower(p[1]);
        let is_right = a.len() == b.len()
            && (2..=8).contains(&a.len())
            && (a.iter().chain(&b)).all(|c| c.is_ascii_alphabetic())
            && a.chunks(2).chain(b.chunks(2)).all(is_pair)
            && a.chunks(2)
                .zip(b.chunks(2))
                .all(|(a, b)| lower(a[0]) == lower(b[0]));
        assert!(
            is_right,
            "fernim: two parents have the same genes, each one with two letters, such as \"AaBb\" and \
             \"Aabb\", not {above:?} and {left:?}"
        );
        let (gives, takes) = (gametes(&a), gametes(&b));
        let mut children = Vec::new();
        for from_left in &takes {
            for from_above in &gives {
                children.push(child(from_above, from_left));
            }
        }
        let mut square = Self {
            children,
            root: VItem::empty(),
        };
        square.root = square.drawing(&gives, &takes);
        square
    }

    fn drawing(&self, gives: &[Vec<char>], takes: &[Vec<char>]) -> VItem {
        let shown = self.phenotypes();
        let n = gives.len() as f32;
        let side = 6.0 / (n + 0.7);
        let genes = gives[0].len() as f32;
        let size = side * 62.0 / genes.max(1.6);
        let write = |text: &str, at: Vec3| {
            let mut v = label(text, size, WHITE);
            v.move_to(at);
            v
        };
        let at = |row: f32, column: f32| {
            Vec3::new(
                column - (n - 1.0) / 2.0 + 0.35,
                (n - 1.0) / 2.0 - row - 0.35,
                0.0,
            ) * side
        };
        let mut parts = Vec::new();
        for (i, letters) in gives.iter().enumerate() {
            parts.push(write(
                &letters.iter().collect::<String>(),
                at(-0.85, i as f32),
            ));
        }
        for (i, letters) in takes.iter().enumerate() {
            let middle = at(i as f32, -0.85);
            let mut v = write(&letters.iter().collect::<String>(), middle);
            // all of them end as far from the squares
            v.shift(Vec3::X * (at(0.0, -0.64).x - v.edge(Vec3::X).x));
            parts.push(v);
        }
        for (i, genes) in self.children.iter().enumerate() {
            let (row, column) = (i / gives.len(), i % gives.len());
            let mut square = Rectangle::new(side, side).stroke(WHITE, 3.0).build();
            let which = shown
                .iter()
                .position(|s| s.0 == phenotype(genes))
                .unwrap_or(0);
            square.fill = Fill::new(COLORS[which % COLORS.len()].into_paint(), 1.0);
            let mut letters = label(genes, size * 0.72, WHITE);
            letters.move_to(Vec3::ZERO);
            square.children.push(letters);
            square.shift(at(row as f32, column as f32));
            parts.push(square);
        }
        VItem::group(parts)
    }

    /// Each combination of genes that a child may have, with how many squares have it.
    pub fn genotypes(&self) -> Vec<(String, usize)> {
        count(self.children.iter().cloned())
    }

    /// What may show, with how many squares do: the capital letter if there is one, for each gene.
    pub fn phenotypes(&self) -> Vec<(String, usize)> {
        count(self.children.iter().map(|genes| phenotype(genes)))
    }
}

fn lower(c: char) -> char {
    c.to_ascii_lowercase()
}

/// What a parent may give: one letter of each gene.
fn gametes(parent: &[char]) -> Vec<Vec<char>> {
    let mut all = vec![Vec::new()];
    for gene in parent.chunks(2) {
        let with = |c: char| {
            let add = move |g: &Vec<char>| g.iter().copied().chain([c]).collect::<Vec<char>>();
            all.iter().map(add).collect::<Vec<_>>()
        };
        // the first gene changes last
        let [first, second] = [with(gene[0]), with(gene[1])];
        all = first
            .into_iter()
            .zip(second)
            .flat_map(|(a, b)| [a, b])
            .collect();
    }
    all
}

/// The genes of a child, with the capital letter first.
fn child(a: &[char], b: &[char]) -> String {
    let mut out = String::new();
    for (&x, &y) in a.iter().zip(b) {
        out.push(x.min(y)); // capitals come before in ASCII
        out.push(x.max(y));
    }
    out
}

fn phenotype(genes: &str) -> String {
    genes.chars().step_by(2).collect()
}

/// How many times each text is there, in the order in which they come.
fn count(all: impl Iterator<Item = String>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for text in all {
        match out.iter_mut().find(|(t, _)| *t == text) {
            Some((_, n)) => *n += 1,
            None => out.push((text, 1)),
        }
    }
    out
}

/// [`Punnett::new`] without `::new`: the square for a parent that is above, and one at the left.
#[allow(non_snake_case)]
#[track_caller]
pub fn Punnett(above: &str, left: &str) -> Punnett {
    Punnett::new(above, left)
}
