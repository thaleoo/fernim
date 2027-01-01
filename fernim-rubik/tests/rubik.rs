//! The moves against what is known of the cube, and how they are drawn.

use fernim_core::prelude::*;
use fernim_rubik::{Face, Moves, RubikCube, RubikHandleExt, Twist};

fn moves(s: &str) -> Moves {
    s.parse().unwrap()
}

/// How many times some moves have to be done for the cube to be as it was.
fn order(s: &str) -> usize {
    let mut cube = RubikCube(3);
    (1..2000)
        .find(|_| {
            cube = cube.clone().after(s);
            cube.is_solved()
        })
        .unwrap()
}

#[test]
fn known_orders() {
    for (s, n) in [
        ("R", 4),
        ("R U", 105),
        ("R U R' U'", 6),
        ("R U2 D' B D'", 1260),
        ("M' U M U'", 5),
    ] {
        assert_eq!(order(s), n, "{s}");
    }
}

#[test]
fn moves_that_are_the_same() {
    for (a, b) in [
        ("M", "L' R x'"),
        ("E", "D' U y'"),
        ("S", "F' B z"),
        ("Rw", "L x"),
        ("r U", "Rw U"),
        ("R2", "R R"),
        ("R'", "R R R"),
    ] {
        let (one, other) = (RubikCube(3).after(a), RubikCube(3).after(b));
        for face in Face::ALL {
            assert_eq!(one.face(face), other.face(face), "{a} is not {b}");
        }
    }
}

/// `R` takes the right column of the front up, and `F` turns clockwise.
#[test]
fn which_way_they_go() {
    let cube = RubikCube(3).after("R");
    let up = cube.face(Face::Up);
    assert_eq!([up[2], up[5], up[8]], [Face::Front; 3]);
    assert_eq!([up[0], up[4]], [Face::Up; 2]);
    let front = cube.face(Face::Front);
    assert_eq!([front[2], front[5], front[8]], [Face::Down; 3]);
    let cube = RubikCube(3).after("F");
    let right = cube.face(Face::Right);
    assert_eq!([right[0], right[3], right[6]], [Face::Up; 3]);
    let cube = RubikCube(3).after("U");
    assert_eq!(cube.face(Face::Front)[..3], [Face::Right; 3]);
    let cube = RubikCube(3).after("x");
    assert_eq!(cube.face(Face::Up), [Face::Front; 9]);
    assert!(cube.is_solved());
}

#[test]
fn notation() {
    let s = "R U2 F' Rw M' E2 S x y' z2 3Lw";
    assert_eq!(moves(s).to_string(), s);
    assert_eq!(moves("(R U R' U')").len(), 4);
    assert_eq!(moves("r 3r l2'").to_string(), "Rw 3Rw Lw2");
    assert_eq!(moves("R U").times(2).to_string(), "R U R U");
    for wrong in ["Q", "R3", "3R", "2x", "0Rw", "Rww", "w", "'", "m", "é"] {
        let error = wrong.parse::<Moves>().unwrap_err().to_string();
        assert!(
            error.starts_with(&format!("`{wrong}` is not a move")),
            "{error}"
        );
    }
}

#[test]
#[should_panic(expected = "`T` is not a move of the cube")]
fn a_text_that_is_not_a_move() {
    let _ = RubikCube(3).after("R T");
}

#[test]
fn at_random_and_back() {
    for size in [1, 2, 3, 4, 5, 7] {
        let mix = Moves::random(size, 40, &mut Random(size as u64));
        assert_eq!(mix.len(), 40);
        let cube = RubikCube(size).after(&mix);
        assert!(size == 1 || !cube.is_solved());
        assert!(cube.after(mix.inverse()).is_solved());
        assert!(RubikCube(size).before(&mix).after(&mix).is_solved());
        // as many stickers of each color as before
        let cube = RubikCube(size).after(mix);
        let all: Vec<_> = Face::ALL.iter().flat_map(|f| cube.face(*f)).collect();
        for face in Face::ALL {
            assert_eq!(all.iter().filter(|f| **f == face).count(), size * size);
        }
    }
    let same = |seed| Moves::random(3, 9, &mut Random(seed)).to_string();
    assert_eq!(same(1), same(1));
    assert_ne!(same(1), same(2));
}

/// The stickers that are seen on each side are those that `face` says.
#[test]
fn the_drawing_is_the_state() {
    let mut sc = Scene::new(SceneConfig::default());
    let cube = sc.add(RubikCube(3).side(6.0).after("R U"));
    sc.play(Twist(cube, "F2 M' Uw y").each(0.2));
    let cube = sc.get(cube).clone();
    let fresh = RubikCube(3).side(6.0);
    let color_of = |face: Face| {
        let i = Face::ALL.iter().position(|f| *f == face).unwrap();
        // the middle of each face of a new one
        let at = [
            (1, 1, 2),
            (1, 1, 0),
            (0, 1, 1),
            (2, 1, 1),
            (1, 0, 1),
            (1, 2, 1),
        ][i];
        let child = fresh.cubie_at(at.0, at.1, at.2).unwrap();
        fresh.root().children[child].children[1].fill.paint.color()
    };
    let stickers = || cube.root().children.iter().flat_map(|c| &c.children[1..]);
    assert_eq!(stickers().count(), 54);
    for (i, want) in cube.face(Face::Front).into_iter().enumerate() {
        let at = Vec3::new((i % 3) as f32 * 2.0 - 2.0, -3.0, 2.0 - (i / 3) as f32 * 2.0);
        let near = stickers().min_by(|a, b| {
            let far = |v: &VItem| v.center().distance(at);
            far(a).total_cmp(&far(b))
        });
        let near = near.unwrap();
        assert!(near.center().distance(at) < 0.1, "{}", near.center());
        assert_eq!(near.fill.paint.color(), color_of(want), "{i}");
    }
    // and in the net
    let net = cube.net(0.5);
    for (i, want) in cube.face(Face::Right).into_iter().enumerate() {
        assert_eq!(
            net.children[3].children[i].fill.paint.color(),
            color_of(want)
        );
    }
}

#[test]
fn it_turns_where_it_is_and_comes_back() {
    let mut sc = Scene::new(SceneConfig::default());
    let cube = sc.add(RubikCube(4));
    sc.set(cube, |c| {
        c.shift(RIGHT * 2.0)
            .rotate_axis(0.7, RIGHT + UP, ORIGIN)
            .scale(0.6);
    });
    let before = sc.get(cube).clone();
    let mix = Moves::random(4, 12, &mut Random(3));
    let twist = Twist(cube, &mix).duration(3.0);
    assert!((twist.turn_times()[11] - 2.7).abs() < 0.2);
    sc.play(twist);
    sc.play(Twist(cube, mix.inverse()).duration(3.0));
    let after = sc.get(cube);
    assert!(after.is_solved());
    for (a, b) in before.root().family().iter().zip(after.root().family()) {
        for (p, q) in a.points.iter().zip(&b.points) {
            assert!(p.distance(*q) < 1e-3, "{p} {q}");
        }
    }
    // a turn does not take the cubies out of the ball around the cube
    let tl = sc.finish();
    for i in 0..60 {
        let now = tl.eval_item(cube, i as f32 * 0.1).unwrap();
        let center = now.root().marks[0];
        let family = now.root().family();
        let far = family.iter().flat_map(|v| v.points.clone());
        let far = far.map(|p| p.distance(center)).fold(0.0, f32::max);
        assert!(far < 0.6 * 1.5 * 3.0_f32.sqrt() * 1.02, "{far}");
    }
}

#[test]
fn a_small_cube_can_be_animated() {
    let mut sc = Scene::new(SceneConfig::default());
    let cube = sc.add(RubikCube(3).after("R"));
    let corner = sc.get(cube).cubie_at(2, 0, 2).unwrap();
    let at = sc.get(cube).root().children[corner].center();
    assert!(at.x > 0.9 && at.y < -0.9 && at.z > 0.9, "{at}");
    sc.play(cube.cubie(corner).anim().shift(OUT));
    assert_eq!(sc.get(cube).cubie_at(1, 1, 1), None);
    assert_eq!(sc.get(cube).cubie_at(5, 0, 0), None);
}
