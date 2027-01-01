//! What of the core acts on some epicycles: the camera, an inset, and `Restore`.

use fernim_core::prelude::*;
use fernim_core::scene::Inset;
use fernim_core::timeline::Timeline;
use fernim_fourier::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// A pixel of a video 1080 high.
const PIXEL: f32 = 8.0 / 1080.0;

#[test]
fn the_short_way_to_make_them() {
    let figure = Square(2.0).build();
    let [a, b] = [Epicycles(&figure, 3), Epicycles::new(&figure, 3)].map(|x| format!("{x:?}"));
    assert_eq!(a, b);
}

#[test]
fn it_follows_what_spins_with_an_inset_on_it() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&Square(4.0).build(), 20));
    let lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(arms.tip(), 0.6);
    let lens = sc.add(lens);
    sc.play((
        arms.spin(0.2),
        sc.camera().anim().zoom(3.0).follow(arms.tip()),
    ));
    let from = sc.time();
    sc.wait(3.0);
    let to = sc.time();
    let tl = sc.finish();
    for t in (0..=180).map(|i| from + (to - from) * i as f32 / 180.0) {
        let camera = tl.frame_at(t).unwrap().camera;
        let tip = tl.eval_item(arms, t).unwrap().tip();
        assert!((camera.focus - tip).length() < PIXEL / 3.0);
    }
    assert!(tl.eval_item(lens, to).is_some());
}

/// The largest step of the points of `h` between frames, from `t` on.
fn largest_step<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> f32 {
    fn all(v: &VItem, out: &mut Vec<Vec3>) {
        out.extend(v.points.first());
        v.children.iter().for_each(|v| all(v, out));
    }
    let points = |i: i32| {
        let mut out = Vec::new();
        let now = tl.eval_item(h, t + i as f32 / 60.0).unwrap();
        all(now.root(), &mut out);
        out
    };
    let far = |a: Vec<Vec3>, b: Vec<Vec3>| {
        // the same parts are there all the time but at the ends
        let far = a.iter().zip(&b).map(|(a, b)| a.distance(*b));
        far.fold(0.0, f32::max)
    };
    (2..58)
        .map(|i| far(points(i), points(i + 1)))
        .fold(0.0, f32::max)
}

#[test]
fn they_go_back_little_by_little() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&Square(2.0).build(), 5));
    sc.save(arms);
    sc.play(Transform(arms, Square(1.0)));
    sc.play(Restore(arms));
    let step = largest_step(&sc.finish(), arms, 1.0);
    assert!(step > 0.01 && step < 0.4, "{step}");
}
