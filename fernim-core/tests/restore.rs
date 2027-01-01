//! `Scene::save` and `Restore`.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use std::f32::consts::TAU;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[test]
fn it_goes_back_to_what_was_saved() {
    let mut sc = scene();
    let square = sc.add(Square(1.0).color(BLUE).shift(LEFT));
    sc.save(square);
    let before = sc.get(square).clone();
    sc.play(square.anim().shift(RIGHT * 4.0).scale(2.0).color(RED));
    let far = sc.get(square).center();
    sc.play(Restore(square).duration(2.0));
    assert_eq!(sc.time(), 3.0);
    assert_eq!(sc.get(square), &before);
    let half = sc.finish().eval_item(square, 2.0).unwrap().center();
    assert!((half - (far + LEFT) / 2.0).length() < 1e-3);
}

#[test]
fn also_after_turning_into_something_else() {
    let mut sc = scene();
    let square = sc.add(Square(1.0));
    sc.save(square);
    let before = sc.get(square).clone();
    sc.play(Transform(square, vgroup![Circle(2.0), Triangle(1.0)]));
    sc.play(Restore(square));
    assert_eq!(sc.get(square), &before);
    // it is something in between on the way
    let half = sc.finish().eval_item(square, 1.5).unwrap();
    assert!(half.width() > 1.1 && half.width() < 3.9);
}

/// The largest step of the points of `h` between frames, from `t` on.
fn largest_step<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> f32 {
    fn all(v: &VItem, out: &mut Vec<Vec3>) {
        out.extend(v.points.first());
        v.children.iter().for_each(|v| all(v, out));
    }
    let points = |i: i32| {
        let mut out = Vec::new();
        let now = tl.eval_item(h, t + i as f32 / 60.0).unwrap();
        all(now.root(), &mut out);
        out
    };
    let far = |a: Vec<Vec3>, b: Vec<Vec3>| {
        // the same parts are there all the time but at the ends
        let far = a.iter().zip(&b).map(|(a, b)| a.distance(*b));
        far.fold(0.0, f32::max)
    };
    (2..58)
        .map(|i| far(points(i), points(i + 1)))
        .fold(0.0, f32::max)
}

#[test]
fn what_is_not_only_a_drawing_goes_back_little_by_little() {
    let mut sc = scene();
    let axes = sc.add(Axes().size(4.0, 3.0));
    let curve = sc.add(axes.plot(f32::sin));
    sc.save(axes);
    sc.save(curve);
    let before = (sc.get(axes).root().clone(), sc.get(curve).root().clone());
    sc.play((
        Transform(axes, Circle(1.0).shift(LEFT * 3.0)),
        Transform(curve, vgroup![Square(1.0), Circle(2.0)]),
    ));
    sc.play((Restore(axes), Restore(curve)));
    assert_eq!(sc.get(axes).root(), &before.0);
    let now = sc.get(curve).root();
    let far = before.1.points.iter().zip(&now.points);
    assert!(far.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max) < 1e-3);
    let tl = sc.finish();
    let steps = [largest_step(&tl, axes, 1.0), largest_step(&tl, curve, 1.0)];
    assert!(steps.iter().all(|s| *s > 0.01 && *s < 0.4), "{steps:?}");
}

#[test]
fn the_last_one_that_was_saved_and_as_many_times_as_wanted() {
    let mut sc = scene();
    let dot = sc.add(Dot(ORIGIN));
    sc.save(dot);
    sc.set(dot, |dot| {
        dot.shift(RIGHT);
    });
    sc.save(dot);
    for _ in 0..2 {
        sc.play(dot.anim().shift(UP * 3.0));
        sc.play(Restore(dot));
        assert!((sc.get(dot).center() - RIGHT).length() < 1e-5);
    }
}

#[test]
fn several_at_once() {
    let mut sc = scene();
    let dots = [LEFT, RIGHT].map(|p| sc.add(Dot(p)));
    dots.iter().for_each(|&dot| sc.save(dot));
    sc.play(dots.map(|dot| dot.anim().shift(UP)));
    sc.play(Restore(dots).duration(0.5));
    assert_eq!(sc.get(dots[1]).center(), RIGHT);
    assert_eq!(sc.time(), 1.5);
}

#[test]
fn a_part() {
    let mut sc = scene();
    let group = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    let circle = sc.resolve(group.part(&[1]));
    sc.save(circle);
    sc.play(group.anim().color(RED));
    sc.play(Restore(circle));
    let now = sc.get(group);
    assert_eq!(now.children[0].stroke.paint, RED.into());
    assert_ne!(now.children[1].stroke.paint, RED.into());
}

#[test]
fn axes_take_their_graphs_along() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0));
    let curve = sc.add(axes.plot(|x| x * x).domain(-2.0..=2.0));
    sc.save(axes);
    let corner = sc.get(axes).c2p(-3.0, 0.0);
    let before = sc.get(curve).root().clone();
    sc.play(axes.anim().x_range(-6.0..=6.0, 1.0).shift(UP));
    sc.play(Restore(axes));
    assert_eq!(sc.get(axes).c2p(-3.0, 0.0), corner);
    let now = sc.get(curve).root();
    let far = before.points.iter().zip(&now.points);
    assert!(far.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max) < 1e-3);
}

#[test]
fn the_camera_and_the_numbers() {
    let mut sc = scene();
    let cam = sc.camera();
    let x = sc.add(ValueTracker(2.0));
    sc.set(cam, |cam| (cam.phi, cam.height) = (0.5, 5.0));
    let before = *sc.get(cam);
    sc.save(cam);
    sc.save(x);
    sc.play((
        cam.anim().zoom(3.0).move_to(RIGHT * 2.0).orbit(1.0, 1.0),
        x.anim().value(7.0),
    ));
    sc.play((Restore(cam), Restore(x).rate(linear)));
    assert_eq!(sc.get(cam), &before);
    assert_eq!(sc.value(x), 2.0);
    assert_eq!(sc.finish().eval_item(x, 1.5).unwrap().value(), 4.5);
}

#[test]
fn a_camera_that_turns_stops_there() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |cam| (cam.theta, cam.phi) = (0.4, 0.8));
    sc.save(cam);
    sc.play(cam.spin(0.2));
    sc.wait(7.0);
    sc.play(Restore(cam).duration(1.5));
    sc.wait(1.0);
    let now = sc.get(cam);
    let turns = (now.theta - 0.4) / TAU;
    assert!((turns - turns.round()).abs() < 1e-5 && (now.phi - 0.8).abs() < 1e-5);
}

#[test]
fn a_camera_that_followed_something_follows_it_again() {
    let mut sc = scene();
    let cam = sc.camera();
    let dot = sc.add(Dot(ORIGIN));
    sc.play(cam.anim().zoom(2.0).follow(dot));
    sc.save(cam);
    sc.play(cam.anim().reset());
    sc.play((dot.anim().shift(RIGHT * 2.0), Restore(cam)));
    sc.play(dot.anim().shift(UP));
    assert!((sc.get(cam).focus - (RIGHT * 2.0 + UP)).length() < 1e-4);
    assert_eq!(sc.get(cam).height, 4.0);
}

#[test]
#[should_panic(expected = "sc.save(..)")]
fn nothing_saved() {
    let mut sc = scene();
    let dot = sc.add(Dot(ORIGIN));
    sc.play(Restore(dot));
}
