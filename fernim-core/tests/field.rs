//! Vector fields: `VectorField`, `StreamLines` and `PhaseFlow`.

use fernim_core::prelude::*;

/// How wide the frame of a video of 16:9 is.
const FRAME_WIDTH: f32 = 8.0 * 16.0 / 9.0;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn turn(x: f32, y: f32) -> (f32, f32) {
    (-y, x)
}

/// The middle of the tail and the tip of an arrow of a plane.
fn ends(arrow: &VItem) -> (Vec3, Vec3) {
    ((arrow.points[0] + arrow.points[4]) / 2.0, arrow.points[16])
}

#[test]
fn each_arrow_goes_where_the_field_says() {
    let mut sc = scene();
    // twice as wide as high: the direction is that of the scene
    let axes = Axes()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(8.0, 4.0);
    let axes = sc.add(axes);
    let field = sc.add(axes.vector_field(|_, _| (1.0, 1.0)).count([5, 3]));
    let arrows = &sc.get(field).root().children;
    assert_eq!(arrows.len(), 15);
    for (i, arrow) in arrows.iter().enumerate() {
        let (tail, tip) = ends(arrow);
        let way = (tip - tail).normalize();
        assert!((way - Vec3::new(2.0, 1.0, 0.0).normalize()).length() < 1e-3);
        let place = sc
            .get(axes)
            .c2p((i % 5) as f32 - 2.0, (i / 5) as f32 * 2.0 - 2.0);
        assert!(((tail + tip) / 2.0 - place).length() < 1e-4, "{i}");
        assert!((tip - tail).length() < 2.0); // the space between them
    }
}

#[test]
fn the_length_and_the_color_say_how_much() {
    let field = VectorField(|x, _| (x, 0.0)).count([3, 1]).full(8.0);
    let arrows = field
        .colorscale([BLUE, RED])
        .into_item()
        .root()
        .children
        .clone();
    // x is -7.1, 0 and 7.1
    assert!(
        arrows[1].points.is_empty(),
        "there is none where it is zero"
    );
    let long = |v: &VItem| (ends(v).1 - ends(v).0).length();
    assert!((long(&arrows[0]) - long(&arrows[2])).abs() < 1e-4);
    let part = FRAME_WIDTH / 2.0 / 8.0;
    assert_eq!(arrows[2].fill.paint.color(), BLUE.lerp(RED, part));
    assert!((long(&arrows[2]) / (FRAME_WIDTH / 2.0 * 0.9) - part.sqrt()).abs() < 1e-3);
}

#[test]
fn it_covers_the_axes_when_their_ranges_change() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0).y_range(-3.0..=3.0, 1.0));
    let field = sc.add(axes.vector_field(|x, y| (x, y)).count([7, 7]).full(10.0));
    sc.play(field.anim().shift(UP * 0.5));
    sc.play(axes.anim().x_range(0.0..=6.0, 1.0));
    let want = sc
        .get(axes)
        .vector_field(|x, y| (x, y))
        .count([7, 7])
        .full(10.0);
    let want: VItem = want.into();
    for (now, want) in sc.get(field).root().children.iter().zip(&want.children) {
        assert_eq!(now.points.len(), want.points.len());
        let far = now.points.iter().zip(&want.points);
        assert!(
            far.map(|(a, b)| a.distance(*b + UP * 0.5))
                .fold(0.0, f32::max)
                < 1e-3
        );
        assert_eq!(now.fill.paint, want.fill.paint);
    }
    // a color that somebody has given stays
    sc.play(field.anim().fill_color(RED));
    sc.play(axes.anim().x_range(0.0..=3.0, 1.0));
    assert!(
        sc.get(field)
            .root()
            .children
            .iter()
            .all(|v| v.fill.paint == RED.into())
    );
}

#[test]
fn in_space() {
    let mut sc = scene();
    let axes = sc.add(Axes3D().x_range(-1.0..=1.0, 1.0));
    let field = sc.add(axes.vector_field(|x, y, z| (-y, x, z)).count([3, 3, 2]));
    assert_eq!(sc.get(field).root().children.len(), 18);
    let lines = sc.add(axes.stream_lines(|x, y, z| (-y, x, 0.2 * z)));
    assert!(sc.get(lines).root().children.len() > 5);
    sc.play((Create(field), Create(lines)));
    sc.play(axes.anim().x_range(-2.0..=2.0, 1.0));
    let _ = sc.finish().frame_at(1.5).unwrap();
}

#[test]
fn a_field_with_holes() {
    let mut sc = scene();
    let f = |x: f32, y: f32| (1.0 / x, if y > 1.0 { f32::NAN } else { y });
    let axes = sc.add(Axes());
    let field = sc.add(axes.vector_field(f));
    let lines = sc.add(axes.stream_lines(f));
    for v in [sc.get(field).root(), sc.get(lines).root()] {
        let all = v.children.iter().flat_map(|v| &v.points);
        assert!(all.clone().count() > 0);
        assert!(all.into_iter().all(|p| p.is_finite()));
    }
    let empty = sc.add(axes.stream_lines(|_, _| (0.0, 0.0)));
    assert!(sc.get(empty).root().children.is_empty());
    sc.play(empty.flow(1.0));
    sc.add(axes.vector_field(|_, _| (0.0, 0.0)));
    sc.finish().frame_at(0.5).unwrap();
}

#[test]
fn the_lines_are_those_of_the_field() {
    // circles: each line stays as far from the middle
    let lines = StreamLines(turn).into_item();
    let mut longest = 0.0_f32;
    for line in &lines.root().children {
        let far: Vec<f32> = line.points.iter().step_by(4).map(|p| p.length()).collect();
        let (low, high) = (
            far.iter().copied().fold(f32::MAX, f32::min),
            far.iter().copied().fold(0.0, f32::max),
        );
        assert!(high - low < 2e-3, "{low}, {high}");
        longest = longest.max(high);
    }
    assert!(longest > 6.5, "they get to the sides: {longest}");
    // one that closes ends where it starts
    let closed = |v: &&VItem| v.points[0].distance(*v.points.last().unwrap()) < 1e-3;
    assert!(lines.root().children.iter().filter(closed).count() >= 5);
}

#[test]
fn they_are_apart_and_cover_everything() {
    let f = |x: f32, y: f32| (y, -x.sin());
    let lines = StreamLines(f).spacing(0.5).into_item();
    let lines = &lines.root().children;
    let near = |p: Vec3, but: usize| {
        let others = lines.iter().enumerate().filter(move |(i, _)| *i != but);
        let far = others
            .flat_map(|(_, v)| v.points.iter().step_by(4))
            .map(|q| p.distance(*q));
        far.fold(f32::MAX, f32::min)
    };
    // the places of the frame that have no line near
    let places = (0..14 * 8).map(|i| Vec3::new((i % 14) as f32 - 6.5, (i / 14) as f32 - 3.5, 0.0));
    let empty = places.filter(|p| near(*p, usize::MAX) > 0.75).count();
    assert!(empty <= 5, "{empty}");
    // and the middles of the lines that have another one on them
    let middles = lines
        .iter()
        .enumerate()
        .map(|(i, v)| near(v.points[v.points.len() / 8 * 4], i));
    let touching = middles.filter(|far| *far < 0.08).count();
    assert!(
        touching * 10 <= lines.len(),
        "{touching} of {}",
        lines.len()
    );
}

#[test]
fn they_flow_by_themselves() {
    let mut sc = scene();
    let lines = sc.add(StreamLines(turn).color(WHITE));
    sc.play(lines.flow(1.0));
    sc.wait(2.0);
    sc.play((lines.flow(0.0), lines.anim().shift(RIGHT)));
    let stopped = sc.time();
    sc.wait(1.0);
    let tl = sc.finish();
    let opacities = |t: f32| -> Vec<f32> {
        let frame = tl.frame_at(t).unwrap();
        let strokes = frame.items.iter().filter(|v| v.has_stroke());
        let mut all = Vec::new();
        for v in strokes {
            match &v.stroke.paint {
                Paint::PerPoint(colors) => all.extend(colors.iter().map(|c| c.3)),
                Paint::Along(stops) => all.extend(stops.iter().map(|(_, c)| c.3)),
                paint => all.push(paint.color().3),
            }
        }
        all
    };
    assert!(
        opacities(0.0).iter().all(|a| *a == 1.0),
        "whole at the start"
    );
    let (a, b) = (opacities(2.0), opacities(2.0 + 1.0 / 60.0));
    assert!(a.iter().any(|a| *a > 0.9) && a.iter().any(|a| *a < 0.3));
    assert_eq!(a.len(), b.len());
    // from a frame to the next one nothing blinks
    let jump = a
        .iter()
        .zip(&b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(jump > 0.0 && jump < 0.35, "{jump}");
    assert_eq!(opacities(stopped + 0.1), opacities(stopped + 0.9));
}

#[test]
fn they_go_back_to_what_was_saved() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let arrows = sc.add(axes.vector_field(turn).count([5, 5]));
    let lines = sc.add(axes.stream_lines(turn));
    sc.save(arrows);
    sc.save(lines);
    let before = (sc.get(arrows).root().clone(), sc.get(lines).root().clone());
    sc.play(lines.flow(1.0));
    sc.play(lines.flow(0.0));
    let square = Square(1.0).on(&mut sc);
    sc.play((
        Transform(arrows, square),
        lines.anim().shift(UP).opacity(0.2),
    ));
    sc.play((Restore(arrows), Restore(lines)));
    assert_eq!(sc.get(arrows).root(), &before.0);
    assert_eq!(sc.get(lines).root(), &before.1);
}

#[test]
fn a_shape_goes_with_the_field() {
    let mut sc = scene();
    let square = sc.add(Square(1.0).shift(RIGHT * 2.0));
    let before = sc.get(square).points[0];
    // a quarter of a turn
    sc.play(PhaseFlow(square, turn).duration(PI / 2.0));
    assert!((sc.time() - PI / 2.0).abs() < 1e-5);
    let now = sc.get(square);
    assert!((now.center() - UP * 2.0).length() < 1e-3);
    let want = Vec3::new(-before.y, before.x, 0.0);
    assert!((now.points[0] - want).length() < 1e-3);
    // and back, in half the time
    sc.play(PhaseFlow(square, turn).speed(-2.0).duration(PI / 4.0));
    assert!((sc.get(square).points[0] - before).length() < 1e-3);
}

#[test]
fn in_the_coordinates_of_some_axes() {
    let mut sc = scene();
    let axes = Axes()
        .x_range(0.0..=10.0, 1.0)
        .y_range(0.0..=1.0, 1.0)
        .size(5.0, 2.0);
    let axes = sc.add(axes);
    let place = sc.get(axes).c2p(1.0, 0.5);
    let dot = sc.add(Dot(place));
    let linked = sc.add(Dot(ORIGIN).pin(axes.at(2.0, 0.5)));
    let grow = |x: f32, _: f32| (x, 0.0);
    sc.play((
        axes.phase_flow(dot, grow).whole(),
        axes.phase_flow(linked, grow).whole(),
    ));
    let e = std::f32::consts::E;
    let place = |x: f32| sc.get(axes).c2p(x, 0.5);
    assert!((sc.get(dot).center() - place(e)).length() < 1e-3);
    assert!((sc.get(linked).center() - place(2.0 * e)).length() < 1e-3);
    // only moved
    assert!((sc.get(dot).width() - Dot(ORIGIN).build().width()).abs() < 1e-5);
}

#[test]
fn each_member_and_each_dot_on_its_own() {
    let mut sc = scene();
    let pair = sc.add(vgroup![
        Square(0.2).shift(RIGHT),
        Square(0.2).shift(RIGHT * 2.0)
    ]);
    let dots = sc.add(Dots([RIGHT, RIGHT * 2.0]));
    let away = |x: f32, _: f32| (0.0, x);
    sc.play((PhaseFlow(pair, away).whole(), PhaseFlow(dots, away)));
    for (i, x) in [1.0, 2.0].into_iter().enumerate() {
        let want = Vec3::new(x, x, 0.0);
        assert!((sc.get(pair).children[i].center() - want).length() < 1e-4);
        assert!((sc.get(dots).points[i] - want).length() < 1e-4);
    }
}

#[test]
fn the_dots_keep_their_colors() {
    let mut sc = scene();
    let colors = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    let dots = sc.add(Dots([LEFT, ORIGIN, RIGHT]).fill(colors, 1.0));
    sc.play(PhaseFlow(dots, |x, y| (y + 3.0, x)).duration(2.0));
    let want = Paint::per_point([RED, RED.lerp(BLUE, 0.5), BLUE]);
    assert_eq!(sc.get(dots).fill.paint, want);
}

#[test]
fn lorenz_goes_smoothly() {
    let lorenz =
        |x: f32, y: f32, z: f32| (10.0 * (y - x), x * (28.0 - z) - y, x * y - 8.0 / 3.0 * z);
    let mut sc = scene();
    let axes = Axes3D()
        .x_range(-20.0..=20.0, 10.0)
        .y_range(-30.0..=30.0, 10.0);
    let axes = sc.add(axes.z_range(0.0..=50.0, 10.0));
    let dot = sc.add(Dot3D(ORIGIN).pin(axes.at(1.0, 1.0, 20.0)));
    sc.play(axes.phase_flow(dot, lorenz).whole().duration(10.0));
    let tl = sc.finish();
    let at = |i: i32| tl.eval_item(dot, i as f32 / 60.0).unwrap().center();
    let steps: Vec<Vec3> = (0..599).map(|i| at(i + 1) - at(i)).collect();
    let bend = steps
        .windows(2)
        .map(|w| (w[1] - w[0]).length())
        .fold(0.0, f32::max);
    assert!(steps.iter().all(|s| s.is_finite() && s.length() < 1.2));
    assert!(bend < 0.35, "{bend}");
}

#[test]
#[should_panic(expected = "at least one color")]
fn without_colors() {
    let _ = VectorField(turn).colorscale(Vec::<Color>::new());
}

#[test]
#[should_panic(expected = "from 1 to")]
fn without_arrows() {
    let _ = VectorField(turn).count([0, 3]);
}
