//! The frame of the video, and placing an item at its real edges.

use fernim_core::prelude::*;

/// How wide the frame of a video of 16:9 is.
const FRAME_WIDTH: f32 = 8.0 * 16.0 / 9.0;

const DIRECTIONS: [Vec3; 8] = [UP, DOWN, LEFT, RIGHT, UL, UR, DL, DR];

fn config(width: u32, height: u32) -> SceneConfig {
    SceneConfig {
        width,
        height,
        ..SceneConfig::default()
    }
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-5, "{a} is not {b}");
}

#[test]
fn the_frame_is_that_of_the_video() {
    for (width, height, half) in [
        (1920, 1080, 64.0 / 9.0),
        (1080, 1920, 2.25),
        (1000, 1000, 4.0),
    ] {
        let mut sc = Scene::new(config(width, height));
        let frame = sc.frame();
        assert_eq!(frame, sc.config().frame());
        assert!((frame.width() - 2.0 * half).abs() < 1e-5);
        assert_eq!(frame.height(), 8.0);

        assert_close(frame.left(), LEFT * half);
        assert_close(frame.right(), RIGHT * half);
        assert_close(frame.top(), UP * 4.0);
        assert_close(frame.bottom(), DOWN * 4.0);
        for corner in [UL, UR, DL, DR] {
            let p = Vec3::new(corner.x * half, corner.y * 4.0, 0.0);
            assert_close(frame.corner(corner), p);
        }

        sc.play(sc.camera().anim().zoom(2.0).move_to(RIGHT));
        assert_eq!(sc.frame(), frame);
    }
}

#[test]
fn a_corner_only_looks_at_the_signs() {
    let frame = SceneConfig::default().frame();
    assert_eq!(frame.corner(Vec3::new(-0.1, 3.0, 5.0)), frame.corner(UL));
    assert_eq!(frame.corner(UP * 0.5), frame.top());
    assert_eq!(frame.corner(DOWN), frame.bottom());
    assert_eq!(frame.corner(LEFT), frame.left());
    assert_eq!(frame.corner(RIGHT * 7.0), frame.right());
    assert_eq!(frame.corner(OUT), ORIGIN);
    // `cos(PI / 2)` is not exactly 0
    let up = Vec3::new((PI / 2.0).cos(), 1.0, 0.0);
    assert_ne!(up.x, 0.0);
    assert_eq!(frame.corner(up), frame.top());
}

#[test]
fn at_edge_of_a_vertical_video() {
    let sc = Scene::new(config(1080, 1920));
    let square = Square(1.0).to_edge_of(sc.frame(), UL, 0.4);
    assert!((square.left().x - (-2.25 + 0.4)).abs() < 1e-5);
    assert!((square.top().y - (4.0 - 0.4)).abs() < 1e-5);

    let mut edited = Square(1.0).build();
    edited.root_mut().to_edge_of(sc.frame(), UL, 0.4);
    assert_eq!(edited, square);

    // only along the axes of the direction
    let square = Square(1.0).move_to((0.5, 1.0));
    let right = square.clone().to_edge_of(sc.frame(), RIGHT, 0.0);
    assert_close(right.center(), Vec3::new(1.75, 1.0, 0.0));
}

#[test]
fn to_edge_has_not_changed() {
    let mut item = vgroup![Rectangle(2.0, 1.0), Circle(0.3)].shift(Vec3::new(0.7, -0.4, 0.2));
    item.children[1].root_mut().shift(UR);
    for direction in DIRECTIONS {
        let (edge, center) = (item.edge(direction), item.center());
        let mut target = center;
        if direction.x != 0.0 {
            target.x = direction.x * (FRAME_WIDTH / 2.0 - 0.3) - (edge.x - center.x);
        }
        if direction.y != 0.0 {
            target.y = direction.y * (8.0 / 2.0 - 0.3) - (edge.y - center.y);
        }
        // to the last bit
        let wanted = item.clone().move_to(target);
        assert_eq!(item.clone().to_edge(direction, 0.3), wanted);
        assert_eq!(*item.clone().root_mut().to_edge(direction, 0.3), wanted);
    }
}
