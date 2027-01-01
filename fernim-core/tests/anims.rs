use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn sample_times(tl: &Timeline) -> Vec<f32> {
    (0..=40).map(|k| k as f32 / 40.0 * tl.duration()).collect()
}

#[test]
fn fade_in_starts_invisible() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    let orig = sc.get(h).clone();
    sc.play(FadeIn::new(h).rate(linear));
    let tl = sc.finish();
    let v0 = tl.eval_item(h, 0.0).unwrap();
    assert_eq!(v0.stroke.paint.color().3, 0.0);
    assert_eq!(v0.fill.opacity, 0.0);
    let mid = tl.eval_item(h, 0.5).unwrap();
    assert!((mid.stroke.paint.color().3 - 0.5 * orig.stroke.paint.color().3).abs() < 1e-5);
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), orig);
}

#[test]
fn fade_in_family_and_hidden_item() {
    let mut sc = scene();
    let mut g = vgroup![Square::new(1.0), Circle::new(1.0)];
    g.children[1].root_mut().root_mut().fill(RED, 0.8);
    let h = sc.add_hidden(g);
    let orig = sc.get(h).clone();
    sc.play(FadeIn::new(h).duration(2.0));
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    let v0 = tl.eval_item(h, 0.0).unwrap();
    for n in v0.family() {
        assert_eq!(n.stroke.paint.color().3, 0.0);
        assert_eq!(n.fill.opacity, 0.0);
    }
    assert_eq!(tl.eval_item(h, 2.0).unwrap(), orig);
}

#[test]
fn fade_out_hides_after() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    let orig = sc.get(h).clone();
    sc.play(FadeOut::new(h));
    sc.wait(1.0);
    // the current state goes back to the original, hidden
    assert_eq!(sc.get(h), &orig);
    sc.show(h);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.frame_at(1.5).unwrap().items.is_empty());
    assert!(tl.eval_item(h, 1.0).is_none());
    assert_eq!(tl.eval_item(h, 2.5).unwrap(), orig);
    let mid = tl.eval_item(h, 0.5).unwrap();
    assert!(mid.stroke.paint.color().3 > 0.0 && mid.stroke.paint.color().3 < 1.0);
}

#[test]
fn transform_ends_exactly_on_target() {
    let mut sc = scene();
    let a = sc.add(Square::new(2.0));
    let mut target: VItem = Circle::new(1.0).into();
    target.root_mut().shift(RIGHT).stroke(RED, 2.0);
    let b = sc.add_hidden(target.clone());
    sc.play(Transform::new(a, b));
    assert_eq!(sc.get(a).root(), &target);
    // b keeps its visibility
    let tl = sc.finish();
    assert_eq!(tl.eval_item(a, 1.0).unwrap(), target);
    assert!(tl.eval_item(b, 1.0).is_none());
    let mid = tl.eval_item(a, 0.5).unwrap();
    assert!((mid.center() - RIGHT * 0.5).length() < 1e-3);
}

#[test]
fn transform_mismatched_children() {
    let mut sc = scene();
    let a = sc.add(vgroup![Square::new(1.0)]);
    let target = vgroup![Circle::new(1.0), Square::new(1.0), Circle::new(0.5)];
    let b = sc.add_hidden(target.clone());
    sc.play(Transform::new(a, b));
    assert_eq!(sc.get(a), &target);
    let tl = sc.finish();
    for t in sample_times(&tl) {
        tl.frame_at(t).unwrap();
    }
}

#[test]
fn transform_from_empty() {
    let mut sc = scene();
    let a = sc.add(VItem::empty());
    let target: VItem = Circle::new(1.0).into();
    let b = sc.add_hidden(target.clone());
    sc.play(Transform::new(a, b).rate(ease_in_out_back));
    assert_eq!(sc.get(a), &target);
    let tl = sc.finish();
    for t in sample_times(&tl) {
        tl.frame_at(t).unwrap();
    }
}

#[test]
fn create_with_overshooting_rate() {
    let mut sc = scene();
    let h = sc.add(vgroup![Square::new(1.0), Annulus::new(0.5, 1.0)]);
    let orig = sc.get(h).clone();
    sc.play(Create::new(h).rate(ease_in_out_back));
    assert_eq!(sc.get(h), &orig);
    let tl = sc.finish();
    for t in sample_times(&tl) {
        tl.frame_at(t).unwrap();
    }
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), orig);
}

#[test]
fn create_draws_partial_stroke_then_fill() {
    let mut sc = scene();
    let mut sq: VItem = Square::new(2.0).into();
    sq.root_mut().fill(BLUE, 0.6);
    let h = sc.add(sq.clone());
    sc.play(Create::new(h).rate(linear));
    let tl = sc.finish();
    let v0 = tl.eval_item(h, 0.0).unwrap();
    assert!(v0.points.is_empty());
    let q = tl.eval_item(h, 0.25).unwrap();
    // a quarter of the 4 curves: exactly the first one
    assert_eq!(q.points, sq.points[..4].to_vec());
    assert_eq!(q.fill.opacity, 0.0);
    let h3 = tl.eval_item(h, 0.75).unwrap();
    assert!((h3.fill.opacity - 0.3).abs() < 1e-4);
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), sq);
}

#[test]
fn uncreate_hides_and_restores() {
    let mut sc = scene();
    let h = sc.add(Circle::new(1.0));
    let orig = sc.get(h).clone();
    sc.play(Uncreate::new(h));
    assert_eq!(sc.get(h), &orig);
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 0.0).unwrap(), orig);
    assert!(tl.eval_item(h, 1.5).is_none());
}

#[test]
fn write_staggers_children() {
    let mut sc = scene();
    let g = vgroup![Square::new(1.0), Square::new(1.0), Square::new(1.0)];
    let h = sc.add_hidden(g.clone());
    sc.play(Write::new(h).rate(linear));
    assert_eq!(sc.get(h), &g);
    let tl = sc.finish();
    // with lag 0.2 and 3 children: the first starts at 0, the last at 0.4/1.4 of the total
    let early = tl.eval_item(h, 0.2).unwrap();
    assert!(!early.children[0].points.is_empty());
    assert!(early.children[2].points.is_empty());
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), g);
}

#[test]
fn grow_from_center() {
    let mut sc = scene();
    let mut sq: VItem = Square::new(2.0).into();
    sq.root_mut().shift(UP);
    let h = sc.add(sq.clone());
    sc.play(GrowFromCenter::new(h).rate(linear));
    let tl = sc.finish();
    let v0 = tl.eval_item(h, 0.0).unwrap();
    assert!(v0.width() < 1e-5);
    let mid = tl.eval_item(h, 0.5).unwrap();
    assert!((mid.width() - 1.0).abs() < 1e-4);
    assert!((mid.center() - UP).length() < 1e-4);
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), sq);
}

#[test]
fn indicate_ends_exactly_on_original() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    let orig = sc.get(h).clone();
    sc.play(Indicate::new(h));
    assert_eq!(sc.get(h), &orig);
    let tl = sc.finish();
    let mid = tl.eval_item(h, 0.5).unwrap();
    assert!((mid.width() - 2.4).abs() < 1e-3);
    assert_eq!(mid.stroke.paint.color(), YELLOW);
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), orig);
}

#[test]
fn lagged_start_offsets() {
    let mut sc = scene();
    let hs: Vec<_> = (0..3).map(|_| sc.add(Square::new(1.0))).collect();
    let anims: Vec<_> = hs.iter().map(|h| h.anim().shift(RIGHT).boxed()).collect();
    let lagged = LaggedStart::new(anims, 0.5);
    assert_eq!(Animation::duration(&lagged), 2.0);
    sc.play(lagged);
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    let x = |h: Handle<VItem>, t: f32| tl.eval_item(h, t).unwrap().center().x;
    assert!(x(hs[2], 1.0).abs() < 1e-5);
    assert!(x(hs[2], 1.1) > 1e-4);
    assert!(x(hs[1], 0.6) > 1e-4);
    assert!((x(hs[0], 1.5) - 1.0).abs() < 1e-4);
    assert!((x(hs[2], 2.0) - 1.0).abs() < 1e-4);
}

#[test]
fn succession_duration_sums() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    let s = Succession::new(vec![
        h.anim().shift(RIGHT).boxed(),
        h.anim().shift(UP).duration(2.0).boxed(),
    ]);
    assert_eq!(Animation::duration(&s), 3.0);
    sc.play(s);
    assert_eq!(sc.time(), 3.0);
    // the second one starts from the state the first one left
    assert!((sc.get(h).center() - (RIGHT + UP)).length() < 1e-4);
    let tl = sc.finish();
    assert!((tl.eval_item(h, 1.0).unwrap().center() - RIGHT).length() < 1e-4);
}

#[test]
fn animation_group_and_nested_composition() {
    let mut sc = scene();
    let a = sc.add(Square::new(1.0));
    let b = sc.add(Circle::new(1.0));
    let g = vec![
        a.anim().shift(RIGHT).duration(2.0).boxed(),
        Succession::new(vec![FadeOut::new(b).boxed(), FadeIn::new(b).boxed()]).boxed(),
    ];
    assert_eq!(Animation::duration(&g), 2.0);
    sc.play(g);
    let tl = sc.finish();
    let bv = tl.eval_item(b, 1.5).unwrap();
    assert!(bv.stroke.paint.color().3 > 0.0 && bv.stroke.paint.color().3 < 1.0);
    assert!((tl.eval_item(a, 2.0).unwrap().center() - RIGHT).length() < 1e-4);
}

#[test]
fn group_with_nested_lag_on_other_items() {
    let mut sc = scene();
    let a = sc.add(Square::new(1.0));
    let b = sc.add(Square::new(1.0));
    sc.play(vec![
        Succession::new(vec![Wait(1.0).boxed(), a.anim().shift(UP).boxed()]).boxed(),
        b.anim().shift(RIGHT).boxed(),
    ]);
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    assert!(tl.eval_item(a, 1.0).unwrap().center().length() < 1e-5);
    assert!((tl.eval_item(b, 1.0).unwrap().center() - RIGHT).length() < 1e-4);
}

// Known limitation: children are recorded in start order, so a nested
// child that touches the same item later can't go before another one that
// touches it earlier. It fails with a clear message instead of recording wrongly.
#[test]
#[should_panic(
    expected = "fernim: VItem#0 recorded at 0s, before a previously recorded segment ending at 2s; reorder so earlier-starting animations come first, or split into separate plays"
)]
fn nested_same_item_out_of_order_panics() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    let g = vec![
        Succession::new(vec![Wait(1.0).boxed(), h.anim().shift(UP).boxed()]).boxed(),
        h.anim().shift(RIGHT).boxed(),
    ];
    sc.play(g);
}

#[test]
fn tuple_plays_together() {
    let mut sc = scene();
    let a = sc.add(Square::new(1.0));
    let b = sc.add(Square::new(1.0));
    sc.play((a.anim().shift(UP), b.anim().shift(DOWN)));
    assert_eq!(sc.time(), 1.0);
    assert!((sc.get(a).center() - UP).length() < 1e-4);
    assert!((sc.get(b).center() - DOWN).length() < 1e-4);
    let c = sc.add(Circle::new(1.0));
    sc.play((
        FadeOut::new(a),
        FadeOut::new(b),
        Indicate::new(c).duration(2.0),
    ));
    assert_eq!(sc.time(), 3.0);
}

#[test]
fn boxed_animation_plays() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    let anim: Box<dyn Animation> = Box::new(h.anim().shift(UP));
    sc.play(anim);
    assert!((sc.get(h).center() - UP).length() < 1e-4);
}

#[test]
fn replacement_swaps_visibility() {
    let mut sc = scene();
    let a = sc.add(Square::new(2.0));
    let orig = sc.get(a).clone();
    let target: VItem = Circle::new(1.0).into();
    let b = sc.add_hidden(target.clone());
    sc.play(ReplacementTransform::new(a, b));
    // `a` is hidden, with its original state
    assert_eq!(sc.get(a), &orig);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(a, 1.5).is_none());
    assert_eq!(tl.eval_item(b, 1.5).unwrap(), target);
    assert!(tl.eval_item(b, 0.5).is_none());
    assert!(tl.eval_item(a, 0.5).is_some());
    assert_eq!(tl.frame_at(1.5).unwrap().items.len(), 1);
}

/// The fix suggested by the docs: the animation touching the item earliest first.
#[test]
fn nested_group_reordered_works() {
    let mut sc = Scene::new(SceneConfig::default());
    let a = sc.add(Square::new(1.0));
    sc.play(vec![
        a.anim().shift(RIGHT).boxed(),
        Succession::new(vec![Wait(1.0).boxed(), a.anim().shift(UP).boxed()]).boxed(),
    ]);
    assert!((sc.get(a).center() - (RIGHT + UP)).length() < 1e-4);
}

trait Widen {
    fn widen(self) -> Self;
}

impl Widen for AnimBuilder<VItem> {
    fn widen(self) -> Self {
        self.op(|_, a, out| {
            let c = out.center();
            out.scale_about(1.0 + a, c);
        })
    }
}

#[test]
fn op_hook_runs_custom_change() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    sc.play(h.anim().widen().rate(linear));
    assert!((sc.get(h).width() - 4.0).abs() < 1e-4);
    let tl = sc.finish();
    assert!((tl.eval_item(h, 0.5).unwrap().width() - 3.0).abs() < 1e-4);
}

#[test]
fn write_default_duration_depends_on_leaf_count() {
    let mut sc = scene();
    let few = sc.add_hidden(vgroup![
        Square::new(1.0),
        Square::new(1.0),
        Square::new(1.0)
    ]);
    sc.play(Write::new(few));
    assert_eq!(sc.time(), 1.0);
    let many = sc.add_hidden(VItem::group(
        (0..20).map(|_| VItem::from(Square::new(1.0))).collect(),
    ));
    let t0 = sc.time();
    sc.play(Write::new(many));
    assert_eq!(sc.time() - t0, 2.0);
    let t1 = sc.time();
    let other = sc.add_hidden(Square::new(1.0));
    sc.play(Write::new(other).duration(3.0));
    assert_eq!(sc.time() - t1, 3.0);
}

fn styled_leaves() -> VItem {
    let mut a: VItem = Square::new(1.0).into();
    a.root_mut().fill(RED, 0.7);
    a.stroke.width = 6.0;
    let mut b: VItem = Circle::new(0.5).into();
    b.root_mut().fill(BLUE, 1.0);
    b.stroke.paint = GREEN.into();
    vgroup![a, b, Square::new(1.0)]
}

#[test]
fn write_ends_with_original_style() {
    let mut sc = scene();
    let g = styled_leaves();
    let h = sc.add_hidden(g.clone());
    sc.play(Write::new(h));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), g);
    let end = tl.eval_item(h, 0.999999).unwrap();
    let (e, o) = (&end.children[0], &g.children[0]);
    assert_eq!(o.stroke.width, 6.0);
    assert!((e.stroke.width - 6.0).abs() < 1e-3);
    assert!((e.fill.opacity - 0.7).abs() < 1e-3);
    assert!((e.stroke.paint.color().3 - o.stroke.paint.color().3).abs() < 1e-3);
}

#[test]
fn write_midway_shows_outline_before_fill() {
    let mut sc = scene();
    let mut sq: VItem = Square::new(2.0).into();
    sq.root_mut().fill(RED, 1.0);
    sq.stroke.paint = BLUE.into();
    let h = sc.add_hidden(sq.clone());
    sc.play(Write::new(h).rate(linear));
    let tl = sc.finish();
    let q = tl.eval_item(h, 0.25).unwrap();
    assert_eq!(q.fill.opacity, 0.0);
    assert!(q.stroke.paint.color().3 > 0.0);
    assert_eq!(q.stroke.width, 1.0);
    assert_eq!(
        (
            q.stroke.paint.color().0,
            q.stroke.paint.color().1,
            q.stroke.paint.color().2
        ),
        (RED.0, RED.1, RED.2)
    );
    assert_eq!(q.points.len(), 8); // half of 4 curves
    let late = tl.eval_item(h, 0.75).unwrap();
    assert_eq!(late.points.len(), 16);
    assert!((late.fill.opacity - 0.5).abs() < 1e-5);
}

#[test]
fn draw_border_then_fill_standalone() {
    let mut sc = scene();
    let mut sq: VItem = Square::new(2.0).into();
    sq.root_mut().fill(RED, 1.0);
    let h = sc.add_hidden(sq.clone());
    sc.play(DrawBorderThenFill::new(h).rate(linear).duration(2.0));
    assert_eq!(sc.time(), 2.0);
    assert_eq!(sc.get(h), &sq);
    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 0.0).unwrap().points.len(), 0);
    assert_eq!(tl.eval_item(h, 1.0).unwrap().fill.opacity, 0.0);
    assert_eq!(tl.eval_item(h, 2.0).unwrap(), sq);
}

fn squares(n: usize) -> VItem {
    VItem::group((0..n).map(|_| VItem::from(Square::new(1.0))).collect())
}

#[test]
fn write_lag_with_20_leaves_is_four_over_21() {
    let mut sc = scene();
    let h = sc.add_hidden(squares(20));
    sc.play(Write::new(h).rate(linear).duration(1.0));
    let tl = sc.finish();
    let lag = 4.0f32 / 21.0;
    let start1 = lag / (1.0 + 19.0 * lag);
    let before = tl.eval_item(h, start1 * 0.99).unwrap();
    let after = tl.eval_item(h, start1 * 1.01).unwrap();
    assert!(before.children[1].points.is_empty());
    assert!(!after.children[1].points.is_empty());
    assert!(!before.children[0].points.is_empty());
}

#[test]
fn write_inside_lagged_start_uses_leaf_count() {
    let mut sc = scene();
    let a = sc.add_hidden(squares(20));
    let b = sc.add_hidden(squares(20));
    sc.play(LaggedStart::new(
        vec![Write::new(a).boxed(), Write::new(b).boxed()],
        0.5,
    ));
    // each Write lasts 2 s; the second starts at 1 s
    assert_eq!(sc.time(), 3.0);
}

#[test]
fn write_in_tuple_uses_leaf_count() {
    let mut sc = scene();
    let a = sc.add_hidden(squares(20));
    let b = sc.add_hidden(squares(3));
    sc.play((Write::new(a), Write::new(b)));
    assert_eq!(sc.time(), 2.0);
}

#[test]
fn nested_composition_forwards_prepare() {
    let mut sc = scene();
    let a = sc.add_hidden(squares(20));
    let b = sc.add_hidden(squares(3));
    let group = vec![Write::new(a).boxed()];
    sc.play(Succession::new(vec![group.boxed(), Write::new(b).boxed()]));
    assert_eq!(sc.time(), 3.0);
}

#[test]
fn write_fill_less_leaf_outlines_with_its_own_stroke() {
    let mut sc = scene();
    let mut sq: VItem = Square::new(2.0).into();
    sq.stroke.paint = GREEN.into();
    assert_eq!(sq.fill.opacity, 0.0);
    let h = sc.add_hidden(sq);
    sc.play(Write::new(h).rate(linear));
    let tl = sc.finish();
    let q = tl.eval_item(h, 0.25).unwrap();
    assert_eq!(q.stroke.paint.color(), GREEN);
    assert_eq!(q.stroke.width, 1.0);
    assert_eq!(q.points.len(), 8);
}

#[track_caller]
fn assert_near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

#[test]
fn grows_from_a_point() {
    let sq = Square::new(2.0).shift(RIGHT * 3.0);
    let mut sc = scene();
    let h = sc.add(sq.clone());
    let g = sc.add(vgroup![Dot::new(UP), sq.clone()]);
    sc.play((
        GrowFromPoint::new(h, UP).rate(linear),
        GrowFromPoint::new(g.part(&[1]), UP).rate(linear),
    ));
    let tl = sc.finish();
    for t in [0.0, 0.25, 0.9, 1.0] {
        let part = tl.eval_item(g, t).unwrap().children[1].clone();
        let whole = tl.eval_item(h, t).unwrap();
        assert_eq!(part, whole);
        for (p, q) in sq.points.iter().zip(&whole.points) {
            assert_near(*q, UP.lerp(*p, t));
        }
        assert_near(Vec3::X * whole.stroke.paint.color().3, Vec3::X * t);
    }
}

/// On the same axes it comes out of the coordinates wherever they are at each moment, and
/// otherwise from where they are when it is recorded.
#[test]
fn grows_from_a_point_of_axes() {
    for (moves, axes_first) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene();
        let axes = sc.add(Axes::new().x_range(-4.0..=4.0, 1.0));
        let curve = sc.add_hidden(axes.plot(f32::sin));
        let dot = sc.add_hidden(Dot::new(ORIGIN).pin(axes.at(3.0, 2.0)));
        let loose = sc.add_hidden(Dots::new([LEFT * 3.0]));
        let from = Vec3::new(1.0, -1.0, 0.0);
        let at = || axes.at(1.0, -1.0);
        let mut plays = vec![
            GrowFromPoint::new(curve, at()).rate(linear).boxed(),
            GrowFromPoint::new(dot, at()).rate(linear).boxed(),
            GrowFromPoint::new(loose, at()).rate(linear).boxed(),
        ];
        if moves {
            let change = axes.anim().x_range(-4.0..=0.0, 1.0).shift(UP).rotate(0.5);
            plays.insert(if axes_first { 0 } else { 3 }, change.boxed());
        }
        sc.play(plays);
        let tl = sc.finish();
        let map = |t: f32| tl.eval_item(axes, t).unwrap().coord_map();
        let known = map(if axes_first { 1.0 } else { 0.0 });
        for t in [0.0, 0.3, 0.7] {
            let now = map(t);
            // the first point of the curve is that of x = -4
            let first = from.lerp(Vec3::new(-4.0, (-4f32).sin(), 0.0), t);
            assert_near(
                tl.eval_item(curve, t).unwrap().root().points[0],
                now.c2p(first),
            );
            let way = from.lerp(Vec3::new(3.0, 2.0, 0.0), t);
            assert_near(tl.eval_item(dot, t).unwrap().center(), now.c2p(way));
            let point = tl.eval_item(loose, t).unwrap().points[0];
            assert_near(point, known.c2p(from).lerp(LEFT * 3.0, t));
        }
    }
}

#[test]
fn grows_from_an_edge() {
    let item = vgroup![Square::new(2.0).shift(RIGHT), Dot::new(UP * 3.0)];
    for edge in [DOWN, UP, LEFT, DL, UR, ORIGIN, DOWN * 2.0] {
        let mut sc = scene();
        let h = sc.add(item.clone());
        sc.play(GrowFromEdge::new(h, edge).rate(linear));
        let tl = sc.finish();
        let still = item.edge(edge);
        for t in [0.0, 0.2, 0.6, 1.0] {
            let v = tl.eval_item(h, t).unwrap();
            assert_near(v.edge(edge), still);
            assert!((v.height() - t * item.height()).abs() < 1e-4);
        }
    }
}

/// It is the edge that is seen when the animation starts, also if the axes have turned
/// earlier in the same `play`.
#[test]
fn grows_from_the_edge_that_is_seen() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let sq = sc.add(Rectangle::new(4.0, 1.0).attach(axes));
    let label = sc.add(Square::new(1.0).pin(axes.at(2.0, 0.0)));
    sc.play(Succession::new(vec![
        axes.anim().rotate(PI / 2.0).shift(UP).boxed(),
        vec![
            GrowFromEdge::new(sq, DOWN).boxed(),
            GrowFromEdge::new(label, DOWN).boxed(),
        ]
        .boxed(),
    ]));
    let tl = sc.finish();
    let ends = [
        tl.eval_item(sq, 2.0).unwrap(),
        tl.eval_item(label, 2.0).unwrap(),
    ];
    assert!(ends[0].height() > 3.0); // it was lying
    for t in [1.1, 1.5, 1.9] {
        for (h, end) in [sq, label].into_iter().zip(&ends) {
            assert_near(tl.eval_item(h, t).unwrap().bottom(), end.bottom());
        }
    }
}

/// It does not move the place from which the item faces the camera: with a zoom, the edge
/// would go with it.
#[test]
fn edge_of_an_item_that_faces_the_camera() {
    let label = Square::new(1.0).shift(RIGHT * 2.0);
    let mut by_hand = label.clone();
    by_hand.placement = Some(Placement::Facing);
    for v in [label.facing(), by_hand] {
        let mut sc = scene();
        let h = sc.add(v);
        sc.play(GrowFromEdge::new(h, DOWN).rate(linear));
        let v = sc.finish().eval_item(h, 0.5).unwrap();
        assert_near(v.pivot.unwrap(), RIGHT * 2.0);
        assert_near(v.bottom(), RIGHT * 2.0 + DOWN * 0.5);
    }
}

#[test]
fn grow_ends_exact() {
    type Play = fn(Handle<VItem>) -> Box<dyn Animation>;
    let plays: [Play; 6] = [
        |h| GrowFromCenter::new(h).boxed(),
        |h| GrowFromPoint::new(h, Vec3::new(0.1, 0.7, 0.3)).boxed(),
        |h| GrowFromEdge::new(h, DL).boxed(),
        |h| GrowFromEdge::new(h, DL).duration(0.0).boxed(),
        |h| GrowFromPoint::new(h, UP).rate(ease_out_elastic).boxed(),
        |h| GrowFromEdge::new(h, UP).rate(ease_in_out_bounce).boxed(),
    ];
    let odd = Square::new(0.3).shift(Vec3::new(1.0 / 3.0, 0.7, 0.1));
    for v in [vgroup![odd, Dots::new([UP, LEFT / 7.0])], VItem::empty()] {
        for play in plays {
            let mut sc = scene();
            let h = sc.add_hidden(v.clone());
            sc.play(play(h));
            assert_eq!(sc.get(h), &v);
            sc.wait(0.5);
            let tl = sc.finish();
            assert_eq!(tl.eval_item(h, tl.duration()).unwrap(), v);
        }
    }
}

/// A rate that goes out of `[0, 1]` does not take anything to where it makes no sense.
#[test]
fn elastic_rates_are_harmless() {
    type Plays = fn(Handle<VItem>, Handle<VItem>) -> Vec<Box<dyn Animation>>;
    fn all<R: Fn(f32) -> f32 + Copy + Send + Sync + 'static>(
        h: Handle<VItem>,
        to: Handle<VItem>,
        r: R,
    ) -> Vec<Box<dyn Animation>> {
        vec![
            h.anim().shift(UP).scale(0.0).rate(r).boxed(),
            h.anim().stroke_width(0.0).fill_opacity(0.0).rate(r).boxed(),
            h.anim().color(BLACK).rate(r).boxed(),
            h.anim().match_style(&VItem::group(vec![])).rate(r).boxed(),
            FadeIn::new(h).rate(r).boxed(),
            FadeOut::new(h).rate(r).boxed(),
            Create::new(h).rate(r).boxed(),
            Uncreate::new(h).rate(r).boxed(),
            Write::new(h).rate(r).boxed(),
            DrawBorderThenFill::new(h).rate(r).boxed(),
            GrowFromCenter::new(h).rate(r).boxed(),
            GrowFromPoint::new(h, UP).rate(r).boxed(),
            GrowFromEdge::new(h, UP).rate(r).boxed(),
            Indicate::new(h).rate(r).boxed(),
            Wiggle::new(h).rate(r).duration(1.0).boxed(),
            FadeIn::new(h).shift(UP).scale(0.0).rate(r).boxed(),
            FadeOut::new(h).shift(UP).scale(0.0).rate(r).boxed(),
            FadeTransform::new(h, to).rate(r).boxed(),
            TransformFromCopy::new(h, to).rate(r).boxed(),
            Blink::new(h).rate(r).boxed(),
            TransformMatchingShapes::new(h, to).rate(r).boxed(),
            h.anim().match_style(to).rate(r).boxed(),
            Transform::new(h, to).rate(r).boxed(),
            MoveAlongPath::new(h, to).rate(r).boxed(),
            Homotopy::new(h, |p, t| p * (1.0 + t)).rate(r).boxed(),
            ApplyWave::new(h).rate(r).boxed(),
        ]
    }
    let plays: [Plays; 3] = [
        |h, to| all(h, to, ease_in_elastic),
        |h, to| all(h, to, ease_out_elastic),
        |h, to| all(h, to, ease_in_out_elastic),
    ];
    let square = Square::new(1.0)
        .stroke(RED, 4.0)
        .fill(BLUE, 0.9)
        .backdrop(WHITE, 6.0);
    let thin = Circle::new(1.0)
        .stroke(BLUE, 0.0)
        .fill(RED, 0.0)
        .backdrop(RED, 0.0);
    let dots = |radius: f32| Dots::new([LEFT, UP]).radius(radius).build();
    let pairs = [
        (
            vgroup![square.clone(), Dots::new([UP])],
            thin.clone().build(),
        ),
        (vgroup![square, dots(10.0)], vgroup![thin, dots(1.0)]),
    ];
    for (play, (v, to)) in plays.iter().flat_map(|p| pairs.iter().map(move |x| (p, x))) {
        for i in 0..24 {
            let mut sc = scene();
            let (h, to) = (sc.add(v.clone()), sc.add_hidden(to.clone()));
            sc.play(play(h, to).remove(i));
            let tl = sc.finish();
            for k in 0..=100 {
                let Some(v) = tl.eval_item(h, k as f32 / 100.0) else {
                    continue;
                };
                for v in v.family() {
                    assert!(v.points.iter().all(|p| p.is_finite()), "{i} at {k}");
                    assert!(v.fill.opacity.is_finite());
                    // without a radius they would have no box
                    if let Kind::Dots { radius } = v.kind {
                        assert!(radius > 0.0, "{i} at {k}: {radius}");
                    }
                    for s in std::iter::once(&v.stroke).chain(&v.backdrop) {
                        assert!(s.width >= 0.0, "{i} at {k}: {}", s.width);
                        assert!(s.paint.color().to_array().iter().all(|c| c.is_finite()));
                    }
                }
            }
        }
    }
}

// ---- steps that follow one another ----

/// Durations of all sizes, most of which are not exact.
fn durations() -> impl Iterator<Item = f32> {
    (0..400).map(|i| 0.1 + i as f32 * 5.5 / 399.0)
}

/// With few frames, to look at all of them.
fn short_scene() -> Scene {
    Scene::new(SceneConfig {
        fps: 15,
        ..SceneConfig::default()
    })
}

/// Whether playing `anim` panics, and the message.
fn plays(sc: &mut Scene, anim: impl Animation + 'static) -> Result<(), String> {
    let play = std::panic::AssertUnwindSafe(|| sc.play(anim));
    std::panic::catch_unwind(play).map_err(|e| *e.downcast::<String>().expect("a message"))
}

/// A move to the right for `a` seconds and then one up for `b`, at a constant speed.
fn right_and_up(h: Handle<VItem>, a: f32, b: f32) -> [Boxed; 2] {
    let shift = |v: Vec3, d: f32| h.anim().shift(v).duration(d).rate(linear).boxed();
    [shift(RIGHT, a), shift(UP, b)]
}

type Boxed = Box<dyn Animation>;

fn in_order(anims: impl IntoIterator<Item = Boxed>) -> Boxed {
    Succession::new(anims.into_iter().collect::<Vec<_>>()).boxed()
}

#[test]
fn steps_of_any_duration_follow_one_another() {
    type Steps = fn(Handle<VItem>, f32) -> Boxed;
    let cases: [(&str, Steps); 7] = [
        ("one after another", |h, d| {
            let [right, up] = right_and_up(h, 1.3 * d, d);
            in_order([Wait(d).boxed(), right, up])
        }),
        ("nested", |h, d| {
            let [right, up] = right_and_up(h, 1.3 * d, d);
            let inner = in_order([Wait(0.7 * d).boxed(), Wait(0.3 * d).boxed(), right]);
            in_order([inner, up])
        }),
        ("nested twice, after others", |h, d| {
            let [right, up] = right_and_up(h, 1.3 * d, d);
            let first = in_order([in_order([Wait(d / 3.0).boxed(), right]), Wait(0.0).boxed()]);
            in_order([
                Wait(d / 7.0).boxed(),
                first,
                in_order([up, Wait(d).boxed()]),
            ])
        }),
        ("lagged", |h, d| {
            let [right, up] = right_and_up(h, 1.3 * d, d);
            LaggedStart::new(vec![Wait(d).boxed(), right, up], 1.0).boxed()
        }),
        ("lagged by thirds", |h, d| {
            let [right, up] = right_and_up(h, d, 0.7 * d);
            let waits = [0, 1].map(|_| Wait(d).boxed());
            let steps = std::iter::once(right).chain(waits).chain([up]);
            LaggedStart::new(steps.collect::<Vec<_>>(), 1.0 / 3.0).boxed()
        }),
        ("two that meet", |h, d| {
            let [right, up] = right_and_up(h, d, d);
            let waits = (0..10).map(|_| Wait(d / 10.0).boxed());
            vec![right, in_order(waits.chain([up]))].boxed()
        }),
        ("an instant between", |h, d| {
            let [right, up] = right_and_up(h, 1.3 * d, d);
            let now = h.anim().color(RED).duration(0.0).boxed();
            in_order([Wait(d).boxed(), right, now, up])
        }),
    ];
    for (name, steps) in cases {
        let mut failed = Vec::new();
        for d in durations() {
            let mut sc = short_scene();
            let h = sc.add(Square::new(1.0).build());
            sc.wait(d / 3.0);
            if let Err(e) = plays(&mut sc, steps(h, d)) {
                failed.push((d, e));
                continue;
            }
            assert!((sc.get(h).center() - UP - RIGHT).length() < 1e-4);
            // it goes to the corner, and only then up
            let tl = sc.finish();
            for k in 0..=tl.frame_count() {
                let p = tl.eval_item(h, tl.frame_time(k)).unwrap().center();
                assert!(p.y < 1e-4 || p.x > 1.0 - 1e-4, "{name}, {d}, {k}: {p}");
            }
        }
        let n = failed.len();
        assert!(n == 0, "{name}: {n} panics, the first of {:?}", failed[0]);
    }
}

/// The step that comes after another starts from its exact end, at the exact instant, also
/// if they are of other items that are linked or replaced.
#[test]
fn steps_of_several_items_share_their_instants() {
    for d in durations() {
        let mut sc = short_scene();
        let [a, b] = [1.0, 2.0].map(|r| Circle::new(r).build());
        let [a, b] = [sc.add(a), sc.add_hidden(b)];
        let parts = sc.add(vgroup![Square::new(1.0), Square::new(1.0)]);
        let (p, all) = (sc.resolve(parts.part(&[0])), parts);
        let steps = [
            Wait(d).boxed(),
            ReplacementTransform::new(a, b).duration(1.3 * d).boxed(),
            b.anim().shift(UP).duration(d).boxed(),
            FadeOut::new(b).duration(0.0).boxed(),
        ];
        let of_parts = [
            Wait(d).boxed(),
            p.anim().shift(UP).duration(1.3 * d).boxed(),
            all.anim().shift(UP).duration(d).boxed(),
            p.anim().shift(UP).duration(0.3 * d).boxed(),
        ];
        let played = plays(&mut sc, (in_order([in_order(steps)]), in_order(of_parts)));
        assert_eq!(played, Ok(()), "{d}");
        let tl = sc.finish();
        for k in 0..tl.frame_count() {
            let t = tl.frame_time(k);
            // always one of the two circles, until the end
            let circles = [a, b].map(|h| tl.eval_item(h, t).is_some());
            let n = circles.into_iter().filter(|c| *c).count();
            let left = d + 1.3 * d + d - t;
            assert!(n == 1 || left < 1e-4, "{d}, {t}: {circles:?}");
        }
    }
}

#[test]
fn an_overlap_still_panics() {
    for d in durations().chain([60.0, 600.0]) {
        let mut sc = short_scene();
        let h = sc.add(Square::new(1.0).build());
        let [right, up] = right_and_up(h, d, d);
        let early = Wait(d - 2e-3).boxed();
        let e = plays(&mut sc, (right, in_order([early, up]))).expect_err("no panic");
        assert!(e.contains("two animations target"), "{d}: {e}");
    }
}

#[test]
fn a_wiggle_goes_to_both_sides_and_back() {
    let mut sc = scene();
    let v = Square::new(2.0).shift(RIGHT);
    let h = sc.add(v.clone());
    sc.play(Wiggle(h).angle(0.3).times(2.0).rate(linear));
    assert_eq!(sc.get(h), &v);
    let tl = sc.finish();
    assert_eq!(tl.duration(), 2.0);
    // how much the first side turns
    let turn = |t: f32| {
        let v = tl.eval_item(h, t).unwrap();
        assert!((v.center() - RIGHT).length() < 1e-4);
        let side = v.points[3] - v.points[0];
        side.truncate().angle_to((h_side()).truncate())
    };
    fn h_side() -> Vec3 {
        let v = Square::new(2.0).build();
        v.points[3] - v.points[0]
    }
    assert!(turn(0.5).abs() > 0.05 && turn(1.5).abs() > 0.05);
    assert!(turn(0.5) * turn(1.5) < 0.0, "{} {}", turn(0.5), turn(1.5));
    assert!(turn(1.0).abs() < 1e-3);
    let middle = tl.eval_item(h, 1.0).unwrap();
    assert!((middle.width() - 2.2).abs() < 1e-3);
}
