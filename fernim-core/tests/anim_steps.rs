//! The steps of `.anim()` that place an item, give it a size or an opacity, or take it to
//! how a function leaves it.

use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

/// The state of a new `v` after `play`, at each quarter of it.
fn played<I: IntoItem<Item = VItem>>(
    v: I,
    play: impl FnOnce(AnimBuilder<VItem>) -> AnimBuilder<VItem>,
) -> [VItem; 5] {
    let mut sc = scene();
    let h = sc.add(v.into_item());
    sc.play(play(h.anim()).rate(linear));
    let end = sc.get(h).clone();
    let tl = sc.finish();
    let states = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| tl.eval_item(h, t).unwrap());
    assert_eq!(states[4], end);
    states
}

// ---- Places ----

#[test]
fn to_edge_goes_straight_to_where_the_item_would_be() {
    let square = Square::new(1.0).build();
    let mut want = square.clone();
    want.root_mut().to_edge(UL, 0.5);
    let states = played(square, |b| b.to_edge(UL, 0.5));
    for (v, a) in states.iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        near(v.center(), want.center() * a);
    }
}

#[test]
fn to_edge_counts_the_steps_before() {
    let v = &played(Square::new(1.0), |b| b.scale(2.0).to_edge(UP, 0.5))[4];
    assert!((v.top().y - (4.0 - 0.5)).abs() < 1e-4);
    let v = &played(Square::new(1.0), |b| b.to_edge(UP, 0.5).shift(DOWN))[4];
    assert!((v.top().y - (4.0 - 1.5)).abs() < 1e-4);
}

#[test]
fn to_edge_of_a_vertical_frame() {
    let mut sc = Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..Default::default()
    });
    let square = sc.add(Square::new(1.0));
    let frame = sc.frame();
    sc.play(square.anim().to_edge_of(frame, RIGHT, 0.5));
    let right = sc.get(square).right().x;
    assert!((right - (frame.width() / 2.0 - 0.5)).abs() < 1e-4);
}

#[test]
fn to_edge_follows_the_arc() {
    let straight = &played(Square::new(1.0), |b| b.to_edge(RIGHT, 0.5))[2];
    let bent = &played(Square::new(1.0), |b| b.to_edge(RIGHT, 0.5).path_arc(PI))[2];
    let (x, y) = (straight.center().x, bent.center().y);
    // half a turn: as far below as half of the way
    assert!((bent.center().x - x).abs() < 1e-4 && (y + x).abs() < 1e-4);
}

#[test]
fn next_to_everything_that_it_takes() {
    let next_to = |near: fn(&mut Scene) -> Target<VItem>| {
        let mut sc = scene();
        let near = near(&mut sc);
        let dot = sc.add(Dot::new(DOWN * 3.0).radius(0.1));
        sc.play(dot.anim().next_to(near, RIGHT, 0.5));
        sc.get(dot).center()
    };
    near(
        next_to(|sc| sc.add(Square::new(2.0)).into_target()),
        RIGHT * 1.6,
    );
    near(
        next_to(|sc| {
            let g = vgroup![Square::new(2.0), Circle::new(1.0).shift(UP * 3.0)];
            sc.add(g).part(&[1])
        }),
        RIGHT * 1.6 + UP * 3.0,
    );

    let dot = || Dot::new(DOWN * 3.0).radius(0.1);
    let v = &played(dot(), |b| b.next_to(&Square::new(2.0), RIGHT, 0.5))[4];
    near(v.center(), RIGHT * 1.6);
    let v = &played(dot(), |b| b.next_to((1.0, 0.0), RIGHT, 0.5))[4];
    near(v.center(), RIGHT * 1.6);

    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(dot());
    sc.play(dot.anim().next_to(axes.at(1.0, 0.0), RIGHT, 0.5));
    near(sc.get(dot).center(), RIGHT * 1.6);
}

#[test]
fn next_to_something_that_moves_goes_to_where_it_was() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let dot = sc.add(Dot::new(DOWN * 3.0).radius(0.1));
    sc.play((
        square.anim().shift(UP),
        dot.anim().next_to(square, RIGHT, 0.5),
    ));
    near(sc.get(dot).center(), RIGHT * 1.6);
}

#[test]
fn next_to_in_a_succession_and_after_a_change_of_size() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let ball = sc.add(Circle::new(1.0).shift(DOWN * 3.0));
    sc.play(Succession((
        ball.anim().shift(LEFT),
        ball.anim().scale(0.5).next_to(square, LEFT, 0.5),
    )));
    near(sc.get(ball).center(), LEFT * 2.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn next_to_an_item_of_another_scene_panics() {
    let other = scene().add(Square::new(1.0));
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    sc.play(dot.anim().next_to(other, UP, 0.1));
}

#[test]
fn a_placed_graph_is_still_sampled() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let curve = sc.add(axes.plot(|x| x * 0.5));
    sc.play(curve.anim().to_edge(UP, 0.5).next_to(ORIGIN, UP, 1.0));
    // a line through many points, not the old one stretched
    let points = sc.get(curve).root().points.len();
    sc.play(axes.anim().x_range(-1.0..=1.0, 1.0));
    assert_eq!(sc.get(curve).root().points.len(), points);
    assert!((sc.get(curve).root().height() - 1.0).abs() < 1e-3);
}

// ---- Sizes ----

#[test]
fn width_and_height_keep_the_proportions_and_the_center() {
    let bar = || Rectangle::new(4.0, 1.0).shift(UP);
    let states = played(bar(), |b| b.fit_width(2.0));
    for (v, w) in states.iter().zip([4.0, 3.5, 3.0, 2.5, 2.0]) {
        assert!((v.width() - w).abs() < 1e-4);
        assert!((v.height() - w / 4.0).abs() < 1e-4);
        near(v.center(), UP);
    }
    let v = &played(bar(), |b| b.scale(3.0).fit_height(0.5))[4];
    assert!((v.width() - 2.0).abs() < 1e-4);
}

#[test]
fn what_has_no_size_stays() {
    let line = Line::new(DOWN, UP).build();
    assert_eq!(played(line.clone(), |b| b.fit_width(3.0))[4], line);
}

// ---- Style ----

#[test]
fn stroke_and_fill_at_once() {
    let [start, _, half, _, end] = played(Circle::new(1.0).fill(RED, 1.0), |b| {
        b.stroke(BLUE, 9.0).fill(GREEN, 0.5)
    });
    assert_eq!(end.stroke, Stroke::new(BLUE, 9.0));
    assert_eq!(end.fill, Fill::new(GREEN, 0.5));
    assert_eq!(half.stroke.width, (start.stroke.width + 9.0) / 2.0);
    assert_eq!(half.fill.opacity, 0.75);
}

#[test]
fn opacity_of_the_whole_family() {
    let group = vgroup![
        Square::new(1.0).fill(RED, 0.8),
        Circle::new(1.0),
        Square::new(1.0).fill(RED, 0.2).backdrop(BLACK, 8.0),
    ];
    let [_, _, half, _, end] = played(group, |b| b.opacity(0.4));
    for v in &end.children {
        assert_eq!(v.stroke.paint, Color(1.0, 1.0, 1.0, 0.4).into());
    }
    assert!((half.children[0].stroke.paint.color().3 - 0.7).abs() < 1e-6);
    assert!((half.children[0].fill.opacity - 0.6).abs() < 1e-6);
    let fills = [0, 1, 2].map(|i| end.children[i].fill.opacity);
    assert_eq!(fills, [0.4, 0.0, 0.4]);
    let backdrop = end.children[2].backdrop.as_ref().unwrap();
    assert_eq!(backdrop.paint.color().3, 0.4);
}

#[test]
fn opacity_keeps_the_differences_of_a_gradient() {
    let clear = |c: Color, a| Color(c.0, c.1, c.2, a);
    let paint = |k: f32| Paint::per_point([clear(RED, 0.2 * k), clear(BLUE, 0.8 * k)]);
    let line = Line::new(LEFT, RIGHT).stroke(paint(1.0), 4.0);
    let v = &played(line, |b| b.opacity(0.4))[4];
    let alphas = |p: &Paint| match p {
        Paint::PerPoint(colors) => colors.iter().map(|c| c.3).collect::<Vec<_>>(),
        _ => panic!("another kind of paint"),
    };
    let (got, want) = (alphas(&v.stroke.paint), alphas(&paint(0.5)));
    assert_eq!(got.len(), want.len());
    for (got, want) in got.iter().zip(want) {
        assert!((got - want).abs() < 1e-6);
    }
}

#[test]
fn a_stroke_comes_back_after_no_opacity() {
    let mut sc = scene();
    let square = sc.add(Square::new(1.0).stroke(BLUE, 4.0));
    sc.play(square.anim().opacity(0.0));
    assert_eq!(sc.get(square).stroke.paint.color().3, 0.0);
    sc.play(square.anim().opacity(1.0));
    assert_eq!(sc.get(square).stroke.paint, BLUE.into());
}

#[test]
fn opacity_after_a_color() {
    let v = &played(Square::new(1.0), |b| b.color(RED).opacity(0.5))[4];
    let Color(r, g, b, a) = v.stroke.paint.color();
    assert_eq!(Color(r, g, b, 1.0), RED);
    assert_eq!(a, 0.5);
}

// ---- To how a function leaves it ----

#[test]
fn to_ends_where_the_function_leaves_it_and_goes_straight() {
    let square = Square::new(1.0).build();
    let edit = |v: &mut VItem| {
        v.shift(RIGHT * 2.0).fill(BLUE, 0.6);
    };
    let mut want = square.clone();
    edit(&mut want);
    let states = played(square.clone(), |b| b.to(edit));
    assert_eq!(states[0], square);
    assert_eq!(states[4], want);
    near(states[1].center(), RIGHT * 0.5);
    assert!((states[2].fill.opacity - 0.3).abs() < 1e-6);
}

#[test]
fn to_takes_its_turn_in_the_chain() {
    let v = &played(Square::new(1.0), |b| {
        b.shift(RIGHT)
            .to(|v| {
                let c = v.center();
                v.scale_about(3.0, c).move_to(c * 2.0);
            })
            .shift(UP)
    })[4];
    near(v.center(), RIGHT * 2.0 + UP);
    assert!((v.width() - 3.0).abs() < 1e-4);
}

#[test]
fn a_turn_shrinks_midway_only_in_a_function() {
    let turned = &played(Square::new(2.0), |b| b.rotate(PI))[2];
    assert!((turned.width() - 2.0).abs() < 1e-3);
    let in_a_function = &played(Square::new(2.0), |b| {
        b.to(|v| {
            v.rotate_about(PI, ORIGIN);
        })
    })[2];
    assert!(in_a_function.width() < 1e-3);
}

#[test]
fn to_works_on_items_that_are_not_vitems() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(1.0));
    let axes = sc.add(Axes::new());
    sc.play((
        x.anim().to(|x| x.value *= 5.0).rate(linear),
        axes.anim().to(|axes| {
            axes.root_mut().shift(UP);
        }),
    ));
    assert_eq!(sc.value(x), 5.0);
    near(sc.get(axes).c2p(0.0, 0.0), UP);
    assert_eq!(sc.finish().eval_item(x, 0.5).unwrap().value(), 3.0);
}

#[test]
fn other_points_change_all_at_once_at_the_end() {
    let square = Square::new(1.0).build();
    let states = played(square.clone(), |b| {
        b.to(|v| *v = Triangle::new(1.0).build())
    });
    assert_eq!(states[3], square);
    assert_eq!(states[4], Triangle::new(1.0).build());
}

/// A rate that ends where it began leaves the item as it was.
#[test]
fn a_rate_that_returns() {
    let mut sc = scene();
    let square = sc.add(Square::new(1.0));
    let before = sc.get(square).clone();
    sc.play(
        square
            .anim()
            .to_edge(UP, 0.5)
            .fit_width(3.0)
            .to(|v| {
                v.shift(LEFT);
            })
            .rate(there_and_back),
    );
    near(sc.get(square).center(), before.center());
    assert!((sc.get(square).width() - 1.0).abs() < 1e-5);
}
