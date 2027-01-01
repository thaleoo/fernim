//! `DecimalNumber`: formatting, layout, and edits that outlive value changes.
//! No GPU involved.

use fernim_core::prelude::*;
use fernim_text::{DecimalAnimExt, DecimalNumber, Text, TextError, compile_count};
use std::f32::consts::PI;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// Largest distance between corresponding points of two trees, which must
/// have the same shape.
fn distance(a: &VItem, b: &VItem) -> f32 {
    assert_eq!(a.children.len(), b.children.len(), "number of children");
    assert_eq!(a.points.len(), b.points.len(), "number of points");
    let own = a.points.iter().zip(&b.points).map(|(p, q)| p.distance(*q));
    let below = a.children.iter().zip(&b.children);
    own.chain(below.map(|(x, y)| distance(x, y)))
        .fold(0.0, f32::max)
}

/// The drawn pieces' fill colors.
fn fills(n: &DecimalNumber) -> Vec<Color> {
    n.root()
        .children
        .iter()
        .map(|c| c.fill.paint.color())
        .collect()
}

/// The piece that draws character `i` of `text()`.
fn piece(n: &DecimalNumber, i: usize) -> &VItem {
    &n.root().children[i]
}

/// The decimal point's center. Digits differ in ink, the point does not, so
/// it shows where the layout put things.
fn point_at(n: &DecimalNumber) -> Vec3 {
    let i = n.text().find('.').expect("a decimal point");
    piece(n, i).center()
}

fn panic_message(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let err = std::panic::catch_unwind(f).unwrap_err();
    err.downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap()
}

// ---- Formatting ----

#[test]
fn formats_like_manim() {
    assert_eq!(DecimalNumber::new(1234.5).text(), "1,234.50");
    let signed = |v| DecimalNumber::new(v).include_sign().text();
    assert_eq!(signed(-3.0), "-3.00");
    assert_eq!(signed(3.0), "+3.00");
    assert_eq!(DecimalNumber::new(-3.0).text(), "-3.00");
}

#[test]
fn groups_thousands() {
    let n = DecimalNumber::new(1234567.891);
    assert_eq!(n.text(), "1,234,567.89");
    assert_eq!(n.clone().decimals(3).text(), "1,234,567.891");
    assert_eq!(n.group_with_commas(false).text(), "1234567.89");
    assert_eq!(DecimalNumber::new(-123456.0).text(), "-123,456.00");
    assert_eq!(DecimalNumber::new(999.999).text(), "1,000.00");
    // A tie goes to the even digit, as in Python.
    assert_eq!(DecimalNumber::new(0.125).text(), "0.12");
    assert_eq!(DecimalNumber::new(0.375).text(), "0.38");
    // Only the integer part is grouped.
    assert_eq!(DecimalNumber::new(0.12345).decimals(5).text(), "0.12345");
}

#[test]
fn zero_has_no_minus() {
    assert_eq!(DecimalNumber::new(-0.001).text(), "0.00");
    assert_eq!(DecimalNumber::new(-0.0).text(), "0.00");
    let signed = DecimalNumber::new(-0.001).include_sign();
    assert_eq!(signed.text(), "+0.00");
    assert_eq!(DecimalNumber::new(-0.01).text(), "-0.01");
}

#[test]
fn no_decimals_no_point() {
    let n = DecimalNumber::new(41.7).decimals(0);
    assert_eq!(n.text(), "42");
    assert_eq!(n.root().children.len(), 2);
}

#[test]
fn non_finite_values_panic() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let messages = [
            panic_message(move || drop(DecimalNumber::new(v))),
            panic_message(move || DecimalNumber::new(0.0).set_value(v)),
            panic_message(move || {
                let mut sc = scene();
                let n = sc.add(DecimalNumber::new(0.0));
                let _ = n.anim().value(v);
            }),
        ];
        for m in messages {
            assert!(m.contains("finite"), "{m}");
        }
    }
}

// ---- Layout ----

#[test]
fn laid_out_like_text() {
    // Same glyphs, same advances, same centring as Typst. No commas or
    // points next to digits here: Typst may kern those, a counter must not.
    let n = DecimalNumber::new(9876543210.0)
        .decimals(0)
        .group_with_commas(false);
    let t = Text::new("9876543210");
    assert!(distance(n.root(), t.root()) < 1e-5);
    assert_eq!(n.root().children[0].fill.paint.color(), WHITE);
    assert!(!n.root().children[0].has_stroke());
}

#[test]
fn centered_by_its_ink() {
    for size in [48.0, 130.0] {
        let n = DecimalNumber::new(-1234.5).font_size(size).unit(" cm");
        assert!(n.root().center().length() < 1e-5);
    }
}

#[test]
fn minus_is_a_true_minus() {
    let n = DecimalNumber::new(-1.0);
    let minus = Text::new("\u{2212}1");
    let hyphen = Text::new("\\-1");
    let width = |v: &VItem| v.children[0].width();
    assert!((width(n.root()) - width(minus.root())).abs() < 1e-5);
    assert!(width(n.root()) > width(hyphen.root()) * 1.5);
}

#[test]
fn digits_do_not_shake() {
    let fonts = [
        "New Computer Modern",
        "Libertinus Serif",
        "DejaVu Sans Mono",
    ];
    for font in fonts {
        for anchor in [LEFT, ORIGIN, RIGHT] {
            let mut n = DecimalNumber::new(1.0).font(font).anchor(anchor);
            let before = n.clone();
            n.set_value(2.0);
            assert_ne!(piece(&n, 0), piece(&before, 0));
            for i in 1..4 {
                assert_eq!(piece(&n, i), piece(&before, i), "{font}: piece {i}");
            }
        }
    }
}

#[test]
fn digit_count_changes_around_the_anchor() {
    // A digit of New Computer Modern is half an em wide: 0.3 units at 48 pt.
    let digit = 0.3;
    for (anchor, moved) in [(LEFT, digit), (RIGHT, 0.0), (ORIGIN, digit / 2.0)] {
        let mut n = DecimalNumber::new(9.99).anchor(anchor);
        let before = point_at(&n);
        n.set_value(10.0);
        assert_eq!(n.text(), "10.00");
        let delta = point_at(&n) - before;
        assert!((delta - RIGHT * moved).length() < 1e-5, "{anchor}: {delta}");
        // And back.
        n.set_value(9.99);
        assert!((point_at(&n) - before).length() < 1e-6);
    }
}

#[test]
fn building_late_does_not_matter() {
    // `value` before the first look at the item and after it agree.
    let mut lazy = DecimalNumber::new(9.99);
    lazy.set_value(10.0);
    let mut built = DecimalNumber::new(9.99).try_build().unwrap();
    let _ = built.root();
    built.set_value(10.0);
    assert_eq!(lazy.root(), built.root());
}

// ---- Unit ----

#[test]
fn unit_suffix() {
    let n = DecimalNumber::new(5.0).unit(" cm");
    assert_eq!(n.text(), "5.00"); // the unit is not part of the text
    assert_eq!(n.root().children.len(), 4 + 2);

    // Typst sets the number, the space and the baseline the same way.
    let t = Text::new("5.00 cm");
    let gap = |v: &VItem| v.children[4].left().x - v.children[3].right().x;
    assert!((gap(n.root()) - gap(t.root())).abs() < 1e-4);
    let drop = |v: &VItem| v.children[4].bottom().y - v.children[3].bottom().y;
    assert!((drop(n.root()) - drop(t.root())).abs() < 1e-4);

    // Without the space the unit is closer.
    let tight = DecimalNumber::new(5.0).unit("cm");
    assert!(gap(tight.root()) < gap(n.root()) - 0.1);
}

#[test]
fn unit_with_math() {
    let n = DecimalNumber::new(9.81).unit(" $\"m/s\"^2$");
    // `m`, `/`, `s` and a raised `2`.
    assert_eq!(n.root().children.len(), 4 + 4);
    let bottom = |i: usize| piece(&n, i).bottom().y;
    assert!(bottom(7) > bottom(4) + 0.1);
}

#[test]
fn unit_follows_the_number() {
    let mut n = DecimalNumber::new(9.99).unit(" cm");
    let before = n.clone();
    n.set_value(10.0);
    assert_eq!(n.root().children.len(), 5 + 2);
    for i in 0..2 {
        let delta = piece(&n, 5 + i).center() - piece(&before, 4 + i).center();
        assert!((delta - RIGHT * 0.3).length() < 1e-5, "{delta}");
    }
}

#[test]
fn unit_colors_last_until_the_value_changes() {
    let mut n = DecimalNumber::new(1.0).color(YELLOW).unit("#text(red)[m]");
    let red = n.root().children[4].fill.paint.color();
    assert_ne!(red, YELLOW);
    // The same digits: nothing is rebuilt.
    n.set_value(1.001);
    assert_eq!(n.value(), 1.001);
    assert_eq!(n.root().children[4].fill.paint.color(), red);
    n.set_value(2.0);
    assert_eq!(fills(&n), [YELLOW; 5]);
}

#[test]
fn unit_that_leaves_the_line() {
    // "0. x" is a numbered list in Typst: there is no zero to measure from.
    let err = DecimalNumber::new(1.0).unit(". x").try_build().unwrap_err();
    assert!(err.to_string().contains("unit"), "{err}");
}

// ---- Fonts and errors ----

#[test]
fn unknown_font_is_an_error() {
    let n = DecimalNumber::new(1.0).font("No Such Font");
    let err = n.clone().try_build().unwrap_err();
    assert_eq!(err, TextError::UnknownFont("No Such Font".into()));
    let m = panic_message(move || drop(n.root().clone()));
    assert!(m.contains("No Such Font"), "{m}");
}

#[test]
fn other_fonts() {
    let mono = DecimalNumber::new(42.0)
        .decimals(0)
        .font("DejaVu Sans Mono");
    let t = Text::new("42").font("DejaVu Sans Mono");
    assert!(distance(mono.root(), t.root()) < 1e-5);
}

#[test]
fn bad_unit_is_an_error() {
    let err = DecimalNumber::new(1.0)
        .unit("#foo")
        .try_build()
        .unwrap_err();
    assert!(err.to_string().contains("unknown variable: foo"), "{err}");
}

// ---- Edits and value changes ----

#[test]
fn edits_survive_value_change() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(1.0).unit(" m"));
    sc.play(n.anim().shift(RIGHT * 2.0).color(RED));
    let moved = sc.get(n).clone();
    sc.play(n.anim().value(12.5));
    let end = sc.get(n);
    assert_eq!(end.text(), "12.50");
    // Both texts start with `1`, so the advance box's left edge can be
    // compared through the ink of the first piece.
    assert!(distance(piece(end, 0), piece(&moved, 0)) < 1e-5);
    assert_eq!(fills(end), [RED; 6]);
}

#[test]
fn affine_edits_survive_value_change() {
    let edit = |n: &mut DecimalNumber| {
        let r = n.root_mut();
        r.rotate_about(0.7, UP);
        r.scale_about(1.8, LEFT);
        r.rotate_axis(0.4, UP, ORIGIN);
        r.apply_fn(&|p| Vec3::new(p.x, 0.6 * p.y, p.z));
        r.shift(RIGHT * 3.0 + DOWN);
    };
    let mut before = DecimalNumber::new(3.5).unit(" kg");
    let mut after = before.clone();
    edit(&mut before);
    before.set_value(-12345.67);
    after.set_value(-12345.67);
    edit(&mut after);
    let d = distance(before.root(), after.root());
    assert!(d < 1e-4, "{d}");
}

#[test]
fn style_survives_value_change() {
    let mut n = DecimalNumber::new(9.0);
    n.root_mut().fill(BLUE, 0.4).stroke(GREEN, 3.0);
    for c in &mut n.root_mut().children {
        c.z_index = 7;
    }
    n.set_value(10.0);
    assert_eq!(n.root().children.len(), 5);
    for c in &n.root().children {
        assert_eq!((c.fill.paint.color(), c.fill.opacity), (BLUE, 0.4));
        assert_eq!((c.stroke.paint.color(), c.stroke.width), (GREEN, 3.0));
        assert_eq!(c.z_index, 7);
    }
}

#[test]
fn new_digits_keep_the_cap_and_the_join() {
    let mut n = DecimalNumber::new(9.0);
    for c in &mut n.root_mut().children {
        c.stroke.cap = Cap::Butt;
        c.stroke.join = Join::Bevel;
    }
    n.set_value(123.0);
    assert_eq!(n.root().children.len(), 6);
    for c in &n.root().children {
        assert_eq!((c.stroke.cap, c.stroke.join), (Cap::Butt, Join::Bevel));
    }
}

#[test]
fn new_digits_keep_the_backdrop() {
    let mut n = DecimalNumber::new(9.0).backdrop(BLACK, 9.0).unit("%");
    n.set_value(123.0);
    assert_eq!(n.root().children.len(), 7);
    let halo = Some(Stroke::new(BLACK, 9.0));
    assert!(n.root().children.iter().all(|c| c.backdrop == halo));

    // it fades in while the digits change
    let mid = DecimalNumber::new(9.0).unit("%").interpolate(&n, 0.5);
    assert_ne!(mid.root().children.len(), 0);
    for c in &mid.root().children {
        let alpha = c.backdrop.as_ref().map(|b| b.paint.color().3);
        assert_eq!(alpha, Some(0.5));
    }
}

#[test]
fn collapsed_number_can_change() {
    // Scaled to a point there is still a transform to keep: the point.
    let mut n = DecimalNumber::new(1.0);
    n.root_mut().shift(UP * 2.0).scale_about(0.0, UP * 2.0);
    n.set_value(22.0);
    let c = n.root().center();
    assert!((c - UP * 2.0).length() < 1e-5, "{c}");
    assert!(n.root().width() < 1e-5);
}

#[test]
fn one_displaced_digit_does_not_skew_the_rest() {
    let mut n = DecimalNumber::new(1234.0);
    n.root_mut().shift(UP);
    let straight = {
        let mut m = n.clone();
        m.set_value(5678.0);
        m
    };
    for i in 0..n.root().children.len() {
        let mut m = n.clone();
        m.root_mut().children[i]
            .root_mut()
            .shift(UP * 0.5 + RIGHT * 0.2);
        m.set_value(5678.0);
        let d = distance(m.root(), straight.root());
        assert!(d < 1e-4, "piece {i}: {d}");
    }
}

#[test]
fn another_shape_falls_back() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(1.0).color(YELLOW));
    let home = sc.get(n).clone();
    let circle = sc.add_hidden(Circle::new(1.0).fill(BLUE, 1.0));
    sc.play(Transform::new(n, circle));
    sc.play(n.anim().value(12.0));
    let end = sc.get(n);
    assert_eq!(end.text(), "12.00");
    assert!(end.root().points.is_empty(), "the circle is gone");
    assert_eq!(fills(end), [YELLOW; 5]);
    assert!(distance(piece(end, 0), piece(&home, 0)) < 1e-6);

    // Emptied by hand.
    let mut n = DecimalNumber::new(1.0);
    n.root_mut().children.clear();
    n.set_value(2.0);
    assert_eq!(n.root().children.len(), 4);
}

#[test]
fn no_drift() {
    let mut n = DecimalNumber::new(0.0);
    n.root_mut().rotate_about(0.3, LEFT).shift(RIGHT * 5.0);
    n.set_value(1.0);
    let first = n.clone();
    for i in 0..1000 {
        n.set_value(f64::from(i) * 7.31 - 2000.0);
    }
    n.set_value(1.0);
    assert_eq!(n.root(), first.root());
}

#[test]
fn moving_while_counting_stays_accurate() {
    // A simulation moves the item and changes the value at every step, so
    // the transform is recovered anew each time.
    let mut n = DecimalNumber::new(0.0);
    for i in 1..=1000 {
        n.root_mut().shift(RIGHT * 0.005);
        n.set_value(f64::from(i));
    }
    let mut fresh = DecimalNumber::new(0.0);
    fresh.set_value(1000.0);
    fresh.root_mut().shift(RIGHT * 5.0);
    let d = distance(n.root(), fresh.root());
    println!("error after 1000 steps: {d}");
    assert!(d < 2e-3, "{d}");
}

#[test]
fn no_recompile_on_value_change() {
    let mut n = DecimalNumber::new(0.0).unit(" km").try_build().unwrap();
    let count = compile_count();
    for i in 0..100 {
        n.set_value(f64::from(i) * 123.4);
        let _ = n.root();
    }
    // Another number with the same options compiles nothing either.
    let _ = DecimalNumber::new(77.0).unit(" km").root();
    assert_eq!(compile_count(), count);
}

// ---- Animations ----

#[test]
fn animating_value_midway() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(0.0));
    sc.play(n.anim().value(10.0).rate(linear));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(n, 0.5).unwrap().text(), "5.00");
    assert_eq!(tl.eval_item(n, 1.0).unwrap().value(), 10.0);
}

#[test]
fn ends_exactly_at_the_target() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(0.1));
    for target in [0.3, -1e15 / 3.0, 1234567.891] {
        sc.play(n.anim().value(target));
        assert_eq!(sc.value(n), target);
    }
}

#[test]
fn set_value_combines_in_any_order() {
    let run = |f: fn(AnimBuilder<DecimalNumber>) -> AnimBuilder<DecimalNumber>| {
        let mut sc = scene();
        let n = sc.add(DecimalNumber::new(9.0));
        sc.play(f(n.anim()).rate(linear));
        let tl = sc.finish();
        [0.5, 1.0].map(|t| tl.eval_item(n, t).unwrap())
    };
    let a = run(|n| n.shift(UP).value(15.0));
    let b = run(|n| n.value(15.0).shift(UP));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.text(), b.text());
        assert!(distance(a.root(), b.root()) < 1e-5);
    }
    // The digits that `value` adds take the color too.
    let a = run(|n| n.color(RED).value(15.0));
    let b = run(|n| n.value(15.0).color(RED));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.root().children.len(), 5);
        assert_eq!(fills(a), fills(b));
    }
    assert_eq!(fills(&b[1]), [RED; 5]);
}

#[test]
fn write_and_fade_in() {
    let make = || DecimalNumber::new(-12.5).unit(" cm");
    let mut sc = scene();
    let w = sc.add_hidden(make());
    let f = sc.add_hidden(make());
    sc.play((Write::new(w).rate(linear), FadeIn::new(f).rate(linear)));
    let tl = sc.finish();
    let seen = |n: &DecimalNumber| {
        let shown = n.root().children.iter();
        shown.filter(|c| c.has_fill() || c.has_stroke()).count()
    };
    let half = tl.eval_item(w, 0.5).unwrap();
    assert!((1..8).contains(&half.root().children.iter().filter(|c| c.has_fill()).count()));
    assert_eq!(seen(&tl.eval_item(f, 0.0).unwrap()), 0);
    assert!(
        (tl.eval_item(f, 0.5).unwrap().root().children[0]
            .fill
            .opacity
            - 0.5)
            .abs()
            < 1e-5
    );
    for h in [w, f] {
        assert_eq!(tl.eval_item(h, 1.0).unwrap().root(), make().root());
    }
}

#[test]
fn follows_a_tracker() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let n = sc.add_hidden(DecimalNumber::new(0.0));
    sc.always(n, move |n, cx| {
        n.set_value(cx.value(x));
        n.root_mut().move_to(UP * 2.0);
    });
    // The updater does not disturb Write while the digits stay the same.
    sc.play(Write::new(n).rate(linear));
    sc.play(x.anim().value(10.0).rate(linear));
    // Animated on top of the updater.
    sc.play(FadeOut::new(n).rate(linear));
    let tl = sc.finish();
    let early = tl.eval_item(n, 0.2).unwrap();
    assert!(early.root().children[3].points.is_empty());
    let mid = tl.eval_item(n, 1.5).unwrap();
    assert_eq!(mid.text(), "5.00");
    assert!((mid.root().center() - UP * 2.0).length() < 1e-5);
    let fading = tl.eval_item(n, 2.5).unwrap();
    assert_eq!(fading.text(), "10.00");
    for c in &fading.root().children {
        assert!((c.fill.opacity * c.fill.paint.color().3 - 0.5).abs() < 1e-5);
    }
}

#[test]
fn color_after_a_transform_into_another_number() {
    // The `1` becomes a `2`, so the first piece is not the one of the value.
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(1.0));
    let two = sc.add_hidden(DecimalNumber::new(2.0).color(BLUE));
    sc.play(Transform::new(n, two));
    sc.play(n.anim().value(3.0));
    let end = sc.get(n);
    assert_eq!(end.text(), "3.00");
    assert_eq!(fills(end), [BLUE; 4]);
}

#[test]
fn cut_first_piece_does_not_hide_the_edits() {
    let edit = |cut: bool| {
        let mut n = DecimalNumber::new(12.0);
        // One edit, so the number is not looked at in between.
        let root = n.root_mut();
        root.shift(UP * 2.0 + RIGHT).fill(BLUE, 1.0);
        if cut {
            root.children[0].points.truncate(4);
        }
        n.set_value(34.0);
        n
    };
    let (cut, whole) = (edit(true), edit(false));
    assert_eq!(fills(&cut), [BLUE; 5]);
    let d = distance(cut.root(), whole.root());
    assert!(d < 1e-4, "off by {d}");
}

/// A number that shows `v` after counting from zero, three units up and red.
fn moved_and_red(v: f64) -> DecimalNumber {
    let mut n = DecimalNumber::new(0.0);
    n.set_value(v);
    n.root_mut().shift(UP * 3.0).fill(RED, 1.0);
    n
}

/// Checks that `now` shows `v` complete, where and with the color that
/// [`moved_and_red`] has.
fn assert_moved_and_red(now: &DecimalNumber, v: f32, t: f32) {
    let want = moved_and_red(v.into());
    assert_eq!(now.text(), want.text(), "at {t}");
    let d = distance(now.root(), want.root());
    assert!(d < 1e-5, "at {t}: off by {d}");
    let red = now
        .root()
        .children
        .iter()
        .all(|c| c.fill.paint.color() == RED);
    assert!(red, "at {t}: {:?}", fills(now));
}

#[test]
fn counting_while_half_drawn_keeps_place_and_color() {
    // The documented limit: half drawn pieces cannot be carried over, so the
    // whole number shows. It must be where it was put, in its color.
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let [w, c] = [0, 1].map(|_| sc.add_hidden(moved_and_red(0.0)));
    for n in [w, c] {
        sc.always(n, move |n, cx| n.set_value(cx.value(x)));
    }
    let count = x.anim().value(10.0).rate(linear);
    let draw = (Write::new(w).rate(linear), Create::new(c).rate(linear));
    sc.play((draw, count));
    let tl = sc.finish();
    for i in 1..=20 {
        let t = i as f32 / 20.0;
        for h in [w, c] {
            assert_moved_and_red(&tl.eval_item(h, t).unwrap(), t * 10.0, t);
        }
        // Create draws all the pieces at once, so none is complete before
        // the end and the style never comes from a half drawn one.
        for piece in &tl.eval_item(c, t).unwrap().root().children {
            assert_eq!(piece.fill.opacity, 1.0, "at {t}");
        }
    }
}

#[test]
fn uncreate_driven_by_an_updater_keeps_place_and_color() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let n = sc.add(DecimalNumber::new(0.0));
    sc.always(n, move |n, cx| n.set_value(cx.value(x)));
    sc.play(x.anim().value(12.5));
    sc.play(n.anim().shift(UP * 3.0).color(RED));
    sc.play(Uncreate::new(n).rate(linear));
    let tl = sc.finish();
    for i in 0..20 {
        let t = 2.0 + i as f32 / 20.0;
        let now = tl.eval_item(n, t).unwrap();
        assert_moved_and_red(&now, 12.5, t);
        assert_eq!(now.root().children[0].fill.opacity, 1.0, "at {t}");
    }
}

#[test]
fn extreme_values_do_not_overflow() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(-1e308));
    sc.play(n.anim().value(1e308).rate(linear));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(n, 0.5).unwrap().value(), 0.0);
    assert_eq!(tl.eval_item(n, 1.0).unwrap().value(), 1e308);
    let (a, b) = (DecimalNumber::new(-1e308), DecimalNumber::new(1e308));
    assert_eq!(a.interpolate(&b, 0.5).value(), 0.0);
}

#[test]
fn animating_to_the_same_value_is_still() {
    // 1.005 is just below a tie: one unit in the last place shows as 1.01.
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(1.005));
    sc.play(n.anim().value(1.005).rate(linear));
    let tl = sc.finish();
    for i in 0..=100 {
        let now = tl.eval_item(n, i as f32 / 100.0).unwrap();
        assert_eq!(now.value(), 1.005);
    }
}

// ---- Interpolate ----

#[test]
fn interpolates_value_transform_and_style() {
    let a = DecimalNumber::new(0.0).color(RED);
    let mut b = DecimalNumber::new(0.0).color(BLUE);
    b.set_value(20.0);
    b.root_mut().shift(UP * 2.0).scale_about(3.0, ORIGIN);
    assert_eq!(a.interpolate(&b, 0.0).root(), a.root());
    assert_eq!(a.interpolate(&b, 1.0).root(), b.root());

    let m = a.interpolate(&b, 0.5);
    assert_eq!(m.text(), "10.00");
    assert_eq!(fills(&m), [RED.lerp(BLUE, 0.5); 5]);
    let mut want = DecimalNumber::new(0.0);
    want.set_value(10.0);
    want.root_mut().scale_about(2.0, ORIGIN).shift(UP * 3.0);
    let d = distance(m.root(), want.root());
    assert!(d < 1e-4, "{d}");
}

#[test]
fn interpolating_the_same_digits_keeps_their_colors() {
    let mut a = DecimalNumber::new(1.0);
    a.root_mut().children[2]
        .root_mut()
        .root_mut()
        .fill(RED, 1.0);
    let mut b = a.clone();
    b.root_mut().shift(UP);
    let m = a.interpolate(&b, 0.5);
    assert_eq!(m.root().children[2].fill.paint.color(), RED);
    assert!((point_at(&m) - point_at(&a) - UP * 0.5).length() < 1e-5);
}

#[test]
fn simulated() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(0.0));
    let sim = sc.simulate(n, |n, _, dt| {
        n.set_value(n.value() + 10.0 * f64::from(dt));
        n.root_mut().rotate_about(PI * dt, ORIGIN);
    });
    sc.wait(1.0);
    sc.stop_simulation(sim);
    let tl = sc.finish();
    let end = tl.eval_item(n, 1.0).unwrap();
    assert!((end.value() - 10.0).abs() < 1e-4);
    // Half a turn: the first digit is now on the right.
    let xs = |i: usize| piece(&end, i).center().x;
    assert!(xs(0) > xs(3));
}

#[test]
fn marks_are_interpolated_when_the_digits_change() {
    let mut a = DecimalNumber::new(0.0);
    a.root_mut().marks = vec![ORIGIN];
    let mut b = a.clone();
    b.set_value(9.0);
    b.root_mut().shift(RIGHT * 2.0);
    let marks = a.interpolate(&b, 0.5).root().marks.clone();
    assert_eq!(marks.len(), 1);
    assert!((marks[0] - RIGHT).length() < 1e-5, "{marks:?}");
}
