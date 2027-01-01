//! Lines, arrows and dots with a body: `Line3D`, `Arrow3D` and `Dot3D`.

use fernim_core::item::{Kind, MeshTopology};
use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn topology(v: &VItem) -> &MeshTopology {
    let Kind::Mesh(topology) = &v.kind else {
        panic!("{:?} is not a mesh", v.kind);
    };
    topology
}

/// The volume inside a closed mesh, which is positive if its triangles look outwards.
fn volume(v: &VItem) -> f32 {
    let part = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| v.points[i as usize] - v.points[0]);
        a.dot(b.cross(c)) / 6.0
    };
    topology(v).triangles().iter().map(part).sum()
}

fn ends(v: &VItem) -> (Vec3, Vec3) {
    (v.points[0], *v.points.last().unwrap())
}

#[track_caller]
fn assert_ends(v: &VItem, start: Vec3, end: Vec3) {
    let (p, q) = ends(v);
    let far = (p - start).length().max((q - end).length());
    assert!(far < 1e-4, "from {p} to {q}, and not from {start} to {end}");
}

/// How far the points are from the line between the ends: all the distances that there are, from
/// the least one.
fn radii(v: &VItem) -> Vec<f32> {
    let (start, end) = ends(v);
    let along = (end - start).normalize();
    let far = |p: &Vec3| (*p - start).reject_from_normalized(along).length();
    let mut all: Vec<f32> = v.points.iter().map(far).collect();
    all.sort_by(f32::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    all
}

/// The largest one, which is that of the tip in an arrow.
fn widest(v: &VItem) -> f32 {
    *radii(v).last().unwrap()
}

#[track_caller]
fn assert_near(a: f32, b: f32) {
    assert!((a - b).abs() < 2e-3 * b.abs().max(0.05), "{a} is not {b}");
}

const P: Vec3 = Vec3::new(1.0, -2.0, 0.5);
const Q: Vec3 = Vec3::new(-1.0, 0.5, 2.5);

#[test]
fn they_are_closed_and_look_outwards() {
    let fine = |r: f32| PI * r * r;
    let length = P.distance(Q);
    let line = Line3D(P, Q).radius(0.2).resolution(200, 3).build();
    assert_ends(&line, P, Q);
    assert!((volume(&line) / (fine(0.2) * length) - 1.0).abs() < 1e-2);
    let arrow = Arrow3D(P, Q).radius(0.1).tip_size(0.6, 0.6);
    let arrow = arrow.resolution(200, 3).build();
    assert_ends(&arrow, P, Q);
    let expected = fine(0.1) * (length - 0.6) + fine(0.3) * 0.6 / 3.0;
    assert!((volume(&arrow) / expected - 1.0).abs() < 1e-2);
    let dot = Dot3D(P).radius(0.5).resolution(200, 100).build();
    assert!((volume(&dot) / (4.0 / 3.0 * PI * 0.125) - 1.0).abs() < 1e-2);
    assert!((dot.center() - P).length() < 1e-5);
}

#[test]
fn style() {
    for v in [
        Line3D(P, Q).build(),
        Arrow3D(P, Q).build(),
        Dot3D(P).build(),
    ] {
        assert_eq!(v.fill, Fill::new(WHITE, 1.0));
        assert!(!v.has_stroke());
    }
    let arrow = Arrow3D(P, Q).color(RED).fill_opacity(0.5).build();
    assert_eq!(arrow.fill, Fill::new(RED, 0.5));
    assert_eq!(Dot3D(P).fill(BLUE, 0.3).build().fill, Fill::new(BLUE, 0.3));
}

#[test]
fn a_point_in_space_is_three_numbers() {
    let line = Line3D((1.0, 2.0), (1.0, 2.0, 3.0));
    assert_eq!((line.start, line.end), (UR + UP, UR + UP + OUT * 3.0));
    let mut sc = scene();
    let dot = sc.add(Dot3D(ORIGIN));
    sc.play(dot.anim().move_to((1.0, 2.0, 3.0)));
    assert!((sc.get(dot).center() - line.end).length() < 1e-4);
}

/// It can be in any direction, also along the axes and with both ends in the same place.
#[test]
fn any_direction() {
    for to in [RIGHT, LEFT, UP, DOWN, OUT, IN, UR + OUT, Vec3::splat(-1e-3)] {
        let arrow = Arrow3D(ORIGIN, to).build();
        assert_ends(&arrow, ORIGIN, to);
        assert!(volume(&arrow) > 0.0, "{to}");
    }
    let point = Arrow3D(P, P).build();
    assert!(point.points.iter().all(|p| *p == P));
}

/// An arrow that is too short for its tip is the same, smaller.
#[test]
fn a_short_arrow_is_smaller_and_gets_its_size_back() {
    let long = Arrow3D(ORIGIN, RIGHT * 2.0).build();
    let mut short = Arrow3D(ORIGIN, RIGHT * 0.09).build();
    // its tip is two thirds of it: a fifth of its 0.3
    assert_near(widest(&long), 0.1);
    assert_near(widest(&short), 0.02);
    short.put_start_and_end_on(ORIGIN, RIGHT * 2.0);
    assert_near(widest(&short), 0.1);
    for (p, q) in short.points.iter().zip(&long.points) {
        assert!((*p - *q).length() < 1e-4);
    }
    // from a point, and back
    let mut point = Arrow3D(P, P).build();
    point.put_start_and_end_on(P, Q);
    assert_ends(&point, P, Q);
    assert_near(widest(&point), 0.1);
}

#[test]
fn it_is_as_thick_when_its_ends_move() {
    for v in [Line3D(P, Q).build(), Arrow3D(P, Q).build()] {
        let before = radii(&v);
        let mut now = v.clone();
        now.put_start_and_end_on(ORIGIN, Q * 3.0);
        assert_ends(&now, ORIGIN, Q * 3.0);
        assert_eq!(radii(&now).len(), before.len());
        assert_near(widest(&now), widest(&v));

        let mut sc = scene();
        let h = sc.add(v.clone());
        sc.play(h.anim().put_end_on(Q * 2.0).rate(linear));
        sc.play(h.anim().put_start_on((0.0, 0.0, -1.0)).rate(linear));
        let tl = sc.finish();
        for (t, start, end) in [
            (0.5, P, Q * 1.5),
            (1.0, P, Q * 2.0),
            (1.5, (P + IN) / 2.0, Q * 2.0),
            (2.0, IN, Q * 2.0),
        ] {
            let now = tl.eval_item(h, t).unwrap();
            assert_ends(&now, start, end);
            assert_near(widest(&now), widest(&v));
        }
    }
}

/// Points that go straight from one to the other would flatten it on the way.
#[test]
fn it_is_not_flattened_when_it_turns_into_another() {
    let half = |a: VItem, b: VItem| {
        let mut sc = scene();
        let a = sc.add(a);
        let b = sc.add_hidden(b);
        sc.play(Transform(a, b).rate(linear));
        let end = sc.get(a).clone();
        assert_eq!(end.points, sc.get(b).points);
        sc.finish().eval_item(a, 0.5).unwrap()
    };
    let v = half(
        Arrow3D(ORIGIN, RIGHT * 2.0).build(),
        Arrow3D(ORIGIN, OUT * 2.0).build(),
    );
    assert_ends(&v, ORIGIN, RIGHT + OUT);
    assert_near(widest(&v), 0.1);
    // a line gets a tip
    let line = Line3D(ORIGIN, RIGHT * 2.0).radius(0.05).build();
    let v = half(line, Arrow3D(ORIGIN, RIGHT * 2.0).radius(0.05).build());
    assert_near(widest(&v), 0.075);
    // and in a group
    let group = |to: Vec3| {
        let arrow = Arrow3D(ORIGIN, to * 2.0);
        VItem::group(vec![arrow.build(), Dot3D(to * 2.0).build()])
    };
    let v = half(group(UP), group(LEFT));
    assert_ends(&v.children[0], ORIGIN, UL);
    assert_near(widest(&v.children[0]), 0.1);
}

/// What goes through its own start is a point there.
#[test]
fn an_arrow_can_turn_into_its_opposite() {
    let a = Arrow3D(ORIGIN, RIGHT).build();
    let b = Arrow3D(ORIGIN, LEFT).build();
    let mut last = 1.0;
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        let v = a.interpolate(&b, t);
        assert!(v.points.iter().all(|p| p.is_finite()));
        assert_ends(&v, ORIGIN, RIGHT * (1.0 - 2.0 * t));
        let wide = v.length_over_dim(2);
        assert!((wide - last).abs() < 0.07 || i == 0, "{wide} after {last}");
        last = wide;
    }
}

#[test]
fn moving_it_moves_all_of_it() {
    let mut v = Arrow3D(P, Q).build();
    let root = v.root_mut();
    root.scale_about(2.0, ORIGIN)
        .rotate_axis(1.0, UR, ORIGIN)
        .shift(OUT);
    let (start, end) = ends(&v);
    assert_near(widest(&v), 0.2);
    // it still knows what it is
    v.put_start_and_end_on(start, end + UP);
    assert_ends(&v, start, end + UP);
    assert_near(widest(&v), 0.2);
}

/// One that is bent is a mesh like any other.
#[test]
fn a_bent_one_stays_bent() {
    let mut v = Line3D(LEFT, RIGHT).build();
    v.apply_fn(&|p| p + UP * p.x * p.x);
    let bent = v.clone();
    v.put_start_and_end_on(ORIGIN, OUT);
    assert_eq!(v, bent);
    let up = bent.clone().shift(UP * 2.0);
    let half = bent.interpolate(&up, 0.5);
    for (p, q) in half.points.iter().zip(&bent.points) {
        assert!((*p - *q - UP).length() < 1e-5);
    }
}

#[test]
fn it_is_drawn_from_its_start() {
    let mut sc = scene();
    let line = sc.add(Line3D(ORIGIN, RIGHT * 4.0));
    let arrow = sc.add(Arrow3D(ORIGIN, OUT * 4.0));
    sc.play((Create(line).rate(linear), Create(arrow).rate(linear)));
    let (whole_line, whole_arrow) = (sc.get(line).clone(), sc.get(arrow).clone());
    sc.play(Uncreate(arrow).rate(linear));
    let tl = sc.finish();
    assert_ends(&tl.eval_item(line, 0.25).unwrap(), ORIGIN, RIGHT);
    let half = tl.eval_item(arrow, 0.5).unwrap();
    assert_ends(&half, ORIGIN, OUT * 2.0);
    // with its tip on
    assert_near(widest(&half), 0.1);
    assert_eq!(whole_line, Line3D(ORIGIN, RIGHT * 4.0).build());
    assert_eq!(whole_arrow, Arrow3D(ORIGIN, OUT * 4.0).build());
    assert_ends(&tl.eval_item(arrow, 1.75).unwrap(), ORIGIN, OUT);
}

#[test]
fn it_goes_with_some_axes_and_keeps_its_thickness() {
    let mut sc = scene();
    let axes = sc.add(Axes3D());
    let arrow = sc.add(Arrow3D(ORIGIN, (1.0, 1.0, 2.0)).attach(axes));
    let group = VItem::group(vec![Line3D(ORIGIN, OUT).build()]);
    let group = sc.add(group.attach(axes));
    let dot = sc.add(Dot3D(ORIGIN).pin(axes.at(1.0, 1.0, 2.0)));
    sc.play(
        axes.anim()
            .z_range(-6.0..=6.0, 1.0)
            .x_range(-2.5..=2.5, 1.0),
    );
    let to = Vec3::new(2.0, 1.0, 1.0);
    assert_ends(sc.get(arrow), ORIGIN, to);
    assert_near(widest(sc.get(arrow)), 0.1);
    assert_ends(&sc.get(group).children[0], ORIGIN, OUT / 2.0);
    assert_near(widest(&sc.get(group).children[0]), 0.025);
    assert!((sc.get(dot).center() - to).length() < 1e-4);
    assert!((sc.get(dot).width() - 0.16).abs() < 1e-4);
    // to other coordinates while the range changes again
    sc.play((
        axes.anim().z_range(-3.0..=3.0, 1.0),
        arrow.anim().put_end_on(axes.at(-1.0, 0.0, 1.0)),
    ));
    assert_ends(sc.get(arrow), ORIGIN, Vec3::new(-2.0, 0.0, 1.0));
    assert_near(widest(sc.get(arrow)), 0.1);
}

#[test]
fn an_updater_can_move_its_ends() {
    let mut sc = scene();
    let t = sc.add(ValueTracker(0.0));
    let arrow = sc.add(Arrow3D(ORIGIN, RIGHT));
    sc.always(arrow, move |arrow, cx| {
        let a = cx.value(t);
        arrow.put_start_and_end_on(ORIGIN, Vec3::new(a.cos(), a.sin(), a));
    });
    sc.play(t.anim().value(PI).rate(linear));
    let tl = sc.finish();
    let half = tl.eval_item(arrow, 0.5).unwrap();
    assert_ends(&half, ORIGIN, Vec3::new(0.0, 1.0, PI / 2.0));
    assert_near(widest(&half), 0.1);
}

/// What a file or a slip of the hand may say.
#[test]
fn odd_sizes_do_not_panic() {
    for v in [
        Line3D(P, Q).radius(0.0).build(),
        Line3D(P, Q).resolution(0, 0).build(),
        Arrow3D(P, Q).tip_size(0.0, 0.0).build(),
        Arrow3D(P, Q * f32::NAN).build(),
        Dot3D(P).radius(0.0).resolution(0, 0).build(),
    ] {
        let mut sc = scene();
        let h = sc.add(v);
        sc.play(Create(h));
        sc.play(h.anim().put_end_on(ORIGIN));
        sc.play(Transform(h, Arrow3D(Q, P)));
        assert_ends(sc.get(h), Q, P);
    }
}
