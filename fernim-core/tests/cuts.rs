//! The frames at which each `play` and `wait` of a scene starts.

use fernim_core::prelude::*;

fn scene(fps: u32) -> Scene {
    Scene::new(SceneConfig {
        fps,
        ..Default::default()
    })
}

#[test]
fn every_play_and_wait_starts_a_cut() {
    let mut sc = scene(60);
    let sq = sc.add(Square::new(1.0));
    sc.play(sq.anim().shift(UP).duration(1.0));
    sc.wait(0.5);
    sc.play(sq.anim().shift(UP).duration(2.0));
    assert_eq!(sc.finish().cuts(), [0, 60, 90]);
}

#[test]
fn the_parts_of_a_composition_start_no_cut() {
    let mut sc = scene(60);
    let sq = sc.add(Square::new(1.0));
    sc.play(Succession::new(vec![
        Box::new(sq.anim().shift(UP).duration(1.0)),
        Box::new(sq.anim().shift(UP).duration(1.0)),
    ]));
    sc.wait(1.0);
    assert_eq!(sc.finish().cuts(), [0, 120]);
}

#[test]
fn what_lasts_nothing_starts_no_cut() {
    let mut sc = scene(60);
    let sq = sc.add(Square::new(1.0));
    sc.wait(1.0);
    sc.wait(0.0);
    sc.play(sq.anim().shift(UP).duration(0.0));
    sc.wait(1.0);
    assert_eq!(sc.finish().cuts(), [0, 60]);
}

#[test]
fn cuts_on_the_same_frame_count_once() {
    let mut sc = scene(60);
    sc.wait(0.001);
    sc.wait(0.001);
    sc.wait(1.0);
    assert_eq!(sc.finish().cuts(), [0, 1]);
}

#[test]
fn no_cut_past_the_last_frame() {
    let mut sc = scene(60);
    sc.wait(1.0);
    // too short to add a frame
    sc.wait(0.000_001);
    let tl = sc.finish();
    assert_eq!(tl.frame_count(), 60);
    assert_eq!(tl.cuts(), [0]);
}

#[test]
fn rounding_moves_no_cut() {
    let mut sc = scene(30);
    for _ in 0..10 {
        sc.wait(0.1);
    }
    assert_eq!(sc.finish().cuts(), [0, 3, 6, 9, 12, 15, 18, 21, 24, 27]);
}

#[test]
fn an_empty_scene_has_no_cuts() {
    assert!(scene(60).finish().cuts().is_empty());
}

#[test]
fn the_first_cut_is_frame_zero_after_an_add() {
    let mut sc = scene(60);
    sc.add(Square::new(1.0));
    sc.wait(1.0);
    assert_eq!(sc.finish().cuts(), [0]);
}
