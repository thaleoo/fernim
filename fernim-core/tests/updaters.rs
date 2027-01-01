use fernim_core::prelude::*;
use fernim_core::timeline::EvalError;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// A tracker 0→10 in 1 s (linear) and a dot that follows x = tracker.
fn follower() -> (Scene, Handle<ValueTracker>, Handle<VItem>) {
    let mut sc = scene();
    let tr = sc.add(ValueTracker::new(0.0));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |d, cx| {
        let x = cx.value(tr);
        d.move_to(Vec3::new(x, 0.0, 0.0));
    });
    (sc, tr, dot)
}

#[test]
fn updater_runs_during_play() {
    let (mut sc, tr, dot) = follower();
    sc.play(tr.anim().value(10.0).rate(linear));
    let tl = sc.finish();
    assert!((tl.eval_item(dot, 0.5).unwrap().center().x - 5.0).abs() < 1e-4);
    assert!((tl.eval_item(dot, 1.0).unwrap().center().x - 10.0).abs() < 1e-4);
}

#[test]
fn updater_keeps_running_during_wait() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, |d, cx| {
        d.move_to(Vec3::new(cx.t(), cx.t_local(), 0.0));
    });
    sc.wait(2.0);
    let tl = sc.finish();
    let c = tl.eval_item(dot, 1.5).unwrap().center();
    assert!((c - Vec3::new(1.5, 1.5, 0.0)).length() < 1e-4);
}

#[test]
fn always_redraw_reads_tracker() {
    let mut sc = scene();
    let tr = sc.add(ValueTracker::new(0.0));
    let line = sc.add(Line::new(ORIGIN, RIGHT));
    sc.always_redraw(line, move |cx| Line::new(ORIGIN, RIGHT * cx.value(tr)));
    sc.play(tr.anim().value(10.0).rate(linear));
    let tl = sc.finish();
    assert!((tl.eval_item(line, 0.5).unwrap().width() - 5.0).abs() < 1e-4);
}

#[test]
fn get_during_recording_is_baked() {
    let (mut sc, tr, dot) = follower();
    sc.play(tr.anim().value(10.0));
    assert!((sc.get(dot).center().x - 10.0).abs() < 1e-4);
    sc.set(tr, |t| t.value = 3.0);
    assert!((sc.get(dot).center().x - 3.0).abs() < 1e-4);
}

#[test]
fn clear_updaters_bakes_state() {
    let (mut sc, tr, dot) = follower();
    sc.play(tr.anim().value(10.0).rate(linear));
    sc.clear_updaters(dot);
    assert!((sc.get(dot).center().x - 10.0).abs() < 1e-4);
    sc.play(tr.anim().value(0.0));
    assert!((sc.get(dot).center().x - 10.0).abs() < 1e-4);
    let tl = sc.finish();
    assert!((tl.eval_item(dot, 0.5).unwrap().center().x - 5.0).abs() < 1e-4);
    assert!((tl.eval_item(dot, 1.5).unwrap().center().x - 10.0).abs() < 1e-4);
    assert!((tl.eval_item(dot, 2.0).unwrap().center().x - 10.0).abs() < 1e-4);
}

#[test]
fn cycle_is_error() {
    let mut sc = scene();
    let a = sc.add(ValueTracker::new(1.0));
    let b = sc.add(ValueTracker::new(2.0));
    sc.name(a, "a");
    sc.name(b, "b");
    sc.always(a, move |v, cx| v.value = cx.value(b));
    sc.always(b, move |v, cx| v.value = cx.value(a));
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(matches!(tl.frame_at(0.0), Err(EvalError::Cycle { .. })));
    assert_eq!(
        tl.frame_at(0.5),
        Err(EvalError::Cycle {
            items: vec!["a".into(), "b".into()]
        })
    );
    assert!(tl.eval_item(a, 0.5).is_none());
}

#[test]
fn chained_dependencies_without_cycle() {
    let mut sc = scene();
    let tr = sc.add(ValueTracker::new(0.0));
    let a = sc.add(Dot::new(ORIGIN));
    let b = sc.add(Dot::new(ORIGIN));
    // b is declared before a and reads a, which reads the tracker
    sc.always(b, move |d, cx| {
        let c = cx.get(a).center();
        d.move_to(c + UP);
    });
    sc.always(a, move |d, cx| {
        d.move_to(RIGHT * cx.value(tr));
    });
    sc.play(tr.anim().value(4.0).rate(linear));
    let tl = sc.finish();
    let f = tl.frame_at(0.5).unwrap();
    assert_eq!(f.items.len(), 2);
    let cb = tl.eval_item(b, 0.5).unwrap().center();
    assert!((cb - Vec3::new(2.0, 1.0, 0.0)).length() < 1e-4);
}

#[test]
fn deterministic() {
    let (mut sc, tr, _dot) = follower();
    sc.play(tr.anim().value(10.0));
    let tl = sc.finish();
    assert_eq!(
        tl.frame_at(0.37).unwrap().items,
        tl.frame_at(0.37).unwrap().items
    );
}

#[test]
fn updater_on_part_reads_other_items() {
    let mut sc = scene();
    let tr = sc.add(ValueTracker::new(0.0));
    let g = sc.add(vgroup![Square::new(1.0), Square::new(1.0)]);
    let p1 = sc.resolve(g.part(&[1]));
    sc.always(p1, move |v, cx| {
        v.move_to(UP * cx.value(tr));
    });
    sc.play(tr.anim().value(2.0).rate(linear));
    let tl = sc.finish();
    let gv = tl.eval_item(g, 0.5).unwrap();
    assert!((gv.children[1].center() - UP).length() < 1e-4);
    assert!(gv.children[0].center().length() < 1e-4);
    // get on a part
    assert!((tl.eval_item(p1, 1.0).unwrap().center() - UP * 2.0).length() < 1e-4);
}

#[test]
fn get_reads_hidden_items() {
    let mut sc = scene();
    let target = sc.add_hidden(Dot::new(UP * 2.0));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |d, cx| {
        let c = cx.get(target).center();
        d.move_to(c);
    });
    assert!((sc.get(dot).center() - UP * 2.0).length() < 1e-4);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(target, 0.5).is_none());
    assert!((tl.eval_item(dot, 0.5).unwrap().center() - UP * 2.0).length() < 1e-4);
}
