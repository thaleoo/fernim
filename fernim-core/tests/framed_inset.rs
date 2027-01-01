//! `Inset::framed`: an inset with a frame around what it looks at and the lines from there.

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::scene::Inset;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn vertical() -> Scene {
    Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..SceneConfig::default()
    })
}

/// The center and the sides of what is around `points`.
fn around(points: &[Vec3]) -> [Vec2; 2] {
    let (lo, hi) = points.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| {
        (lo.min(p.truncate()), hi.max(p.truncate()))
    });
    [(lo + hi) / 2.0, hi - lo]
}

/// What a framed inset draws at `t`: its view, its frame and its lines.
struct Seen {
    camera: Camera,
    view: VItem,
    frame: VItem,
    lines: Vec<VItem>,
}

/// `None` if there is no inset.
fn seen(tl: &Timeline, t: f32) -> Option<Seen> {
    let items = tl.frame_at(t).unwrap().items;
    let i = items
        .iter()
        .position(|v| matches!(v.kind, Kind::View { .. }))?;
    let Kind::View { camera, .. } = items[i].kind else {
        unreachable!();
    };
    Some(Seen {
        camera,
        view: items[i].clone(),
        frame: items[i + 1].clone(),
        lines: items[i + 2..].to_vec(),
    })
}

fn same(a: &VItem, b: &VItem) -> bool {
    let near = |(p, q): (&Vec3, &Vec3)| (*p - *q).length() < 1e-4;
    a.points.len() == b.points.len()
        && a.points.iter().zip(&b.points).all(near)
        && a.placement == b.placement
}

#[test]
fn framed_is_the_three_of_them() {
    let film = |framed: bool| {
        let mut sc = scene();
        let dot = Dot(LEFT * 3.0).on(&mut sc);
        let mut lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(dot, 0.6);
        lens = lens.border(YELLOW, 3.0);
        if framed {
            sc.add(lens.framed());
        } else {
            let lens = sc.add(lens);
            sc.add(lens.frame());
            sc.add(lens.lines());
        }
        sc.play(dot.anim().shift(UP * 2.0));
        sc.play(sc.camera().anim().zoom(1.5));
        sc.finish()
    };
    let (one, three) = (film(true), film(false));
    for i in 0..=20 {
        let t = i as f32 / 10.0;
        let now = seen(&one, t).unwrap();
        let items = three.frame_at(t).unwrap().items;
        let is_guide = |v: &&VItem| v.placement == Some(Placement::Screen) && !v.points.is_empty();
        let apart: Vec<&VItem> = items.iter().filter(is_guide).collect();
        assert_eq!(apart.len(), 4);
        assert!(same(&now.view, apart[0]) && now.view.kind == apart[0].kind);
        assert!(same(&now.frame, apart[1]) && now.frame.stroke == apart[1].stroke);
        assert!(same(&now.lines[0], apart[2]) && same(&now.lines[1], apart[3]));
        // the lines are fainter
        let faint = Color(YELLOW.0, YELLOW.1, YELLOW.2, 0.4);
        assert_eq!(now.lines[0].stroke, Stroke::new(faint, 3.0));
    }
}

#[test]
fn it_opens_closes_and_fades_as_one() {
    let mut sc = scene();
    let lens = Inset(4.0, 3.0).framed().to_edge(DR, 0.4);
    let lens = lens.look_at(LEFT * 3.0, 0.6).on(&mut sc);
    sc.wait(1.0);
    sc.play(lens.open());
    sc.play(lens.close());
    sc.wait(1.0);
    sc.play(FadeIn(lens));
    sc.play(FadeOut(lens));
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [0.5, 3.5, 6.5] {
        assert!(tl.frame_at(t).unwrap().items.is_empty(), "at {t}");
    }
    // it comes out of its frame, which does not move
    let start = seen(&tl, 1.0).unwrap();
    assert_eq!(around(&start.view.points), around(&start.frame.points));
    assert!(start.lines.is_empty());
    for t in [1.5, 2.0, 2.5] {
        let now = seen(&tl, t).unwrap();
        assert!(same(&now.frame, &start.frame));
        assert_eq!(now.lines.len(), 2);
    }
    let half = seen(&tl, 4.5).unwrap();
    let alpha = |v: &VItem| match v.stroke.paint {
        Paint::Solid(color) => color.3,
        _ => panic!("it has one color"),
    };
    assert!((alpha(&half.frame) - alpha(&half.view)).abs() < 1e-5);
    assert!((alpha(&half.lines[0]) - 0.4 * alpha(&half.view)).abs() < 1e-5);
    assert!((0.1..0.9).contains(&alpha(&half.view)));
}

/// The sides of the screen, and how far the frame is from its nearest edge.
fn room(sc: &Scene) -> impl Fn(&VItem) -> f32 + use<> {
    let half = Vec2::new(sc.frame().width(), sc.frame().height()) / 2.0;
    move |frame| {
        let [center, size] = around(&frame.points);
        (half - center.abs() - size / 2.0).min_element()
    }
}

/// Where `p` is in the inset, as a part of its sides from the middle.
fn inside(now: &Seen, p: Vec3) -> Vec2 {
    let at = now.camera.project(p).unwrap().truncate() / 8.0;
    let [_, size] = around(&now.view.points);
    Vec2::new(at.x * size.y / size.x, at.y)
}

#[test]
fn the_frame_stays_on_the_screen() {
    for mut sc in [scene(), vertical()] {
        let room = room(&sc);
        let edge = sc.frame().corner(UR);
        let dot = Dot(edge * 0.5).on(&mut sc);
        let lens = Inset(2.0, 1.5).framed().look_at(dot, 0.6);
        let lens = sc.add(lens);
        // the point is not so near the edge that it would be out of the inset
        let near = edge - UR * 0.35;
        sc.play(dot.anim().move_to(near));
        sc.play(dot.anim().move_to(Vec3::new(-near.x, near.y, 0.0)));
        sc.play(lens.anim().height(1.4));
        sc.play(sc.camera().anim().zoom(0.8));
        let tl = sc.finish();
        for i in 0..=240 {
            let t = i as f32 / 60.0;
            let now = seen(&tl, t).unwrap();
            assert!(room(&now.frame) > 0.1 - 1e-4, "at {t}");
            let at = inside(&now, dot_at(&tl, dot, t));
            assert!(at.abs().max_element() < 0.4 + 1e-4, "{at} at {t}");
        }
        // in the middle while there is room
        assert!(inside(&seen(&tl, 0.0).unwrap(), edge * 0.5).length() < 1e-5);
    }
}

fn dot_at(tl: &Timeline, dot: Handle<VItem>, t: f32) -> Vec3 {
    tl.eval_item(dot, t).unwrap().center()
}

#[test]
fn the_point_crosses_the_edge() {
    let mut sc = scene();
    let dot = sc.add(Dot(RIGHT * 5.0 + UP));
    sc.add(Inset(4.0, 3.0).framed().to_edge(DL, 0.4).look_at(dot, 0.6));
    sc.play(dot.anim().shift(RIGHT * 6.0).rate(linear).duration(2.0));
    let tl = sc.finish();
    let mut before = seen(&tl, 0.0).unwrap();
    for i in 1..=120 {
        let t = i as f32 / 60.0;
        let now = seen(&tl, t).unwrap();
        let moved = (now.camera.focus - before.camera.focus).length();
        assert!(moved < 6.0 / 120.0 + 1e-3, "{moved} at {t}");
        let at = inside(&now, dot_at(&tl, dot, t));
        assert!(at.abs().max_element() < 0.4 + 1e-4, "{at} at {t}");
        before = now;
    }
}

#[test]
fn a_frame_larger_than_the_screen() {
    let mut sc = scene();
    let dot = sc.add(Dot(RIGHT));
    sc.add(Inset(4.0, 3.0).framed().look_at(dot, 2.0));
    sc.play(sc.camera().anim().zoom(10.0).move_to(RIGHT));
    let tl = sc.finish();
    let now = seen(&tl, 1.0).unwrap();
    assert!(inside(&now, RIGHT).length() < 1e-3);
    assert!(around(&now.frame.points)[1].y > 8.0);
}

#[test]
fn a_point_behind_the_camera() {
    let mut sc = scene();
    sc.set(sc.camera(), |c| (c.phi, c.fov) = (1.4, 1.0));
    let lens = Inset(4.0, 3.0).framed().look_at(DOWN * 50.0, 0.6);
    let lens = lens.on(&mut sc);
    sc.play(lens.open());
    let tl = sc.finish();
    for t in [0.3, 1.0] {
        let items = tl.frame_at(t).unwrap().items;
        assert_eq!(items.len(), 1, "only the inset");
        assert!(items[0].points.iter().all(|p| p.is_finite()));
    }
}

/// In perspective and from one side, what is in the frame is what is in the inset.
#[test]
fn from_a_turned_camera() {
    let mut sc = scene();
    let room = room(&sc);
    sc.set(sc.camera(), |c| {
        (c.theta, c.phi, c.fov) = (0.4, 0.9, 0.8);
    });
    let p = Vec3::new(5.0, 2.0, 0.5);
    sc.add(Inset(4.0, 3.0).framed().to_edge(DL, 0.4).look_at(p, 1.0));
    sc.wait(1.0);
    let tl = sc.finish();
    let now = seen(&tl, 0.0).unwrap();
    assert!(room(&now.frame) > 0.1 - 1e-3);
    // the point is at the same place of both
    let at = tl.frame_at(0.0).unwrap().camera.project(p).unwrap();
    let [center, size] = around(&now.frame.points);
    let in_frame = (at.truncate() - center) / size;
    assert!((in_frame - inside(&now, p)).length() < 2e-3);
}
