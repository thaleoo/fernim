//! Dots that shine.

use fernim_core::item::{Kind, align_vitems};
use fernim_core::prelude::*;

fn near(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-4
}

#[test]
fn it_is_as_large_as_its_light() {
    let v = GlowDot((1.0, 2.0, 3.0)).radius(0.5).color(RED).build();
    assert_eq!(v.kind, Kind::Glow { factor: 2.0 });
    assert_eq!(v.fill, Fill::new(RED, 1.0));
    assert!(v.has_fill() && !v.has_stroke() && !v.is_group());
    assert!(near(v.center(), Vec3::new(1.0, 2.0, 3.0)));
    assert_eq!(v.points[0], Vec3::new(1.0, 2.0, 3.0));
    for dim in 0..3 {
        assert!((v.length_over_dim(dim) - 1.0).abs() < 1e-5);
    }
    let v = GlowDot(UP).fill(BLUE, 0.5).glow_factor(3.0).build();
    assert_eq!(v.kind, Kind::Glow { factor: 3.0 });
    assert_eq!(v.fill, Fill::new(BLUE, 0.5));
    assert_eq!(GlowDot(UP).fill_opacity(0.2).build().fill.opacity, 0.2);
    // all of it has a color, and not one for each of its points
    let mut first_is_clear = v.clone();
    first_is_clear.fill.paint = Paint::per_point([TRANSPARENT, RED]);
    assert!(!first_is_clear.has_fill());
}

#[test]
fn it_moves_and_grows_as_the_rest() {
    let mut sc = Scene::new(SceneConfig::default());
    let light = GlowDot(LEFT).radius(0.5).on(&mut sc);
    let label = Square(0.2).next_to(light, UP, 0.1).on(&mut sc);
    assert!(near(sc.get(label).bottom(), LEFT + UP * 0.6));
    sc.play(light.anim().shift(RIGHT * 3.0).scale(2.0).color(TEAL));
    let now = sc.get(light);
    assert!(near(now.center(), RIGHT * 2.0));
    assert!((now.width() - 2.0).abs() < 1e-4);
    assert_eq!(now.fill.paint.color(), TEAL);
    sc.play(light.anim().rotate(1.0).move_to(UP));
    assert!(near(sc.get(light).points[0], UP));
}

#[test]
fn one_turns_into_another() {
    let a = GlowDot(ORIGIN).radius(1.0).glow_factor(1.0).color(RED);
    let b = GlowDot(RIGHT).radius(3.0).glow_factor(5.0).color(BLUE);
    let (a, b) = (a.build(), b.build());
    let (from, to) = align_vitems(&a, &b);
    let half = from.interpolate(&to, 0.5);
    assert_eq!(half.kind, Kind::Glow { factor: 3.0 });
    assert!(near(half.center(), RIGHT / 2.0) && (half.width() - 4.0).abs() < 1e-5);
    assert_eq!(half.fill.paint, Paint::Solid(RED.lerp(BLUE, 0.5)));
    assert_eq!(a.interpolate(&b, 0.0), a);
    assert_eq!(a.interpolate(&b, 1.0), b);

    // with a figure, one goes out and the other in
    let (from, to) = align_vitems(&a, &Square(1.0).build());
    assert_eq!(from.interpolate(&to, 0.5).children.len(), 2);
}

#[test]
fn it_is_created_as_an_image_is() {
    let v = GlowDot(ORIGIN).fill(RED, 0.8).build();
    for way in 0..3 {
        let mut sc = Scene::new(SceneConfig::default());
        let h = sc.add_hidden(v.clone());
        match way {
            0 => sc.play(Create(h).rate(linear)),
            1 => sc.play(Write(h).rate(linear)),
            _ => sc.play(FadeIn(h).rate(linear)),
        }
        let tl = sc.finish();
        let end = tl.duration();
        let half = tl.eval_item(h, end / 2.0).unwrap();
        assert_eq!(half.points, v.points, "{way}");
        assert!((half.fill.opacity - 0.4).abs() < 1e-4, "{way}");
        assert_eq!(tl.eval_item(h, end).unwrap(), v, "{way}");
    }
}

#[test]
fn it_is_pinned_to_some_axes() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes().on(&mut sc);
    let light = GlowDot(axes.at(1.0, 2.0)).radius(0.4).color(RED);
    let light = light.glow_factor(3.0).fill_opacity(0.5).on(&mut sc);
    let v = sc.get(light).clone();
    assert_eq!(
        (&v.fill, v.kind),
        (&Fill::new(RED, 0.5), Kind::Glow { factor: 3.0 })
    );
    sc.play(axes.anim().scale(0.5).shift(UP));
    assert!(near(sc.get(light).center(), sc.get(axes).c2p(1.0, 2.0)));
    // it is as large as before
    assert!((sc.get(light).width() - 0.8).abs() < 1e-4);
}

#[test]
fn a_flow_takes_it_and_not_its_size() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes().on(&mut sc);
    let place = sc.get(axes).c2p(1.0, 0.5);
    let light = GlowDot(place).radius(0.4).on(&mut sc);
    let dot = Dot(place).radius(1e-3).on(&mut sc);
    // it goes away faster the farther it is
    let field = |x: f32, y: f32| (x, -y);
    let flows = (axes.phase_flow(light, field), axes.phase_flow(dot, field));
    sc.play(flows);
    let now = sc.get(light);
    assert!(now.center().distance(place) > 0.5);
    assert!(now.center().distance(sc.get(dot).center()) < 1e-3);
    assert!((now.width() - 0.8).abs() < 1e-4 && (now.height() - 0.8).abs() < 1e-4);
}
