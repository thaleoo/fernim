use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

/// State of a falling body: vertical position and velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Body {
    y: f32,
    vy: f32,
}

impl Item for Body {}

impl Interpolate for Body {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Body {
            y: self.y + (other.y - self.y) * t,
            vy: self.vy + (other.vy - self.vy) * t,
        }
    }
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn value(tl: &Timeline, h: Handle<ValueTracker>, t: f32) -> f32 {
    tl.eval_item(h, t).unwrap().value()
}

#[test]
fn free_fall_matches_analytic() {
    let mut sc = scene();
    sc.substeps(10);
    let b = sc.add(Body { y: 0.0, vy: 0.0 });
    sc.simulate(b, |b, _cx, dt| {
        // semi-implicit Euler
        b.vy += -9.8 * dt;
        b.y += b.vy * dt;
    });
    assert_eq!(sc.time(), 0.0, "simulate does not advance the cursor");
    sc.wait(2.0);
    // pass 1: the state is the one at the start of the simulation
    assert_eq!(*sc.get(b), Body { y: 0.0, vy: 0.0 });
    let tl = sc.finish();
    let y = tl.eval_item(b, 1.0).unwrap().y;
    assert!((y - (-4.9)).abs() < 0.05, "y(1) = {y}");
    assert_eq!(tl.eval_item(b, 0.0).unwrap().y, 0.0);
}

#[test]
fn simulation_runs_alongside_play() {
    let mut sc = scene();
    let clock = sc.add(ValueTracker::new(0.0));
    let other = sc.add(ValueTracker::new(0.0));
    sc.simulate(clock, |c, _cx, dt| c.value += dt);
    sc.play(other.anim().value(1.0).duration(2.0));
    let tl = sc.finish();
    assert_eq!(tl.duration(), 2.0);
    for t in [0.5, 1.0, 1.5, 2.0] {
        assert!((value(&tl, clock, t) - t).abs() < 1e-3, "t = {t}");
    }
}

#[test]
fn stop_simulation_freezes() {
    let mut sc = scene();
    let clock = sc.add(ValueTracker::new(0.0));
    let s = sc.simulate(clock, |c, _cx, dt| c.value += dt);
    sc.wait(1.0);
    sc.stop_simulation(s);
    sc.wait(1.0);
    let tl = sc.finish();
    let at1 = value(&tl, clock, 1.0);
    assert!((at1 - 1.0).abs() < 1e-3);
    assert_eq!(value(&tl, clock, 1.5), at1);
    assert_eq!(value(&tl, clock, 2.0), at1);
}

fn coupled_scene() -> (Scene, Handle<VItem>) {
    let mut sc = scene();
    sc.substeps(4);
    let a = sc.add(Body { y: 1.0, vy: 0.0 });
    let b = sc.add(Body { y: -1.0, vy: 0.0 });
    // two masses joined by a spring
    sc.simulate(a, move |s, cx, dt| {
        let other = cx.get(b);
        s.vy += -4.0 * (s.y - other.y) * dt;
        s.y += s.vy * dt;
    });
    sc.simulate(b, move |s, cx, dt| {
        let other = cx.get(a);
        s.vy += -4.0 * (s.y - other.y) * dt;
        s.y += s.vy * dt;
    });
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |d, cx| {
        d.move_to(UP * cx.get(a).y);
    });
    sc.wait(3.0);
    (sc, dot)
}

#[test]
fn deterministic_samples() {
    let (sc1, dot) = coupled_scene();
    let (sc2, _) = coupled_scene();
    let (tl1, tl2) = (sc1.finish(), sc2.finish());
    for k in 0..tl1.frame_count() {
        let t = tl1.frame_time(k);
        assert_eq!(tl1.frame_at(t).unwrap(), tl2.frame_at(t).unwrap());
    }
    // the dot follows the simulated mass and has moved
    let y = tl1.eval_item(dot, 1.0).unwrap().center().y;
    assert!(y < 0.99 && y > -1.5, "y = {y}");
}

#[test]
fn sims_step_in_declaration_order() {
    let mut sc = scene();
    let a = sc.add(ValueTracker::new(0.0));
    let b = sc.add(ValueTracker::new(0.0));
    // a counts steps; b, declared later, sees a's value already advanced in the same step
    sc.simulate(a, |s, _cx, _dt| s.value += 1.0);
    sc.simulate(b, move |s, cx, _dt| s.value = cx.get(a).value);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!((value(&tl, a, 1.0) - 60.0).abs() < 1e-3);
    assert!((value(&tl, b, 1.0) - 60.0).abs() < 1e-3);
}

#[test]
fn sim_reads_animated_item_at_step_time() {
    let mut sc = scene();
    let tr = sc.add(ValueTracker::new(0.0));
    let follower = sc.add(ValueTracker::new(0.0));
    sc.simulate(follower, move |s, cx, _dt| s.value = cx.get(tr).value);
    sc.play(tr.anim().value(10.0).rate(linear));
    let tl = sc.finish();
    // one step of delay (1/60 s), as in any explicit integration
    assert!((value(&tl, follower, 0.5) - 5.0).abs() < 0.2);
}

#[test]
fn updaters_apply_on_top_of_simulation() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    sc.simulate(dot, |d, _cx, dt| {
        d.shift(RIGHT * dt);
    });
    sc.always(dot, |d, _cx| {
        d.shift(UP);
    });
    sc.wait(1.0);
    let tl = sc.finish();
    let c = tl.eval_item(dot, 1.0).unwrap().center();
    assert!((c - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-3, "{c:?}");
}

#[test]
fn hidden_simulated_item_drives_visible_one() {
    let mut sc = scene();
    let state = sc.add_hidden(Body { y: 0.0, vy: 1.0 });
    sc.simulate(state, |b, _cx, dt| b.y += b.vy * dt);
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |d, cx| {
        d.move_to(UP * cx.get(state).y);
    });
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(state, 0.5).is_none(), "stays hidden");
    let f = tl.frame_at(0.5).unwrap();
    assert_eq!(f.items.len(), 1);
    assert!((f.items[0].center().y - 0.5).abs() < 1e-3);
}

#[test]
#[should_panic(expected = "fernim: cannot animate or change ValueTracker#0")]
fn animate_while_simulated_panics() {
    let mut sc = scene();
    let h = sc.add(ValueTracker::new(0.0));
    sc.simulate(h, |s, _cx, dt| s.value += dt);
    sc.wait(1.0);
    sc.play(h.anim().value(3.0));
}

#[test]
#[should_panic(expected = "fernim: cannot animate or change ValueTracker#0")]
fn set_while_simulated_panics() {
    let mut sc = scene();
    let h = sc.add(ValueTracker::new(0.0));
    sc.simulate(h, |s, _cx, dt| s.value += dt);
    sc.set(h, |s| s.value = 1.0);
}

#[test]
fn animate_after_stop_is_allowed() {
    let mut sc = scene();
    let h = sc.add(ValueTracker::new(0.0));
    let s = sc.simulate(h, |s, _cx, dt| s.value += dt);
    sc.wait(1.0);
    sc.stop_simulation(s);
    sc.play(h.anim().value(5.0).rate(linear));
    let tl = sc.finish();
    assert!((value(&tl, h, 0.5) - 0.5).abs() < 1e-3);
    assert!((value(&tl, h, 2.0) - 5.0).abs() < 1e-4);
}

#[test]
#[should_panic(expected = "fernim: ValueTracker#0 is already simulated")]
fn simulate_twice_panics() {
    let mut sc = scene();
    let h = sc.add(ValueTracker::new(0.0));
    sc.simulate(h, |s, _cx, dt| s.value += dt);
    sc.simulate(h, |s, _cx, dt| s.value += dt);
}

#[test]
#[should_panic(expected = "fernim: substeps must be at least 1")]
fn zero_substeps_panics() {
    scene().substeps(0);
}
