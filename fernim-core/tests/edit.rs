//! The items with a type of their own are changed in place as a `VItem`.

use fernim_core::prelude::*;

#[test]
fn some_axes_are_changed_as_a_circle() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = sc.add(Axes());
    let circle = sc.add(Circle(1.0));
    sc.set(circle, |v| {
        v.shift(UR).scale_about(2.0, ORIGIN).stroke(RED, 3.0);
    });
    sc.set(axes, |v| {
        v.shift(UR).scale_about(2.0, ORIGIN).stroke(RED, 3.0);
    });
    let (axes, circle) = (sc.get(axes), sc.get(circle));
    assert!((axes.c2p(0.0, 0.0) - circle.center()).length() < 1e-4);
    assert!((axes.c2p(1.0, 0.0) - axes.c2p(0.0, 0.0)).length() > 1.0);
    let style = |v: &VItem| v.family().iter().any(|v| v.stroke == circle.stroke);
    assert!(style(axes.root()));
}

#[test]
fn an_updater_and_an_animation_change_them_too() {
    let mut sc = Scene::new(SceneConfig::default());
    let [live, moved] = [(); 2].map(|()| sc.add(NumberLine()));
    let circle = sc.add(Circle(0.5).shift(UP * 2.0));
    sc.always(live, move |line, cx| {
        line.next_to(&cx.get(circle), DOWN, 0.5);
    });
    sc.play(moved.anim().to(|line| {
        line.move_to(DOWN).fit_width(2.0);
    }));
    let tl = sc.finish();
    let root = |h: Handle<NumberLine>| tl.eval_item(h, 1.0).unwrap().root().clone();
    assert!((root(live).top().y - 1.0).abs() < 1e-4);
    assert!((root(moved).center() - DOWN).length() < 1e-4);
    assert!((root(moved).width() - 2.0).abs() < 1e-4);
}

#[test]
fn sectors_sweep_an_angle_as_an_arc() {
    for (start, angle) in [(0.0, PI / 2.0), (PI, PI / 3.0), (1.0, -2.0)] {
        let arc = Arc(2.0, start, angle).build();
        let ends = [arc.points[0], *arc.points.last().unwrap()];
        let sector = Sector(2.0, start, angle).build();
        let ring = AnnulusSector(1.0, 2.0, start, angle).build();
        for v in [sector, ring] {
            for p in ends {
                assert!(v.points.iter().any(|q| (*q - p).length() < 1e-5), "{p}");
            }
        }
    }
}
