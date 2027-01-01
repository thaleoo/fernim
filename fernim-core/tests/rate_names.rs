//! Rates that know their name.

use fernim_core::prelude::*;

const TIMES: [f32; 9] = [0.0, 0.07, 0.2, 0.33, 0.5, 0.61, 0.8, 0.95, 1.0];

#[track_caller]
fn assert_same(a: &Rate, b: &Rate) {
    for t in TIMES {
        assert_eq!(a.apply(t), b.apply(t), "at {t}");
    }
}

#[test]
fn a_rate_of_fernim_knows_its_name() {
    assert_eq!(Rate::new(there_and_back).name(), Some("there_and_back"));
    assert_eq!(Rate::from(ease_out_bounce).name(), Some("ease_out_bounce"));
    assert_eq!(Rate::default().name(), Some("smooth"));
    assert_eq!(Rate::new(linear).clone().name(), Some("linear"));
}

#[test]
fn a_function_of_ones_own_has_no_name() {
    fn mine(t: f32) -> f32 {
        t * t
    }
    assert_eq!(Rate::new(mine).name(), None);
    assert_eq!(Rate::new(|t| t).name(), None);
    // these are any function of that type, and the name is not in them
    assert_eq!(Rate::from(smooth as fn(f32) -> f32).name(), None);
    assert_eq!(squish(|t| t, 0.0, 0.5).name(), None);
    assert_eq!(not_quite_there(mine, 0.5).name(), None);
}

#[test]
fn every_simple_rate_comes_back_from_its_name() {
    for name in Rate::names() {
        let rate = Rate::named(name).unwrap();
        assert_eq!(rate.name(), Some(name));
    }
    assert_same(
        &Rate::named("ease_in_out_back").unwrap(),
        &Rate::new(ease_in_out_back),
    );
    assert_same(&Rate::named("smooth").unwrap(), &Rate::default());
}

/// Fails if a rate is written and not added to the list.
#[test]
fn no_rate_is_left_out() {
    let source = include_str!("../src/math/rate.rs");
    let written: Vec<&str> = source
        .lines()
        .filter_map(|l| l.strip_prefix("pub fn ")?.strip_suffix("(t: f32) -> f32 {"))
        .collect();
    assert!(written.len() > 35);
    let mut listed: Vec<&str> = Rate::names().collect();
    assert_eq!(listed.len(), written.len());
    listed.retain(|n| !written.contains(n));
    assert!(listed.is_empty(), "{listed:?}");
}

#[test]
fn those_with_arguments_have_them_in_the_name() {
    let late = Rate::new(|t| t * t).with_name("mine/late");
    assert_eq!(
        squish(late, 0.0, 0.5).name(),
        Some("squish(mine/late, 0, 0.5)")
    );
    assert_eq!(wiggle(f32::NAN).name(), None);
    let cases: [(&str, Rate); 8] = [
        ("wiggle(3)", wiggle(3.0)),
        ("squish(smooth, 0.25, 0.75)", squish(smooth, 0.25, 0.75)),
        (
            "there_and_back_with_pause(0.2)",
            there_and_back_with_pause(0.2),
        ),
        ("not_quite_there(linear, 0.7)", not_quite_there(linear, 0.7)),
        ("running_start(-0.5)", running_start(-0.5)),
        ("overshoot(1.5)", overshoot(1.5)),
        ("squish(wiggle(2), 0.5, 1)", squish(wiggle(2.0), 0.5, 1.0)),
        (
            "not_quite_there(squish(smooth, 0, 0.5), 0.7)",
            not_quite_there(squish(smooth, 0.0, 0.5), 0.7),
        ),
    ];
    for (name, by_hand) in cases {
        let rate = Rate::named(name).unwrap();
        assert_same(&rate, &by_hand);
        assert_eq!(rate.name(), Some(name));
        assert_eq!(by_hand.name(), Some(name));
    }
}

#[test]
fn spaces_do_not_change_the_name() {
    let rate = Rate::named(" squish( smooth ,0.250, 1 ) ").unwrap();
    assert_eq!(rate.name(), Some("squish(smooth, 0.25, 1)"));
    assert_eq!(Rate::named(" linear ").unwrap().name(), Some("linear"));
}

#[test]
fn ones_own_can_be_given_a_name() {
    let rate = Rate::new(|t| t * t).with_name("lesson/slow start");
    assert_eq!(rate.name(), Some("lesson/slow start"));
    assert_eq!(rate.apply(0.5), 0.25);
    assert_eq!(rate.clone().name(), rate.name());
    // only its owner knows what it does
    assert!(Rate::named("lesson/slow start").is_err());
}

#[test]
#[should_panic(expected = "`smooth` is the name of a rate of fernim")]
fn ones_own_cannot_take_a_name_of_fernim() {
    let _ = Rate::new(|t| t * t).with_name("smooth");
}

#[test]
#[should_panic(expected = "`wiggle` is the name of a rate of fernim")]
fn nor_one_with_arguments() {
    let _ = Rate::new(|t| t * t).with_name("wiggle(2)");
}

#[test]
#[should_panic(expected = "a name")]
fn nor_none_at_all() {
    let _ = Rate::new(|t| t * t).with_name("  ");
}

#[track_caller]
fn assert_error(name: &str, says: &[&str]) {
    let e = Rate::named(name).expect_err("it is a rate").to_string();
    for s in says {
        assert!(e.contains(s), "{e:?} does not say {s:?}");
    }
}

#[test]
fn a_wrong_name_says_why() {
    assert_error("smoth", &["`smoth`", "did you mean `smooth`"]);
    assert_error("bouncy castle", &["`bouncy castle`"]);
    assert_error("", &["no name"]);
    assert_error("wiggle", &["`wiggle`", "`wiggle(3)`"]);
    assert_error("wiggle()", &["`wiggle(3)`"]);
    assert_error("wiggle(3, 4)", &["`wiggle(3)`"]);
    assert_error("wiggle(3", &["`wiggle(3)`"]);
    assert_error("wiggle(many)", &["`many`", "number"]);
    assert_error("wiggle(nan)", &["`nan`", "number"]);
    assert_error("smooth(2)", &["`smooth`", "takes no"]);
    assert_error("squish(smoth, 0, 1)", &["did you mean `smooth`"]);
    assert_error("squish(wiggle, 0, 1)", &["`wiggle`", "`wiggle(3)`"]);
    assert_error("squish(smooth, 1)", &["`squish(smooth, 0.2, 0.8)`"]);
    assert_error("squish(squish(smooth, 0, many), 0, 1)", &["`many`"]);
}

#[test]
fn debug_shows_the_name() {
    assert_eq!(format!("{:?}", Rate::default()), "Rate(smooth)");
    assert_eq!(format!("{:?}", Rate::new(|t| t)), "Rate(..)");
}
