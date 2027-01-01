use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn record() -> (Timeline, Handle<VItem>, f32) {
    let mut sc = Scene::new(SceneConfig::default());
    let graph = sc.add(
        FunctionGraph::new(|x| x.sin())
            .x_range(-3.0..=3.0)
            .stroke(BLUE, 3.0),
    );
    let h = sc.add(ValueTracker::new(1.0));
    let secant = sc.add(Line::new(ORIGIN, RIGHT));
    sc.always_redraw(secant, move |cx| {
        let h = cx.value(h);
        let (x0, x1) = (1.0_f32, 1.0 + h);
        Line::new(Vec3::new(x0, x0.sin(), 0.0), Vec3::new(x1, x1.sin(), 0.0))
    });
    sc.play(Create::new(graph));
    sc.play(h.anim().value(0.01).duration(5.0).rate(linear));
    sc.clear_updaters(secant);
    sc.play(secant.anim().stroke_color(YELLOW));
    sc.wait(1.0);
    let tl = sc.finish();
    let d = tl.duration();
    (tl, secant, d)
}

#[test]
fn frame_count_and_all_frames_ok() {
    let (tl, _, d) = record();
    assert_eq!(tl.frame_count(), (d * 60.0).ceil() as usize);
    for k in 0..tl.frame_count() {
        assert!(tl.frame_at(tl.frame_time(k)).is_ok(), "frame {k}");
    }
}

#[test]
fn secant_ends_yellow() {
    let (tl, secant, d) = record();
    assert_eq!(
        tl.eval_item(secant, d).unwrap().stroke.paint.color(),
        YELLOW
    );
}

#[test]
fn updaters_run_during_play() {
    let (tl, secant, _) = record();
    let a = tl.eval_item(secant, 0.5).unwrap();
    let b = tl.eval_item(secant, 2.5).unwrap();
    assert_ne!(a.points, b.points);
}
