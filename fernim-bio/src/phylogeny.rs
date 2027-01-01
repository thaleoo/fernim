//! [`struct@Phylogeny`].

use crate::label;
use fernim_core::item::{Kept, Stroke, VItem};
use fernim_core::math::consts::WHITE;
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::Vec3;

/// One of the points where a tree splits, or one of its ends.
#[derive(Clone, Debug, Default)]
struct Node {
    name: String,
    /// How long is the branch that comes to it, if it is told.
    length: Option<f32>,
    children: Vec<usize>,
    /// Where it is, from 0 to 1 to the side, and the place of its leaf from above.
    x: f32,
    y: f32,
}

/// A tree of species, from left to right.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_bio::{Phylogeny, PhylogenyHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // in millions of years
/// let apes = Phylogeny("(((Human:6,Chimpanzee:6):2,Gorilla:8):5,Orangutan:13);");
/// assert_eq!(apes.leaves(), ["Human", "Chimpanzee", "Gorilla", "Orangutan"]);
/// let apes = apes.on(&mut sc);
/// sc.play(Create(apes));
/// let human = apes.branch(&sc, "Human");
/// sc.play(human.anim().stroke(YELLOW, 8.0));
/// ```
///
/// The text is in the Newick format: those that are closest go together between parentheses, with a name and
/// how long their branch is after a colon, if that is known. Without lengths, all the species end at the
/// same place.
///
/// Its children are the branches, each one with its name, in the order in which their text ends.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Phylogeny {
    nodes: Vec<Node>,
    size: (f32, f32),
    root: VItem,
}

impl Phylogeny {
    /// The tree of a text in the Newick format.
    ///
    /// # Panics
    ///
    /// If the text is not a tree, with what is wrong and where.
    #[track_caller]
    pub fn new(newick: &str) -> Self {
        let nodes = match read(newick) {
            Ok(nodes) => nodes,
            Err((at, what)) => panic!("fernim: {what} at character {at} of the tree {newick:?}"),
        };
        let mut tree = Self {
            nodes,
            size: (7.0, 6.0),
            root: VItem::empty(),
        };
        tree.place();
        tree.draw();
        tree
    }

    /// Sets how wide and high it is, without the names (default 7 by 6).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        assert!(
            width.is_finite() && height.is_finite() && width.min(height) > 0.0,
            "fernim: a tree has a positive size, not {width} by {height}"
        );
        self.size = (width, height);
        self.draw();
        self
    }

    /// The names of the species, from above to below.
    pub fn leaves(&self) -> Vec<&str> {
        let is_leaf = |n: &&Node| n.children.is_empty();
        self.nodes
            .iter()
            .filter(is_leaf)
            .map(|n| &n.name[..])
            .collect()
    }

    /// How far apart two species are: the length of the branches between them. Without lengths, how many
    /// branches there are.
    ///
    /// # Panics
    ///
    /// If one of them is not in the tree.
    #[track_caller]
    pub fn distance(&self, a: &str, b: &str) -> f32 {
        let [a, b] = [a, b].map(|name| self.to_the_start(self.find(name)));
        let length = |i: &&usize| self.nodes[**i].length.unwrap_or(1.0);
        let one = a
            .iter()
            .filter(|i| !b.contains(i))
            .map(|i| length(&i))
            .sum::<f32>();
        one + b
            .iter()
            .filter(|i| !a.contains(i))
            .map(|i| length(&i))
            .sum::<f32>()
    }

    /// A node and all those that it comes from.
    fn to_the_start(&self, mut i: usize) -> Vec<usize> {
        let mut out = vec![i];
        while let Some(parent) = self.nodes.iter().position(|n| n.children.contains(&i)) {
            out.push(parent);
            i = parent;
        }
        out
    }

    #[track_caller]
    fn find(&self, name: &str) -> usize {
        let found = self.nodes.iter().position(|n| n.name == name);
        found.unwrap_or_else(|| {
            let all: Vec<_> = self
                .nodes
                .iter()
                .map(|n| &n.name)
                .filter(|n| !n.is_empty())
                .collect();
            panic!("fernim: there is no {name:?} in the tree, which has {all:?}")
        })
    }

    /// Finds where each node is.
    fn place(&mut self) {
        let last = self.nodes.len() - 1; // the start, as its text ends last
        let has_lengths = self.nodes[..last].iter().all(|n| n.length.is_some());
        let mut row = 0.0;
        for i in 0..=last {
            if self.nodes[i].children.is_empty() {
                self.nodes[i].y = row;
                row += 1.0;
            } else {
                let of = |i: &usize| self.nodes[*i].y;
                let ys: Vec<f32> = self.nodes[i].children.iter().map(of).collect();
                self.nodes[i].y = (ys[0] + ys[ys.len() - 1]) / 2.0;
            }
        }
        // how many steps there are from each one to its farthest species
        let mut steps = vec![0.0_f32; last + 1];
        for i in 0..=last {
            let of = |k: &usize| steps[*k] + 1.0;
            steps[i] = self.nodes[i].children.iter().map(of).fold(0.0, f32::max);
        }
        for i in (0..=last).rev() {
            for k in self.nodes[i].children.clone() {
                self.nodes[k].x = if has_lengths {
                    self.nodes[i].x + self.nodes[k].length.unwrap_or(0.0)
                } else {
                    steps[last] - steps[k]
                };
            }
        }
        let far = self.nodes.iter().map(|n| n.x).fold(0.0, f32::max).max(1e-9);
        let rows = (row - 1.0).max(1.0);
        for n in &mut self.nodes {
            (n.x, n.y) = (n.x / far, n.y / rows);
        }
    }

    fn draw(&mut self) {
        let (width, height) = self.size;
        let at = |x: f32, y: f32| Vec3::new((x - 0.5) * width, (0.5 - y) * height, 0.0);
        let leaves = self.leaves().len() as f32;
        let letters = (height / leaves * 62.0).min(34.0);
        let mut before: Vec<Option<usize>> = vec![None; self.nodes.len()];
        for (i, n) in self.nodes.iter().enumerate() {
            for k in &n.children {
                before[*k] = Some(i);
            }
        }
        let branch = |(i, n): (usize, &Node)| {
            let mut v = VItem::empty();
            let end = at(n.x, n.y);
            if let Some(from) = before[i].map(|i| &self.nodes[i]) {
                v.start_new_path(at(from.x, from.y));
                v.add_line_to(at(from.x, n.y))
                    .add_line_to(end)
                    .finish_path();
            }
            v.stroke = Stroke::new(WHITE, 4.0);
            if !n.name.is_empty() {
                let mut name = label(&n.name, letters, WHITE);
                let half = name.width() / 2.0;
                // the name of a species after it, and that of a group over its branch
                name.move_to(if n.children.is_empty() {
                    end + Vec3::X * (half + 0.2)
                } else {
                    end + Vec3::new(-half - 0.1, name.height() / 2.0 + 0.1, 0.0)
                });
                v.children.push(name);
            }
            v
        };
        let root = VItem::group(self.nodes.iter().enumerate().map(branch).collect());
        self.root = Kept::redrawn(&self.root, root);
    }
}

/// Reads a tree, whose last node is where it starts. The error is where it is wrong, and how.
fn read(text: &str) -> Result<Vec<Node>, (usize, &'static str)> {
    let chars: Vec<char> = text.chars().collect();
    let mut nodes: Vec<Node> = Vec::new();
    // the children of each parenthesis that is open
    let mut open: Vec<Vec<usize>> = Vec::new();
    let mut done: Vec<usize> = Vec::new(); // those of the one that has been closed
    let mut i = 0;
    let mut has_start = false;
    loop {
        while chars.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        if chars.get(i) == Some(&'(') {
            if !done.is_empty() {
                return Err((i, "a comma is missing"));
            }
            open.push(Vec::new());
            i += 1;
            continue;
        }
        // a name and a length, and with them a node is complete
        let from = i;
        while chars.get(i).is_some_and(|c| !"(),:;".contains(*c)) {
            i += 1;
        }
        let name: String = chars[from..i].iter().collect();
        let name = name.trim().replace('_', " ");
        let mut length = None;
        if chars.get(i) == Some(&':') {
            i += 1;
            let from = i;
            while chars.get(i).is_some_and(|c| !"(),:;".contains(*c)) {
                i += 1;
            }
            let number: String = chars[from..i].iter().collect();
            let number = number.trim().parse::<f32>().ok();
            let number = number.filter(|n| n.is_finite() && *n >= 0.0);
            length = Some(number.ok_or((from, "there is no length"))?);
        }
        let children = std::mem::take(&mut done);
        if children.is_empty() && name.is_empty() {
            return Err((from, "there is no name"));
        }
        nodes.push(Node {
            name,
            length,
            children,
            ..Node::default()
        });
        let this = nodes.len() - 1;
        match (chars.get(i), open.last_mut()) {
            (Some(','), Some(siblings)) => siblings.push(this),
            (Some(')'), Some(siblings)) => {
                siblings.push(this);
                done = open.pop().unwrap_or_default();
            }
            (Some(';') | None, None) => {
                has_start = true;
            }
            (Some(';') | None, Some(_)) => return Err((i, "a parenthesis is not closed")),
            _ => return Err((i, "there is something that is not expected")),
        }
        i += 1;
        if has_start {
            let rest = chars.get(i..).unwrap_or_default();
            if rest.iter().any(|c| !c.is_whitespace()) {
                return Err((i, "there is something after the end"));
            }
            if nodes[this].children.is_empty() {
                return Err((0, "there is only one name"));
            }
            return Ok(nodes);
        }
    }
}

/// The parts of a [`Phylogeny`](struct@Phylogeny) in a scene.
pub trait PhylogenyHandleExt {
    /// The branch that ends at a species or at a group, by its name.
    ///
    /// # Panics
    ///
    /// If there is none with that name.
    #[track_caller]
    fn branch(self, sc: &fernim_core::scene::Scene, name: &str) -> Target<VItem>;
}

impl PhylogenyHandleExt for Handle<Phylogeny> {
    #[track_caller]
    fn branch(self, sc: &fernim_core::scene::Scene, name: &str) -> Target<VItem> {
        self.part(&[sc.get(self).find(name)])
    }
}

/// [`Phylogeny::new`] without `::new`: the tree of a text in the Newick format.
#[allow(non_snake_case)]
#[track_caller]
pub fn Phylogeny(newick: &str) -> Phylogeny {
    Phylogeny::new(newick)
}
