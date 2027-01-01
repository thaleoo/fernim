//! The [`Moves`] of a cube, in the usual notation.

use fernim_core::math::random::Random;
use std::fmt;
use std::str::FromStr;

/// A face of the cube.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// The one that looks up.
    Up,
    /// The one that looks down.
    Down,
    /// The one on the left.
    Left,
    /// The one on the right.
    Right,
    /// The one that looks at who holds it.
    Front,
    /// The one behind.
    Back,
}

impl Face {
    /// All of them: up, down, left, right, front and back.
    pub const ALL: [Self; 6] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Front,
        Self::Back,
    ];

    /// Which way is out of it: the axis, from 0, and whether it is towards its end or not. Right is
    /// `x`, back is `y` and up is `z`.
    pub(crate) fn out(self) -> (usize, i32) {
        match self {
            Self::Right => (0, 1),
            Self::Left => (0, -1),
            Self::Back => (1, 1),
            Self::Front => (1, -1),
            Self::Up => (2, 1),
            Self::Down => (2, -1),
        }
    }

    fn letter(self) -> char {
        match self {
            Self::Up => 'U',
            Self::Down => 'D',
            Self::Left => 'L',
            Self::Right => 'R',
            Self::Front => 'F',
            Self::Back => 'B',
        }
    }
}

/// Which layers turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Layers {
    /// As many as this, from the face.
    Outer(usize),
    /// All but those of the two faces.
    Inner,
    /// All of them: the cube turns.
    All,
}

/// One turn of some layers, a quarter or two, seen from a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Move {
    pub(crate) face: Face,
    pub(crate) layers: Layers,
    /// Clockwise, 1 or 2, or -1 if it is the other way.
    pub(crate) quarters: i32,
}

impl Move {
    /// The one that undoes it.
    pub fn inverse(self) -> Self {
        let quarters = if self.quarters == 2 {
            2
        } else {
            -self.quarters
        };
        Self { quarters, ..self }
    }
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = self.face.letter();
        match (self.layers, self.face) {
            (Layers::Outer(1), _) => write!(f, "{letter}")?,
            (Layers::Outer(2), _) => write!(f, "{letter}w")?,
            (Layers::Outer(n), _) => write!(f, "{n}{letter}w")?,
            (Layers::Inner, Face::Left) => write!(f, "M")?,
            (Layers::Inner, Face::Down) => write!(f, "E")?,
            (Layers::Inner, _) => write!(f, "S")?,
            (Layers::All, Face::Right) => write!(f, "x")?,
            (Layers::All, Face::Up) => write!(f, "y")?,
            (Layers::All, _) => write!(f, "z")?,
        }
        match self.quarters {
            2 => write!(f, "2"),
            -1 => write!(f, "'"),
            _ => Ok(()),
        }
    }
}

/// Some moves, one after another.
///
/// They are read as they are usually written:
///
/// - `R`, `L`, `U`, `D`, `F` and `B` turn a face a quarter clockwise, as it is seen from outside.
/// - `Rw` or `r` turns two layers, and `3Rw` three of them.
/// - `M`, `E` and `S` turn what is between two faces, as `L`, `D` and `F` go.
/// - `x`, `y` and `z` turn the whole cube, as `R`, `U` and `F` go.
/// - `'` after it is the other way, and `2` is half a turn.
///
/// ```
/// use fernim_rubik::Moves;
///
/// let moves: Moves = "R U2 (Rw' M)".parse()?;
/// assert_eq!(moves.len(), 4);
/// assert_eq!(moves.inverse().to_string(), "M' Rw U2 R'");
/// assert!("R Q".parse::<Moves>().is_err());
/// # Ok::<(), fernim_rubik::MovesError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moves(pub(crate) Vec<Move>);

impl Moves {
    /// How many there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each one of them.
    pub fn iter(&self) -> impl Iterator<Item = Move> + '_ {
        self.0.iter().copied()
    }

    /// Those that undo them: the last one first, and each one the other way.
    pub fn inverse(&self) -> Self {
        Self(self.0.iter().rev().map(|m| m.inverse()).collect())
    }

    /// These moves this many times.
    pub fn times(&self, n: usize) -> Self {
        Self(self.0.repeat(n))
    }

    /// As many moves as `count` at random, for a cube of `size`. None is of the same face as the one
    /// before, nor of the opposite one if the one before that was of the same.
    pub fn random(size: usize, count: usize, random: &mut Random) -> Self {
        let mut moves: Vec<Move> = Vec::with_capacity(count);
        while moves.len() < count {
            let face = *random.pick(&Face::ALL);
            let axis = face.out().0;
            let last = moves.last().map(|m| m.face);
            let before = moves
                .iter()
                .rev()
                .take(2)
                .filter(|m| m.face.out().0 == axis);
            if last == Some(face) || before.count() == 2 {
                continue;
            }
            // up to half of the cube: more is the same as less from the other side
            let deepest = (size / 2).max(1) as i64;
            moves.push(Move {
                face,
                layers: Layers::Outer(random.integer(1..=deepest) as usize),
                quarters: *random.pick(&[1, 2, -1]),
            });
        }
        Self(moves)
    }
}

impl fmt::Display for Moves {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, m) in self.0.iter().enumerate() {
            let space = if i == 0 { "" } else { " " };
            write!(f, "{space}{m}")?;
        }
        Ok(())
    }
}

/// Something that is not a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovesError {
    word: String,
}

impl fmt::Display for MovesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let word = &self.word;
        write!(
            f,
            "`{word}` is not a move of the cube: they are as `R`, `U'`, `F2`, `Rw`, `M` and `x`"
        )
    }
}

impl std::error::Error for MovesError {}

impl FromStr for Moves {
    type Err = MovesError;

    fn from_str(s: &str) -> Result<Self, MovesError> {
        let words = s.split(|c: char| c.is_whitespace() || "(),".contains(c));
        let words = words.filter(|word| !word.is_empty());
        let read = |word: &str| one(word).ok_or_else(|| MovesError { word: word.into() });
        words.map(read).collect::<Result<_, _>>().map(Self)
    }
}

fn one(word: &str) -> Option<Move> {
    let start = word.trim_start_matches(|c: char| c.is_ascii_digit());
    let count = &word[..word.len() - start.len()];
    let count = if count.is_empty() {
        None
    } else {
        Some(count.parse::<usize>().ok().filter(|n| *n > 0)?)
    };
    let mut letters = start.chars();
    let letter = letters.next()?;
    let mut rest = letters.as_str();
    let face = match letter.to_ascii_uppercase() {
        'U' | 'Y' => Face::Up,
        'D' | 'E' => Face::Down,
        'L' | 'M' => Face::Left,
        'R' | 'X' => Face::Right,
        'F' | 'S' | 'Z' => Face::Front,
        'B' => Face::Back,
        _ => return None,
    };
    let layers = match letter {
        'M' | 'E' | 'S' => Layers::Inner,
        'x' | 'y' | 'z' => Layers::All,
        'U' | 'D' | 'L' | 'R' | 'F' | 'B' => match rest.strip_prefix('w') {
            Some(left) => {
                rest = left;
                Layers::Outer(count.unwrap_or(2))
            }
            None => Layers::Outer(1),
        },
        'u' | 'd' | 'l' | 'r' | 'f' | 'b' => Layers::Outer(count.unwrap_or(2)),
        _ => return None,
    };
    // only some layers from a face are counted, and `1Rw` is `R`
    let is_wide = matches!(layers, Layers::Outer(_))
        && (rest.len() < start.len() - 1 || letter.is_ascii_lowercase());
    if count.is_some() && !is_wide {
        return None;
    }
    let quarters = match rest {
        "" => 1,
        "'" | "’" => -1,
        "2" | "2'" | "2’" => 2,
        _ => return None,
    };
    Some(Move {
        face,
        layers,
        quarters,
    })
}

/// What can be read as [`Moves`]: them, or a text such as `"R U R' U'"`.
pub trait IntoMoves {
    /// The moves.
    ///
    /// # Panics
    ///
    /// If it is a text and something in it is not a move.
    fn into_moves(self) -> Moves;
}

impl IntoMoves for Moves {
    fn into_moves(self) -> Moves {
        self
    }
}

impl IntoMoves for &Moves {
    fn into_moves(self) -> Moves {
        self.clone()
    }
}

impl IntoMoves for &str {
    #[track_caller]
    fn into_moves(self) -> Moves {
        match self.parse() {
            Ok(moves) => moves,
            Err(e) => panic!("fernim: {e}"),
        }
    }
}
