//! Formulas written as text.

use fernim_core::prelude::*;

#[track_caller]
fn at(text: &str, x: f32) -> f32 {
    Expr::parse(text).unwrap_or_else(|e| panic!("{e}")).eval(x)
}

#[track_caller]
fn assert_same(text: &str, f: impl Fn(f32) -> f32) {
    for i in -40..=40 {
        let x = i as f32 * 0.13;
        let (got, want) = (at(text, x), f(x));
        let same = (got - want).abs() <= 1e-5 * (1.0 + want.abs());
        assert!(
            same || got.is_nan() && want.is_nan() || got == want,
            "{text} at {x}: {got} is not {want}"
        );
    }
}

/// The message, and what it points to.
#[track_caller]
fn error(text: &str) -> (String, &str) {
    let e = Expr::parse(text).expect_err("it is a formula");
    (e.message().to_owned(), &text[e.span()])
}

#[track_caller]
fn assert_error(text: &str, points_to: &str, says: &[&str]) {
    let (message, at) = error(text);
    assert_eq!(at, points_to, "{message}");
    for s in says {
        assert!(message.contains(s), "{message:?} does not say {s:?}");
    }
}

#[test]
fn reads_the_four_operations_and_powers() {
    assert_same("x^2", |x| x * x);
    assert_same("9 - x^2", |x| 9.0 - x * x);
    assert_same("1 / x", |x| 1.0 / x);
    assert_same("x*x - 3*x + 0.5", |x| x * x - 3.0 * x + 0.5);
    assert_same("x**3", |x| x * x * x);
}

#[test]
fn the_square_is_the_one_of_f32() {
    for i in 0..10_000 {
        let x = i as f32 * 0.00137 - 6.0;
        assert_eq!(at("x^2", x), x * x);
    }
}

#[test]
fn operations_go_in_the_usual_order() {
    assert_eq!(at("2 + 3 * 4", 0.0), 14.0);
    assert_eq!(at("(2 + 3) * 4", 0.0), 20.0);
    assert_eq!(at("10 - 4 - 3", 0.0), 3.0);
    assert_eq!(at("16 / 4 / 2", 0.0), 2.0);
    assert_eq!(at("2^3^2", 0.0), 512.0);
    assert_eq!(at("-x^2", 3.0), -9.0);
    assert_eq!(at("(-x)^2", 3.0), 9.0);
    assert_eq!(at("2^-1", 0.0), 0.5);
    assert_eq!(at("3 - -x", 2.0), 5.0);
    assert_eq!(at("+x", 2.0), 2.0);
    assert_eq!(at("-2^2 + 1", 0.0), -3.0);
}

#[test]
fn the_sign_of_times_can_be_left_out() {
    assert_same("2x", |x| 2.0 * x);
    assert_same("2x^2", |x| 2.0 * x * x);
    assert_same("x sin(x)", |x| x * x.sin());
    assert_same("(x + 1)(x - 1)", |x| x * x - 1.0);
    assert_same("2(x + 1)", |x| 2.0 * (x + 1.0));
    assert_same("x(x + 1)", |x| x * (x + 1.0));
    assert_same("sin(x)cos(x)", |x| x.sin() * x.cos());
    assert_same("2 pi x", |x| TAU * x);
    // in order from the left, as with the sign
    assert_same("1/2x", |x| x / 2.0);
}

#[test]
fn numbers_are_written_as_usual() {
    assert_eq!(at("2.50", 0.0), 2.5);
    assert_eq!(at(".5", 0.0), 0.5);
    assert_eq!(at("2.", 0.0), 2.0);
    assert_eq!(at("1.5e3", 0.0), 1500.0);
    assert_eq!(at("2e-3", 0.0), 0.002);
    // not an exponent without digits after it
    assert_same("2e^x", |x| 2.0 * x.exp());
    assert_eq!(at("2e", 0.0), 2.0 * std::f32::consts::E);
}

#[test]
fn has_the_constants() {
    assert_eq!(at("pi", 0.0), PI);
    assert_eq!(at("π", 0.0), PI);
    assert_eq!(at("tau", 0.0), TAU);
    assert_eq!(at("τ", 0.0), TAU);
    assert_eq!(at("e", 0.0), std::f32::consts::E);
}

#[test]
fn has_the_functions_of_a_calculator() {
    assert_same("sin(x)", f32::sin);
    assert_same("cos(x)", f32::cos);
    assert_same("tan(x)", f32::tan);
    assert_same("sec(x)", |x| 1.0 / x.cos());
    assert_same("csc(x)", |x| 1.0 / x.sin());
    assert_same("cot(x)", |x| 1.0 / x.tan());
    assert_same("asin(x)", f32::asin);
    assert_same("acos(x)", f32::acos);
    assert_same("atan(x)", f32::atan);
    assert_same("arcsin(x)", f32::asin);
    assert_same("arccos(x)", f32::acos);
    assert_same("arctan(x)", f32::atan);
    assert_same("sinh(x)", f32::sinh);
    assert_same("cosh(x)", f32::cosh);
    assert_same("tanh(x)", f32::tanh);
    assert_same("exp(x)", f32::exp);
    assert_same("ln(x)", f32::ln);
    assert_same("log2(x)", f32::log2);
    assert_same("log10(x)", f32::log10);
    assert_same("sqrt(x)", f32::sqrt);
    assert_same("cbrt(x)", f32::cbrt);
    assert_same("abs(x)", f32::abs);
    assert_same("floor(x)", f32::floor);
    assert_same("ceil(x)", f32::ceil);
    assert_same("round(x)", f32::round);
    assert_same("min(x, 1)", |x| x.min(1.0));
    assert_same("max(0, x)", |x| x.max(0.0));
}

#[test]
fn the_sign_of_zero_is_zero() {
    assert_eq!(at("sign(x)", 0.0), 0.0);
    assert_eq!(at("sign(x)", -0.3), -1.0);
    assert_eq!(at("sign(x)", 7.0), 1.0);
}

#[test]
fn has_no_value_where_the_function_has_none() {
    assert!(at("sqrt(x)", -1.0).is_nan());
    assert!(at("ln(x)", -1.0).is_nan());
    assert!(!at("1/x", 0.0).is_finite());
    assert!(at("min(sqrt(x), 1)", -1.0).is_nan());
    assert!(at("max(1, ln(x))", -1.0).is_nan());
}

#[test]
fn does_not_lose_digits_that_f32_would() {
    // 0 with f32, because cos(0.0001) rounds to 1
    assert!((at("(1 - cos(x)) / x^2", 1e-4) - 0.5).abs() < 1e-6);
}

#[test]
fn keeps_the_text_as_it_was_written() {
    let e = Expr::parse(" 2x ^ 2 ").unwrap();
    assert_eq!(e.as_str(), " 2x ^ 2 ");
    assert_eq!(e.to_string(), " 2x ^ 2 ");
    assert_eq!(format!("{e:?}"), r#"Expr(" 2x ^ 2 ")"#);
    let again: Expr = e.to_string().parse().unwrap();
    assert_eq!(again, e);
    assert_ne!(again, Expr::parse("2x^2").unwrap());
}

#[test]
fn becomes_a_function_that_owns_itself() {
    let f = {
        let e = Expr::parse("x^2 + 1").unwrap();
        e.to_fn()
    };
    let g = f.clone();
    assert_eq!(f(2.0), 5.0);
    assert_eq!(std::thread::spawn(move || g(3.0)).join().unwrap(), 10.0);
}

#[test]
fn says_what_it_does_not_know() {
    assert_error("2 * foo(x)", "foo", &["`foo`", "sqrt", "pi", "`x`"]);
    assert_error("t^2", "t", &["`t`", "`x`"]);
    assert_error("sqr(x)", "sqr", &["did you mean `sqrt`"]);
    assert_error("Sin(x)", "Sin", &["did you mean `sin`"]);
    assert_error("sen(x)", "sen", &["did you mean `sin`"]);
    assert_error("tg(x)", "tg", &["did you mean `tan`"]);
    assert_error("X + 1", "X", &["did you mean `x`"]);
}

#[test]
fn does_not_choose_the_base_of_log() {
    assert_error("log(x)", "log", &["`ln", "`log10"]);
}

#[test]
fn says_how_to_write_names_that_are_together() {
    assert_error("xsin(x)", "xsin", &["`x sin`"]);
    assert_error("2pix", "pix", &["`pi x`"]);
    assert_error("sinx", "sinx", &["`sin(x)`"]);
}

#[test]
fn says_that_a_function_takes_parentheses() {
    assert_error("sin x", "sin", &["`sin(x)`"]);
    assert_error("1 + sin", "sin", &["`sin(x)`"]);
    assert_error("sin^2(x)", "sin", &["`sin(x)^2`"]);
    assert_error("sin()", "sin()", &["`sin`", "1 value", "0"]);
    assert_error("sin(x, 2)", "sin(x, 2)", &["1 value", "2"]);
    assert_error("max(x)", "max(x)", &["2 values", "1"]);
}

#[test]
fn says_what_is_missing() {
    assert_error("", "", &["empty"]);
    assert_error("   ", "", &["empty"]);
    assert_error("x +", "+", &["after `+`"]);
    assert_error("x ^ ", "^", &["after `^`"]);
    assert_error("x + * 2", "*", &["`*`"]);
    assert_error("(x + 1", "(", &["not closed"]);
    assert_error("sin(x", "(", &["not closed"]);
    assert_error("x + 1)", ")", &["not opened"]);
    assert_error("()", ")", &["inside"]);
    assert_error("x 2", "2", &["between"]);
    assert_error("1.2.3", ".3", &["between"]);
}

#[test]
fn says_what_is_not_part_of_a_formula() {
    assert_error("|x|", "|", &["`abs(x)`"]);
    assert_error("y = x^2", "=", &["right of"]);
    assert_error("0,5 x", ",", &["`0.5`"]);
    assert_error("(x, 2)", ",", &[]);
    // this number has its point already
    assert_error("1.5,3", ",", &["`min` and `max`"]);
    assert_error("sin(1.5,3)", "sin(1.5,3)", &["1 value", "2"]);
    assert_error("x² + 1", "²", &["`x^2`"]);
    assert_error("x ñ", "ñ", &["`ñ`"]);
    assert_error("x & 1", "&", &["`&`"]);
    assert_error("1e999", "1e999", &["too large"]);
}

#[test]
fn the_error_shows_the_place() {
    let e = Expr::parse("2π + foo(x)").unwrap_err();
    let shown = e.to_string();
    let lines: Vec<_> = shown.lines().collect();
    assert!(lines[0].contains("`foo`"), "{shown}");
    assert_eq!(lines[1], "  2π + foo(x)");
    assert_eq!(lines[2], "       ^^^");
    // one line of text and one of marks, also if the formula has several
    let e = Expr::parse("x +\n  foo(x)").unwrap_err().to_string();
    assert_eq!(e.lines().count(), 3, "{e}");
    let _: &dyn std::error::Error = &Expr::parse("(").unwrap_err();
}

#[test]
fn a_text_from_a_file_cannot_make_it_overflow() {
    for (open, close) in [("(", ")"), ("-", ""), ("2^", ""), ("sin(", ")")] {
        let text = format!("{}x{}", open.repeat(100_000), close.repeat(100_000));
        let (message, _) = error(&text);
        assert!(message.contains("inside"), "{message}");
    }
    // while a long one is not a problem
    let sum = vec!["x"; 100_000].join(" + ");
    assert_eq!(at(&sum, 1.0), 100_000.0);
    assert_eq!(
        at(&format!("{}x{}", "(".repeat(50), ")".repeat(50)), 2.0),
        2.0
    );
}

#[test]
fn nor_a_long_name() {
    for name in ["x", "pi", "sinx", "ñ"] {
        let (message, _) = error(&name.repeat(100_000));
        assert!(message.contains("there is no"), "{}", &message[..40]);
    }
}

/// Whatever is written, there is a formula or an error that can be shown.
#[test]
fn any_text_gives_an_answer() {
    let pieces = [
        "x", "sin", "max", "(", ")", "(", ")", "+", "-", "*", "/", "^", "**", ",", ".", "0,5", "2",
        "1e", "e", "π", "²", "=", "|", " ", "\n", "ñ", "𝑥", "log",
    ];
    let mut seed = 7_u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % n
    };
    let mut good = 0;
    for _ in 0..50_000 {
        let text: String = (0..1 + next(7))
            .map(|_| pieces[next(pieces.len())])
            .collect();
        match Expr::parse(&text) {
            Ok(e) => {
                e.eval(0.7);
                good += 1;
            }
            Err(e) => {
                assert!(text.get(e.span()).is_some(), "{text:?}: {e:?}");
                assert!(!e.to_string().is_empty());
            }
        }
    }
    assert!(good > 1000, "{good}");
}
