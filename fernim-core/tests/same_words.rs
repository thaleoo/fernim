//! The same words do the same to an item that is described, in `.anim()` and in place.

use fernim_core::prelude::*;

/// A group that is not at the origin, with something in it that has no fill.
fn group() -> VItem {
    Group((
        Rectangle(2.0, 1.0).stroke(WHITE, 4.0).fill(BLUE, 0.5),
        Line(LEFT, RIGHT * 2.0),
        Circle(0.5).stroke(GREEN, 2.0),
    ))
    .arrange(RIGHT, 0.3)
    .shift(UP + RIGHT * 2.0)
}

/// The frame of a vertical video.
fn frame() -> FrameRect {
    let (width, height) = (600, 800);
    Scene::new(SceneConfig {
        width,
        height,
        ..Default::default()
    })
    .frame()
}

#[track_caller]
fn assert_same(what: &str, a: &VItem, b: &VItem) {
    let (a, b) = (a.family(), b.family());
    assert_eq!(a.len(), b.len(), "{what}");
    for (a, b) in a.into_iter().zip(b) {
        let far = a.points.iter().zip(&b.points);
        let far = far.map(|(p, q)| p.distance(*q)).fold(0.0, f32::max);
        assert!(
            a.points.len() == b.points.len() && far < 1e-4,
            "{what}: {far}"
        );
        assert_eq!((&a.stroke, &a.fill), (&b.stroke, &b.fill), "{what}");
        assert_eq!((&a.backdrop, a.z_index), (&b.backdrop, b.z_index), "{what}");
    }
}

macro_rules! check {
    ($($method:ident($($arg:expr),*);)+) => {$({
        let what = stringify!($method($($arg),*));
        let described = group().$method($($arg),*);
        assert!(described != group(), "{what} does nothing");
        let mut sc = Scene::new(SceneConfig::default());
        let [set, played, both] = [(); 3].map(|()| sc.add(group()));
        sc.set(set, |v| {
            v.$method($($arg),*);
        });
        sc.play(played.anim().$method($($arg),*));
        // on top of another change
        sc.play(both.anim().shift(ORIGIN).$method($($arg),*));
        assert_same(&format!("{what} in place"), sc.get(set), &described);
        assert_same(&format!("{what} in an animation"), sc.get(played), &described);
        assert_same(&format!("{what} after a shift"), sc.get(both), &described);
        // it starts from what there was
        let start = sc.finish().eval_item(played, 0.0).unwrap();
        if !what.starts_with("z_index") {
            assert_same(&format!("{what} at the start"), &start, &group());
        }
    })+};
}

#[test]
fn placing() {
    check! {
        shift(LEFT * 2.0);
        move_to((1.0, 2.0));
        scale(2.0);
        scale_about(0.5, (3.0, 0.0));
        stretch(2.0, 0);
        stretch(0.5, 1);
        fit_width(3.0);
        fit_height(3.0);
        rotate(0.7);
        rotate_about(0.7, (1.0, 0.0));
        rotate_axis(0.7, UP, ORIGIN);
        to_edge(DL, 0.5);
        to_edge_of(frame(), UP, 0.5);
    }
}

#[test]
fn style() {
    let gradient = || Paint::linear(LEFT, RIGHT, [(0.0, RED), (1.0, YELLOW)]);
    check! {
        color(RED);
        color(gradient());
        stroke(RED, 6.0);
        stroke_color(RED);
        stroke_width(8.0);
        fill(RED, 0.8);
        fill(gradient(), 0.8);
        fill_color(RED);
        fill_opacity(0.8);
        opacity(0.3);
        opacity(0.0);
        backdrop(BLACK, 6.0);
        z_index(3);
    }
}

#[test]
fn aligning() {
    let near = Rectangle(3.0, 2.0).shift(DOWN * 2.0 + LEFT);
    for direction in [LEFT, RIGHT, UP, DOWN, DL] {
        let described = group().align_to(&near, direction);
        let (want, got) = (near.clone().edge(direction), described.edge(direction));
        for i in 0..2 {
            if direction[i] == 0.0 {
                assert!(
                    (got[i] - group().center()[i]).abs() < 1e-5,
                    "it does not move there"
                );
            } else {
                assert!((got[i] - want[i]).abs() < 1e-5, "{direction}");
            }
        }
        let mut sc = Scene::new(SceneConfig::default());
        let there = sc.add(near.clone());
        let late = sc.add(group().align_to(there, direction));
        let [set, played] = [(); 2].map(|()| sc.add(group()));
        sc.set(set, |v| {
            v.align_to(&near.clone(), direction);
        });
        sc.play(played.anim().align_to(there, direction));
        for h in [late, set, played] {
            assert_same("align_to", sc.get(h), &described);
        }
    }
}

#[test]
fn what_is_aligned_with_the_edge_of_a_vertical_video() {
    let mut sc = Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..Default::default()
    });
    let title = Rectangle(2.0, 0.5).to_edge(UL, 0.5);
    let text = sc.add(Rectangle(1.0, 0.5).align_to(&title, LEFT));
    let side = sc.add(Rectangle(1.0, 0.5).align_to(&title, UP));
    assert!((sc.get(text).left().x + 1.75).abs() < 1e-5);
    // only its height is that of the title
    assert_eq!(sc.get(side).center().x, 0.0);
    assert!((sc.get(side).top().y - 3.5).abs() < 1e-5);
}

#[test]
fn halfway() {
    let mut sc = Scene::new(SceneConfig::default());
    let line = sc.add(Line(LEFT, RIGHT).shift(UP));
    let all = [(); 4].map(|()| sc.add(Circle(1.0).stroke(RED, 4.0)));
    sc.play(
        (
            line.anim().scale_about(3.0, ORIGIN),
            all[0].anim().fill_opacity(0.8),
            all[1].anim().backdrop(BLACK, 6.0),
            all[2].anim().stretch(3.0, 0),
            all[3].anim().z_index(2),
        )
            .rate(linear),
    );
    let tl = sc.finish();
    let half = |h| tl.eval_item(h, 0.5).unwrap();
    assert!((half(line).center() - UP * 2.0).length() < 1e-5);
    assert!((half(line).width() - 4.0).abs() < 1e-5);
    // a fill that was not there comes with the color that it ends with
    assert_eq!(
        (half(all[0]).fill.paint, half(all[0]).fill.opacity),
        (RED.into(), 0.4)
    );
    let backdrop = half(all[1]).backdrop.unwrap();
    assert_eq!((backdrop.width, backdrop.paint.color().3), (6.0, 0.5));
    assert!((half(all[2]).width() - 4.0).abs() < 1e-4);
    assert_eq!(tl.eval_item(all[3], 0.0).unwrap().z_index, 2);
}

#[test]
fn the_style_goes_before_or_after_the_place() {
    let before = Circle(1.0).fill(RED, 1.0).stroke_width(2.0).shift(UP);
    let after = Circle(1.0).shift(UP).fill(RED, 1.0).stroke_width(2.0);
    assert_same("order", &before, &after);
}

#[test]
fn every_item_takes_the_same_style() {
    macro_rules! styled {
        ($($make:expr;)+) => {$(
            let v = $make.stroke(RED, 3.0).fill(BLUE, 0.5);
            let v = v.opacity(0.4).z_index(2);
            let v = v.root();
            assert!(!v.family().is_empty());
            // a group has nothing of its own to be seen
            for v in v.family().into_iter().filter(|v| !v.points.is_empty()) {
                assert_eq!(v.stroke.width, 3.0, "{}", stringify!($make));
                assert_eq!(v.stroke.paint.color(), Color(RED.0, RED.1, RED.2, 0.4));
                assert_eq!((v.fill.paint.color(), v.fill.opacity), (BLUE, 0.4));
                assert_eq!(v.z_index, 2);
            }
            let v = $make.color(GREEN).fill_opacity(0.3).into_item();
            assert_eq!(v.root().fill.opacity, 0.3);
        )+};
    }
    styled! {
        Dot(UP);
        Vector(UP);
        Line(LEFT, RIGHT);
        DashedLine(LEFT, RIGHT);
        Sphere(1.0);
        Cube(1.0);
        Torus(1.0, 0.3);
        Cone(1.0, 1.0);
        Cylinder(1.0, 1.0);
        Dot3D(UP);
        GlowDot(UP);
        Line3D(LEFT, RIGHT);
        Group((Dot(UP), Circle(1.0)));
    }
}

#[test]
fn dots_and_arrows_take_gradients() {
    let paint = Paint::linear(LEFT, RIGHT, [(0.0, RED), (1.0, YELLOW)]);
    let dots = [Dot(ORIGIN).color(paint.clone()).build()];
    assert!(dots.iter().all(|dot| dot.fill.paint == paint));
    for arrow in [
        Arrow(LEFT, RIGHT).color(paint.clone()).build(),
        Vector(UP).color(paint.clone()).build(),
    ] {
        assert_eq!(
            (
                &arrow.children[0].stroke.paint,
                &arrow.children[1].fill.paint
            ),
            (&paint, &paint)
        );
    }
}

#[test]
fn the_rectangles_of_a_sum() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = sc.add(Axes());
    let sum = axes
        .riemann(|x| x + 5.0, 0.0..=2.0, 4)
        .color(RED)
        .fill_opacity(0.8);
    let sum = sc.add(sum);
    for v in &sc.get(sum).root().children {
        assert_eq!((v.fill.paint.color(), v.fill.opacity), (RED, 0.8));
    }
}

#[test]
fn axes_take_a_color_and_an_opacity() {
    let axes = Axes().color(RED).opacity(0.5);
    let line = NumberLine().color(RED).opacity(0.5);
    for v in [axes.root(), line.root()] {
        for v in v.family() {
            assert_eq!(v.stroke.paint.color(), Color(RED.0, RED.1, RED.2, 0.5));
        }
    }
    // they are still axes
    assert!((axes.shift(UP).c2p(0.0, 0.0) - UP).length() < 1e-5);
}
