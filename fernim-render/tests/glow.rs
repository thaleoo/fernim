//! Dots that shine.

mod common;

use common::{at, bytes, look, off, place, render, scene};
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::Image;

const VIEWS: [(f32, f32, f32); 5] = [
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 50.0),
    (30.0, 60.0, 0.0),
    (-20.0, 65.0, 40.0),
    (200.0, 90.0, 60.0),
];

fn linear_light(c: u8) -> f32 {
    fernim_render::srgb_to_linear(f32::from(c) / 255.0)
}

/// How many whole pixels of white there are, on black.
fn light(img: &Image) -> f32 {
    img.rgba.chunks_exact(4).map(|p| linear_light(p[0])).sum()
}

/// How much there is at this fraction of the radius.
fn part(away: f32, factor: f32) -> f32 {
    let square = away * away;
    ((1.0 - square) / (1.0 + 4.0 * square)).powf(factor)
}

/// All that there is in one, for each square of its radius.
fn whole(factor: f32) -> f32 {
    let steps = (0..2000).map(|i| (i as f32 + 0.5) / 2000.0);
    steps.map(|r| part(r, factor) * TAU * r / 2000.0).sum()
}

/// A scene of 1080p with nothing behind.
fn on_black(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        background: BLACK,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

/// It is as large as it says, whatever the camera, and round.
#[test]
fn the_light_falls_from_the_middle_to_the_edge() {
    let Some(gpu) = common::gpu() else { return };
    for (i, view) in VIEWS.into_iter().enumerate() {
        let factor = [2.0, 1.0, 4.0, 2.0, 0.5][i];
        let p = Vec3::new(0.3, -0.2, 0.4 * i as f32 - 0.8);
        let radius = 1.2;
        let tl = on_black(|sc| {
            sc.add(GlowDot(p).radius(radius).glow_factor(factor));
            look(sc, view);
        });
        let cam = tl.frame_at(0.0).unwrap().camera;
        let img = render(gpu, &tl, 0.0);
        let center = cam.project(p).unwrap().truncate();
        // what is to the right of the camera is at the same distance
        let side = cam.project(p + cam.rotation() * RIGHT * radius).unwrap();
        let seen = side.truncate().distance(center);
        for step in 0..60 {
            let away = step as f32 / 50.0;
            let along = Vec2::from_angle(step as f32) * seen * away;
            let [column, row] = place(&img, center + along).unwrap();
            let want = if away < 1.0 { part(away, factor) } else { 0.0 };
            let got = linear_light(at(&img, column, row)[0]);
            assert!((got - want).abs() < 0.02, "{away}: {got}, {want}, {view:?}");
        }
    }
}

/// Smaller than a pixel it gets darker, but is still there wherever it is.
#[test]
fn tiny_ones_keep_their_light() {
    let Some(gpu) = common::gpu() else { return };
    for px in [0.5_f32, 1.0, 2.0, 4.0] {
        let tl = on_black(|sc| {
            // each at another place of its pixel
            let all = (0..200).map(|i| {
                let (i, j) = ((i % 20) as f32, (i / 20) as f32);
                let p = Vec3::new(i * 15.05 - 150.0, j * 15.05 - 100.0, 0.0);
                GlowDot(p * 8.0 / 1080.0).radius(px * 8.0 / 1080.0)
            });
            sc.add(Group(all));
        });
        let got = light(&render(gpu, &tl, 0.0)) / 200.0;
        let want = whole(2.0) * px * px;
        assert!((got / want - 1.0).abs() < 0.12, "{px}: {got}, {want}");
    }
}

#[test]
fn a_zoom_and_a_scale_make_it_larger() {
    let Some(gpu) = common::gpu() else { return };
    let size = |zoom: f32, scale: f32| {
        let tl = on_black(|sc| {
            sc.add(GlowDot(ORIGIN).radius(0.4).scale(scale));
            sc.set(sc.camera(), |c| c.height = 8.0 / zoom);
        });
        light(&render(gpu, &tl, 0.0))
    };
    let one = size(1.0, 1.0);
    for (zoom, scale) in [(3.0, 1.0), (1.0, 3.0), (6.0, 0.5)] {
        let times = size(zoom, scale) / one;
        assert!((times / 9.0 - 1.0).abs() < 0.02, "{times}");
    }
}

/// With no light in the middle more than elsewhere, it is a `Dot`.
#[test]
fn without_a_factor_it_is_a_disc() {
    let Some(gpu) = common::gpu() else { return };
    let glow = |factor| {
        let dot = GlowDot(UR).radius(0.7).color(TEAL).glow_factor(factor);
        render(gpu, &scene(|sc| _ = sc.add(dot)), 0.0)
    };
    let dot = scene(|sc| _ = sc.add(Dot(UR).radius(0.7).color(TEAL)));
    let dot = render(gpu, &dot, 0.0);
    for factor in [0.0, -3.0] {
        let img = glow(factor);
        // some of the edge is not the same, as that of a figure is smoothed in another way
        let pairs = img.rgba.chunks_exact(4).zip(dot.rgba.chunks_exact(4));
        let other = pairs.filter(|(a, b)| a != b).count();
        assert!(other < 120, "{other}");
        assert!((light(&img) / light(&dot) - 1.0).abs() < 1e-3);
    }
    for factor in [f32::NAN, f32::INFINITY] {
        let img = glow(factor);
        assert!(img.rgba.chunks_exact(4).all(|p| p == &img.rgba[..4]));
    }
}

#[test]
fn a_ball_hides_it_from_behind() {
    let Some(gpu) = common::gpu() else { return };
    for view in VIEWS {
        for (away, is_seen) in [(-3.0, false), (1.6, true), (3.0, true)] {
            let tl = scene(|sc| {
                look(sc, view);
                let toward = sc.get(sc.camera()).rotation() * OUT;
                sc.add(GlowDot(toward * away).radius(0.5).color(YELLOW));
                sc.add(Sphere(1.5).fill(BLUE, 1.0));
            });
            let [r, _, b] = at(&render(gpu, &tl, 0.0), 160, 90);
            assert_eq!(r > b, is_seen, "{view:?}, {away}");
        }
    }
}

/// On flat figures it follows the order in which they were added, as they do.
#[test]
fn it_is_over_what_was_there_and_under_what_comes_later() {
    let Some(gpu) = common::gpu() else { return };
    let light = || GlowDot(ORIGIN).radius(1.0).color(YELLOW);
    let square = || Square(1.0).fill(BLUE, 1.0).stroke(BLUE, 0.0);
    let over = scene(|sc| {
        sc.add(square());
        sc.add(light());
    });
    let under = scene(|sc| {
        sc.add(light());
        sc.add(square());
    });
    let middle = |tl: &Timeline| at(&render(gpu, tl, 0.0), 160, 90);
    // a bit of what is behind is seen as soon as it is not the very middle
    assert!(off(middle(&over), bytes(YELLOW)) < 40);
    assert_eq!(middle(&under), bytes(BLUE));
}

/// One that is fixed is the same through a camera that turns.
#[test]
fn it_stays_on_the_screen() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        look(sc, (40.0, 60.0, 50.0));
        sc.add(GlowDot(ORIGIN).radius(0.8).color(RED).fixed());
    });
    let turned = render(gpu, &tl, 0.0);
    let still = scene(|sc| _ = sc.add(GlowDot(ORIGIN).radius(0.8).color(RED)));
    assert_eq!(turned.rgba, render(gpu, &still, 0.0).rgba);
}
