//! [`Formula`]: one that can have the names of other things in it, and points.

use super::{
    ALIASES, CONSTANTS, ExprError, FUNCTIONS, Mistake, Named, Names, Parser, Step, closest, unknown,
};
use glam::Vec3;
use std::ops::Range;
use std::sync::Arc;

/// A formula as those of an [`Expr`](super::Expr), with these differences:
///
/// - It has no `x`. It has names, which are found later, and `t`, which is the time.
/// - It can be a point, `(1, 2)`, and points can be added, and multiplied by a number. `UP` and the
///   others of the prelude are points too.
/// - A name can have values: `axes(2, 1)`.
/// - It can be several values with commas between them.
#[derive(Clone, Debug)]
pub(crate) struct Formula {
    source: Arc<str>,
    steps: Arc<[Step]>,
    /// The names in the order of the text, and where each one is.
    names: Arc<[(String, Range<usize>)]>,
    values: usize,
}

/// A number, or a point with two or three.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Val {
    Number(f64),
    Two([f64; 2]),
    Three([f64; 3]),
}

impl From<Vec3> for Val {
    fn from(p: Vec3) -> Self {
        Self::Three(p.to_array().map(f64::from))
    }
}

impl Val {
    fn list(all: &[Self]) -> Result<Self, String> {
        let mut numbers = [0.0; 3];
        for (to, v) in numbers.iter_mut().zip(all) {
            *to = v.number()?;
        }
        let [x, y, z] = numbers;
        Ok(match all.len() {
            2 => Self::Two([x, y]),
            _ => Self::Three([x, y, z]),
        })
    }

    pub(crate) fn number(self) -> Result<f64, String> {
        match self {
            Self::Number(n) => Ok(n),
            _ => Err("there is a point where only a number can be".into()),
        }
    }

    fn each(self, f: impl Fn(f64) -> f64) -> Self {
        match self {
            Self::Number(n) => Self::Number(f(n)),
            Self::Two(p) => Self::Two(p.map(f)),
            Self::Three(p) => Self::Three(p.map(f)),
        }
    }

    fn plus(self, other: Self) -> Result<Self, String> {
        let three = |v| match v {
            Self::Two([x, y]) => [x, y, 0.0],
            Self::Three(p) => p,
            Self::Number(_) => unreachable!("fernim: a number is not a point"),
        };
        Ok(match (self, other) {
            (Self::Number(a), Self::Number(b)) => Self::Number(a + b),
            (Self::Two([x, y]), Self::Two([u, v])) => Self::Two([x + u, y + v]),
            (Self::Number(_), _) | (_, Self::Number(_)) => {
                return Err("a number and a point cannot be added".into());
            }
            _ => {
                let (a, b) = (three(self), three(other));
                Self::Three([a[0] + b[0], a[1] + b[1], a[2] + b[2]])
            }
        })
    }

    pub(crate) fn times(self, other: Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Number(a), b) => Ok(b.each(|b| a * b)),
            (a, Self::Number(b)) => Ok(a.each(|a| a * b)),
            _ => Err("two points cannot be multiplied".into()),
        }
    }
}

/// What a formula asks of one of its names.
pub(crate) enum Ask<'a> {
    /// What it is.
    Is,
    /// What it is with these values in parentheses.
    At(&'a [Val]),
}

impl Formula {
    pub(crate) fn parse(text: &str) -> Result<Self, ExprError> {
        let mut parser = Parser::new(text, Some(Names::default()));
        let values = parser.whole().map_err(|mistake| mistake.of(text))?;
        Ok(Self {
            source: text.into(),
            steps: parser.steps.into(),
            names: parser.names.unwrap_or_default().0.into(),
            values,
        })
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.source
    }

    /// The names that it has, each one as many times as it is there. One can have a field after it,
    /// as in `dot.x`.
    pub(crate) fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.names.iter().map(|(name, _)| name.as_str())
    }

    /// The text with another name in the place of each one. The fields stay.
    pub(crate) fn renamed(&self, to: impl Fn(usize) -> String) -> String {
        let mut text = String::new();
        let mut done = 0;
        for (i, (name, span)) in self.names.iter().enumerate() {
            let base = name.split('.').next().unwrap_or(name);
            text.push_str(&self.source[done..span.start]);
            text.push_str(&to(i));
            done = span.start + base.len();
        }
        text.push_str(&self.source[done..]);
        text
    }

    /// The error that is in the name `i`.
    pub(crate) fn wrong(&self, i: usize, message: impl Into<String>) -> ExprError {
        Mistake {
            message: message.into(),
            span: self.names[i].1.clone(),
        }
        .of(&self.source)
    }

    /// The error of the name `i` if nothing is called that way. `known` are the names that there
    /// are.
    pub(crate) fn not_there<'a>(
        &self,
        i: usize,
        known: impl Iterator<Item = &'a str>,
    ) -> ExprError {
        let name = self.names[i].0.split('.').next().unwrap_or_default();
        if name == "log" || ALIASES.iter().any(|(other, _)| *other == name) {
            return self.wrong(i, unknown(name));
        }
        let library = FUNCTIONS.iter().map(|(n, _)| *n);
        let library = library.chain(CONSTANTS.iter().map(|(n, _)| *n));
        if let Some(meant) = closest(name, known.chain(library)) {
            return self.wrong(i, format!("there is no `{name}`; did you mean `{meant}`?"));
        }
        let message = format!(
            "nothing has the name `{name}`; to use an item, give it one before: \
             `sc.name(item, \"{name}\")`"
        );
        self.wrong(i, message)
    }

    /// Whether `name` is always the same in a formula, so that nothing else can have it.
    pub(crate) fn is_taken(name: &str) -> bool {
        name == "t" || super::constant(name).is_some_and(|_| name != "x")
    }

    /// Whether `word` is in the text as a name.
    pub(crate) fn has_word(&self, word: &str) -> bool {
        let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
        // `2t` has it
        let words = self.source.split(|c| !is_part(c));
        words
            .map(|w| w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.'))
            .any(|w| w.split('.').next() == Some(word))
    }

    /// Its values when the time is `t`. `read` gives those of the names, by their place.
    pub(crate) fn eval(
        &self,
        t: f32,
        mut read: impl FnMut(usize, Ask) -> Result<Val, String>,
    ) -> Result<Vec<Val>, String> {
        let mut stack: Vec<Val> = Vec::new();
        // the parser puts the values of each step before it
        let pop = |stack: &mut Vec<Val>| stack.pop().unwrap_or(Val::Number(f64::NAN));
        for step in &*self.steps {
            let value = match step {
                Step::Number(n) => Val::Number(*n),
                Step::X => Val::Number(t.into()),
                Step::One(f) => Val::Number(f(pop(&mut stack).number()?)),
                Step::Two(f) => {
                    let b = pop(&mut stack).number()?;
                    Val::Number(f(pop(&mut stack).number()?, b))
                }
                Step::Minus => pop(&mut stack).each(|x| -x),
                Step::Sum(sign) => {
                    let b = pop(&mut stack).each(|x| sign * x);
                    pop(&mut stack).plus(b)?
                }
                Step::Times => {
                    let b = pop(&mut stack);
                    pop(&mut stack).times(b)?
                }
                Step::Over => {
                    let b = pop(&mut stack);
                    let b = b.number().map_err(|_| "nothing is divided by a point")?;
                    pop(&mut stack).each(|a| a / b)
                }
                Step::Named(Named::Is(i)) => read(*i, Ask::Is)?,
                Step::Named(Named::At(i, n)) => {
                    let all = stack.split_off(stack.len().saturating_sub(*n));
                    read(*i, Ask::At(&all))?
                }
                Step::Named(Named::List(n)) => {
                    let all = stack.split_off(stack.len().saturating_sub(*n));
                    Val::list(&all)?
                }
            };
            stack.push(value);
        }
        debug_assert_eq!(stack.len(), self.values);
        Ok(stack)
    }
}

impl std::fmt::Debug for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Step")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With `r` = 2 and `axes(x, y)` = (10 x, 10 y).
    fn eval(text: &str) -> Result<Vec<Val>, String> {
        let f = Formula::parse(text).map_err(|e| e.message().to_owned())?;
        let names: Vec<String> = f.names().map(str::to_owned).collect();
        f.eval(3.0, |i, ask| match (&*names[i], ask) {
            ("r", Ask::Is) => Ok(Val::Number(2.0)),
            ("r", Ask::At(&[by])) => Val::Number(2.0).times(by),
            ("dot.x", Ask::Is) => Ok(Val::Number(7.0)),
            ("axes", Ask::At(all)) => Ok(Val::list(all)?.each(|x| 10.0 * x)),
            (name, _) => Err(format!("no {name}")),
        })
    }

    fn one(text: &str) -> Val {
        let all = eval(text).unwrap();
        assert_eq!(all.len(), 1, "{text}");
        all[0]
    }

    #[test]
    fn numbers_and_names() {
        for (text, value) in [
            ("2 r", 4.0),
            ("2r + 1", 5.0),
            ("r^2 - t", 1.0),
            ("-r / 4", -0.5),
            ("sin(pi r)", (std::f64::consts::PI * 2.0).sin()),
            ("dot.x + 1", 8.0),
            ("r(1 + 2)", 6.0),
            ("r (1 + 2)", 6.0),
            ("min(r, 1)", 1.0),
        ] {
            assert_eq!(one(text), Val::Number(value), "{text}");
        }
    }

    #[test]
    fn points() {
        for (text, value) in [
            ("(1, r)", Val::Two([1.0, 2.0])),
            ("(0,5)", Val::Two([0.0, 5.0])),
            ("axes(r, 1)", Val::Two([20.0, 10.0])),
            ("axes(0,5) + (1, 0)", Val::Two([1.0, 50.0])),
            ("r UP - (0, 0, 1)", Val::Three([0.0, 2.0, -1.0])),
            ("-(1, 2) / 2", Val::Two([-0.5, -1.0])),
        ] {
            assert_eq!(one(text), value, "{text}");
        }
        assert_eq!(
            eval("(1, 2), r").unwrap(),
            [Val::Two([1.0, 2.0]), Val::Number(2.0)]
        );
    }

    #[test]
    fn what_makes_no_sense() {
        for (text, why) in [
            ("(1, 2) + 1", "a number and a point cannot be added"),
            ("(1, 2) (1, 2)", "two points cannot be multiplied"),
            ("1 / (1, 2)", "nothing is divided by a point"),
            ("sin((1, 2))", "there is a point where only a number can be"),
            ("(1, 2, 3, 4)", "a point has two or three values"),
            ("r +", "there is nothing after `+`"),
            ("1, ", "there is nothing after `,`"),
            ("axes()", "there is nothing inside the parentheses"),
            ("sin", "`sin` takes its value in parentheses: `sin(x)`"),
        ] {
            assert_eq!(eval(text).unwrap_err(), why, "{text}");
        }
    }

    #[test]
    fn other_names_in_their_place() {
        let f = Formula::parse("axes(r, r^2) + (dot.x, sin(r))").unwrap();
        assert_eq!(
            f.renamed(|i| format!("n{i}")),
            "n0(n1, n2^2) + (n3.x, sin(n4))"
        );
        assert_eq!(
            f.renamed(|i| f.names().nth(i).unwrap().replace(".x", "")),
            f.as_str()
        );
    }

    #[test]
    fn says_what_is_not_there() {
        let f = Formula::parse("2 radios + k").unwrap();
        let known = || ["radius", "axes"].into_iter();
        assert_eq!(
            f.not_there(0, known()).message(),
            "there is no `radios`; did you mean `radius`?"
        );
        assert_eq!(f.not_there(0, known()).span(), 2..8);
        let e = f.not_there(1, known());
        assert!(e.message().contains("`sc.name(item, \"k\")`"), "{e}");
    }
}
