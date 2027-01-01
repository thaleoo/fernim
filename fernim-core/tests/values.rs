//! How values are given: places, colors and numbers.

use fernim_core::coords::Place;
use fernim_core::item::IntoColor;
use fernim_core::prelude::*;
use fernim_core::scene::{Follow, Inset};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

fn near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

/// A scene with a square of side 2 at `(3, 1)`.
fn with_square() -> (Scene, Handle<VItem>) {
    let mut sc = Scene::new(SceneConfig::default());
    let square = sc.add(Square(2.0).move_to((3.0, 1.0)));
    (sc, square)
}

const AT: Vec3 = Vec3::new(3.0, 1.0, 0.0);

// ---- Places ----

#[test]
fn an_animation_goes_to_whatever_has_a_place() {
    let end = |place: &dyn Fn(Handle<VItem>, &mut Scene) -> Place| {
        let (mut sc, square) = with_square();
        let dot = sc.add(Dot(ORIGIN));
        let place = place(square, &mut sc);
        sc.play(dot.anim().move_to(place));
        sc.get(dot).center()
    };
    near(end(&|s, _| s.into()), AT);
    near(end(&|s, _| (&s).into()), AT);
    near(end(&|s, _| s.center().into()), AT);
    near(end(&|s, _| s.edge(UR).into()), AT + UR);
    near(end(&|s, _| (&s.edge(DOWN)).into()), AT + DOWN);
    near(
        end(&|_, _| (&Square(1.0).move_to((1.0, 2.0))).into()),
        Vec3::new(1.0, 2.0, 0.0),
    );
    near(
        end(&|_, _| (1.0, 2.0, 3.0).into()),
        Vec3::new(1.0, 2.0, 3.0),
    );
    let part = end(&|_, sc| {
        let group = sc.add(vgroup![Dot(LEFT), Dot(UP * 2.0)]);
        group.part(&[1]).into()
    });
    near(part, UP * 2.0);
}

#[test]
fn a_place_counts_when_the_play_begins() {
    let (mut sc, square) = with_square();
    let dot = sc.add(Dot(ORIGIN));
    let go = dot.anim().move_to(square);
    sc.play(square.anim().shift(LEFT));
    // it moves at the same time, before or after it in the tuple
    sc.play((square.anim().shift(DOWN * 5.0), go));
    near(sc.get(dot).center(), AT + LEFT);
}

#[test]
fn every_step_towards_a_place_takes_items() {
    let (mut sc, square) = with_square();
    let dot = sc.add(Dot(AT + RIGHT));
    sc.play(dot.anim().rotate_about(PI, square));
    near(sc.get(dot).center(), AT + LEFT);
    sc.play(dot.anim().rotate_axis(PI, UP, square.center()));
    near(sc.get(dot).center(), AT + RIGHT);
    sc.play(dot.anim().scale_about(3.0, square));
    near(sc.get(dot).center(), AT + RIGHT * 3.0);

    let line = sc.add(Line(ORIGIN, UP));
    sc.play(line.anim().put_end_on(square.edge(LEFT)));
    near(sc.get(line).points[0], ORIGIN);
    near(*sc.get(line).points.last().unwrap(), AT + LEFT);
    sc.play(line.anim().put_start_on(square));
    near(sc.get(line).points[0], AT);

    let cam = sc.camera();
    sc.play(cam.anim().zoom(2.0).move_to(square));
    near(sc.get(cam).focus, AT);

    let new = Dot(ORIGIN).on(&mut sc);
    sc.play(GrowFromPoint(new, square));
    sc.play((Flash::at(square.edge(UP)), FocusOn::at(square)));
}

#[test]
fn an_item_is_made_on_another() {
    let (mut sc, square) = with_square();
    let dots = [
        sc.add(Dot(ORIGIN).move_to(square)),
        sc.add(Dot(ORIGIN).move_to(square.edge(UL))),
        sc.add(Dot(ORIGIN).move_to(&Square(1.0).shift(UP))),
    ];
    near(sc.get(dots[0]).center(), AT);
    near(sc.get(dots[1]).center(), AT + UL);
    near(sc.get(dots[2]).center(), UP);

    let axes = sc.add(Axes().shift(RIGHT));
    let dot = sc.add(Dot(ORIGIN).color(RED).move_to(axes.at(1.0, 2.0)));
    near(sc.get(dot).center(), sc.get(axes).c2p(1.0, 2.0));
}

#[test]
fn an_edge_is_followed() {
    let (mut sc, square) = with_square();
    let dot = sc.add(Dot(ORIGIN));
    let corner = square.edge(DR);
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&corner));
    });
    sc.play(square.anim().scale(2.0).shift(UP));
    near(sc.get(dot).center(), AT + UP + DR * 2.0);
    let cam = sc.camera();
    sc.play(cam.anim().follow(square.edge(LEFT)));
    sc.play(square.anim().shift(RIGHT));
    near(sc.get(cam).focus, AT + UP + RIGHT + LEFT * 2.0);
    let _ = Inset(2.0, 2.0).look_at(square.edge(UP), 1.0);
}

#[test]
fn an_edge_of_what_is_empty_is_its_center() {
    let mut sc = Scene::new(SceneConfig::default());
    let square = Square(2.0).shift(UP).on(&mut sc);
    let dot = sc.add(Dot(ORIGIN));
    let edge = square.edge(UR);
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&edge));
    });
    sc.play(Create(square));
    near(sc.get(dot).center(), UP + UR);
    let timeline = sc.finish();
    for t in [0.0, 0.01, 0.5] {
        assert!(timeline.eval_item(dot, t).unwrap().center().is_finite());
    }
}

#[test]
#[should_panic(expected = "another scene")]
fn a_place_of_another_scene_panics() {
    let (mut sc, _) = with_square();
    let (_, other) = with_square();
    let dot = sc.add(Dot(ORIGIN));
    sc.play(dot.anim().move_to(other));
}

#[test]
fn a_function_can_take_any_place() {
    fn go(sc: &mut Scene, dot: Handle<VItem>, to: impl Into<Place>) {
        sc.play(dot.anim().move_to(to));
    }
    let (mut sc, square) = with_square();
    let dot = sc.add(Dot(ORIGIN));
    go(&mut sc, dot, square);
    near(sc.get(dot).center(), AT);
    go(&mut sc, dot, (1.0, 1.0));
    near(sc.get(dot).center(), UR);
    go(&mut sc, dot, Follow(|_| LEFT));
    near(sc.get(dot).center(), LEFT);
}

// ---- Colors ----

#[test]
fn a_color_can_be_written() {
    let red = Color(1.0, 0.0, 0.0, 1.0);
    let item = Square(1.0)
        .stroke("#f00", 2.0)
        .fill("#ff000080", 1.0)
        .build();
    assert_eq!(item.stroke.paint, red.into());
    assert!((item.fill.paint.color().3 - 0.5).abs() < 0.01);
    assert_eq!(
        Paint::gradient(LEFT, RIGHT, ["#f00", "#00f"]),
        Paint::gradient(
            LEFT,
            RIGHT,
            [RED, BLUE].map(|c| {
                if c == RED {
                    red
                } else {
                    Color(0.0, 0.0, 1.0, 1.0)
                }
            })
        )
    );
    assert_eq!("ff0000".into_color(), red);

    let mut sc = Scene::new(SceneConfig::default());
    let square = sc.add(Square(1.0));
    sc.play((square.anim().color("#f00"), Flash(square).color("#0f0")));
    assert_eq!(sc.get(square).stroke.paint, red.into());
    sc.set(square, |s| {
        s.fill("#00f", 1.0);
    });
    assert_eq!(sc.get(square).fill.paint, Color(0.0, 0.0, 1.0, 1.0).into());
}

/// The message with which `f` panics, and its line.
fn panics(f: impl FnOnce()) -> (String, u32) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let line = Arc::new(Mutex::new(0));
    let (seen, before) = (line.clone(), std::panic::take_hook());
    std::panic::set_hook(Box::new(move |info| {
        // the other tests can panic meanwhile
        if let Some(at) = info.location().filter(|l| l.file().ends_with("values.rs")) {
            *seen.lock().unwrap() = at.line();
        }
    }));
    let e = catch_unwind(AssertUnwindSafe(f)).expect_err("it panics");
    std::panic::set_hook(before);
    let line = *line.lock().unwrap();
    (
        e.downcast_ref::<String>().cloned().unwrap_or_default(),
        line,
    )
}

#[test]
fn a_wrong_color_says_where_it_is() {
    let (said, line) = panics(|| {
        let _ = Square(1.0).color("#ff88f");
    });
    assert_eq!(line, line!() - 2);
    assert!(
        said.contains("\"#ff88f\" is not a color") && said.contains("#rrggbb"),
        "{said}"
    );

    let (mut sc, square) = with_square();
    let all: [&mut dyn FnMut() -> u32; 9] = [
        &mut || (line!(), drop(Square(1.0).fill("no", 1.0))).0,
        &mut || (line!(), drop(Square(1.0).build().stroke("no", 1.0))).0,
        &mut || (line!(), drop(square.anim().fill_color("no"))).0,
        &mut || (line!(), drop(Flash(square).color("no"))).0,
        &mut || (line!(), drop(Paint::gradient(LEFT, RIGHT, ["#fff", "no"]))).0,
        &mut || (line!(), drop(VectorField(|x, y| (x, y)).colorscale(["no"]))).0,
        &mut || (line!(), drop(Axes().grid_stroke("no", 1.0))).0,
        &mut || (line!(), drop(PointLight(OUT).color("no"))).0,
        &mut || (line!(), sc.set(square, |s| _ = s.color("no"))).0,
    ];
    let first = line!() - 10;
    for (i, f) in all.into_iter().enumerate() {
        let (said, line) = panics(|| _ = f());
        assert!(said.contains("\"no\" is not a color"), "{said}");
        assert_eq!(line, first + i as u32, "of {i}");
    }
}

// ---- Numbers ----

#[test]
fn a_tracker_is_read_and_set() {
    let mut sc = Scene::new(SceneConfig::default());
    let x = sc.add(ValueTracker(1.0));
    let z = sc.add(ComplexTracker(1.0, 2.0));
    assert_eq!((sc.value(x), sc.value(z)), (1.0, Complex::new(1.0, 2.0)));
    sc.set(x, |x| x.set_value(4.0));
    assert_eq!(sc.value(x), 4.0);
    let dot = sc.add(Dot(ORIGIN));
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.value(z) + cx.value(x));
    });
    sc.play(x.anim().value(0.0));
    near(sc.get(dot).center(), Vec3::new(1.0, 2.0, 0.0));
    sc.set(z, |z| z.set_value(Complex::I));
    assert_eq!(sc.value(z), Complex::I);
    near(sc.get(dot).center(), UP);
}

#[test]
fn an_interval_is_written_in_three_ways() {
    let axes = |a: Axes| a.root().clone();
    let one = axes(Axes().x_range(-1.0..=2.0, 0.5));
    assert_eq!(one, axes(Axes().x_range(-1.0..2.0, 0.5)));
    assert_eq!(one, axes(Axes().x_range((-1.0, 2.0), 0.5)));
}

#[test]
fn each_color_goes_from_light_to_dark() {
    for shades in [
        [BLUE_A, BLUE_B, BLUE, BLUE_D, BLUE_E],
        [TEAL_A, TEAL_B, TEAL, TEAL_D, TEAL_E],
        [GREEN_A, GREEN_B, GREEN, GREEN_D, GREEN_E],
        [YELLOW_A, YELLOW_B, YELLOW, YELLOW_D, YELLOW_E],
        [ORANGE_A, ORANGE_B, ORANGE, ORANGE_D, ORANGE_E],
        [RED_A, RED_B, RED, RED_D, RED_E],
        [MAROON_A, MAROON_B, MAROON, MAROON_D, MAROON_E],
        [PINK_A, PINK_B, PINK, PINK_D, PINK_E],
        [PURPLE_A, PURPLE_B, PURPLE, PURPLE_D, PURPLE_E],
        [GRAY_A, GRAY_B, GRAY, GRAY_D, GRAY_E],
    ] {
        let light = shades.map(|c| 0.2126 * c.0 + 0.7152 * c.1 + 0.0722 * c.2);
        // `GREEN_B` and `GREEN` are as light as each other
        assert!(light.windows(2).all(|w| w[0] > w[1] - 0.001), "{light:?}");
    }
}

/// What the methods of the item were before, for a point and for an item.
#[test]
fn next_to_takes_points_and_items() {
    let mut a = Square(2.0).build();
    let near = Circle(0.5).build();
    a.root_mut().next_to(&near, UP, 0.5);
    assert!((a.bottom() - UP).length() < 1e-4);
    a.root_mut().next_to(ORIGIN, LEFT, 1.0);
    assert!((a.right() - LEFT).length() < 1e-4);
    a.root_mut().align_to((3.0, 2.0), UR);
    assert!((a.edge(UR) - Vec3::new(3.0, 2.0, 0.0)).length() < 1e-4);
    a.root_mut().align_to(&near, DOWN);
    assert!((a.bottom().y + 0.5).abs() < 1e-4 && (a.right().x - 3.0).abs() < 1e-4);
}
