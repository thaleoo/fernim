use fernim_core::item::{RenderList, align_vitems};
use fernim_core::prelude::*;

#[test]
fn a_color_is_a_paint() {
    assert_eq!(Paint::from(RED), Paint::Solid(RED));
    assert_eq!(Paint::from(RED).color(), RED);

    let direct = Square::new(1.0).stroke(BLUE, 3.0).fill(RED, 0.5).build();
    let paints = Square::new(1.0)
        .stroke(Paint::Solid(BLUE), 3.0)
        .fill(Paint::Solid(RED), 0.5)
        .build();
    assert_eq!(direct, paints);
    assert_eq!(direct.stroke, Stroke::new(BLUE, 3.0));
    assert_eq!(direct.fill, Fill::new(RED, 0.5));
}

#[test]
fn defaults() {
    let v = VItem::empty();
    assert_eq!(v.stroke, Stroke::default());
    assert_eq!(v.fill, Fill::default());
    assert_eq!(v.stroke, Stroke::new(WHITE, 4.0));
    assert_eq!(v.fill, Fill::new(TRANSPARENT, 0.0));
    assert_eq!((v.stroke.cap, v.stroke.join), (Cap::Round, Join::Round));
    assert_eq!(v.fill.rule, FillRule::NonZero);
}

#[test]
fn solid_paints_blend_like_colors() {
    let (a, b) = (Color(0.1, 0.7, 0.3, 0.2), Color(0.9, 0.2, 0.6, 1.0));
    for t in [-0.2, 0.0, 0.3, 0.5, 1.0, 1.1] {
        let paint = Paint::from(a).lerp(&Paint::from(b), t);
        assert_eq!(paint, Paint::Solid(a.lerp(b, t)));
    }
}

#[test]
fn scaling_alpha_leaves_the_channels() {
    let mut paint = Paint::from(Color(0.1, 0.7, 0.3, 0.5));
    paint.scale_alpha(0.5);
    assert_eq!(paint.color(), Color(0.1, 0.7, 0.3, 0.25));
    // not clamped
    paint.scale_alpha(8.0);
    assert_eq!(paint.color(), Color(0.1, 0.7, 0.3, 2.0));
}

#[test]
fn invisible_paint_is_no_stroke() {
    let clear = Color(1.0, 0.0, 0.0, 0.0);
    assert!(Paint::from(RED).is_visible());
    assert!(!Paint::from(clear).is_visible());

    let mut v = Square::new(1.0).stroke(RED, 4.0).fill(RED, 1.0).build();
    assert!(v.has_stroke() && v.has_fill());
    v.root_mut().stroke(clear, 4.0).fill(clear, 1.0);
    assert!(!v.has_stroke() && !v.has_fill());
    v.root_mut().stroke(RED, 0.0).fill(RED, 0.0);
    assert!(!v.has_stroke() && !v.has_fill());
}

/// A square with a style that has nothing in common with the default one.
fn fancy() -> VItem {
    let mut v = Square::new(2.0).stroke(RED, 7.0).fill(BLUE, 0.6).build();
    v.stroke.cap = Cap::Butt;
    v.stroke.join = Join::Bevel;
    v.fill.rule = FillRule::EvenOdd;
    v
}

#[test]
fn match_style_copies_cap_and_join() {
    let like = fancy();
    let mut v = Circle::new(1.0).build();
    v.match_style(&like);
    assert_eq!(v.stroke, like.stroke);
    assert_eq!(v.fill.paint, like.fill.paint);
    assert_eq!(v.fill.opacity, like.fill.opacity);
    assert_eq!(v.fill.rule, FillRule::NonZero, "each item keeps its rule");
}

#[test]
fn an_animated_match_style_copies_cap_and_join() {
    let like = fancy();
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add(Circle::new(1.0));
    sc.play(h.anim().match_style(&like));
    let v = sc.get(h);
    assert_eq!(v.stroke, like.stroke);
    assert_eq!(v.fill.rule, FillRule::NonZero);
    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 0.0).unwrap().stroke.cap, Cap::Round);
}

#[test]
fn interpolating_takes_the_cap_and_join_of_the_target() {
    let (a, b) = (Square::new(1.0).build(), fancy());
    let caps = |t| {
        let v = a.interpolate(&b, t);
        (v.stroke.cap, v.stroke.join)
    };
    assert_eq!(caps(0.0), (Cap::Round, Join::Round));
    assert_eq!(caps(0.1), (Cap::Butt, Join::Bevel));
    assert_eq!(caps(1.0), (Cap::Butt, Join::Bevel));
}

#[test]
fn setting_paint_and_width_keeps_the_rest() {
    let mut v = fancy();
    v.root_mut().stroke(GREEN, 1.0).fill(GREEN, 1.0);
    assert_eq!((v.stroke.cap, v.stroke.join), (Cap::Butt, Join::Bevel));
    assert_eq!(v.fill.rule, FillRule::EvenOdd);
}

#[test]
fn numbers_that_appear_have_the_cap_and_join_of_the_others() {
    let number = |v: f64, _: usize| Square::new(0.1 + 0.001 * v as f32).build();
    let mut sc = Scene::new(SceneConfig::default());
    let line = sc.add(NumberLine::new().range(0.0..=4.0, 1.0).numbers_with(number));
    sc.play(line.anim().match_style(&fancy()));
    sc.play(line.anim().range(0.0..=8.0, 1.0));
    let numbers = &sc.get(line).root().children[2].children;
    assert_eq!(numbers.len(), 9);
    for n in numbers {
        assert_eq!(n.stroke, fancy().stroke);
    }
}

// ---- gradients ----

/// The ends and stops of a linear gradient.
fn linear_parts(p: &Paint) -> (Vec3, Vec3, Vec<(f32, Color)>) {
    match p {
        Paint::Linear { from, to, stops } => (*from, *to, stops.to_vec()),
        p => panic!("not a linear gradient: {p:?}"),
    }
}

fn point_colors(p: &Paint) -> Vec<Color> {
    match p {
        Paint::PerPoint(colors) => colors.to_vec(),
        p => panic!("not a color per point: {p:?}"),
    }
}

/// The color of a linear gradient at `t`.
fn color_at(p: &Paint, t: f32) -> Color {
    let (_, _, stops) = linear_parts(p);
    let next = stops.partition_point(|s| s.0 <= t);
    if next == 0 || next == stops.len() {
        return stops[next.min(stops.len() - 1)].1;
    }
    let (a, b) = (stops[next - 1], stops[next]);
    a.1.lerp(b.1, (t - a.0) / (b.0 - a.0))
}

/// The color at a fraction `s` of a stroke.
fn color_along(colors: &[Color], s: f32) -> Color {
    let x = s * (colors.len() - 1) as f32;
    let i = (x as usize).min(colors.len().saturating_sub(2));
    colors[i].lerp(colors[(i + 1).min(colors.len() - 1)], x - i as f32)
}

#[track_caller]
fn assert_color(a: Color, b: Color, tolerance: f32) {
    let far = a
        .to_array()
        .into_iter()
        .zip(b.to_array())
        .map(|(x, y)| x - y);
    let far = far.fold(0.0, |m: f32, d| m.max(d.abs()));
    assert!(far <= tolerance, "{a:?} is not {b:?}");
}

#[track_caller]
fn assert_near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

fn red_to_blue() -> Paint {
    Paint::gradient(LEFT, RIGHT, [RED, BLUE])
}

#[test]
fn linear_cleans_its_stops() {
    let paint = Paint::linear(
        LEFT,
        RIGHT,
        [
            (0.7, BLUE),
            (f32::NAN, WHITE),
            (-3.0, RED),
            (f32::INFINITY, WHITE),
            (0.7, GREEN),
            (9.0, YELLOW),
        ],
    );
    let (from, to, stops) = linear_parts(&paint);
    assert_eq!((from, to), (LEFT, RIGHT));
    assert_eq!(
        stops,
        [(0.0, RED), (0.7, BLUE), (0.7, GREEN), (1.0, YELLOW)]
    );

    for none in [
        Paint::linear(LEFT, RIGHT, []),
        Paint::linear(LEFT, RIGHT, [(f32::NAN, RED)]),
        Paint::gradient(LEFT, RIGHT, Vec::<Color>::new()),
        Paint::per_point(Vec::<Color>::new()),
    ] {
        assert_eq!(none, Paint::Solid(TRANSPARENT));
    }
}

#[test]
fn gradient_spreads_its_colors() {
    let (_, _, stops) = linear_parts(&Paint::gradient(LEFT, RIGHT, [RED, GREEN, BLUE]));
    assert_eq!(stops, [(0.0, RED), (0.5, GREEN), (1.0, BLUE)]);
    let (_, _, stops) = linear_parts(&Paint::gradient(LEFT, RIGHT, [RED]));
    assert_eq!(stops, [(0.0, RED)]);
}

#[test]
fn gradient_ends_can_be_pairs() {
    let (from, to) = (Vec3::new(-1.0, 0.5, 0.0), Vec3::new(2.0, 0.0, 0.0));
    let colors = [RED, BLUE];
    assert_eq!(
        Paint::gradient((-1.0, 0.5), (2.0, 0.0), colors),
        Paint::gradient(from, to, colors)
    );
    let stops = [(0.0, RED), (0.3, BLUE)];
    let paint = Paint::linear((-1.0, 0.5), to, stops);
    assert_eq!(linear_parts(&paint), (from, to, stops.to_vec()));
}

#[test]
fn a_gradient_is_visible_if_some_color_is() {
    let clear = Color(1.0, 0.0, 0.0, 0.0);
    assert!(Paint::gradient(LEFT, RIGHT, [clear, RED]).is_visible());
    assert!(!Paint::gradient(LEFT, RIGHT, [clear, clear]).is_visible());
    assert!(Paint::per_point([clear, RED]).is_visible());
    assert_eq!(Paint::per_point([GREEN, RED]).color(), GREEN);

    // only the first color fills a region
    let mut v = Square::new(1.0)
        .fill(Paint::per_point([clear, RED]), 1.0)
        .build();
    assert!(!v.has_fill());
    v.root_mut().fill(Paint::per_point([RED, clear]), 1.0);
    assert!(v.has_fill());
}

#[test]
fn gradient_ends_move_with_the_item() {
    let mut v = Square::new(2.0)
        .fill(red_to_blue(), 1.0)
        .stroke(red_to_blue(), 4.0)
        .backdrop(red_to_blue(), 8.0)
        .build();
    v.root_mut()
        .shift(UP)
        .scale_about(2.0, UP)
        .root_mut()
        .rotate_about(PI / 2.0, UP);
    let backdrop = v.backdrop.clone().unwrap().paint;
    for paint in [&v.fill.paint, &v.stroke.paint, &backdrop] {
        let (from, to, _) = linear_parts(paint);
        assert_near(from, UP + DOWN * 2.0);
        assert_near(to, UP + UP * 2.0);
    }
    // in the children too
    let g = vgroup![Square::new(1.0).fill(red_to_blue(), 1.0)];
    let g = g.next_to(RIGHT * 3.0, RIGHT, 0.5);
    let (from, _, _) = linear_parts(&g.children[0].fill.paint);
    assert_near(from, RIGHT * 4.0 + LEFT);
}

#[test]
fn gradient_ends_follow_the_axes() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = sc.add(Axes::new());
    let sq = sc.add(Square::new(2.0).fill(red_to_blue(), 1.0));
    sc.attach(sq, axes);
    // these are drawn again when the range changes, and not stretched
    let curve = sc.add(axes.plot(|x| x.sin()).stroke(red_to_blue(), 4.0));
    let half = sc.add(axes.plot(|x| x.cos()).stroke(red_to_blue(), 4.0));
    let (from, to, _) = linear_parts(&sc.get(curve).root().stroke.paint);
    assert_eq!((from, to), (LEFT, RIGHT), "points of the scene");
    sc.play((axes.anim().shift(UP), half.anim().shift(RIGHT)));
    sc.play(axes.anim().x_range(-2.0..=10.0, 1.0));
    let at = |x| sc.get(axes).c2p(x, 0.0);
    let ends = |v: &Paint| {
        let (from, to, _) = linear_parts(v);
        (from, to)
    };
    for paint in [&sc.get(sq).fill.paint, &sc.get(curve).root().stroke.paint] {
        let (from, to) = ends(paint);
        assert_near(from, at(-1.0));
        assert_near(to, at(1.0));
    }
    let (from, _) = ends(&sc.get(half).root().stroke.paint);
    assert_near(from, at(0.0));
}

#[test]
fn solid_to_gradient_starts_and_ends_exact() {
    let solid = Paint::from(Color(0.1, 0.7, 0.3, 0.2));
    let others = [
        red_to_blue(),
        Paint::linear(UP, DOWN, [(0.2, GREEN), (0.3, RED), (0.9, WHITE)]),
        Paint::per_point([RED, GREEN, BLUE]),
        Paint::per_point([YELLOW]),
        solid,
    ];
    for a in &others {
        for b in &others {
            assert_eq!(&a.lerp(b, 0.0), a);
            assert_eq!(&a.lerp(b, 1.0), b);
        }
    }
}

#[test]
fn a_solid_blends_as_a_gradient_of_one_color() {
    let c = Color(0.1, 0.7, 0.3, 0.2);
    let mid = Paint::from(c).lerp(&red_to_blue(), 0.25);
    let (from, to, stops) = linear_parts(&mid);
    assert_eq!((from, to), (LEFT, RIGHT));
    assert_eq!(stops, [(0.0, c.lerp(RED, 0.25)), (1.0, c.lerp(BLUE, 0.25))]);
    let mid = Paint::per_point([RED, BLUE]).lerp(&c.into(), 0.25);
    assert_eq!(point_colors(&mid), [RED.lerp(c, 0.25), BLUE.lerp(c, 0.25)]);
}

#[test]
fn gradients_of_two_and_three_stops_blend() {
    let a = Paint::linear(LEFT, RIGHT, [(0.1, RED), (1.0, BLUE)]);
    let b = Paint::linear(UP, DOWN, [(0.0, GREEN), (0.4, WHITE), (0.8, YELLOW)]);
    let mid = a.lerp(&b, 0.5);
    let (from, to, stops) = linear_parts(&mid);
    assert_near(from, (LEFT + UP) / 2.0);
    assert_near(to, (RIGHT + DOWN) / 2.0);
    assert!(stops.windows(2).all(|w| w[0].0 <= w[1].0));
    for t in [0.0, 0.1, 0.25, 0.4, 0.5, 0.8, 0.9, 1.0] {
        let want = color_at(&a, t).lerp(color_at(&b, t), 0.5);
        assert_color(color_at(&mid, t), want, 1e-5);
    }
}

#[test]
fn hard_edges_stay_hard_while_blending() {
    let a = Paint::linear(LEFT, RIGHT, [(0.5, RED), (0.5, BLUE)]);
    let mid = a.lerp(&Paint::gradient(LEFT, RIGHT, [WHITE, WHITE]), 0.5);
    let near = |t: f32| color_at(&mid, t);
    assert_color(near(0.499), RED.lerp(WHITE, 0.5), 1e-5);
    assert_color(near(0.501), BLUE.lerp(WHITE, 0.5), 1e-5);
}

#[test]
fn colors_per_point_blend_one_to_one_or_resampled() {
    let a = Paint::per_point([RED, GREEN, BLUE]);
    let b = Paint::per_point([WHITE, BLACK, YELLOW]);
    assert_eq!(
        point_colors(&a.lerp(&b, 0.25)),
        [
            RED.lerp(WHITE, 0.25),
            GREEN.lerp(BLACK, 0.25),
            BLUE.lerp(YELLOW, 0.25)
        ]
    );
    // the shorter one is black, gray, white
    let short = Paint::per_point([BLACK, WHITE]);
    let gray = Color(0.5, 0.5, 0.5, 1.0);
    for (x, y, t) in [(&a, &short, 0.25), (&short, &a, 0.75)] {
        let mid = point_colors(&x.lerp(y, t));
        assert_eq!(mid.len(), 3);
        assert_color(mid[1], GREEN.lerp(gray, 0.25), 1e-6);
    }
    let one = Paint::per_point([YELLOW]);
    assert_color(
        point_colors(&one.lerp(&a, 0.5))[2],
        YELLOW.lerp(BLUE, 0.5),
        1e-6,
    );
}

#[test]
fn linear_and_per_point_go_through_the_mean_color() {
    // black over a fourth and white over the rest: 0.75
    let linear = Paint::linear(LEFT, RIGHT, [(0.25, BLACK), (0.25, WHITE)]);
    // from black to white: 0.5
    let points = Paint::per_point([BLACK, WHITE]);
    let colors = |p: &Paint| match p {
        Paint::Solid(c) => vec![*c],
        Paint::PerPoint(c) => c.to_vec(),
        p => linear_parts(p).2.iter().map(|s| s.1).collect(),
    };
    let gray = Color(0.625, 0.625, 0.625, 1.0);
    for (a, b) in [(&linear, &points), (&points, &linear)] {
        for t in [0.4999, 0.5, 0.5001] {
            for c in colors(&a.lerp(b, t)) {
                assert_color(c, gray, 1e-3);
            }
        }
    }
}

#[test]
fn overshooting_blends_stay_in_order_and_finite() {
    let bad = Paint::Linear {
        from: ORIGIN,
        to: ORIGIN,
        stops: [(0.9, RED), (f32::NAN, GREEN), (0.1, BLUE)].into(),
    };
    let empty = Paint::Linear {
        from: LEFT,
        to: RIGHT,
        stops: [].into(),
    };
    let all = [
        RED.into(),
        red_to_blue(),
        Paint::linear(UP, DOWN, [(0.2, GREEN), (0.3, RED), (0.9, WHITE)]),
        Paint::per_point([RED, GREEN, BLUE]),
        Paint::per_point([RED]),
        Paint::PerPoint([].into()),
        empty,
    ];
    for t in [-0.3, 0.2, 0.8, 1.3] {
        for a in &all {
            for b in &all {
                match a.lerp(b, t) {
                    Paint::Linear { from, to, stops } => {
                        assert!(from.is_finite() && to.is_finite());
                        assert!(stops.windows(2).all(|w| w[0].0 <= w[1].0));
                        assert!(stops.iter().all(|s| (0.0..=1.0).contains(&s.0)));
                        assert!(
                            stops
                                .iter()
                                .all(|s| s.1.to_array().iter().all(|c| c.is_finite()))
                        );
                    }
                    Paint::PerPoint(c) => {
                        assert!(c.iter().all(|c| c.to_array().iter().all(|c| c.is_finite())));
                    }
                    p => assert!(p.color().to_array().iter().all(|c| c.is_finite())),
                }
            }
        }
        // stops out of order are put in order
        let (_, _, stops) = linear_parts(&bad.lerp(&red_to_blue(), t));
        assert!(stops.windows(2).all(|w| w[0].0 <= w[1].0));
    }
}

#[test]
fn fades_fade_gradients() {
    let half = Color(0.0, 1.0, 0.0, 0.5);
    let mut sc = Scene::new(SceneConfig::default());
    let v = Square::new(1.0)
        .stroke(Paint::gradient(LEFT, RIGHT, [RED, half]), 4.0)
        .backdrop(Paint::per_point([BLACK, half]), 9.0);
    let h = sc.add_hidden(v);
    sc.play(FadeIn::new(h).rate(linear));
    let tl = sc.finish();
    let v = tl.eval_item(h, 0.5).unwrap();
    let (_, _, stops) = linear_parts(&v.stroke.paint);
    assert_eq!(stops.iter().map(|s| s.1.3).collect::<Vec<_>>(), [0.5, 0.25]);
    let back = point_colors(&v.backdrop.as_ref().unwrap().paint);
    assert_eq!(back.iter().map(|c| c.3).collect::<Vec<_>>(), [0.5, 0.25]);
    let v = tl.eval_item(h, 0.0).unwrap();
    assert!(!v.has_stroke());
}

#[test]
fn a_moving_gradient_does_not_lag_while_its_color_changes() {
    let mut sc = Scene::new(SceneConfig::default());
    let v = Square::new(2.0).fill(red_to_blue(), 1.0);
    let h = sc.add(v.backdrop(red_to_blue(), 4.0));
    let other = Square::new(1.0)
        .fill(GREEN, 1.0)
        .backdrop(WHITE, 4.0)
        .build();
    sc.play(h.anim().shift(RIGHT * 6.0).match_style(&other).rate(linear));
    let tl = sc.finish();
    let v = tl.eval_item(h, 0.5).unwrap();
    for paint in [&v.fill.paint, &v.backdrop.as_ref().unwrap().paint] {
        let (from, _, _) = linear_parts(paint);
        assert_near(from, RIGHT * 3.0 + LEFT);
    }
    let v = tl.eval_item(h, 1.0).unwrap();
    assert_eq!(v.fill.paint, GREEN.into());
    assert_eq!(v.backdrop, other.backdrop);
}

#[test]
fn a_piece_that_shrinks_away_takes_its_gradient_along() {
    let a = vgroup![Square::new(2.0).fill(red_to_blue(), 1.0)];
    let mut b = a.clone();
    b.children.clear();
    let (a, b) = align_vitems(&a, &b);
    let (from, to, _) = linear_parts(&a.interpolate(&b, 0.5).children[0].fill.paint);
    assert_near(from, LEFT * 0.5);
    assert_near(to, RIGHT * 0.5);
}

// ---- colors along a stroke ----

/// The color of the stroke of `v` at `x` curves from its start.
fn stroke_color(v: &VItem, x: f32) -> Color {
    let s = x / (v.points.len() / 4) as f32;
    match &v.stroke.paint {
        Paint::Along(stops) => {
            let stops = stops.iter().copied();
            color_at(&Paint::linear(LEFT, RIGHT, stops), s)
        }
        paint => color_along(&point_colors(paint), s),
    }
}

/// How many colors the stroke of `v` has.
fn color_count(v: &VItem) -> usize {
    match &v.stroke.paint {
        Paint::Along(stops) => stops.len(),
        paint => point_colors(paint).len(),
    }
}

/// A short piece, a long one and one that bends, with colors along the stroke.
fn uneven_stroke() -> VItem {
    let mut v = VItem::empty();
    v.start_new_path(ORIGIN);
    v.add_line_to(RIGHT * 0.2);
    v.add_line_to(RIGHT * 5.0);
    v.add_cubic_bezier_curve_to(RIGHT * 5.0 + UP, UP * 2.0, LEFT);
    v.finish_path();
    v.stroke.paint = Paint::per_point([RED, GREEN, WHITE, BLUE, BLACK]);
    v
}

/// Compares the colors of `divided` with those of `v` at the same points. The pieces
/// of a curve are all as long as each other.
#[track_caller]
fn assert_same_colors(divided: &VItem, v: &VItem, color: impl Fn(Color) -> Color) {
    let mut first = 0;
    let curves: Vec<_> = divided.points.chunks_exact(4).collect();
    assert!(curves.len() > v.points.len() / 4);
    for (i, c) in v.points.chunks_exact(4).enumerate() {
        let count = 1 + curves[first..].iter().position(|p| p[3] == c[3]).unwrap();
        for j in 0..count {
            for u in [0.25, 0.75] {
                let was = stroke_color(v, i as f32 + (j as f32 + u) / count as f32);
                let is = stroke_color(divided, (first + j) as f32 + u);
                assert_color(is, color(was), 1e-3);
            }
        }
        first += count;
    }
}

#[test]
fn split_keeps_colors_along_the_stroke() {
    let v = uneven_stroke();
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add(v.clone());
    sc.play(h.anim().apply_fn(|p| p));
    assert_same_colors(sc.get(h), &v, |c| c);
    // in a group, as in the item alone
    let g = sc.add(vgroup![v.clone()]);
    sc.play(g.anim().apply_fn(|p| p));
    assert_same_colors(&sc.get(g).children[0], &v, |c| c);
}

/// A change of color after the division starts from the colors where they are.
#[test]
fn a_color_after_a_split_does_not_slide_the_others() {
    let mut v = uneven_stroke();
    v.backdrop = Some(v.stroke.clone());
    let mut like = Square::new(1.0).build();
    like.root_mut().stroke(YELLOW, v.stroke.width);
    like.backdrop = Some(like.stroke.clone());
    let play = |sc: &mut Scene, by_style: bool| {
        let h = sc.add(v.clone());
        let anim = h.anim().apply_fn(|p| p).rate(linear);
        sc.play(if by_style {
            anim.match_style(&like)
        } else {
            anim.stroke_color(YELLOW)
        });
        h
    };
    for by_style in [false, true] {
        let mut sc = Scene::new(SceneConfig::default());
        let h = play(&mut sc, by_style);
        assert_eq!(sc.get(h).stroke.paint, YELLOW.into());
        let tl = sc.finish();
        for t in [0.0, 0.25, 0.5] {
            let divided = tl.eval_item(h, t).unwrap();
            assert_same_colors(&divided, &v, |c| c.lerp(YELLOW, t));
            let mut behind = divided.clone();
            behind.stroke = divided.backdrop.unwrap();
            let t = if by_style { t } else { 0.0 };
            assert_same_colors(&behind, &v, |c| c.lerp(YELLOW, t));
        }
    }
}

#[test]
fn drawing_a_stroke_does_not_slide_its_colors() {
    for colors in [
        vec![RED, BLUE],
        vec![RED, GREEN, BLUE],
        vec![RED, WHITE, GREEN, BLUE, YELLOW, RED],
    ] {
        for item in [
            Line::new(LEFT, RIGHT)
                .stroke(Paint::per_point(colors.clone()), 4.0)
                .build(),
            Square::new(2.0)
                .stroke(Paint::per_point(colors.clone()), 4.0)
                .build(),
        ] {
            let curves = (item.points.len() / 4) as f32;
            let mut sc = Scene::new(SceneConfig::default());
            let h = sc.add_hidden(item);
            sc.play(Create::new(h).rate(linear));
            let tl = sc.finish();
            for t in [0.1, 0.25, 0.4, 0.6, 0.93] {
                let v = tl.eval_item(h, t).unwrap();
                let (x, drawn) = (t * curves, (v.points.len() / 4) as f32);
                // the last curve is only a part of the original
                let part = x - (drawn - 1.0);
                for i in 0..=20 {
                    let s = i as f32 / 20.0;
                    let (i, u) = ((s * drawn).floor().min(drawn - 1.0), s * drawn);
                    let in_whole = if i == drawn - 1.0 {
                        i + (u - i) * part
                    } else {
                        u
                    };
                    let want = color_along(&colors, in_whole / curves);
                    assert_color(stroke_color(&v, u), want, 1e-3);
                }
            }
            assert_eq!(
                point_colors(&tl.eval_item(h, 1.0).unwrap().stroke.paint),
                colors
            );
        }
    }
}

#[test]
fn aligning_keeps_each_color_where_it_was() {
    let paint = || Paint::per_point([RED, GREEN, BLUE, WHITE]);
    let a = Line::new(LEFT, RIGHT).stroke(paint(), 4.0).build();
    let mut b = Annulus::new(1.0, 2.0).stroke(paint(), 4.0).build();
    b.root_mut().rotate_about(2.0, ORIGIN);
    let ring = Circle::new(1.0).stroke(paint(), 4.0).build();
    for (x, y) in [(&a, &b), (&b, &a), (&ring, &b)] {
        let (p, q) = align_vitems(x, y);
        for (old, new) in [(x, &p), (y, &q)] {
            let curves = old.points.len() / 4;
            for i in 0..new.points.len() / 4 {
                // the middle of each new curve, where it is in the old item
                let middle =
                    new.point_from_proportion((i as f32 + 0.5) / (new.points.len() / 4) as f32);
                let (at, far) = (0..=4000)
                    .map(|k| k as f32 / 4000.0)
                    .map(|s| (s, old.point_from_proportion(s).distance(middle)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap();
                assert!(far < 0.01);
                let want = stroke_color(old, at * curves as f32);
                assert_color(stroke_color(new, i as f32 + 0.5), want, 0.01);
            }
            assert!(color_count(new) <= 2 * (new.points.len() / 4) + 4 + 2);
        }
    }
    let (p, _) = align_vitems(&ring, &ring);
    assert_eq!(p, ring, "nothing to do");
}

#[test]
fn colors_of_an_outline_that_is_turned_stay_exact_and_few() {
    // 40 curves and the start of the other one is a third of a turn away
    let colors = [RED, GREEN, BLUE, WHITE, YELLOW, BLACK, GREEN];
    let ring = |turn: f32| {
        let mut v = RegularPolygon::new(40, 1.0).build();
        v.root_mut().stroke(Paint::per_point(colors), 4.0);
        v.root_mut().rotate_about(turn, ORIGIN);
        v
    };
    let (a, b) = (ring(0.0), ring(2.0 * PI / 3.0));
    let (p, q) = align_vitems(&a, &b);
    let curves = q.points.len() / 4;
    assert!(color_count(&q) <= curves + colors.len() + 2);
    assert_eq!(p, a);
    let first = (0..curves).min_by_key(|i| {
        let far = b.points[4 * i].distance(q.points[0]);
        (far * 1e6) as i64
    });
    let first = first.unwrap();
    assert_ne!(first, 0, "it is turned");
    for i in 0..curves {
        for u in [0.001, 0.3, 0.7, 0.999] {
            let old = ((i + first) % curves) as f32 + u;
            let want = color_along(&colors, old / curves as f32);
            assert_color(stroke_color(&q, i as f32 + u), want, 2e-3);
        }
    }

    // halfway, the colors of both at each place
    let mid = p.interpolate(&q, 0.5);
    for x in [0.5, 7.25, 13.4, 26.5, 39.9] {
        let want = stroke_color(&p, x).lerp(stroke_color(&q, x), 0.5);
        assert_color(stroke_color(&mid, x), want, 2e-3);
    }
    assert!(color_count(&mid) <= 2 * (curves + colors.len() + 2));
}

// ---- caps, joins and backdrop ----

#[test]
fn builders_and_items_set_cap_join_and_backdrop() {
    let halo = Stroke::new(BLACK, 9.0);
    let look = |v: &VItem| (v.stroke.cap, v.stroke.join, v.backdrop.clone());
    let want = (Cap::Butt, Join::Miter, Some(halo));
    macro_rules! check {
        ($($builder:expr),+ $(,)?) => {$(
            let v: VItem = $builder.cap(Cap::Butt).join(Join::Miter).backdrop(BLACK, 9.0).into();
            let leaves: Vec<_> = v.family().into_iter().filter(|v| !v.points.is_empty()).collect();
            assert!(!leaves.is_empty());
            assert_eq!(look(leaves[0]), want, "{}", stringify!($builder));
            assert!(leaves.iter().all(|v| v.backdrop == want.2));
        )+};
    }
    let axes = Axes::new();
    check!(
        Arc::new(1.0, 0.0, PI),
        ArcBetweenPoints::new(LEFT, RIGHT, 1.0),
        Circle::new(1.0),
        Line::new(LEFT, RIGHT),
        DashedLine::new(LEFT, RIGHT),
        Polyline::new(vec![LEFT, UP, RIGHT]),
        Polygon::new(vec![LEFT, UP, RIGHT]),
        RegularPolygon::new(5, 1.0),
        Triangle::new(1.0),
        Rectangle::new(2.0, 1.0),
        Square::new(1.0),
        RoundedRectangle::new(2.0, 1.0, 0.2),
        Arrow::new(LEFT, RIGHT),
        ArrowTip::new(),
        Ellipse::new(2.0, 1.0),
        Sector::new(1.0, 0.0, 1.0),
        Annulus::new(1.0, 2.0),
        AnnulusSector::new(1.0, 2.0, 0.0, 1.0),
        ParametricFunction::new(|t| Vec3::new(t, t, 0.0)),
        FunctionGraph::new(f32::sin),
        axes.plot(f32::sin),
        axes.area(f32::sin, 0.0..=1.0),
        axes.riemann(f32::sin, 0.0..=1.0, 3),
        axes.tangent(f32::sin, 1.0),
        axes.vertical_line(1.0, 1.0),
    );
    let mut g = vgroup![Square::new(1.0), vgroup![Circle::new(1.0)]];
    g.cap(Cap::Butt).join(Join::Miter).backdrop(BLACK, 9.0);
    assert!(g.family().into_iter().all(|v| look(v) == want));
    assert_eq!(VItem::empty().backdrop, None);
}

#[test]
fn backdrops_come_before_the_whole_family() {
    let mut g = vgroup![Square::new(1.0).fill(RED, 1.0), Circle::new(1.0)];
    g.children[1].z_index = 3;
    g.root_mut().backdrop(BLACK, 9.0);
    g.add(Square::new(3.0).backdrop(BLACK, 0.0).build());
    g.add(Square::new(3.0).backdrop(TRANSPARENT, 5.0).build());
    let mut out = RenderList::default();
    g.render(&mut out);
    let items = out.items();
    // the root has no points, and two backdrops are not seen
    assert_eq!(items.len(), 2 + 5);
    for (item, child) in items.iter().zip(&g.children[..2]) {
        assert_eq!(item.stroke, Stroke::new(BLACK, 9.0));
        assert_eq!(item.points, child.points);
        assert_eq!(item.z_index, child.z_index);
        assert!(!item.has_fill());
    }
    assert!(items.iter().all(|v| v.backdrop.is_none()));
    assert_eq!(items[3].fill, g.children[0].fill);
}

#[test]
fn a_backdrop_is_part_of_the_style() {
    let like = Square::new(1.0).backdrop(BLACK, 9.0).build();
    let mut v = Circle::new(1.0).build();
    v.match_style(&like);
    assert_eq!(v.backdrop, like.backdrop);

    let plain = Square::new(1.0).build();
    let alpha = |t: f32| {
        let mid = plain.interpolate(&like, t);
        let back = like.interpolate(&plain, 1.0 - t);
        assert_eq!(back.backdrop, mid.backdrop);
        mid.backdrop.map(|b| (b.width, b.paint.color().3))
    };
    assert_eq!(alpha(0.0), None);
    assert_eq!(alpha(0.25), Some((9.0, 0.25)));
    assert_eq!(alpha(1.0), Some((9.0, 1.0)));

    let wide = Square::new(1.0).backdrop(WHITE, 19.0).build();
    let mid = like.interpolate(&wide, 0.5).backdrop.unwrap();
    assert_eq!((mid.width, mid.paint.color().0), (14.0, 0.5));
}

#[test]
fn the_backdrop_appears_with_the_fill() {
    let v = Square::new(2.0).fill(RED, 1.0).backdrop(BLACK, 9.0).build();
    let mut sc = Scene::new(SceneConfig::default());
    let handles = [(); 3].map(|_| sc.add_hidden(v.clone()));
    let [a, b, c] = handles;
    sc.play((
        Create::new(a).rate(linear),
        Write::new(b).rate(linear),
        DrawBorderThenFill::new(c).rate(linear),
    ));
    let tl = sc.finish();
    for h in handles {
        let at = |t: f32| tl.eval_item(h, t).unwrap();
        let alpha = |t: f32| at(t).backdrop.unwrap().paint.color().3;
        assert_eq!(alpha(0.25), 0.0);
        assert_eq!(alpha(0.75), at(0.75).fill.opacity);
        assert_eq!(at(1.0), v);
    }
}

#[test]
fn numbers_take_their_gradients_along() {
    let paint = |c: Vec3| Paint::gradient(c + LEFT * 0.1, c + RIGHT * 0.1, [RED, BLUE]);
    let number = move |_: f64, _: usize| Square::new(0.2).fill(paint(ORIGIN), 1.0).build();
    let mut sc = Scene::new(SceneConfig::default());
    let line = sc.add(NumberLine::new().range(0.0..=4.0, 1.0).numbers_with(number));
    let numbers = |sc: &Scene| sc.get(line).root().children[2].children.clone();
    sc.play(line.anim().range(0.0..=8.0, 1.0).shift(UP));
    assert_eq!(numbers(&sc).len(), 9);
    for n in numbers(&sc) {
        let (from, to, _) = linear_parts(&n.fill.paint);
        assert_near(from, n.center() + LEFT * 0.1);
        assert_near(to, n.center() + RIGHT * 0.1);
    }

    // one over all of them stays where it is
    let wide = Paint::gradient(LEFT * 6.0, RIGHT * 6.0, [GREEN, WHITE]);
    sc.play(line.part(&[2]).anim().fill_color(wide.clone()));
    sc.play(line.anim().range(0.0..=10.0, 1.0));
    assert_eq!(numbers(&sc).len(), 11);
    for n in numbers(&sc) {
        assert_eq!(n.fill.paint, wide);
    }
}

#[test]
fn one_number_takes_its_gradient_along() {
    let number = |_: f64, _: usize| Square::new(0.2).fill(WHITE, 1.0).build();
    let mut sc = Scene::new(SceneConfig::default());
    let numbers = NumberLine::new().range(0.0..=4.0, 1.0).numbers_with(number);
    let line = sc.add(numbers);
    let ends = |c: Vec3| (c + LEFT * 0.1, c + RIGHT * 0.1);
    let (from, to) = ends(sc.get(line).root().children[2].children[3].center());
    let paint = Paint::gradient(from, to, [RED, BLUE]);
    let one = line.part(&[2, 3]).anim().fill_color(paint.clone());
    sc.play(one.stroke_color(paint.clone()));
    sc.play(line.anim().range(0.0..=8.0, 1.0));
    let n = &sc.get(line).root().children[2].children[3];
    let (want_from, want_to) = ends(n.center());
    assert!(want_from.distance(from) > 1.0, "it moves");
    for paint in [&n.fill.paint, &n.stroke.paint] {
        let (from, to, _) = linear_parts(paint);
        assert_near(from, want_from);
        assert_near(to, want_to);
    }
}

#[test]
fn numbers_that_appear_take_a_new_gradient_with_the_same_colors() {
    let at_origin = Paint::gradient(LEFT * 0.1, RIGHT * 0.1, [RED, BLUE]);
    let own = at_origin.clone();
    let number = move |_: f64, _: usize| Square::new(0.2).fill(own.clone(), 1.0).build();
    let wide = Paint::gradient(LEFT * 6.0, RIGHT * 6.0, [RED, BLUE]);
    // moved before or after, and drawn again more than once
    for (before, after) in [(ORIGIN, ORIGIN), (UP, ORIGIN), (ORIGIN, UP)] {
        let mut sc = Scene::new(SceneConfig::default());
        let line = NumberLine::new().range(0.0..=4.0, 1.0);
        let line = sc.add(line.numbers_with(number.clone()));
        sc.play(line.anim().shift(before));
        sc.play(line.part(&[2]).anim().fill_color(wide.clone()));
        sc.play(line.anim().shift(after));
        for (end, count) in [(8.0, 9), (10.0, 11)] {
            sc.play(line.anim().range(0.0..=end, 1.0));
            let numbers = &sc.get(line).root().children[2].children;
            assert_eq!(numbers.len(), count);
            for n in numbers {
                let (from, to, _) = linear_parts(&n.fill.paint);
                assert_near(from, LEFT * 6.0 + after);
                assert_near(to, RIGHT * 6.0 + after);
            }
        }
    }
    // without a new one, those that appear have their own
    let mut sc = Scene::new(SceneConfig::default());
    let line = NumberLine::new().range(0.0..=4.0, 1.0);
    let line = sc.add(line.numbers_with(number));
    sc.play(line.anim().shift(UP).rotate(0.3));
    sc.play(line.anim().range(0.0..=8.0, 1.0));
    for n in &sc.get(line).root().children[2].children {
        let (from, to, _) = linear_parts(&n.fill.paint);
        assert_near((from + to) / 2.0, n.center());
        assert!((from.distance(to) - 0.2).abs() < 1e-4);
    }
}

#[test]
fn a_bad_gradient_stays_in_its_number() {
    let good = (LEFT * 0.1, RIGHT * 0.1);
    let bad = [
        (LEFT * 0.1, RIGHT * f32::NAN),
        (LEFT * 0.1, Vec3::new(f32::INFINITY, 0.0, 0.0)),
        (Vec3::new(f32::NEG_INFINITY, 0.0, 0.0), RIGHT * 0.1),
        (Vec3::NAN, Vec3::NAN),
        (ORIGIN, ORIGIN),
    ];
    for first in bad {
        let number = move |v: f64, _: usize| {
            let (from, to) = if v == 0.0 { first } else { good };
            let paint = Paint::gradient(from, to, [RED, BLUE]);
            let mut n = Square::new(0.2).fill(paint.clone(), 1.0).build();
            n.root_mut().stroke(paint.clone(), 2.0).backdrop(paint, 6.0);
            n
        };
        let check = |line: &NumberLine, count: usize| {
            let numbers = &line.root().children[2].children;
            assert_eq!(numbers.len(), count);
            for n in &numbers[1..] {
                let backdrop = &n.backdrop.as_ref().unwrap().paint;
                for paint in [&n.fill.paint, &n.stroke.paint, backdrop] {
                    let (from, to, _) = linear_parts(paint);
                    let off = ((from + to) / 2.0).distance(n.center());
                    assert!(off < 1e-4, "{first:?}: {from} to {to}");
                    let length = from.distance(to);
                    assert!((length - 0.2).abs() < 1e-4, "{first:?}: {from} to {to}");
                }
            }
        };
        let line = NumberLine::new().range(0.0..=4.0, 1.0).length(6.1);
        let mut line = line.numbers_with(number);
        check(&line, 5);
        // the origin stays, up to the rounding
        line.root_mut().rotate_about(0.3, ORIGIN);
        let mut sc = Scene::new(SceneConfig::default());
        let line = sc.add(line);
        sc.play(line.anim().range(0.0..=8.0, 1.0));
        check(sc.get(line), 9);
        sc.play(line.anim().shift(UP).rotate(0.3));
        sc.play(line.anim().range(0.0..=10.0, 1.0));
        check(sc.get(line), 11);
    }
}

#[test]
fn a_bad_value_stays_in_its_number() {
    type Edit = fn(&mut VItem, f32);
    let edits: [(&str, Edit); 5] = [
        ("width", |n, bad| n.stroke.width = bad),
        ("backdrop", |n, bad| {
            n.backdrop.as_mut().unwrap().width = bad
        }),
        ("opacity", |n, bad| n.fill.opacity = bad),
        ("color", |n, bad| {
            n.fill.paint = Color(bad, 0.5, 0.5, 1.0).into();
            n.stroke.paint = Color(0.5, bad, 0.5, 1.0).into();
        }),
        ("alpha", |n, bad| {
            n.fill.paint = Color(0.5, 0.5, 0.5, bad).into();
        }),
    ];
    for (name, edit) in edits {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            // each has a color, a width and an opacity of its own
            let own = |v: f64| {
                let x = 0.1 + 0.05 * v as f32;
                let mut n = Square::new(0.2).fill(Color(x, 0.0, 0.0, 1.0), x).build();
                n.root_mut().stroke(Color(0.0, x, 0.0, 1.0), 10.0 * x);
                n.root_mut().backdrop(Color(0.0, 0.0, x, 1.0), 20.0 * x);
                n
            };
            let number = move |v: f64, _: usize| {
                let mut n = own(v);
                if v == 0.0 {
                    edit(&mut n, bad);
                }
                n
            };
            let check = |line: &NumberLine, count: usize| {
                let numbers = &line.root().children[2].children;
                assert_eq!(numbers.len(), count);
                for (i, n) in numbers.iter().enumerate().skip(1) {
                    let own = own(i as f64);
                    let style = |v: &VItem| (v.stroke.clone(), v.fill.clone(), v.backdrop.clone());
                    assert_eq!(style(n), style(&own), "{name} {bad}, number {i}");
                }
            };
            let line = NumberLine::new().range(0.0..=4.0, 1.0).numbers_with(number);
            check(&line, 5);
            let mut sc = Scene::new(SceneConfig::default());
            let line = sc.add(line);
            sc.play(line.anim().range(0.0..=8.0, 1.0));
            check(sc.get(line), 9);
        }
    }
}

#[test]
fn numbers_that_appear_have_the_backdrop_of_the_others() {
    let number = |v: f64, _: usize| Square::new(0.1 + 0.001 * v as f32).build();
    let mut sc = Scene::new(SceneConfig::default());
    let line = sc.add(NumberLine::new().range(0.0..=4.0, 1.0).numbers_with(number));
    let like = Square::new(1.0).backdrop(BLACK, 9.0).build();
    sc.play(line.anim().match_style(&like));
    sc.play(line.anim().range(0.0..=8.0, 1.0));
    let numbers = &sc.get(line).root().children[2].children;
    assert_eq!(numbers.len(), 9);
    assert!(numbers.iter().all(|n| n.backdrop == like.backdrop));
}

#[test]
fn the_tip_of_a_line_has_its_last_color() {
    let line = NumberLine::new()
        .tip()
        .stroke(Paint::per_point([RED, BLUE]), 2.0);
    assert_eq!(line.root().children[3].fill.paint, BLUE.into());
}
