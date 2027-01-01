//! `LaggedStartMap`, and groups in rows and columns.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn dots(n: usize) -> VItem {
    let dot = |i: usize| Dot(RIGHT * i as f32).radius(0.1).into();
    VItem::group((0..n).map(dot).collect())
}

/// Which of the circles are seen at `t`.
fn seen(tl: &Timeline, t: f32) -> Vec<usize> {
    let frame = tl.frame_at(t).unwrap();
    let is_seen = |v: &&VItem| !v.points.is_empty() && (v.has_fill() || v.has_stroke());
    let at = |v: &VItem| v.center().x.round() as usize;
    frame.items.iter().filter(is_seen).map(at).collect()
}

#[test]
fn a_hidden_group_appears_one_by_one() {
    let mut sc = scene();
    sc.wait(1.0);
    let group = dots(3).on(&mut sc);
    sc.play(LaggedStartMap(FadeIn, group, 1.0));
    sc.wait(1.0);
    assert_eq!(sc.time(), 5.0);
    let tl = sc.finish();
    assert!(seen(&tl, 0.5).is_empty());
    assert_eq!(seen(&tl, 1.5), [0]);
    assert_eq!(seen(&tl, 2.5), [0, 1]);
    assert_eq!(seen(&tl, 3.5), [0, 1, 2]);
    assert_eq!(seen(&tl, 4.5), [0, 1, 2]);
}

#[test]
fn so_does_a_new_item_and_one_later_in_a_succession() {
    let mut sc = scene();
    sc.play(LaggedStartMap(GrowFromCenter, dots(2), 1.0));
    let tl = sc.finish();
    assert_eq!(seen(&tl, 0.5), [0]);
    assert_eq!(seen(&tl, 1.5), [0, 1]);

    let mut sc = scene();
    let group = dots(2).on(&mut sc);
    sc.play(Succession((Wait(1.0), LaggedStartMap(FadeIn, group, 1.0))));
    let tl = sc.finish();
    assert!(seen(&tl, 0.5).is_empty());
    assert_eq!(seen(&tl, 1.5), [0]);
    assert_eq!(seen(&tl, 2.5), [0, 1]);
}

#[test]
fn a_group_that_is_seen_stays_so() {
    let mut sc = scene();
    let group = sc.add(dots(3));
    let up = |dot: Target<VItem>| dot.anim().shift(UP).duration(0.5);
    sc.play(LaggedStartMap(up, group, 0.5).duration(2.0));
    assert_eq!(sc.time(), 2.0);
    assert!(
        sc.get(group)
            .children
            .iter()
            .all(|c| (c.center().y - 1.0).abs() < 1e-5)
    );
    sc.play(LaggedStartMap(FadeOut, group, 1.0));
    let tl = sc.finish();
    assert_eq!(seen(&tl, 0.0), [0, 1, 2]);
    assert_eq!(seen(&tl, 3.5), [1, 2]);
}

#[test]
fn it_is_the_same_as_a_lagged_start_of_each_one() {
    let by_hand = |sc: &mut Scene, group: Handle<VItem>| {
        let anims = [0, 1, 2, 3].map(|i| Indicate(group.part(&[i])));
        sc.play(LaggedStart(anims, 0.2));
    };
    let mapped = |sc: &mut Scene, group: Handle<VItem>| {
        sc.play(LaggedStartMap(Indicate, group, 0.2));
    };
    let frames = |play: &dyn Fn(&mut Scene, Handle<VItem>)| {
        let mut sc = scene();
        let group = sc.add(dots(4));
        play(&mut sc, group);
        let tl = sc.finish();
        let at = |i| tl.frame_at(i as f32 * 0.1).unwrap().items;
        (tl.duration(), (0..16).map(at).collect::<Vec<_>>())
    };
    assert_eq!(frames(&by_hand), frames(&mapped));
}

#[test]
fn a_group_without_children_takes_no_time() {
    let mut sc = scene();
    let group = sc.add(VItem::group(Vec::new()));
    sc.play(LaggedStartMap(FadeIn, group, 0.5));
    assert_eq!(sc.time(), 0.0);
}

#[test]
#[should_panic(expected = "fernim: invalid lag ratio -1")]
fn a_lag_ratio_is_not_negative() {
    let _ = LaggedStartMap(FadeIn, dots(1), -1.0);
}

#[test]
fn a_grid_goes_by_rows_and_keeps_its_center() {
    let sizes = [(1.0, 1.0), (2.0, 0.5), (0.5, 0.5), (1.0, 1.0), (1.0, 1.0)];
    let boxes = sizes.map(|(w, h)| Rectangle(w, h).into());
    let mut grid = VItem::group(boxes.into());
    grid.root_mut().shift(UP * 3.0 + OUT);
    let center = grid.center();
    grid.root_mut().arrange_in_grid(2, 0.5);
    assert!((grid.center() - center).length() < 1e-5);
    let at = |i: usize| grid.children[i].center() - grid.children[0].center();
    // the cells are 2 by 1
    for (i, (column, row)) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2)]
        .into_iter()
        .enumerate()
    {
        let want = Vec3::new(2.5 * column as f32, -1.5 * row as f32, 0.0);
        assert!((at(i) - want).length() < 1e-5, "{i}");
    }
}

#[test]
fn a_grid_without_columns_or_children_is_left() {
    let mut group = dots(3);
    group.root_mut().arrange_in_grid(0, 1.0);
    assert_eq!(group, dots(3));
    let empty = VItem::group(Vec::new());
    assert_eq!(empty.clone().arrange_in_grid(4, 1.0), empty);
    // one row with more columns than children
    let row = dots(3).arrange_in_grid(9, 0.8);
    assert!((row.width() - 2.2).abs() < 1e-5);
}
