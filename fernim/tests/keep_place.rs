//! It is the same to give an option before or after an item is moved, turned, scaled and painted.
#![cfg(all(feature = "plugins", feature = "svg", feature = "text"))]

use fernim::prelude::*;
use fernim::{
    algorithms::*, bio::*, chemistry::*, circuits::*, geo::*, physics::*, rubik::*, stats::*,
    waves::*,
};

type Edit = fn(&mut VItem);

/// What takes an item somewhere, around the origin, so that it is the same before and after it
/// changes its size.
const PLACES: [(&str, Edit); 6] = [
    ("moved", |v| _ = v.shift(RIGHT * 2.0 + UP)),
    ("turned", |v| {
        v.rotate_about(0.7, ORIGIN).shift(LEFT + UP);
    }),
    ("scaled", |v| _ = v.scale_about(0.3, ORIGIN).shift(DR)),
    ("in space", |v| {
        v.rotate_axis(1.0, UR, ORIGIN).shift(OUT + UP);
    }),
    ("over the others", |v| _ = v.z_index(3)),
    ("on the screen", |v| {
        v.shift(UP).place(Some(Placement::Screen));
    }),
];

#[track_caller]
fn assert_near(a: &VItem, b: &VItem, case: &str) {
    let (a, b) = (a.family(), b.family());
    assert_eq!(a.len(), b.len(), "{case}");
    let is_seen = |v: &&&VItem| !v.points.is_empty();
    for (a, b) in a.iter().zip(&b).filter(|(a, _)| is_seen(a)) {
        assert_eq!(a.points.len(), b.points.len(), "{case}");
        assert_eq!(a.z_index, b.z_index, "{case}");
        assert_eq!(a.placement, b.placement, "{case}");
        let far = |(p, q): (&Vec3, &Vec3)| p.distance(*q);
        let far = a.points.iter().zip(&b.points).map(far).fold(0.0, f32::max);
        assert!(far < 1e-3, "{case}: {far}");
    }
}

#[track_caller]
fn check_place<T: Visual + Clone>(name: &str, item: T, set: impl Fn(T) -> T) {
    for (place, edit) in PLACES {
        let mut last = set(item.clone());
        edit(last.root_mut());
        let mut first = item.clone();
        edit(first.root_mut());
        let first = set(first);
        assert_near(first.root(), last.root(), &format!("{name}, {place}"));
        // and once more
        assert_near(
            set(first).root(),
            set(last).root(),
            &format!("{name}, {place} twice"),
        );
    }
}

/// How many ways of changing an item [`change`] has.
const CHANGES: usize = 6;

fn change<T: Visual>(way: usize, item: T) -> T {
    match way {
        0 => item.to_edge(UL, 0.5),
        1 => item.color(RED).shift(RIGHT),
        2 => item.scale(0.5).rotate(0.7).stroke_width(9.0),
        3 => item.next_to((1.0, 1.0), RIGHT, 0.2).opacity(0.4),
        4 => item.shift(UP).fit_width(3.0).fixed().z_index(2),
        _ => item.stroke(BLUE, 1.0).align_to((-3.0, 0.0), LEFT),
    }
}

/// Like [`check_place`], with what is done to the item in a chain. That is done again to the new
/// drawing, so it is the same in all, however large the item is now.
#[track_caller]
fn check_changes<T: Visual + Clone>(name: &str, item: T, set: impl Fn(T) -> T) {
    for way in 0..CHANGES {
        let first = set(change(way, item.clone()));
        let last = change(way, set(item.clone()));
        assert!(first.root() == last.root(), "{name}, change {way}");
        // and with one more change and option after them
        let next = (way + 1) % CHANGES;
        let first = set(change(next, first));
        let last = change(next, change(way, set(set(item.clone()))));
        assert!(
            first.root() == last.root(),
            "{name}, changes {way} and {next}"
        );
    }
}

#[track_caller]
fn check<T: Visual + Clone>(name: &str, item: T, set: impl Fn(T) -> T) {
    check_place(name, item.clone(), &set);
    check_changes(name, item, set);
}

#[test]
fn axes() {
    check("size", Axes(), |a| a.size(4.0, 3.0));
    check("range", Axes(), |a| a.x_range(0.0..=5.0, 1.0));
    check("numbers", Axes(), |a| a.numbers().labels("x", "y"));
    check("range of a plane", NumberPlane(), |a| {
        a.y_range(0.0..=2.0, 1.0)
    });
    check("line", NumberLine(), |l| l.length(3.0).numbers());
    check("polar", PolarPlane(), |p| p.radius(2.0).rays(8));
    check("complex", ComplexPlane(), |p| p.x_range(-1.0..=1.0, 1.0));
    check("in space", Axes3D(), |a| a.size(4.0, 3.0, 2.0));
}

#[test]
fn axes_that_are_fixed_or_go_to_an_edge() {
    let first = Axes().fixed().shift(UP).size(4.0, 3.0);
    assert_near(
        first.root(),
        Axes().size(4.0, 3.0).fixed().shift(UP).root(),
        "fixed",
    );
    let axes = Axes()
        .size(4.0, 3.0)
        .to_edge(UL, 0.5)
        .x_range(0.0..=1.0, 0.5);
    let same = Axes().size(4.0, 3.0).x_range(0.0..=1.0, 0.5);
    let same = same.to_edge(UL, 0.5);
    assert_eq!(axes.c2p(0.0, -3.0), same.c2p(0.0, -3.0));
}

/// What was changed by hand cannot be done again, and then it is only where it was.
#[test]
fn what_is_changed_by_hand_keeps_its_place() {
    let mut axes = Axes().color(RED).shift(UP);
    axes.root_mut().shift(RIGHT);
    let axes = axes.size(4.0, 3.0);
    assert!((axes.c2p(0.0, 0.0) - UR).length() < 1e-5);
    // and what comes after it goes on from there
    let axes = axes.shift(LEFT).color(BLUE).x_range(0.0..=2.0, 1.0);
    let same = Axes().size(4.0, 3.0).x_range(0.0..=2.0, 1.0);
    let same = same.shift(UP).color(BLUE);
    assert_near(axes.root(), same.root(), "by hand");
    assert_eq!(
        axes.root().children[1].stroke,
        same.root().children[1].stroke
    );
}

/// What was not moved is as it was always.
#[test]
fn what_is_at_the_origin_does_not_change_at_all() {
    let axes = Axes();
    let _ = axes.root();
    assert_eq!(axes.size(4.0, 3.0).root(), Axes().size(4.0, 3.0).root());
}

#[test]
fn algorithms() {
    check("Bars", Bars([3.0, 1.0, 2.0]), |b| b.size(6.0, 2.0));
    check_place("BinaryTree", BinaryTree([2, 1, 3]), |t| t.radius(0.3));
    check_place("Stack", Stack([2, 1, 3]), |s| s.cell_size(1.0, 0.5));
}

#[test]
fn trees_and_plants() {
    check("Phylogeny", Phylogeny("((A:1,B:2):1,C:3);"), |p| {
        p.size(4.0, 3.0)
    });
    let plant = Plant("F").rule('F', "F[+F]F[-F]F");
    check("Plant", plant, |p| {
        p.steps(2).angle(30.0).colors(RED, BLUE).trunk_width(2.0)
    });
}

#[test]
fn dna() {
    check_place("Dna", Dna("ACGTACGT"), |d| d.ladder());
}

#[test]
fn molecules() {
    let letters = |m: Molecule| m.letters().colored().bond_length(0.7).ink(BLUE);
    check("Molecule", Molecule("CCO"), letters);
    let sticks = |m: Molecule3D| m.sticks().unit(0.5).no_hydrogens();
    check("Molecule3D", Molecule3D("CCO"), sticks);
}

#[test]
fn boards_and_cubes() {
    check("GaltonBoard", GaltonBoard(5), |b| b.height(4.0));
    check("RubikCube", RubikCube(2), |c| c.side(2.0).colors([RED; 6]));
    check("RubikCube after", RubikCube(3), |c| c.after("R").side(2.0));
}

#[test]
fn maps() {
    check_place("WorldMap", WorldMap(Projection::Mercator), |m| {
        m.grid(30.0).circle((2.0, 48.0), 500.0)
    });
}

#[test]
fn balls_and_light() {
    let balls = Balls(4.0, 3.0)
        .z_index(3)
        .shift(UP)
        .ball((0.5, 0.0), (1.0, 0.0), 0.2);
    let all = balls.root().family();
    assert!(all.iter().all(|v| v.z_index == 3));
    let ball = all.last().unwrap().center();
    assert!((ball - (RIGHT * 0.5 + UP)).length() < 1e-4, "{ball}");
    let light = |b: Bench| {
        b.mirror((0.0, 1.0), (1.0, 0.0))
            .ray((-1.0, 0.0), (0.0, 0.0))
    };
    check_place("Bench", Bench(), light);
}

#[test]
fn waves() {
    let signal = Winding(|t: f32| (6.0 * t).cos(), 2.0);
    check_place("Winding", signal, |w| w.frequency(1.0));
}

#[test]
fn logic() {
    let part = |c: Circuit| c.resistor((0.0, 0.0), (2.0, 0.0), 1.0).joints();
    check("Circuit", Circuit(), part);
    check("Gate", Logic().input((0.0, 0.0)), |l| {
        l.output((2.0, 0.0), 0)
    });
}

#[test]
fn an_svg_keeps_its_center() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="20" height="10"/></svg>"#;
    let svg = SvgItem::from_str(svg).unwrap().shift(RIGHT * 3.0 + UP);
    let (wide, high) = (svg.clone().width(1.0), svg.height(1.0));
    for (item, width) in [(wide, 1.0), (high, 2.0)] {
        assert!((item.root().center() - (RIGHT * 3.0 + UP)).length() < 1e-4);
        assert!((item.root().width() - width).abs() < 1e-4);
    }
}
