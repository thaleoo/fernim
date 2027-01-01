//! `Network`, `Angle` and `RightAngle`.

use fernim_core::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

const EDGES: usize = 0;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn near(p: Vec3, q: Vec3) -> bool {
    p.distance(q) < 1e-3
}

fn message(f: impl FnOnce()) -> String {
    let e = catch_unwind(AssertUnwindSafe(f)).expect_err("it has to panic");
    match e.downcast::<String>() {
        Ok(s) => *s,
        Err(e) => e.downcast::<&str>().unwrap().to_string(),
    }
}

/// The ends of the line of the edge `i`.
fn ends(net: &VItem, i: usize) -> (Vec3, Vec3) {
    let points = &net.children[EDGES].children[i].points;
    (points[0], points[points.len() - 1])
}

fn finite(v: &VItem) -> bool {
    v.points.iter().all(|p| p.is_finite()) && v.children.iter().all(finite)
}

const DOT: f32 = 0.12;

#[test]
fn a_circle_starts_at_the_top_and_goes_clockwise() {
    let net = Network(4, [(0, 1)]).size(6.0, 4.0).into_item();
    let places = [UP * 2.0, RIGHT * 3.0, DOWN * 2.0, LEFT * 3.0];
    for (i, p) in places.into_iter().enumerate() {
        assert!(near(net.place(i).unwrap(), p), "{i}: {:?}", net.place(i));
    }
    assert_eq!(net.place(4), None);
    assert!(near(Network(1, []).into_item().place(0).unwrap(), ORIGIN));
}

#[test]
fn an_edge_goes_from_the_border_of_one_to_that_of_the_other() {
    let net = Network(2, [(0, 1)]).layout(Layout::at([LEFT, RIGHT * 3.0]));
    let (a, b) = ends(net.clone().into_item().root(), 0);
    assert!(near(a, LEFT + RIGHT * DOT) && near(b, RIGHT * (3.0 - DOT)));
    // with a tip, the line ends where it starts
    let net = net.directed().into_item();
    let edge = &net.root().children[EDGES].children[0];
    assert!((edge.children[0].right().x - (3.0 - DOT)).abs() < 1e-4);
    assert!((edge.points.last().unwrap().x - edge.children[0].left().x).abs() < 1e-4);
}

#[test]
fn a_tree_hangs_from_its_root() {
    let edges = [(3, 0), (3, 1), (1, 2), (1, 4)];
    let net = Network(5, edges).layout(Layout::Tree(3)).into_item();
    let y = |i: usize| net.place(i).unwrap().y;
    let x = |i: usize| net.place(i).unwrap().x;
    assert!((y(3) - 2.5).abs() < 1e-4 && (y(2) + 2.5).abs() < 1e-4);
    assert!(y(0) == y(1) && y(2) == y(4));
    assert!((x(1) - (x(2) + x(4)) / 2.0).abs() < 1e-4);
    assert!(x(0) < x(2) && x(2) < x(4));
    // one under the other, and what is not joined has a place of its own
    let line = Network(3, [(0, 1)]).layout(Layout::Tree(0)).into_item();
    let places = [0, 1, 2].map(|i| line.place(i).unwrap());
    assert!(places.iter().all(|p| p.is_finite()));
    assert!(places[0].x == places[1].x && places[2].x > places[0].x);
}

#[test]
fn springs_keep_the_vertices_apart_and_inside() {
    let edges = [(0, 1), (1, 2), (2, 0), (2, 3), (5, 6)];
    let made = || {
        Network(7, edges)
            .size(6.0, 4.0)
            .layout(Layout::Spring)
            .into_item()
    };
    let net = made();
    let places: Vec<Vec3> = (0..7).map(|i| net.place(i).unwrap()).collect();
    for (i, p) in places.iter().enumerate() {
        assert!(p.x.abs() < 3.001 && p.y.abs() < 2.001, "{p}");
        assert!(
            places[..i].iter().all(|q| p.distance(*q) > 0.4),
            "{places:?}"
        );
    }
    assert!(net.root() == made().root());
}

#[test]
fn the_edges_follow_a_vertex() {
    let mut sc = scene();
    let net = Network(3, [(0, 1), (1, 2)]).layout(Layout::at([LEFT * 2.0, ORIGIN, RIGHT]));
    let net = sc.add(net.directed());
    let tip = |v: &VItem| v.children[EDGES].children[0].children[0].clone();
    let length = tip(sc.get(net).root()).width();
    sc.play(net.vertex(0).anim().move_to(UP * 3.0));
    let now = sc.get(net).clone();
    assert!(near(now.place(0).unwrap(), UP * 3.0));
    let (a, _) = ends(now.root(), 0);
    assert!(near(a, UP * (3.0 - DOT)), "{a}");
    // the tip is as it was, but turned
    let tip = tip(now.root());
    assert!((tip.height() - length).abs() < 1e-3);
    assert!((tip.bottom().y - DOT).abs() < 1e-3);
    // the other edge does not join it
    assert!(near(ends(now.root(), 1).0, RIGHT * DOT));
    // half of the way, and back to where it was
    let tl = sc.finish();
    let half = tl.eval_item(net, 0.5).unwrap();
    let way = half.place(0).unwrap().normalize();
    assert!(near(
        ends(half.root(), 0).0,
        half.place(0).unwrap() - way * DOT
    ));
}

#[test]
fn an_edge_survives_that_its_vertices_meet() {
    let mut sc = scene();
    let net = sc.add(
        Network(2, [(0, 1)])
            .layout(Layout::at([LEFT, RIGHT]))
            .directed(),
    );
    sc.play(net.vertex(0).anim().move_to(RIGHT));
    assert!(finite(sc.get(net).root()));
    sc.play(net.vertex(0).anim().move_to(UP * 2.0 + RIGHT));
    let (a, _) = ends(sc.get(net).root(), 0);
    assert!(near(a, RIGHT + UP * (2.0 - DOT)), "{a}");
}

#[test]
fn a_layout_goes_where_the_network_is() {
    let mut sc = scene();
    let net = sc.add(Network(4, [(0, 1), (0, 2), (2, 3)]));
    sc.play(net.anim().shift(RIGHT).scale(0.5));
    let center = |net: &fernim_core::item::NetworkItem| {
        let all: Vec<Vec3> = (0..4).map(|i| net.place(i).unwrap()).collect();
        all.iter().copied().fold(ORIGIN, |a, b| a + b) / 4.0
    };
    assert!(near(center(sc.get(net)), RIGHT));
    sc.play(net.anim().layout(Layout::at([UP, DOWN, LEFT, RIGHT])));
    assert!(near(sc.get(net).place(0).unwrap(), RIGHT + UP * 0.5));
    assert!(near(sc.get(net).place(3).unwrap(), RIGHT * 1.5));
    let (a, b) = ends(sc.get(net).root(), 0);
    let r = DOT * 0.5;
    assert!(near(a, RIGHT + UP * (0.5 - r)) && near(b, RIGHT + DOWN * (0.5 - r)));
}

#[test]
fn an_edge_is_found_by_its_vertices() {
    let mut sc = scene();
    let net = sc.add(Network(3, [(0, 1), (1, 2)]));
    sc.play(net.edge_between(2, 1).anim().color(RED));
    sc.play(net.vertex(0).anim().color(BLUE));
    let v = sc.get(net).root().clone();
    assert_eq!(v.children[EDGES].children[1].stroke.paint, RED.into());
    assert_ne!(v.children[EDGES].children[0].stroke.paint, RED.into());
    assert_eq!(v.children[1].children[0].fill.paint, BLUE.into());
    let lost = message(|| sc.play(net.edge_between(0, 2).anim().color(RED)));
    assert!(lost.contains("there is no edge (0, 2)"), "{lost}");
    let lost = message(|| sc.play(net.vertex(3).anim().color(RED)));
    assert!(lost.contains("there is no vertex 3"), "{lost}");
    // one with a direction only goes one way
    let mut sc = scene();
    let net = sc.add(Network(2, [(0, 1)]).directed());
    let lost = message(|| sc.play(net.edge_between(1, 0).anim().color(RED)));
    assert!(lost.contains("there is no edge (1, 0)"), "{lost}");
}

#[test]
fn a_wrong_network_says_why() {
    assert!(message(|| drop(Network(0, []))).contains("at least one vertex"));
    assert!(message(|| drop(Network(2, [(0, 2)]))).contains("got (0, 2)"));
    assert!(message(|| drop(Network(2, [(1, 1)]))).contains("got (1, 1)"));
    let labels = || drop(Network(2, []).labels([Dot(ORIGIN)]));
    assert!(message(labels).contains("a label for each of its 2 vertices, got 1"));
    let root = || drop(Network(2, []).layout(Layout::Tree(2)));
    assert!(message(root).contains("there is no vertex 2"));
    let places = || drop(Network(2, []).layout(Layout::at([UP])));
    assert!(message(places).contains("as many points, got 1"));
}

#[test]
fn an_angle_is_the_small_one_whatever_the_order() {
    for angle in [
        Angle(RIGHT, ORIGIN, UP),
        Angle(UP * 3.0, ORIGIN, RIGHT * 0.1),
    ] {
        assert!((angle.value() - PI / 2.0).abs() < 1e-5);
        let arc = angle.radius(2.0).build();
        let middle = arc.point_from_proportion(0.5);
        assert!(near(middle, UR.normalize() * 2.0), "{middle}");
    }
    let reflex = Angle(RIGHT, ORIGIN, UP).reflex();
    assert!((reflex.value() - 1.5 * PI).abs() < 1e-5);
    let middle = reflex.radius(1.0).build().point_from_proportion(0.5);
    assert!(near(middle, DL.normalize()), "{middle}");
}

#[test]
fn an_angle_can_be_flat_or_nothing() {
    assert!((Angle(LEFT, ORIGIN, RIGHT).value() - PI).abs() < 1e-5);
    let flat = Angle(RIGHT, ORIGIN, LEFT).radius(1.0).build();
    assert!(near(flat.point_from_proportion(0.5), UP));
    assert_eq!(Angle(RIGHT, ORIGIN, RIGHT * 2.0).value(), 0.0);
    let none = Angle(ORIGIN, ORIGIN, RIGHT);
    assert_eq!(none.value(), 0.0);
    assert!(none.clone().fill(RED, 1.0).build().points.is_empty());
    assert!(finite(&none.label(Dot(ORIGIN))));
}

#[test]
fn an_angle_can_be_on_any_plane() {
    let arc = Angle(OUT, UP, UP + RIGHT).radius(1.0);
    let middle = arc.clone().build().point_from_proportion(0.5);
    let sides = [(OUT - UP).normalize(), RIGHT];
    assert!(
        near(middle, UP + (sides[0] + sides[1]).normalize()),
        "{middle}"
    );
}

#[test]
fn a_right_angle_is_a_square() {
    let corner = RightAngle(LEFT * 2.0, ORIGIN, UP).radius(0.5);
    let v = corner.clone().build();
    assert!(near(v.points[0], LEFT * 0.5) && near(v.points[3], UL * 0.5));
    assert!(near(v.points[7], UP * 0.5));
    // a label is past the corner
    let label = corner.label(Dot(ORIGIN).radius(0.1));
    assert!(label.center().length() > 0.5 * 2f32.sqrt() + 0.1);
}

#[test]
fn a_filled_angle_goes_up_to_the_vertex() {
    let v = Angle(RIGHT, ORIGIN, UP).radius(1.0).fill(RED, 0.5).build();
    assert!(v.points.iter().any(|p| near(*p, ORIGIN)));
    assert_eq!((v.stroke.width, v.children[0].stroke.width), (0.0, 4.0));
    assert!(v.children[0].points.iter().all(|p| p.length() > 0.9));
}
