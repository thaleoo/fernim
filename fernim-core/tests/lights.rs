//! Lights as items: where they are, how they change and what they turn into.

use fernim_core::item::{Kind, Lamp, LampShape};
use fernim_core::prelude::*;

const AT: Vec3 = Vec3::new(1.0, 2.0, 3.0);

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn lamp(v: &VItem) -> Lamp {
    let Kind::Light(lamp) = v.kind else {
        panic!("{:?} is not a light", v.kind)
    };
    lamp
}

#[test]
fn each_one_has_what_it_is_given() {
    let v = PointLight(AT).build();
    let is = lamp(&v);
    assert_eq!((is.shape, is.intensity), (LampShape::Point, 1.0));
    assert_eq!((is.reach, is.shadow), (f32::INFINITY, None));
    assert_eq!((&v.points[..], v.children.len()), (&[AT][..], 0));
    assert_eq!(v.fill, Fill::new(WHITE, 1.0));

    let v = PointLight(AT).color(RED).intensity(2.0).reach(4.0);
    let v = v.soft_shadows(0.3).bulb(7.0).build();
    let is = lamp(&v);
    assert_eq!((is.intensity, is.reach, is.shadow), (2.0, 4.0, Some(0.3)));
    assert_eq!(v.fill.paint, RED.into());
    assert_eq!(v.children[0].kind, Kind::Dots { radius: 7.0 });
    assert_eq!(v.children[0].points, [AT]);

    let v = SpotLight(AT, ORIGIN).angle(0.4).edge(0.5).build();
    assert_eq!(v.points, [AT, ORIGIN]);
    let LampShape::Spot { angle, edge, .. } = lamp(&v).shape else {
        panic!()
    };
    assert_eq!((angle, edge), (0.4, 0.5));
    let sun = DirectionalLight(OUT).shadows().build();
    assert!(lamp(&sun).shadow.is_some());
    assert_eq!(lamp(&AmbientLight(0.2).build()).intensity, 0.2);
}

#[test]
fn only_where_it_is_counts_for_the_box() {
    let place = Some((AT, AT));
    assert_eq!(PointLight(AT).bulb(9.0).build().bounding_box(), place);
    assert_eq!(SpotLight(AT, LEFT * 9.0).build().bounding_box(), place);
    assert_eq!(DirectionalLight(AT).build().bounding_box(), None);
    assert_eq!(AmbientLight(1.0).build().bounding_box(), None);
    let group = vgroup![Square(2.0), DirectionalLight(OUT * 50.0)];
    assert_eq!(group.center(), ORIGIN);
}

#[test]
fn it_moves_and_turns() {
    let mut sc = scene();
    let bulb = sc.add(PointLight(ORIGIN).bulb(5.0));
    let spot = sc.add(SpotLight(ORIGIN, OUT));
    let sun = sc.add(DirectionalLight(OUT));
    sc.play((
        bulb.anim().move_to(AT),
        spot.anim().move_to(AT),
        sun.anim().shift(RIGHT * 5.0),
    ));
    assert_eq!(sc.get(bulb).points, [AT]);
    assert_eq!(sc.get(bulb).children[0].points, [AT]);
    // it goes in the same direction
    assert_eq!(sc.get(spot).points, [AT, AT + OUT]);
    let points = &sc.get(sun).points;
    assert_eq!(points[1] - points[0], OUT);

    sc.play((
        spot.anim().aim_at((4.0, 0.0)),
        sun.anim().rotate_axis(PI / 2.0, UP, ORIGIN),
    ));
    assert_eq!(sc.get(spot).points, [AT, RIGHT * 4.0]);
    let points = &sc.get(sun).points;
    assert!((points[1] - points[0] - RIGHT).length() < 1e-5);
    // the others have nothing to point with
    sc.play(bulb.anim().aim_at(ORIGIN));
    assert_eq!(sc.get(bulb).points, [AT]);
}

#[test]
fn what_it_is_like_changes_little_by_little() {
    let mut sc = scene();
    let light = sc.add(PointLight(AT).shadows());
    let ball = sc.add(Sphere(1.0).shine(1.0));
    sc.play((
        light.anim().intensity(3.0).reach(2.0).rate(linear),
        ball.anim().shine(0.0).rate(linear),
    ));
    let tl = sc.finish();
    let frame = tl.frame_at(0.5).unwrap();
    let is = lamp(&frame.items[0]);
    // from the infinite, half way is twice as far
    assert!((is.intensity - 2.0).abs() < 1e-5 && (is.reach - 4.0).abs() < 1e-4);
    assert!((frame.items[1].fill.shine - 0.5).abs() < 1e-5);
    let is = lamp(&tl.frame_at(1.0).unwrap().items[0]);
    assert_eq!((is.intensity, is.reach), (3.0, 2.0));
    assert!(is.shadow.is_some());
}

#[test]
fn it_fades() {
    let mut sc = scene();
    let light = sc.add_hidden(SpotLight(AT, ORIGIN).bulb(3.0));
    sc.play(FadeIn(light).rate(linear));
    sc.play(Create(light).rate(linear));
    let tl = sc.finish();
    for t in [0.25, 1.25] {
        let items = tl.frame_at(t).unwrap().items;
        assert!((items[0].fill.opacity - 0.25).abs() < 1e-5, "{t}");
    }
}

#[test]
fn one_turns_into_another() {
    let mut sc = scene();
    let a = sc.add(PointLight(LEFT).color(RED).intensity(1.0));
    sc.play(Transform(a, PointLight(RIGHT).color(BLUE).intensity(3.0)).rate(linear));
    let tl = sc.finish();
    let items = tl.frame_at(0.5).unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(lamp(&items[0]).intensity, 2.0);
    assert!(items[0].points[0].length() < 1e-5);

    // of another class, one goes and the other comes
    let mut sc = scene();
    let a = sc.add(PointLight(LEFT));
    sc.play(Transform(a, DirectionalLight(OUT)).rate(linear));
    let tl = sc.finish();
    let items = tl.frame_at(0.25).unwrap().items;
    let lights = items.iter().filter(|v| matches!(v.kind, Kind::Light(_)));
    let mut shown: Vec<f32> = lights.map(|v| v.fill.opacity).collect();
    shown.retain(|o| *o > 0.0);
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert!((shown.iter().sum::<f32>() - 1.0).abs() < 1e-5, "{shown:?}");
    let last = tl.frame_at(1.0).unwrap().items;
    let is_sun = |v: &VItem| matches!(v.kind, Kind::Light(l) if l.shape == LampShape::Directional);
    assert!(last.iter().any(is_sun));
}

#[test]
fn a_fill_keeps_the_shine() {
    let shiny = Sphere(1.0).shine(0.7).fill(RED, 0.5).build();
    assert_eq!(shiny.fill.shine, 0.7);
    assert_eq!((shiny.fill.paint, shiny.fill.opacity), (RED.into(), 0.5));
    let line = Line3D(LEFT, RIGHT).shine(0.7).fill(RED, 1.0).build();
    assert_eq!(line.fill.shine, 0.7);
    let cube = Cube(1.0).shine(0.7).fill(RED, 1.0).build();
    assert_eq!(cube.fill.shine, 0.7);
    let mut group = vgroup![Sphere(1.0), Cube(1.0)];
    group.shine(0.2);
    assert!(group.children.iter().all(|v| v.fill.shine == 0.2));
}
