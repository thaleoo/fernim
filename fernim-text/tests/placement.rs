//! Texts and numbers fixed on the screen or facing the camera.

use fernim_core::item::RenderList;
use fernim_core::prelude::*;
use fernim_core::timeline::Frame;
use fernim_text::{DecimalAnimExt, DecimalNumber, Tex, Text, TransformMatchingStrings};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn aim(cam: &mut Camera) {
    cam.focus = Vec3::new(0.5, -0.3, 0.2);
    (cam.theta, cam.phi, cam.roll) = (0.6, 0.9, 0.2);
    (cam.height, cam.fov) = (6.0, 40.0 * DEGREES);
}

fn seen(v: &VItem, p: Vec3, cam: &Camera) -> Vec2 {
    let at = |p| cam.project(p).expect("it is seen").truncate();
    match v.placement {
        Some(Placement::Screen) => p.truncate(),
        Some(Placement::Facing) => {
            let c = v.pivot.expect("it has a pivot");
            at(c) + (p - c).truncate()
        }
        _ => at(p),
    }
}

/// The box in the frame of each item that is seen.
fn boxes(frame: &Frame) -> Vec<(Vec2, Vec2)> {
    let drawn = frame
        .items
        .iter()
        .filter(|v| v.has_fill() || v.has_stroke());
    let points = drawn.map(|v| {
        let curves = v.points.len() / 4;
        let on_curve = |i: usize| {
            let c = &v.points[4 * (i / 16)..][..4];
            let t = (i % 16) as f32 / 15.0;
            let [ab, bc, cd] = [0, 1, 2].map(|k| c[k].lerp(c[k + 1], t));
            ab.lerp(bc, t).lerp(bc.lerp(cd, t), t)
        };
        let points = (0..16 * curves).map(|i| seen(v, on_curve(i), &frame.camera));
        points.collect::<Vec<_>>()
    });
    let bounds = points.filter(|p| !p.is_empty()).map(|p| {
        let first = (p[0], p[0]);
        let grow = |(lo, hi): (Vec2, Vec2), p: &Vec2| (lo.min(*p), hi.max(*p));
        p.iter().fold(first, grow)
    });
    bounds.collect()
}

/// All that `a` has is in `b`, which may have it in another order and more things
/// that are almost transparent.
#[track_caller]
fn assert_same(a: &Frame, b: &Frame, case: &str) {
    let (a, b) = (boxes(a), boxes(b));
    assert!(!a.is_empty() && a.len() <= b.len(), "{case}");
    for (lo, hi) in &a {
        let off = b.iter().map(|b| lo.distance(b.0).max(hi.distance(b.1)));
        let off = off.fold(f32::MAX, f32::min) * 1080.0 / 8.0;
        assert!(off < 1.0, "{case}: {off} px");
    }
}

fn placed<T: Visual>(item: T, placement: Placement) -> T {
    match placement {
        Placement::Screen => item.fixed(),
        Placement::Facing => item.facing(),
        _ => item,
    }
}

const ALL: [Placement; 3] = [Placement::World, Placement::Screen, Placement::Facing];

#[test]
fn matching_strings_between_placements_does_not_jump() {
    for from in ALL {
        for to in ALL {
            for map in [false, true] {
                let mut sc = scene();
                let cam = sc.camera();
                sc.set(cam, aim);
                let mut a = Tex::new("a^2 + b^2 = c^2").font_size(80.0);
                a.root_mut().shift(UL);
                a.root_mut().rotate_axis(0.3, UP, ORIGIN);
                let mut b = Tex::new("a^2 = c^2 - x y").font_size(60.0);
                b.root_mut().shift(DOWN);
                let a = sc.add(placed(a, from));
                let b = sc.add_hidden(placed(b, to));
                sc.wait(1.0);
                let morph = TransformMatchingStrings::new(a, b);
                sc.play(if map {
                    morph.map([("b^2", "x")])
                } else {
                    morph
                });
                sc.wait(1.0);
                let tl = sc.finish();
                let frame = |t: f32| tl.frame_at(t).unwrap();
                let case = format!("{from:?} to {to:?}, {map}");
                assert_same(&frame(0.5), &frame(1.0), &case);
                assert_same(&frame(0.5), &frame(1.0 + 1.0 / 60.0), &case);
                assert_same(&frame(2.0), &frame(1.9999), &case);
            }
        }
    }
}

#[test]
fn options_keep_the_placement() {
    let text = Text::new("some words").facing().font_size(90.0).color(RED);
    assert_eq!(text.root().placement, Some(Placement::Facing));
    let off = text.root().pivot.unwrap() - text.root().center();
    assert!(off.length() < 1e-5);
    let text = Text::new("a b")
        .fixed()
        .t2c([("a", RED)])
        .backdrop(BLACK, 4.0);
    assert_eq!(text.root().placement, Some(Placement::Screen));
    let again = text.clone().wrap(3.0).try_build().unwrap();
    assert_eq!(again.root().placement, Some(Placement::Screen));
    assert_eq!(VItem::from(text).placement, Some(Placement::Screen));
    // the last one is the one that counts
    let mut formula = Tex::new("x").facing();
    formula.root_mut().place(None);
    assert_eq!(formula.font_size(20.0).root().placement, None);

    let number = DecimalNumber::new(3.0).facing().decimals(4).unit("%");
    let off = number.root().pivot.unwrap() - number.root().center();
    assert!(off.length() < 1e-5);
    let number = DecimalNumber::new(3.0).fixed().font_size(20.0);
    assert_eq!(number.root().placement, Some(Placement::Screen));
}

#[test]
fn a_number_faces_the_camera_while_it_counts() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(0.0).facing());
    let start = sc.get(n).root().pivot.unwrap();
    sc.play(n.anim().value(1234.0).rate(linear));
    let raise = n.anim().value(-7.0).shift(UP * 2.0);
    sc.play(raise.rate(linear));
    let tl = sc.finish();
    for i in 0..=20 {
        let t = i as f32 / 10.0;
        let root = tl.eval_item(n, t).unwrap().root().clone();
        assert_eq!(root.placement, Some(Placement::Facing), "{t}");
        let want = start + UP * 2.0 * (t - 1.0).max(0.0);
        assert!((root.pivot.unwrap() - want).length() < 1e-4, "{t}");
    }
    // between two numbers, as with any other item
    let (a, mut b) = (DecimalNumber::new(0.0).facing(), DecimalNumber::new(9.0));
    b.root_mut().shift(RIGHT);
    assert_eq!(a.interpolate(&b, 0.5).root().placement, None);
    assert_eq!(
        b.interpolate(&a, 0.5).root().placement,
        Some(Placement::Facing)
    );
}

/// With the camera still, each letter is all the time where it will be.
#[test]
fn a_facing_label_does_not_move_while_it_is_written() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, aim);
    let mut label = Text::new("a label");
    label.root_mut().shift(Vec3::new(1.0, 0.5, 0.7));
    let label = sc.add(label.facing());
    sc.play(Write::new(label));
    let tl = sc.finish();
    let end = boxes(&tl.frame_at(tl.duration()).unwrap());
    for i in 1..30 {
        let t = tl.duration() * i as f32 / 30.0;
        let frame = tl.frame_at(t).unwrap();
        for (lo, hi) in boxes(&frame) {
            // half drawn, it is inside of what it will be
            let inside = |b: &(Vec2, Vec2)| {
                let small = Vec2::splat(1e-3);
                lo.cmpge(b.0 - small).all() && hi.cmple(b.1 + small).all()
            };
            assert!(end.iter().any(inside), "{t}");
        }
    }
}

/// Also if what it is linked to has moved before in the same `play`.
#[test]
fn matching_strings_of_a_linked_text_does_not_jump() {
    for from in ALL {
        for to in ALL {
            for pin in [true, false] {
                let mut sc = scene();
                let cam = sc.camera();
                sc.set(cam, aim);
                let axes = sc.add_hidden(Axes::new());
                let mut a = Tex::new("a^2 + b^2 = c^2").font_size(80.0);
                a.root_mut().rotate_axis(0.3, UP, ORIGIN);
                let a = placed(a, from);
                let a = if pin {
                    sc.add(a.pin(axes.at(1.0, 1.0)))
                } else {
                    sc.add(a.attach(axes))
                };
                let b = placed(Tex::new("a^2 = c^2 - x y").font_size(60.0), to);
                let b = sc.add_hidden(b);
                let steps = axes.anim().shift(RIGHT * 2.0).scale(0.8);
                sc.play(Succession::new(vec![
                    steps.boxed(),
                    TransformMatchingStrings::new(a, b).boxed(),
                ]));
                let tl = sc.finish();
                // without the axes
                let frame = |t: f32| {
                    let mut frame = tl.frame_at(t).unwrap();
                    let mut of_axes = RenderList::default();
                    tl.eval_item(axes, t).unwrap().render(&mut of_axes);
                    frame.items.drain(..of_axes.items().len());
                    frame
                };
                let case = format!("{from:?} to {to:?}, {pin}");
                assert_same(&frame(0.9999), &frame(1.0), &case);
                assert_same(&frame(2.0), &frame(1.9999), &case);
            }
        }
    }
}
