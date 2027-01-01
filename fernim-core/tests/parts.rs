use fernim_core::prelude::*;
use fernim_core::timeline::{EvalError, Timeline};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn group3(sc: &mut Scene) -> Handle<VItem> {
    let mut g = vgroup![Square::new(1.0), Square::new(1.0), Square::new(1.0)];
    g.root_mut().arrange(RIGHT, 0.5);
    sc.add(g)
}

fn centers(v: &VItem) -> Vec<Vec3> {
    v.children.iter().map(|c| c.center()).collect()
}

#[test]
fn animate_part_only() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = centers(sc.get(g));
    let p1 = sc.resolve(g.part(&[1]));
    sc.play(p1.anim().shift(UP).rate(linear));
    let after = centers(sc.get(g));
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert!((after[1] - before[1] - UP).length() < 1e-4);
    assert!((sc.get(p1).center() - after[1]).length() < 1e-6);
    let tl = sc.finish();
    let mid = centers(&tl.eval_item(g, 0.5).unwrap());
    assert_eq!(mid[0], before[0]);
    assert_eq!(mid[2], before[2]);
    assert!((mid[1] - before[1] - UP * 0.5).length() < 1e-4);
    assert_eq!(tl.frame_at(0.5).unwrap().items.len(), 4);
}

#[test]
fn disjoint_parts_parallel_ok() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = centers(sc.get(g));
    let p0 = sc.resolve(g.part(&[0]));
    let p2 = sc.resolve(g.part(&[2]));
    sc.play((p0.anim().shift(UP), p2.anim().shift(DOWN)));
    let after = centers(sc.get(g));
    assert!((after[0] - before[0] - UP).length() < 1e-4);
    assert_eq!(after[1], before[1]);
    assert!((after[2] - before[2] - DOWN).length() < 1e-4);
}

#[test]
fn disjoint_parts_with_different_durations() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = centers(sc.get(g));
    let p0 = sc.resolve(g.part(&[0]));
    let p2 = sc.resolve(g.part(&[2]));
    sc.play((
        p0.anim().shift(UP).duration(2.0).rate(linear),
        p2.anim().shift(DOWN).duration(1.0).rate(linear),
    ));
    let tl = sc.finish();
    let at = centers(&tl.eval_item(g, 1.5).unwrap());
    assert!((at[0] - before[0] - UP * 0.75).length() < 1e-4);
    assert_eq!(at[1], before[1]);
    assert!((at[2] - before[2] - DOWN).length() < 1e-4);
    let end = centers(&tl.eval_item(g, 2.0).unwrap());
    assert!((end[0] - before[0] - UP).length() < 1e-4);
}

#[test]
#[should_panic(expected = "at the same time")]
fn parent_child_overlap_panics() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p1 = sc.resolve(g.part(&[1]));
    sc.play((g.anim().shift(UP), p1.anim().shift(DOWN)));
}

#[test]
#[should_panic(expected = "at the same time")]
fn same_part_twice_panics() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let a = sc.resolve(g.part(&[1]));
    let b = sc.resolve(g.part(&[1]));
    assert_eq!(a, b);
    sc.play((a.anim().shift(UP), b.anim().shift(DOWN)));
}

#[test]
#[should_panic(expected = "has no part")]
fn bad_path_panics() {
    let mut sc = scene();
    let g = group3(&mut sc);
    sc.resolve(g.part(&[9]));
}

#[test]
fn nested_part_and_sequential_root() {
    let mut sc = scene();
    let inner = vgroup![Square::new(1.0), Circle::new(0.5)];
    let g = sc.add(vgroup![inner, Square::new(1.0)]);
    let p0 = sc.resolve(g.part(&[0]));
    let p01 = sc.resolve(p0.part(&[1]));
    let c0 = sc.get(p01).center();
    sc.play(p01.anim().shift(RIGHT));
    sc.play(g.anim().shift(UP));
    let v = sc.get(g).clone();
    assert!((v.children[0].children[1].center() - c0 - RIGHT - UP).length() < 1e-4);
    let tl = sc.finish();
    let v = tl.eval_item(g, 2.0).unwrap();
    assert!((v.children[0].children[1].center() - c0 - RIGHT - UP).length() < 1e-4);
}

#[test]
fn fade_out_part_hides_only_that_part() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p1 = sc.resolve(g.part(&[1]));
    let orig = sc.get(p1).clone();
    sc.play(FadeOut::new(p1));
    sc.play(g.anim().shift(UP));
    // the part's state is kept
    assert_eq!(sc.get(p1).stroke.paint.color(), orig.stroke.paint.color());
    let tl = sc.finish();
    let v = tl.eval_item(g, 1.5).unwrap();
    assert_eq!(v.children[1].stroke.paint.color().3, 0.0);
    assert!(v.children[0].stroke.paint.color().3 > 0.0);
    // FadeIn shows it again
    let mut sc = scene();
    let g = group3(&mut sc);
    let p1 = sc.resolve(g.part(&[1]));
    sc.play(FadeOut::new(p1));
    sc.play(FadeIn::new(p1));
    let tl = sc.finish();
    assert!(
        tl.eval_item(g, 2.0).unwrap().children[1]
            .stroke
            .paint
            .color()
            .3
            > 0.0
    );
}

#[test]
fn show_and_hide_part() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p2 = sc.resolve(g.part(&[2]));
    sc.remove(p2);
    sc.wait(1.0);
    sc.show(p2);
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(
        tl.eval_item(g, 0.5).unwrap().children[2]
            .stroke
            .paint
            .color()
            .3,
        0.0
    );
    assert!(
        tl.eval_item(g, 1.5).unwrap().children[2]
            .stroke
            .paint
            .color()
            .3
            > 0.0
    );
}

#[test]
fn transform_and_create_on_part() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p0 = sc.resolve(g.part(&[0]));
    let target = sc.add_hidden(Circle::new(0.5).build());
    sc.play(Transform::new(p0, target));
    let end_pts = sc.get(p0).points.clone();
    assert_eq!(end_pts, sc.get(target).points);
    sc.play(Create::new(p0));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(g, 2.0).unwrap().children[0].points, end_pts);
}

// Regression: an updater recorded before a part animation applies after it.
#[test]
fn root_updater_applies_on_top_of_part_animation() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(3.0));
    let g = group3(&mut sc);
    let base = sc.get(g).clone();
    sc.always(g, move |g, cx| {
        g.move_to(RIGHT * cx.value(x));
    });
    let p1 = sc.resolve(g.part(&[1]));
    sc.play(p1.anim().shift(UP).rate(linear));
    let expected = |a: f32| {
        let mut v = base.clone();
        v.children[1].root_mut().shift(UP * a);
        v.root_mut().move_to(RIGHT * 3.0);
        v
    };
    let tl = sc.finish();
    let mid = tl.eval_item(g, 0.5).unwrap();
    for (got, want) in centers(&mid).iter().zip(centers(&expected(0.5))) {
        assert!((*got - want).length() < 1e-4, "{got} vs {want}");
    }
    // no jump at `to`
    let before = centers(&tl.eval_item(g, 0.9999).unwrap());
    let at = centers(&tl.eval_item(g, 1.0).unwrap());
    for (a, b) in before.iter().zip(&at) {
        assert!((*a - *b).length() < 1e-3, "{a} vs {b}");
    }
    for (got, want) in at.iter().zip(centers(&expected(1.0))) {
        assert!((*got - want).length() < 1e-4);
    }
}

#[test]
fn part_updater_applies_on_top_of_its_animation() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(2.0));
    let g = group3(&mut sc);
    let p1 = sc.resolve(g.part(&[1]));
    sc.always(p1, move |v, cx| {
        v.move_to(UP * cx.value(x));
    });
    sc.play(p1.anim().scale(2.0).rate(linear));
    let tl = sc.finish();
    for t in [0.25, 0.5, 0.9999, 1.0] {
        let c = tl.eval_item(g, t).unwrap().children[1].clone();
        assert!((c.center() - UP * 2.0).length() < 1e-4, "t={t}");
        assert!((c.width() - (1.0 + t.min(1.0))).abs() < 1e-3, "t={t}");
    }
}

// ---- several disjoint parts in one handle ----

fn group3_colored(sc: &mut Scene) -> Handle<VItem> {
    let mut g = vgroup![Square::new(1.0), Circle::new(0.5), Triangle::new(0.6)];
    g.root_mut().arrange(RIGHT, 0.5);
    sc.add(g)
}

#[test]
fn parts_group_in_given_order() {
    let mut sc = scene();
    let g = group3_colored(&mut sc);
    let p = sc.resolve(g.parts(&[&[2], &[0]]));
    let v = sc.get(p).clone();
    let whole = sc.get(g).clone();
    assert!(v.points.is_empty());
    assert_eq!(v.children.len(), 2);
    assert_eq!(v.children[0], whole.children[2]);
    assert_eq!(v.children[1], whole.children[0]);
    assert_eq!(sc.resolve(g.parts(&[&[2], &[0]])), p);
    assert_ne!(sc.resolve(g.parts(&[&[0], &[2]])), p);
    let tl = sc.finish();
    assert_eq!(tl.eval_item(p, 0.0).unwrap(), v);
}

#[test]
fn animating_parts_moves_only_them() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = centers(sc.get(g));
    let p = sc.resolve(g.parts(&[&[0], &[2]]));
    sc.play(p.anim().shift(UP).rate(linear));
    let after = centers(sc.get(g));
    assert!((after[0] - before[0] - UP).length() < 1e-4);
    assert_eq!(after[1], before[1]);
    assert!((after[2] - before[2] - UP).length() < 1e-4);
    assert!((sc.get(p).children[1].center() - after[2]).length() < 1e-6);
    let tl = sc.finish();
    let mid = centers(&tl.eval_item(g, 0.5).unwrap());
    assert!((mid[0] - before[0] - UP * 0.5).length() < 1e-4);
    assert_eq!(mid[1], before[1]);
    assert!((mid[2] - before[2] - UP * 0.5).length() < 1e-4);
    let pm = tl.eval_item(p, 0.5).unwrap();
    assert!((pm.children[0].center() - mid[0]).length() < 1e-6);
    assert_eq!(tl.frame_at(0.5).unwrap().items.len(), 4);
}

#[test]
fn disjoint_parts_animate_together() {
    let mut sc = scene();
    let inner = vgroup![Square::new(1.0), Circle::new(0.5)];
    let mut g = vgroup![inner, Square::new(1.0), Circle::new(0.5)];
    g.root_mut().arrange(RIGHT, 0.5);
    let g = sc.add(g);
    let v0 = sc.get(g).clone();
    let a = sc.resolve(g.parts(&[&[0, 1], &[2]]));
    let b = sc.resolve(g.parts(&[&[1], &[0, 0]]));
    sc.play(vec![
        a.anim().shift(UP).boxed(),
        b.anim().shift(DOWN).boxed(),
    ]);
    let v = sc.get(g).clone();
    let d = |x: &VItem, y: &VItem| x.center() - y.center();
    assert!((d(&v.children[0].children[1], &v0.children[0].children[1]) - UP).length() < 1e-4);
    assert!((d(&v.children[2], &v0.children[2]) - UP).length() < 1e-4);
    assert!((d(&v.children[1], &v0.children[1]) - DOWN).length() < 1e-4);
    assert!((d(&v.children[0].children[0], &v0.children[0].children[0]) - DOWN).length() < 1e-4);
}

#[test]
#[should_panic(expected = "at the same time")]
fn overlapping_parts_conflict() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let a = sc.resolve(g.parts(&[&[0], &[1]]));
    let b = sc.resolve(g.parts(&[&[1]]));
    sc.play((a.anim().shift(UP), b.anim().shift(DOWN)));
}

#[test]
#[should_panic(expected = "at the same time")]
fn parts_and_overlapping_part_conflict() {
    let mut sc = scene();
    let inner = vgroup![Square::new(1.0), Circle::new(0.5)];
    let g = sc.add(vgroup![inner, Square::new(1.0)]);
    let a = sc.resolve(g.parts(&[&[1], &[0, 1]]));
    let b = sc.resolve(g.part(&[0]));
    sc.play((a.anim().shift(UP), b.anim().shift(DOWN)));
}

#[test]
#[should_panic(expected = "prefix")]
fn nested_paths_panic() {
    let mut sc = scene();
    let inner = vgroup![Square::new(1.0), Circle::new(0.5)];
    let g = sc.add(vgroup![inner, Square::new(1.0)]);
    sc.resolve(g.parts(&[&[0], &[0, 1]]));
}

#[test]
#[should_panic(expected = "twice")]
fn repeated_path_panics() {
    let mut sc = scene();
    let g = group3(&mut sc);
    sc.resolve(g.parts(&[&[1], &[1]]));
}

#[test]
#[should_panic(expected = "at least one path")]
fn empty_paths_panic() {
    let mut sc = scene();
    let g = group3(&mut sc);
    sc.resolve(g.parts(&[]));
}

#[test]
#[should_panic(expected = "has no part [9]")]
fn missing_path_in_parts_panics() {
    let mut sc = scene();
    let g = group3(&mut sc);
    sc.resolve(g.parts(&[&[0], &[9]]));
}

#[test]
fn transform_on_parts_handle() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p = sc.resolve(g.parts(&[&[2], &[0]]));
    let mut t = vgroup![Circle::new(0.3), Circle::new(0.6)];
    t.root_mut().arrange(DOWN, 1.0);
    let target = sc.add_hidden(t);
    let mid_before = sc.get(g).children[1].clone();
    sc.play(Transform::new(p, target));
    let want = sc.get(target).clone();
    let v = sc.get(g).clone();
    assert_eq!(v.children[2].points, want.children[0].points);
    assert_eq!(v.children[0].points, want.children[1].points);
    assert_eq!(v.children[1], mid_before);
    let tl = sc.finish();
    let end = tl.eval_item(g, 1.0).unwrap();
    assert_eq!(end.children[2].points, want.children[0].points);
    assert_eq!(end.children[0].points, want.children[1].points);
}

#[test]
fn parts_of_a_part_and_part_of_parts() {
    let mut sc = scene();
    let inner = vgroup![Square::new(1.0), Circle::new(0.5), Square::new(0.5)];
    let g = sc.add(vgroup![inner, Square::new(1.0)]);
    let p0 = sc.resolve(g.part(&[0]));
    let a = sc.resolve(p0.parts(&[&[2], &[0]]));
    assert_eq!(a, sc.resolve(g.parts(&[&[0, 2], &[0, 0]])));
    let b = sc.resolve(g.parts(&[&[1], &[0]]));
    // `part` of a several-path handle: the first index picks the piece
    assert_eq!(sc.resolve(b.part(&[1, 2])), sc.resolve(g.part(&[0, 2])));
    assert_eq!(sc.resolve(b.part(&[0])), sc.resolve(g.part(&[1])));
}

#[test]
fn hide_set_and_updater_on_parts() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(2.0));
    let g = group3(&mut sc);
    let before = centers(sc.get(g));
    let p = sc.resolve(g.parts(&[&[0], &[2]]));
    sc.remove(p);
    sc.wait(1.0);
    sc.show(p);
    sc.set(p, |v| {
        v.shift(DOWN);
    });
    sc.always(p, move |v, cx| {
        v.shift(UP * cx.value(x));
    });
    sc.wait(1.0);
    let got = centers(sc.get(g));
    assert!((got[0] - before[0] - UP).length() < 1e-4);
    assert_eq!(got[1], before[1]);
    // `get` on the handle sees the state with updaters, like the root does
    assert!((sc.get(p).children[1].center() - got[2]).length() < 1e-6);
    let tl = sc.finish();
    let hidden = tl.eval_item(g, 0.5).unwrap();
    assert_eq!(hidden.children[0].stroke.paint.color().3, 0.0);
    assert_eq!(hidden.children[2].stroke.paint.color().3, 0.0);
    assert!(hidden.children[1].stroke.paint.color().3 > 0.0);
    let end = centers(&tl.eval_item(g, 1.5).unwrap());
    assert!((end[0] - before[0] - UP).length() < 1e-4);
    assert!((end[2] - before[2] - UP).length() < 1e-4);
    assert_eq!(end[1], before[1]);
}

#[test]
fn updater_on_parts_reading_its_item_is_a_cycle() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p = sc.resolve(g.parts(&[&[0], &[2]]));
    sc.always(p, move |v, cx| {
        let w = cx.get(g).width();
        v.shift(UP * w);
    });
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(matches!(tl.frame_at(0.5), Err(EvalError::Cycle { .. })));
}

#[test]
fn set_parts_with_other_child_count() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let p = sc.resolve(g.parts(&[&[0], &[2]]));
    let extra = Circle::new(0.2).build();
    let added = extra.clone();
    sc.set(p, move |v| {
        v.add(added.clone());
    });
    let v = sc.get(g).clone();
    assert_eq!(v.children.len(), 3);
    assert_eq!(v.children[2].children.last(), Some(&extra));
    // the handle now sees the appended child inside its last piece
    assert_eq!(sc.get(p).children.len(), 2);
}

fn visible(v: &VItem) -> bool {
    v.stroke.paint.color().3 > 0.0 || v.fill.opacity > 0.0
}

/// Drawn items of `v` (flattened, skipping invisible ones and empty groups), as point lists.
fn drawn(v: &VItem) -> Vec<Vec<Vec3>> {
    let mut out = Vec::new();
    fn walk(v: &VItem, out: &mut Vec<Vec<Vec3>>) {
        if !v.points.is_empty() && visible(v) {
            out.push(v.points.clone());
        }
        for c in &v.children {
            walk(c, out);
        }
    }
    walk(v, &mut out);
    out.sort_by(|a, b| a[0].x.total_cmp(&b[0].x).then(a[0].y.total_cmp(&b[0].y)));
    out
}

#[test]
fn transform_parts_to_fewer_children() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = sc.get(g).clone();
    let p = sc.resolve(g.parts(&[&[0], &[1], &[2]]));
    let mut t = vgroup![Circle::new(0.3), Circle::new(0.6)];
    t.root_mut().arrange(DOWN, 1.0).shift(LEFT * 2.0);
    let target = sc.add_hidden(t);
    sc.play(Transform::new(p, target).rate(linear));
    let want = sc.get(target).clone();
    let tl = sc.finish();
    let end = tl.eval_item(g, 1.0).unwrap();
    assert_eq!(end.children[0].points, want.children[0].points);
    assert_eq!(end.children[1].points, want.children[1].points);
    // the leftover piece is invisible and collapsed onto the nearest target child
    let left = &end.children[2];
    assert!(!visible(left));
    let c1 = want.children[1].center();
    assert!(left.points.iter().all(|q| (*q - c1).length() < 1e-5));
    // the end frame draws exactly the target
    assert_eq!(drawn(&end), drawn(&want));
    let frame = tl.frame_at(1.0).unwrap();
    assert_eq!(
        frame
            .items
            .iter()
            .filter(|v| visible(v) && !v.points.is_empty())
            .count(),
        2
    );
    // halfway, the leftover piece goes to the center of the target, as `align_vitems` pads it
    let mid = tl.eval_item(g, 0.5).unwrap();
    let k = &mid.children[2];
    assert!(
        (k.stroke.paint.color().3 - before.children[2].stroke.paint.color().3 * 0.5).abs() < 1e-4
    );
    let way = (before.children[2].center() + want.center()) * 0.5;
    assert!((k.center() - way).length() < 1e-4);
}

#[test]
fn transform_parts_to_more_children() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = sc.get(g).clone();
    let p = sc.resolve(g.parts(&[&[0], &[2]]));
    let mut t = vgroup![Circle::new(0.3), Circle::new(0.6), Circle::new(0.4)];
    t.root_mut().arrange(DOWN, 1.0).shift(LEFT * 2.0);
    let target = sc.add_hidden(t);
    sc.play(Transform::new(p, target).rate(linear));
    let want = sc.get(target).clone();
    let tl = sc.finish();
    let end = tl.eval_item(g, 1.0).unwrap();
    assert_eq!(end.children[0].points, want.children[0].points);
    assert_eq!(end.children[2].points, want.children[1].points);
    assert_eq!(end.children[2].children.last(), Some(&want.children[2]));
    assert_eq!(end.children[1], before.children[1]);
    // the end frame draws the target plus the unselected piece
    let mut expected = drawn(&want);
    expected.push(before.children[1].points.clone());
    expected.sort_by(|a, b| a[0].x.total_cmp(&b[0].x).then(a[0].y.total_cmp(&b[0].y)));
    assert_eq!(drawn(&end), expected);
    assert_eq!(tl.frame_at(1.0).unwrap().items.len(), 5);
    // halfway, the extra child comes from the center of the pieces, as `align_vitems` pads it
    let mid = tl.eval_item(g, 0.5).unwrap();
    let k = mid.children[2].children.last().unwrap();
    assert!(
        (k.stroke.paint.color().3 - want.children[2].stroke.paint.color().3 * 0.5).abs() < 1e-4
    );
    let from = VItem::group(vec![before.children[0].clone(), before.children[2].clone()]);
    let way = (from.center() + want.children[2].center()) * 0.5;
    assert!((k.center() - way).length() < 1e-4);
}

#[test]
fn transform_parts_to_childless_target() {
    let mut sc = scene();
    let g = group3(&mut sc);
    let before = sc.get(g).clone();
    let p = sc.resolve(g.parts(&[&[0], &[2]]));
    let mut circle = Circle::new(1.0).stroke(RED, 6.0).build();
    circle.root_mut().shift(DOWN);
    let target = sc.add_hidden(circle);
    sc.play(Transform::new(p, target).rate(linear));
    let want = sc.get(target).clone();
    let tl = sc.finish();
    let end = tl.eval_item(g, 1.0).unwrap();
    // piece 0 is the circle, with its style; piece 2 is an invisible leftover
    assert_eq!(end.children[0], want);
    assert!(!visible(&end.children[2]));
    assert_eq!(end.children[1], before.children[1]);
    let mut expected = vec![want.points.clone(), before.children[1].points.clone()];
    expected.sort_by(|a, b| a[0].x.total_cmp(&b[0].x).then(a[0].y.total_cmp(&b[0].y)));
    assert_eq!(drawn(&end), expected);
    // halfway, piece 0 is visibly morphing into the circle
    let mid = tl.eval_item(g, 0.5).unwrap();
    let k = &mid.children[0];
    assert!(visible(k));
    assert!(k.points != before.children[0].points && k.points != want.points);
    let c = (before.children[0].center() + want.center()) * 0.5;
    assert!((k.center() - c).length() < 1e-3);
    assert!((k.stroke.width - (before.children[0].stroke.width + 6.0) * 0.5).abs() < 1e-4);
}

/// What is seen of three pieces at `t`: their centers and the opacity of their fill.
fn seen(tl: &Timeline, g: Handle<VItem>, t: f32) -> Vec<(Vec3, f32)> {
    let g = tl.eval_item(g, t).unwrap();
    let seen = |v: &VItem| (v.center(), v.fill.opacity);
    g.children.iter().map(seen).collect()
}

fn row_of_dots(sc: &mut Scene) -> Handle<VItem> {
    sc.add(vgroup![Dot(LEFT), Dot(ORIGIN), Dot(RIGHT)])
}

#[test]
fn several_parts_fade_out_at_once() {
    let mut sc = scene();
    let g = row_of_dots(&mut sc);
    let (first, last) = (g.part(&[0]), g.part(&[2]));
    sc.play((FadeOut(first).rate(linear), FadeOut(last).rate(linear)));
    sc.wait(1.0);
    let first = sc.resolve(g.part(&[0]));
    sc.play(FadeIn(first).rate(linear));
    let tl = sc.finish();
    let opacities = |t| seen(&tl, g, t).iter().map(|p| p.1).collect::<Vec<_>>();
    assert_eq!(opacities(0.0), [1.0, 1.0, 1.0]);
    assert_eq!(opacities(0.5), [0.5, 1.0, 0.5]);
    assert_eq!(opacities(1.5), [0.0, 1.0, 0.0]);
    assert_eq!(opacities(2.5), [0.5, 1.0, 0.0]);
}

#[test]
fn a_part_that_fades_out_does_not_stop_the_next_ones() {
    // the second one starts before the first one ends, and the third one ends after it
    let mut sc = scene();
    let g = row_of_dots(&mut sc);
    let [a, b, c] = [0, 1, 2].map(|i| sc.resolve(g.part(&[i])));
    sc.play(LaggedStart(
        (
            FadeOut(a).rate(linear),
            b.anim().shift(UP).rate(linear),
            Uncreate(c).rate(linear),
        ),
        0.5,
    ));
    sc.play(b.anim().shift(UP).rate(linear));
    let tl = sc.finish();
    let at = |t| seen(&tl, g, t);
    assert_eq!(at(0.25)[0].1, 0.75);
    assert_eq!(at(0.75)[0].1, 0.25);
    assert!((at(0.75)[1].0 - UP * 0.25).length() < 1e-4);
    assert_eq!(at(1.25)[0].1, 0.0);
    assert!((at(1.25)[1].0 - UP * 0.75).length() < 1e-4);
    assert!((at(1.75)[1].0 - UP).length() < 1e-4);
    assert_eq!(at(2.5)[2].1, 0.0);
    assert!((at(2.5)[1].0 - UP * 1.5).length() < 1e-4);
}

#[test]
fn a_part_that_fades_out_ends_before_another_one_does() {
    for reversed in [false, true] {
        let mut sc = scene();
        let g = row_of_dots(&mut sc);
        let long = FadeOut(g.part(&[0])).duration(2.0).rate(linear);
        let short = FadeOut(g.part(&[2])).rate(linear);
        if reversed {
            sc.play((short, long));
        } else {
            sc.play((long, short));
        }
        let tl = sc.finish();
        let opacities = |t| seen(&tl, g, t).iter().map(|p| p.1).collect::<Vec<_>>();
        assert_eq!(opacities(0.5), [0.75, 1.0, 0.5]);
        assert_eq!(opacities(1.5), [0.25, 1.0, 0.0]);
        assert_eq!(opacities(2.0), [0.0, 1.0, 0.0]);
    }
}

#[test]
fn several_parts_turn_into_other_items_at_once() {
    let mut sc = scene();
    let g = row_of_dots(&mut sc);
    let goals = [Square(1.0), Square(2.0)].map(|s| s.shift(UP).on(&mut sc));
    let (a, b) = (sc.resolve(g.part(&[0])), sc.resolve(g.parts(&[&[1], &[2]])));
    sc.play((Transform(a, goals[0]), Transform(b, goals[1])));
    let pieces = sc.get(g).children.clone();
    assert!((pieces[0].width() - 1.0).abs() < 1e-4);
    assert!((pieces[1].width() - 2.0).abs() < 1e-4);
    let half = sc.finish().eval_item(g, 0.5).unwrap();
    assert!((half.children[0].center() - (LEFT + UP) / 2.0).length() < 1e-4);
}

#[test]
fn several_parts_are_replaced_at_once() {
    let mut sc = scene();
    let g = row_of_dots(&mut sc);
    let goals = [LEFT, RIGHT].map(|to| Square(1.0).shift(to + UP).on(&mut sc));
    let (a, b) = (sc.resolve(g.part(&[0])), sc.resolve(g.part(&[2])));
    sc.play((
        ReplacementTransform(a, goals[0]),
        ReplacementTransform(b, goals[1]),
    ));
    sc.wait(1.0);
    let tl = sc.finish();
    let opacities: Vec<_> = seen(&tl, g, 1.5).iter().map(|p| p.1).collect();
    assert_eq!(opacities, [0.0, 1.0, 0.0]);
    assert!(goals.iter().all(|&h| tl.eval_item(h, 1.5).is_some()));
}

#[test]
#[should_panic(expected = "reorder so earlier-starting animations come first")]
fn a_part_that_starts_before_one_that_is_recorded_still_panics() {
    let mut sc = scene();
    let g = row_of_dots(&mut sc);
    let (a, b) = (sc.resolve(g.part(&[0])), sc.resolve(g.part(&[2])));
    sc.play((
        Succession((Wait(1.0), a.anim().shift(UP))),
        b.anim().shift(UP),
    ));
}
