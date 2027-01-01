//! Formulas of one variable written as text: [`Expr`].
//!
//! A closure such as `|x| x * x` can be called and nothing else: what it does cannot be
//! read, shown, changed or saved. `"x^2"` can.
//!
//! The text is read once, into a list of steps for a stack, so that a value does not read
//! it again and neither a long formula nor a deep one can overflow the stack of the thread.

#[cfg(feature = "files")]
pub(crate) mod formula;

use super::names::{DIRECTIONS, closest};
use std::fmt;
use std::ops::Range;
use std::str::FromStr;
use std::sync::Arc;

/// How many things can be one inside another. Each one is some calls of the parser.
const MAX_DEPTH: usize = 100;

/// A function of `x` written as text, such as `"x^2 - 1"` or `"2 sin(pi x)"`.
///
/// It is what [`Axes::plot_expr`](crate::coords::Axes::plot_expr) draws. Its text is all
/// that has to be kept to have the function again.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let f = Expr::parse("x^2 - 1").unwrap();
/// assert_eq!(f.eval(3.0), 8.0);
/// assert_eq!(f.as_str(), "x^2 - 1");
/// ```
///
/// # What it reads
///
/// - The variable, which is always `x`.
/// - Numbers: `2`, `0.5`, `.5`, `1e-3`. Decimals go after a point.
/// - `+`, `-`, `*`, `/`, `^` and parentheses. `**` is `^`.
/// - `pi` or `π`, `tau` or `τ`, and `e`.
/// - `sin`, `cos`, `tan`, `sec`, `csc`, `cot`, `asin`, `acos`, `atan` (also `arcsin`,
///   `arccos`, `arctan`), `sinh`, `cosh`, `tanh`, `exp`, `ln`, `log2`, `log10`, `sqrt`,
///   `cbrt`, `abs`, `sign`, `floor`, `ceil` and `round`, of one value, and `min` and `max`,
///   of two. Angles are in radians.
///
/// The `*` can be left out before a name or a parenthesis: `2x`, `x sin(x)`,
/// `(x + 1)(x - 1)`. Names need a space between them, since `xsin` would be another one.
///
/// Powers go first, from the right, then products and divisions, from the left, and then
/// sums. So `-x^2` is `-(x^2)`, and `1/2x` is `(1/2) x`, as it would be with the `*`.
///
/// `log` is an error and not a choice, because it is base 10 for some and natural for
/// others: write `log10` or `ln`.
///
/// Most of this is also Typst math, so the same text can be the label of its curve.
///
/// # Values
///
/// They are computed with `f64` and rounded to `f32` at the end. Where the function has no
/// value, as in `sqrt(-1)`, they are NaN or infinite, and a curve is cut.
///
/// Two are equal if their text is, so `x^2` and `x*x` are not.
#[derive(Clone)]
pub struct Expr {
    source: Arc<str>,
    steps: Arc<[Step]>,
    /// The most values that wait at once.
    stack: usize,
}

/// What is done with the values that wait on the stack.
#[derive(Clone, Copy)]
enum Step {
    Number(f64),
    X,
    One(fn(f64) -> f64),
    Two(fn(f64, f64) -> f64),
    /// These four are also of points.
    Minus,
    Sum(f64),
    Times,
    Over,
    /// Only of a formula that can have names: see [`Names`].
    Named(Named),
}

/// What a formula has besides that of an [`Expr`].
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "files"), allow(dead_code))]
enum Named {
    /// What the name with this place in the list is.
    Is(usize),
    /// The same, with so many values in parentheses after it.
    At(usize, usize),
    /// A point, or a list, with so many values.
    List(usize),
}

/// The names that a formula has, which are found later.
#[derive(Default)]
struct Names(Vec<(String, Range<usize>)>);

impl Expr {
    /// Reads a formula. See [`Expr`] for what it can have.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let e = Expr::parse("2 sen(x)").unwrap_err();
    /// assert_eq!(e.message(), "there is no `sen`; did you mean `sin`?");
    /// assert_eq!(e.span(), 2..5); // to mark it in an editor
    /// ```
    pub fn parse(text: &str) -> Result<Self, ExprError> {
        let mut parser = Parser::new(text, None);
        match parser.whole() {
            Ok(_) => Ok(Self {
                source: text.into(),
                steps: parser.steps.into(),
                stack: parser.stack,
            }),
            Err(mistake) => Err(mistake.of(text)),
        }
    }

    /// The value at `x`.
    pub fn eval(&self, x: f32) -> f32 {
        let mut stack: Vec<f64> = Vec::with_capacity(self.stack);
        // The parser puts the values of each step before it, so there is always one.
        let pop = |stack: &mut Vec<f64>| stack.pop().unwrap_or(f64::NAN);
        for step in &*self.steps {
            let value = match step {
                Step::Number(n) => *n,
                Step::X => f64::from(x),
                Step::One(f) => f(pop(&mut stack)),
                Step::Two(f) => {
                    let b = pop(&mut stack);
                    f(pop(&mut stack), b)
                }
                Step::Minus => -pop(&mut stack),
                Step::Sum(sign) => {
                    let b = sign * pop(&mut stack);
                    pop(&mut stack) + b
                }
                Step::Times => pop(&mut stack) * pop(&mut stack),
                Step::Over => {
                    let b = pop(&mut stack);
                    pop(&mut stack) / b
                }
                Step::Named(_) => f64::NAN, // the parser gives none without names
            };
            stack.push(value);
        }
        pop(&mut stack) as f32
    }

    /// The text, as it was written.
    pub fn as_str(&self) -> &str {
        &self.source
    }

    /// The same as a closure, for what takes one.
    ///
    /// What it is given to does not know the text.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let f = Expr::parse("x^2 / 4").unwrap();
    /// sc.add(axes.area(f.to_fn(), 0.0..=2.0));
    /// ```
    pub fn to_fn(&self) -> impl Fn(f32) -> f32 + Clone + Send + Sync + use<> {
        let expr = self.clone();
        move |x| expr.eval(x)
    }
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

impl fmt::Debug for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Expr").field(&self.source).finish()
    }
}

impl fmt::Display for Expr {
    /// The text, as it was written.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.source)
    }
}

impl FromStr for Expr {
    type Err = ExprError;
    fn from_str(text: &str) -> Result<Self, ExprError> {
        Self::parse(text)
    }
}

impl TryFrom<&str> for Expr {
    type Error = ExprError;
    fn try_from(text: &str) -> Result<Self, ExprError> {
        Self::parse(text)
    }
}

impl TryFrom<String> for Expr {
    type Error = ExprError;
    fn try_from(text: String) -> Result<Self, ExprError> {
        Self::parse(&text)
    }
}

/// Why a text is not a formula, and where.
///
/// `Display` shows the place under the text:
///
/// ```text
/// cannot read the formula: there is no `sen`; did you mean `sin`?
///   2 sen(x)
///     ^^^
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExprError {
    source: String,
    message: String,
    span: Range<usize>,
}

impl ExprError {
    /// What is wrong, without the text.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The bytes of the text where it is.
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }
}

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read the formula: {}", self.message)?;
        if self.source.trim().is_empty() {
            return Ok(());
        }
        // in one line, so that the marks are under their place
        let line = self.source.replace(char::is_control, " ");
        let before = self.source[..self.span.start].chars().count();
        let marks = self.source[self.span.clone()].chars().count().max(1);
        write!(f, "\n  {line}\n  {:before$}{}", "", "^".repeat(marks))
    }
}

impl std::error::Error for ExprError {}

// ---- Names ----

enum Function {
    One(fn(f64) -> f64),
    Two(fn(f64, f64) -> f64),
}

impl Function {
    fn values(&self) -> usize {
        match self {
            Function::One(_) => 1,
            Function::Two(_) => 2,
        }
    }
}

const CONSTANTS: &[(&str, f64)] = &[
    ("pi", std::f64::consts::PI),
    ("tau", std::f64::consts::TAU),
    ("e", std::f64::consts::E),
    ("π", std::f64::consts::PI),
    ("τ", std::f64::consts::TAU),
];

const FUNCTIONS: &[(&str, Function)] = &[
    ("sin", Function::One(f64::sin)),
    ("cos", Function::One(f64::cos)),
    ("tan", Function::One(f64::tan)),
    ("sec", Function::One(|x| x.cos().recip())),
    ("csc", Function::One(|x| x.sin().recip())),
    ("cot", Function::One(|x| x.tan().recip())),
    ("asin", Function::One(f64::asin)),
    ("acos", Function::One(f64::acos)),
    ("atan", Function::One(f64::atan)),
    ("arcsin", Function::One(f64::asin)),
    ("arccos", Function::One(f64::acos)),
    ("arctan", Function::One(f64::atan)),
    ("sinh", Function::One(f64::sinh)),
    ("cosh", Function::One(f64::cosh)),
    ("tanh", Function::One(f64::tanh)),
    ("exp", Function::One(f64::exp)),
    ("ln", Function::One(f64::ln)),
    ("log2", Function::One(f64::log2)),
    ("log10", Function::One(f64::log10)),
    ("sqrt", Function::One(f64::sqrt)),
    ("cbrt", Function::One(f64::cbrt)),
    ("abs", Function::One(f64::abs)),
    ("sign", Function::One(sign)),
    ("floor", Function::One(f64::floor)),
    ("ceil", Function::One(f64::ceil)),
    ("round", Function::One(f64::round)),
    ("min", Function::Two(|a, b| pick(a, b, a < b))),
    ("max", Function::Two(|a, b| pick(a, b, a > b))),
];

/// Other names that these functions have, too far from ours to guess them or nearer to
/// another one.
const ALIASES: &[(&str, &str)] = &[("sen", "sin"), ("tg", "tan"), ("sgn", "sign")];

/// Unlike `signum`, 0 at 0.
fn sign(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x.signum() }
}

/// Unlike `min` and `max`, NaN if any is.
fn pick(a: f64, b: f64, first: bool) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if first {
        a
    } else {
        b
    }
}

fn constant(name: &str) -> Option<Step> {
    if name == "x" {
        return Some(Step::X);
    }
    let known = CONSTANTS.iter().find(|(n, _)| *n == name);
    known.map(|(_, value)| Step::Number(*value))
}

fn function(name: &str) -> Option<&'static Function> {
    let known = FUNCTIONS.iter().find(|(n, _)| *n == name);
    known.map(|(_, f)| f)
}

/// Why `name` is not one of the names, and what to write.
fn unknown(name: &str) -> String {
    if name == "log" {
        return "`log` can be base 10 or natural; write `log10(x)` or `ln(x)`".into();
    }
    let alias = ALIASES.iter().find(|(n, _)| *n == name).map(|(_, to)| *to);
    // a long one is no product that somebody wrote
    if alias.is_none() && name.len() <= 24 {
        if let Some(apart) = apart(name) {
            return format!("there is no `{name}`; for a product, write `{apart}`");
        }
        if let Some((f, x)) = applied(name) {
            return format!("there is no `{name}`; write `{f}({x})`");
        }
    }
    let functions = || FUNCTIONS.iter().map(|(n, _)| *n);
    let known = || functions().chain(CONSTANTS.iter().map(|(n, _)| *n));
    if let Some(meant) = alias.or_else(|| closest(name, known().chain(["x"]))) {
        return format!("there is no `{name}`; did you mean `{meant}`?");
    }
    let list: Vec<_> = functions().collect();
    format!(
        "there is no `{name}`; the variable is `x`, the constants `pi`, `tau` and `e`, \
         and the functions {}",
        list.join(", ")
    )
}

/// `name` as several names with a space between them, if it is: `x sin` for `xsin`.
fn apart(name: &str) -> Option<String> {
    name.char_indices().skip(1).find_map(|(i, _)| {
        let (first, rest) = name.split_at(i);
        constant(first)?;
        let known = constant(rest).is_some() || function(rest).is_some();
        let rest = known.then(|| rest.to_owned()).or_else(|| apart(rest))?;
        Some(format!("{first} {rest}"))
    })
}

/// `name` as a function and what it is applied to, if it is: `sin` and `x` for `sinx`.
fn applied(name: &str) -> Option<(&str, &str)> {
    let mut cuts = name.char_indices().skip(1).map(|(i, _)| name.split_at(i));
    cuts.find(|(f, x)| function(f).is_some() && constant(x).is_some())
}

// ---- Reading ----

struct Mistake {
    message: String,
    span: Range<usize>,
}

impl Mistake {
    fn of(self, text: &str) -> ExprError {
        ExprError {
            source: text.into(),
            message: self.message,
            span: self.span,
        }
    }
}

fn mistake<T>(span: Range<usize>, message: impl Into<String>) -> Result<T, Mistake> {
    let message = message.into();
    Err(Mistake { message, span })
}

struct Parser<'a> {
    text: &'a str,
    /// The byte where what is not read begins.
    at: usize,
    depth: usize,
    steps: Vec<Step>,
    /// The values on the stack after the steps, and the most that there were.
    waiting: usize,
    stack: usize,
    /// Those that it has, if it can have others than `x`. Then `x` is one of them, `t` is the
    /// time and there are points.
    names: Option<Names>,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, names: Option<Names>) -> Self {
        Self {
            text,
            at: 0,
            depth: 0,
            steps: Vec::new(),
            waiting: 0,
            stack: 0,
            names,
        }
    }

    fn step(&mut self, step: Step) {
        self.steps.push(step);
        self.waiting = match step {
            Step::Number(_) | Step::X => self.waiting + 1,
            Step::One(_) | Step::Minus => self.waiting,
            Step::Two(_) | Step::Sum(_) | Step::Times | Step::Over => self.waiting - 1,
            Step::Named(Named::Is(_)) => self.waiting + 1,
            Step::Named(Named::At(_, n) | Named::List(n)) => self.waiting + 1 - n,
        };
        self.stack = self.stack.max(self.waiting);
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    /// The next character that is not a space, without taking it.
    fn peek(&mut self) -> Option<char> {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start().len();
        self.rest().chars().next()
    }

    /// Takes `symbol` if it is what comes next, and gives where it was.
    fn take(&mut self, symbol: &str) -> Option<Range<usize>> {
        self.peek();
        let start = self.at;
        self.rest().starts_with(symbol).then(|| {
            self.at += symbol.len();
            start..self.at
        })
    }

    /// Takes the characters that come next while they are as `is` says.
    fn take_while(&mut self, is: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c| !is(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// All of the text. Gives how many values it has, which is 1 if it has no names.
    fn whole(&mut self) -> Result<usize, Mistake> {
        if self.text.trim().is_empty() {
            return mistake(0..0, "it is empty");
        }
        // before saying that there is no `y`
        if let Some(at) = self.text.find('=') {
            self.at = at;
            return self.unexpected('=');
        }
        self.sum(None)?;
        let mut n = 1;
        if self.names.is_some() {
            n += self.more()?;
        }
        match self.peek() {
            None => Ok(n),
            Some(c) => self.unexpected(c),
        }
    }

    /// What is wrong with `c`, which comes next after something whole.
    fn unexpected<T>(&mut self, c: char) -> Result<T, Mistake> {
        let span = self.at..self.at + c.len_utf8();
        if c.is_ascii_digit() || c == '.' {
            let start = self.at;
            self.take_while(|c| c.is_ascii_digit() || c == '.');
            return mistake(
                start..self.at,
                "there is nothing between this number and what is before it",
            );
        }
        let message = match c {
            ')' => "this parenthesis was not opened".into(),
            '=' => "write only what is to the right of the `=`".into(),
            '|' => "for the absolute value, write `abs(x)`".into(),
            ',' => self.comma(),
            '²' => "write the power as `x^2`".into(),
            '³' => "write the power as `x^3`".into(),
            '√' => "write the root as `sqrt(x)`".into(),
            '·' | '×' => "write the product with `*`".into(),
            '÷' => "write the division with `/`".into(),
            '−' | '–' => "this is not the minus sign of the keyboard, `-`".into(),
            c => format!("`{c}` cannot be in a formula"),
        };
        mistake(span, message)
    }

    /// What is wrong with the comma that comes next.
    fn comma(&self) -> String {
        match self.decimal() {
            Some((whole, after)) => format!("decimals go after a point: `{whole}.{after}`"),
            None => "a comma only goes between the values of `min` and `max`".into(),
        }
    }

    /// The digits at both sides of the comma that comes next, if it is there as a point.
    fn decimal(&self) -> Option<(&'a str, &'a str)> {
        let digit = |c: char| c.is_ascii_digit();
        let (before, after) = (&self.text[..self.at], &self.rest()[1..]);
        let start = before.trim_end_matches(digit).len();
        let end = after.find(|c| !digit(c)).unwrap_or(after.len());
        let (whole, after) = (&before[start..], &after[..end]);
        // `1.5,3` is not one number
        let one = !whole.is_empty() && !after.is_empty() && !before[..start].ends_with('.');
        one.then_some((whole, after))
    }

    /// Terms with `+` and `-` between them. `after` is what comes before it, if something
    /// has to follow that.
    fn sum(&mut self, after: Option<Range<usize>>) -> Result<(), Mistake> {
        self.product(after)?;
        loop {
            let (sign, step) = match self.peek() {
                Some('+') => ("+", Step::Sum(1.0)),
                Some('-') => ("-", Step::Sum(-1.0)),
                _ => return Ok(()),
            };
            let sign = self.take(sign);
            self.product(sign)?;
            self.step(step);
        }
    }

    fn product(&mut self, after: Option<Range<usize>>) -> Result<(), Mistake> {
        self.signed(after)?;
        loop {
            let (sign, step) = match self.peek() {
                Some('*') => ("*", Step::Times),
                Some('/') => ("/", Step::Over),
                // the `*` was left out
                Some(c) if c == '(' || c.is_alphabetic() => {
                    self.power(None)?;
                    self.step(Step::Times);
                    continue;
                }
                _ => return Ok(()),
            };
            let sign = self.take(sign);
            self.signed(sign)?;
            self.step(step);
        }
    }

    /// All that goes inside something else passes through here.
    fn signed(&mut self, after: Option<Range<usize>>) -> Result<(), Mistake> {
        if self.depth == MAX_DEPTH {
            return mistake(
                self.at..self.at,
                format!("there are more than {MAX_DEPTH} things one inside another"),
            );
        }
        self.depth += 1;
        if let Some(sign) = self.take("-") {
            self.signed(Some(sign))?;
            self.step(Step::Minus);
        } else if let Some(sign) = self.take("+") {
            self.signed(Some(sign))?;
        } else {
            self.power(after)?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn power(&mut self, after: Option<Range<usize>>) -> Result<(), Mistake> {
        self.value(after)?;
        if let Some(sign) = self.take("^").or_else(|| self.take("**")) {
            self.signed(Some(sign))?; // so that `2^-1` can be written
            self.step(Step::Two(f64::powf));
        }
        Ok(())
    }

    /// A number, a name or something in parentheses.
    fn value(&mut self, after: Option<Range<usize>>) -> Result<(), Mistake> {
        let next = self.peek();
        let start = self.at;
        let end = |c: char| start + c.len_utf8();
        match next {
            None => {
                let after = after.unwrap_or(start..start);
                let sign = &self.text[after.clone()];
                mistake(after.clone(), format!("there is nothing after `{sign}`"))
            }
            Some('(') => {
                self.at += 1;
                self.sum(Some(start..self.at))?;
                if self.names.is_some() && self.peek() == Some(',') {
                    let n = 1 + self.more()?;
                    self.close(start)?;
                    if n > 3 {
                        return mistake(start..self.at, "a point has two or three values");
                    }
                    self.step(Step::Named(Named::List(n)));
                    return Ok(());
                }
                self.close(start)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_alphabetic() => self.name(),
            Some(')') if after.as_ref().is_some_and(|a| &self.text[a.clone()] == "(") => {
                mistake(start..end(')'), "there is nothing inside the parentheses")
            }
            Some(c @ (')' | '*' | '/' | '^')) => mistake(
                start..end(c),
                format!("something is missing before this `{c}`"),
            ),
            Some(c) => self.unexpected(c),
        }
    }

    /// The values after one, with a comma before each. Gives how many.
    fn more(&mut self) -> Result<usize, Mistake> {
        let mut n = 0;
        while let Some(comma) = self.take(",") {
            self.sum(Some(comma))?;
            n += 1;
        }
        Ok(n)
    }

    /// Takes the `)` of the parenthesis at `open`.
    fn close(&mut self, open: usize) -> Result<(), Mistake> {
        match self.peek() {
            Some(')') => {
                self.at += 1;
                Ok(())
            }
            None => mistake(open..open + 1, "this parenthesis is not closed"),
            Some(c) => self.unexpected(c),
        }
    }

    fn number(&mut self) -> Result<(), Mistake> {
        let start = self.at;
        let digit = |c: char| c.is_ascii_digit();
        let whole = self.take_while(digit);
        let mut decimals = "";
        if self.rest().starts_with('.') {
            self.at += 1;
            decimals = self.take_while(digit);
        }
        if whole.is_empty() && decimals.is_empty() {
            return mistake(start..self.at, "there are no digits next to this point");
        }
        // `2e3`, but `2e` and `2e^x` have the constant
        let end = self.at;
        if self.rest().starts_with(['e', 'E']) {
            self.at += 1;
            if self.rest().starts_with(['+', '-']) {
                self.at += 1;
            }
            if self.take_while(digit).is_empty() {
                self.at = end;
            }
        }
        let text = &self.text[start..self.at];
        match text.parse::<f64>() {
            Ok(n) if n.is_finite() => {
                self.step(Step::Number(n));
                Ok(())
            }
            _ => mistake(start..self.at, format!("`{text}` is too large")),
        }
    }

    fn name(&mut self) -> Result<(), Mistake> {
        let start = self.at;
        let has_names = self.names.is_some();
        let name = self.take_while(|c| {
            c.is_alphabetic() || c.is_ascii_digit() || has_names && matches!(c, '_' | '.')
        });
        let span = start..self.at;
        if has_names {
            if self.known(name) {
                return Ok(());
            }
            if function(name).is_none() {
                return self.other(name, span);
            }
        } else if let Some(step) = constant(name) {
            self.step(step);
            return Ok(());
        }
        let Some(function) = function(name) else {
            return mistake(span, unknown(name));
        };
        match self.peek() {
            Some('(') => self.call(name, start, function),
            Some('^') => mistake(
                span,
                format!("the power goes after the parentheses: `{name}(x)^2`"),
            ),
            _ => {
                let values = ["x", "x, 1"][function.values() - 1];
                mistake(
                    span,
                    format!("`{name}` takes its value in parentheses: `{name}({values})`"),
                )
            }
        }
    }

    /// Takes `name` if it is always the same in a formula that has names.
    fn known(&mut self, name: &str) -> bool {
        if let Some((_, d)) = DIRECTIONS.iter().find(|(n, _)| *n == name) {
            for x in d.to_array() {
                self.step(Step::Number(x.into()));
            }
            self.step(Step::Named(Named::List(3)));
            return true;
        }
        let step = match name {
            "t" => Some(Step::X),
            "x" => None,
            _ => constant(name),
        };
        step.map(|step| self.step(step)).is_some()
    }

    /// Takes `name`, which is found later, with the values after it.
    fn other(&mut self, name: &str, span: Range<usize>) -> Result<(), Mistake> {
        let Some(names) = &mut self.names else {
            return mistake(span, unknown(name));
        };
        let i = names.0.len();
        names.0.push((name.to_owned(), span));
        let open = self.at;
        if !self.rest().starts_with('(') {
            self.step(Step::Named(Named::Is(i)));
            return Ok(());
        }
        self.at += 1;
        self.sum(Some(open..self.at))?;
        let n = 1 + self.more()?;
        self.close(open)?;
        self.step(Step::Named(Named::At(i, n)));
        Ok(())
    }

    /// The values of a function, from its `(`. Its name is at `start`.
    fn call(&mut self, name: &str, start: usize, function: &Function) -> Result<(), Mistake> {
        let open = self.at;
        self.at += 1;
        let mut given = 0;
        if self.peek() != Some(')') {
            let mut before = open..self.at;
            loop {
                self.sum(Some(before))?;
                given += 1;
                // `0,5` is a decimal and not two values
                match self.peek() {
                    Some(',') if given < function.values() || self.decimal().is_none() => {
                        before = self.at..self.at + 1;
                        self.at += 1;
                    }
                    _ => break,
                }
            }
        }
        self.close(open)?;
        let takes = function.values();
        if given != takes {
            let s = if takes == 1 { "" } else { "s" };
            return mistake(
                start..self.at,
                format!("`{name}` takes {takes} value{s}, and here it has {given}"),
            );
        }
        self.step(match function {
            Function::One(f) => Step::One(*f),
            Function::Two(f) => Step::Two(*f),
        });
        Ok(())
    }
}
