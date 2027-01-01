//! [`Value`]: what is in a cell of a structure.

use std::cmp::Ordering;
use std::fmt;

/// What is in a place of a structure, such as a [`Stack`](struct@crate::Stack): a number or a text.
///
/// They are in order: the numbers by how large they are, then the texts as in a dictionary.
///
/// ```
/// use fernim_algorithms::Value;
///
/// assert!(Value::from(9) < Value::from(10));
/// assert!(Value::from("pear") < Value::from("plum"));
/// assert_eq!(Value::from(0.1_f32).to_string(), "0.1");
/// ```
#[derive(Clone, Debug)]
pub enum Value {
    /// A number.
    Number(f64),
    /// A text.
    Text(String),
}

impl Ord for Value {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => (a + 0.0).total_cmp(&(b + 0.0)),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Value {}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(x) => x.fmt(f),
            Self::Text(text) => text.fmt(f),
        }
    }
}

impl From<f32> for Value {
    /// The number as it is written, so `0.1_f32` is 0.1.
    fn from(x: f32) -> Self {
        Self::Number(x.to_string().parse().unwrap_or(f64::from(x)))
    }
}

macro_rules! from_numbers {
    ($($kind:ty)*) => {
        $(impl From<$kind> for Value {
            fn from(x: $kind) -> Self {
                Self::Number(x as f64)
            }
        })*
    };
}
from_numbers!(f64 i32 i64 u8 u32 u64 usize);

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<char> for Value {
    fn from(letter: char) -> Self {
        Self::Text(letter.into())
    }
}
