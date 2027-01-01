//! Items fixed on the screen, and items that face the camera.

use fernim_core::item::{Kind, RenderList, align_vitems};
use fernim_core::prelude::*;
use fernim_core::timeline::Frame;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// Turned, zoomed and with perspective.
fn aim(cam: &mut Camera) {
    cam.focus = Vec3::new(0.5, -0.3, 0.2);
    (cam.theta, cam.phi, cam.roll) = (0.6, 0.9, 0.2);
    (cam.height, cam.fov) = (6.0, 40.0 * DEGREES);
}

fn camera() -> Camera {
    let mut cam = Camera::default();
    aim(&mut cam);
    cam
}

/// Where a point of a flat item is seen.
fn seen(v: &VItem, p: Vec3, cam: &Camera) -> Vec2 {
    let at = |p| cam.project(p).expect("it is seen").truncate();
    match v.placement {
        Some(Placement::Screen) => p.truncate(),
        Some(Placement::Facing) => {
            let c = v.pivot.expect("it has a pivot");
            at(c) + (p - c).truncate()
        }
        _ => at(p),
    }
}

fn curve_at(c: &[Vec3], t: f32) -> Vec3 {
    let u = 1.0 - t;
    c[0] * (u * u * u) + (c[1] * u + c[2] * t) * (3.0 * u * t) + c[3] * (t * t * t)
}

/// Points along the curves of each item of a frame that can be seen.
fn outlines(frame: &Frame) -> Vec<Vec<Vec2>> {
    let drawn = frame
        .items
        .iter()
        .filter(|v| v.has_stroke() || v.has_fill());
    let outline = |v: &VItem| {
        let curves = v.points.chunks_exact(4);
        let points = curves.flat_map(|c| (0..32).map(|i| curve_at(c, i as f32 / 31.0)));
        points.map(|p| seen(v, p, &frame.camera)).collect()
    };
    drawn
        .map(outline)
        .filter(|o: &Vec<_>| !o.is_empty())
        .collect()
}

fn distance_to(p: Vec2, outline: &[Vec2]) -> f32 {
    let to = |s: &[Vec2]| {
        let v = s[1] - s[0];
        let t = (p - s[0]).dot(v) / v.length_squared().max(f32::MIN_POSITIVE);
        p.distance(s[0] + v * t.clamp(0.0, 1.0))
    };
    outline.windows(2).map(to).fold(f32::MAX, f32::min)
}

/// How far apart, in px, what is seen in two frames is.
fn jump(a: &Frame, b: &Frame) -> f32 {
    let (a, b) = (outlines(a), outlines(b));
    assert_eq!(a.len(), b.len());
    let mut most = 0.0_f32;
    for (a, b) in a.iter().zip(&b) {
        for (from, to) in [(a, b), (b, a)] {
            most = from
                .iter()
                .map(|p| distance_to(*p, to))
                .fold(most, f32::max);
        }
    }
    most * 1080.0 / 8.0
}

const ALL: [Placement; 3] = [Placement::World, Placement::Screen, Placement::Facing];

fn placed(item: impl IntoItem<Item = VItem>, placement: Placement) -> VItem {
    match placement {
        Placement::Screen => item.fixed(),
        Placement::Facing => item.facing(),
        _ => item.into_item(),
    }
}

/// A group of figures out of any plane.
fn figures() -> VItem {
    let mut v = vgroup![Square::new(1.5), Circle::new(0.5), Triangle::new(0.6)];
    v.root_mut().arrange(RIGHT, 0.4);
    v.children[1].root_mut().shift(OUT * 0.7);
    v.root_mut().rotate_axis(0.4, UR.normalize(), ORIGIN);
    v.root_mut().shift(UL * 0.5);
    v
}

/// The items of a flattened tree.
fn flat(v: &VItem) -> Vec<VItem> {
    let mut out = RenderList::default();
    v.render(&mut out);
    out.items().to_vec()
}

#[test]
fn world_is_the_default() {
    assert_eq!(Placement::default(), Placement::World);
    assert_eq!(VItem::empty().placement, None);
    for v in flat(&figures()) {
        assert_eq!(v.placement, Some(Placement::World));
        assert_eq!(v.pivot, None);
    }
}

#[test]
fn children_inherit_unless_they_say_otherwise() {
    let mut row = figures();
    row.root_mut().backdrop(BLACK, 4.0);
    row.children[0].placement = Some(Placement::World);
    let own = vgroup![Dot::new(RIGHT * 4.0), Dot::new(RIGHT * 6.0)].facing();
    row.children[2].add(own);
    let row = row.fixed();
    let got = flat(&row);
    // the backdrops of all the figures go before
    let (backdrops, items) = got.split_at(got.len() - row.family().len());
    assert!(backdrops.iter().all(|v| v.fill == VItem::empty().fill));
    use Placement::{Facing, Screen, World};
    let is = |v: &VItem| v.placement.expect("it is known");
    let backdrops: Vec<_> = backdrops.iter().map(is).collect();
    assert_eq!(backdrops, [World, Screen, Screen]);
    let placements: Vec<_> = items.iter().map(is).collect();
    // the triangle, and in it the group and its dots
    let want = [Screen, World, Screen, Screen, Facing, Facing, Facing];
    assert_eq!(placements, want);
    for v in items {
        // that of the group, for both of its dots
        let want = (v.placement == Some(Facing)).then_some(RIGHT * 5.0);
        assert_eq!(v.pivot, want);
    }
}

#[test]
fn a_placement_set_by_hand_faces_from_its_center() {
    let mut v = figures();
    v.placement = Some(Placement::Facing);
    let center = v.center();
    assert!(flat(&v).iter().all(|i| i.pivot == Some(center)));
    v.root_mut().shift(OUT);
    let center = v.center();
    assert!(flat(&v).iter().all(|i| i.pivot == Some(center)));
}

#[test]
fn a_point_that_is_not_finite_does_not_spoil_the_pivot() {
    let mut v = figures();
    let center = v.center();
    v.children.push(Dot::new(Vec3::NAN).build());
    v.children
        .insert(0, Dot::new(RIGHT * f32::INFINITY).build());
    let pivot = v.facing().pivot.unwrap();
    assert!((pivot - center).length() < 1e-5, "{pivot}");
    assert_eq!(VItem::empty().facing().pivot, Some(ORIGIN));
}

#[test]
fn the_pivot_moves_with_the_item() {
    let mut v = figures().facing();
    let pivot = v.pivot.unwrap();
    assert_eq!(pivot, v.center());
    v.root_mut()
        .shift(UP)
        .scale_about(2.0, ORIGIN)
        .root_mut()
        .rotate_about(PI / 2.0, ORIGIN);
    let want = Vec3::new(-2.0 * (pivot.y + 1.0), 2.0 * pivot.x, 2.0 * pivot.z);
    assert!((v.pivot.unwrap() - want).length() < 1e-5);
    // and not with a part of it, nor when a part is drawn
    let before = v.pivot;
    v.children[0].root_mut().shift(RIGHT);
    assert_eq!(v.pivot, before);

    let mut sc = scene();
    let h = sc.add(figures().facing());
    sc.play(Write::new(h));
    sc.play(h.anim().shift(RIGHT * 2.0).rate(linear));
    let tl = sc.finish();
    let at = |t: f32| tl.eval_item(h, t).unwrap().pivot.unwrap();
    for i in 0..10 {
        assert_eq!(at(i as f32 * tl.duration() * 0.05), pivot);
    }
    assert!((at(tl.duration() - 0.5) - pivot - RIGHT).length() < 1e-5);
}

#[test]
fn a_label_is_written_where_it_will_be() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, aim);
    let row = figures().fixed();
    let label = figures().facing();
    let (row, label) = (sc.add(row), sc.add(label));
    sc.play((Create::new(row), Write::new(label)));
    let tl = sc.finish();
    let end = outlines(&tl.frame_at(tl.duration()).unwrap());
    for i in 1..20 {
        let frame = tl.frame_at(tl.duration() * i as f32 / 20.0).unwrap();
        for part in outlines(&frame) {
            let on = |o: &Vec<Vec2>| part.iter().all(|p| distance_to(*p, o) < 2e-3);
            assert!(end.iter().any(on), "{i}");
        }
    }
}

#[test]
fn interpolation_takes_the_placement_of_the_end() {
    let (a, mut b) = (figures().facing(), figures());
    b.root_mut().shift(RIGHT * 2.0);
    let to_world = |t| a.interpolate(&b, t);
    assert_eq!(to_world(0.0), a);
    assert_eq!(to_world(0.5).placement, None);
    assert_eq!(to_world(1.0), b);
    let b = b.facing();
    let pivot = a.interpolate(&b, 0.5).pivot.unwrap();
    assert!((pivot - a.pivot.unwrap() - RIGHT).length() < 1e-5);
    // without one, it is where the item is
    let mut by_hand = a.clone();
    by_hand.pivot = None;
    let pivot = by_hand.interpolate(&b, 0.5).pivot.unwrap();
    assert!((pivot - a.pivot.unwrap() - RIGHT).length() < 1e-5);
    assert_eq!(by_hand.interpolate(&by_hand, 0.5).pivot, None);
}

#[test]
fn transform_between_placements_does_not_jump() {
    for (i, from) in ALL.into_iter().enumerate() {
        for (j, to) in ALL.into_iter().enumerate() {
            for replace in [false, true] {
                let mut sc = scene();
                let cam = sc.camera();
                sc.set(cam, aim);
                let a = sc.add(placed(figures(), from));
                let mut b = figures();
                b.root_mut().scale_about(0.7, ORIGIN).shift(DR);
                let b = placed(b, to);
                let h = sc.add_hidden(b.clone());
                sc.wait(1.0);
                if replace {
                    sc.play(ReplacementTransform::new(a, h));
                } else {
                    sc.play(Transform::new(a, h));
                }
                assert_eq!(sc.get(h), &b);
                if !replace {
                    assert_eq!(sc.get(a), &b);
                }
                sc.wait(1.0);
                let tl = sc.finish();
                let frame = |t: f32| tl.frame_at(t).unwrap();
                let start = jump(&frame(0.5), &frame(1.0));
                let end = jump(&frame(1.9999), &frame(2.5));
                assert!(start < 0.5, "from {i} to {j}: {start} px");
                assert!(end < 0.5, "from {i} to {j}: {end} px at the end");
                let first = jump(&frame(0.5), &frame(1.0 + 1.0 / 60.0));
                assert!(first < 1.0, "from {i} to {j}: {first} px");
            }
        }
    }
}

#[test]
fn a_transform_takes_the_camera_of_its_start() {
    // that moves before and during it, by an animation and by an updater
    for updater in [false, true] {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, aim);
        let a = sc.add(figures());
        let b = sc.add_hidden(figures().fixed());
        if updater {
            sc.always(cam, |c: &mut Camera, cx| c.theta += 0.3 * cx.t());
        } else {
            sc.play(cam.anim().orbit(0.5, 0.3));
        }
        sc.wait(1.0);
        let start = sc.time();
        let morph = Transform::new(a, b).duration(3.0);
        if updater {
            sc.play(morph);
        } else {
            sc.play((cam.anim().orbit(1.0, 0.0).duration(3.0), morph));
        }
        let tl = sc.finish();
        let frame = |t: f32| tl.frame_at(t).unwrap();
        let start = jump(&frame(start - 1e-4), &frame(start));
        assert!(start < 0.5, "{start} px");
    }
}

#[test]
fn a_transform_without_a_camera_only_changes_the_placement() {
    let mut sc = scene();
    let a = sc.add(figures());
    let b = sc.add_hidden(figures().facing());
    sc.play(Transform::new(a, b));
    let tl = sc.finish();
    let start = tl.eval_item(a, 0.0).unwrap();
    let want = figures().facing();
    for (v, w) in start.family().iter().zip(want.family()) {
        assert_eq!(
            (&v.points, v.pivot, v.placement),
            (&w.points, w.pivot, w.placement)
        );
    }
}

#[test]
fn children_with_their_own_placement_do_not_jump() {
    let mixed = |shift: usize| {
        let mut v = figures();
        for i in 0..3 {
            let child = std::mem::take(&mut v.children[i]);
            v.children[i] = placed(child, ALL[(i + shift) % 3]);
        }
        v
    };
    for (i, whole) in ALL.into_iter().enumerate() {
        for j in 0..3 {
            for back in [false, true] {
                let mut sc = scene();
                let cam = sc.camera();
                sc.set(cam, aim);
                let mut ends = [placed(figures(), whole), mixed(j)];
                if back {
                    ends.reverse();
                }
                let [a, b] = ends;
                let (a, b) = (sc.add(a), sc.add_hidden(b));
                sc.wait(1.0);
                sc.play(Transform::new(a, b));
                let tl = sc.finish();
                let frame = |t: f32| tl.frame_at(t).unwrap();
                let start = jump(&frame(0.5), &frame(1.0));
                assert!(start < 0.5, "{i}, {j}, {back}: {start} px");
            }
        }
    }
}

#[test]
fn what_is_left_over_does_not_jump() {
    for from in ALL {
        for to in ALL {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, aim);
            let a = sc.add(placed(figures(), from));
            let b = sc.add_hidden(placed(vgroup![Square::new(1.0)], to));
            sc.wait(1.0);
            sc.play(Transform::new(a, b));
            let tl = sc.finish();
            let frame = |t: f32| tl.frame_at(t).unwrap();
            let start = jump(&frame(0.5), &frame(1.0));
            assert!(start < 0.5, "{from:?}, {to:?}: {start} px");
        }
    }
}

/// The center of the item it would go to is in other coordinates than its own.
#[test]
fn a_child_on_the_screen_without_a_partner_fades_where_it_is() {
    let at = Vec3::new(5.0, 3.0, 0.0);
    let title = || {
        let mut v: VItem = Square::new(1.0).into();
        v.root_mut().move_to(at);
        v
    };
    let circle = || {
        let mut v: VItem = Circle::new(1.0).into();
        v.root_mut().shift(LEFT * 2.0);
        v
    };
    // The one on the screen may be the child or something in it.
    for child in [title().fixed(), vgroup![title().fixed()]] {
        let two = vgroup![circle(), child];
        for (from, to) in [(two.clone(), vgroup![circle()]), (vgroup![circle()], two)] {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, aim);
            let (a, b) = (sc.add(from), sc.add_hidden(to));
            sc.play(Transform::new(a, b).rate(linear));
            let tl = sc.finish();
            for t in [0.01, 0.5, 0.99] {
                let now = tl.eval_item(a, t).unwrap();
                let center = now.children[1].center();
                assert!((center - at).length() < 1e-4, "{center} at {t}");
            }
        }
    }
    // With the same placement on both sides there is one place to go to.
    for (child, to) in [
        (title(), vgroup![circle()].fixed()),
        (title().fixed(), vgroup![circle()].fixed()),
    ] {
        let two = vgroup![circle(), child];
        let center = to.center();
        let (_, b) = align_vitems(&two.clone().fixed(), &to);
        assert!((b.children[1].center() - center).length() < 1e-5);
        // also if they have it from what they are in
        let (_, b) = align_vitems(&vgroup![two].fixed(), &vgroup![vgroup![circle()]].fixed());
        assert!((b.children[0].children[1].center() - center).length() < 1e-5);
    }
}

/// Parts have the placement of their item although they do not say it.
#[test]
fn transforms_of_parts_do_not_jump() {
    for from in ALL {
        for to in ALL {
            for (one, other) in [(true, true), (true, false), (false, true), (false, false)] {
                let mut sc = scene();
                let cam = sc.camera();
                sc.set(cam, aim);
                let a = sc.add(placed(figures(), from));
                let mut b = figures();
                b.root_mut().shift(DOWN);
                let b = sc.add_hidden(placed(b, to));
                let part = |sc: &mut Scene, h: Handle<VItem>, one: bool| {
                    if one {
                        h.part(&[1])
                    } else {
                        let h = sc.resolve(h.parts(&[&[0], &[2]]));
                        h.into_target()
                    }
                };
                let from_part = part(&mut sc, a, one);
                let to_part = part(&mut sc, b, other);
                sc.wait(1.0);
                sc.play(ReplacementTransform::new(from_part, to_part));
                let b = sc.get(b).clone();
                let tl = sc.finish();
                let frame = |t: f32| tl.frame_at(t).unwrap();
                let start = jump(&frame(0.5), &frame(1.0));
                let case = format!("{from:?}, {to:?}, {one}, {other}");
                assert!(start < 0.5, "{case}: {start} px");
                // at the end each piece is seen where the other item has it
                let before = frame(1.9999);
                let last = outlines(&before);
                let mut shown = Frame::clone(&before);
                shown.items = flat(&b);
                let want = outlines(&shown);
                let pieces: &[usize] = if other { &[1] } else { &[0, 2] };
                let goes = |i: &usize| {
                    let near = |o: &Vec<Vec2>| o.iter().all(|p| distance_to(*p, &want[*i]) < 5e-3);
                    last.iter().any(near)
                };
                assert!(pieces.iter().all(goes), "{case}");
            }
        }
    }
}

#[test]
fn what_the_camera_does_not_see_keeps_its_points() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |c| c.fov = 40.0 * DEGREES);
    let mut behind = figures();
    behind.root_mut().shift(OUT * 100.0);
    let a = sc.add(behind.clone());
    let b = sc.add_hidden(figures().fixed());
    sc.play(Transform::new(a, b));
    let start = sc.finish().eval_item(a, 0.0).unwrap();
    assert_eq!(start.children[0].points, behind.children[0].points);
    assert!(
        start
            .family()
            .iter()
            .flat_map(|v| &v.points)
            .all(|p| p.is_finite())
    );
}

/// The gradient, the marks and the backdrop go with the points.
#[test]
fn a_gradient_changes_place_with_its_item() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, aim);
    let paint = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    let a = Square::new(2.0)
        .fill(paint.clone(), 1.0)
        .stroke(paint.clone(), 2.0);
    let mut a = a.backdrop(paint, 4.0).build();
    a.marks = vec![UP];
    let a = sc.add(a);
    let b = sc.add_hidden(Square::new(1.0).fixed());
    sc.play(Transform::new(a, b));
    let start = sc.finish().eval_item(a, 0.0).unwrap();
    let at = |p| camera().project(p).unwrap().truncate().extend(0.0);
    let want = Paint::gradient(at(LEFT), at(RIGHT), [RED, BLUE]);
    assert_eq!(start.fill.paint, want);
    assert_eq!(start.stroke.paint, want);
    assert_eq!(start.backdrop.unwrap().paint, want);
    assert_eq!(start.marks, [at(UP)]);
}

#[test]
fn a_pinned_facing_label_follows_its_axes() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, aim);
    let axes = sc.add(Axes::new());
    let two = axes.at(2.0, 1.0);
    let label = sc.add(figures().facing().pin(two));
    sc.play(axes.anim().shift(UP).rotate(0.5));
    sc.play((
        axes.anim().x_range(0.0..=4.0, 1.0),
        cam.anim().orbit(1.0, -0.4),
    ));
    let tl = sc.finish();
    for i in 0..=20 {
        let t = tl.duration() * i as f32 / 20.0;
        let at = tl.eval_item(axes, t).unwrap().c2p(2.0, 1.0);
        let label = tl.eval_item(label, t).unwrap();
        let size = figures().width();
        assert!((label.center() - at).length() < 1e-3, "{t}");
        assert!((label.pivot.unwrap() - at).length() < 1e-3, "{t}");
        assert!((label.width() - size).abs() < 1e-3, "{t}");
    }
}

#[test]
fn options_keep_the_placement() {
    let axes = Axes::new().fixed().x_range(0.0..=4.0, 1.0).grid();
    assert_eq!(axes.root().placement, Some(Placement::Screen));
    let line = NumberLine::new().facing().length(3.0).ticks(false);
    assert_eq!(line.root().placement, Some(Placement::Facing));
    let center = |v: &VItem| v.pivot.unwrap() - v.center();
    assert!(center(line.root()).length() < 1e-5);
    let axes = Axes::new().facing().x_label_with(Square::new(1.0));
    assert!(center(axes.root()).length() < 1e-5);
    // and so does another range
    let mut sc = scene();
    let h = sc.add(axes);
    let pivot = sc.get(h).root().pivot;
    sc.play(h.anim().x_range(0.0..=3.0, 1.0));
    let tl = sc.finish();
    for t in [0.0, 0.5, 1.0] {
        let root = tl.eval_item(h, t).unwrap().root().clone();
        assert_eq!(
            (root.placement, root.pivot),
            (Some(Placement::Facing), pivot)
        );
    }
}

/// The numbers of some axes, facing the camera one by one.
#[test]
fn numbers_keep_their_placement_when_they_are_drawn_again() {
    let number = |v: f64, _: usize| Square::new(0.2 + 0.01 * v.abs() as f32).build();
    let mut sc = scene();
    let line = NumberLine::new().numbers_with(number);
    let drawn = move |v: f64, d: usize| number(v, d).facing();
    let other = sc.add(NumberLine::new().numbers_with(drawn));
    let line = sc.add(line);
    // the last child that has as many children as numbers
    let row = |v: &VItem| v.children.iter().rposition(|c| c.children.len() == 13);
    let row = row(sc.get(line).root()).unwrap();
    sc.set(line, |l| {
        for n in &mut l.root_mut().children[row].children {
            *n = std::mem::take(n).facing();
        }
    });
    sc.play((
        line.anim().shift(UP).range(-3.0..=3.0, 1.0),
        other.anim().shift(UP).range(-3.0..=3.0, 1.0),
    ));
    let tl = sc.finish();
    for h in [line, other] {
        for t in [0.0, 0.3, 0.7, 1.0] {
            let v = tl.eval_item(h, t).unwrap();
            let row = &v.root().children[row].children;
            let known = row
                .iter()
                .filter(|n| n.placement == Some(Placement::Facing));
            assert!(known.clone().count() >= 7, "{t}");
            for n in known {
                let off = n.pivot.unwrap() - n.center();
                assert!(off.length() < 1e-3, "{t}: {off}");
            }
        }
    }
}

#[test]
fn a_frame_does_not_count_what_is_on_the_screen() {
    let mut sc = scene();
    let cam = sc.camera();
    let square = Square::new(2.0).build();
    let mut title = Square::new(1.0).build();
    title.root_mut().shift(UP * 30.0);
    let mut label = Square::new(6.0).build();
    label.root_mut().shift(RIGHT);
    let alone = sc.add(vgroup![square.clone()]);
    let title = title.fixed();
    let label = label.facing();
    let all = sc.add(vgroup![square, title.clone(), label.clone()]);
    let title = sc.add(title);
    let part = sc.add(vgroup![label.clone()].fixed());
    sc.play(cam.anim().frame(alone, 0.0));
    let want = *sc.get(cam);
    sc.play(cam.anim().reset());
    sc.play(cam.anim().frame(all, 0.0));
    assert_eq!(*sc.get(cam), want);
    // nothing else: it stays where it is
    sc.play(cam.anim().frame(title, 0.0));
    assert_eq!(*sc.get(cam), want);
    // a part has what it inherits
    let inside = sc.resolve(part.part(&[]));
    sc.set(inside, |v| v.children[0].placement = None);
    sc.play(cam.anim().frame(part.part(&[0]), 0.0));
    assert_eq!(*sc.get(cam), want);
    // the size of a label does not depend on the camera
    let label = sc.add(label);
    sc.play(cam.anim().frame(label, 0.0));
    assert_eq!(sc.get(cam).focus, RIGHT);
    assert_eq!(sc.get(cam).height, want.height);
}

#[test]
fn any_item_can_be_placed() {
    let axes = Axes::new();
    let mut sc = scene();
    let graph: Handle<Graph> = sc.add(axes.plot(f32::sin).facing());
    let axes: Handle<Axes> = sc.add(axes.fixed());
    assert_eq!(sc.get(axes).root().placement, Some(Placement::Screen));
    let dot: Handle<VItem> = sc.add(Dot::new(UP).fixed());
    assert_eq!(sc.get(graph).root().placement, Some(Placement::Facing));
    // a position is a place in the frame
    sc.play(dot.anim().move_to(UL * 2.0));
    let dot = sc.get(dot);
    assert_eq!(dot.placement, Some(Placement::Screen));
    assert!((dot.center() - UL * 2.0).length() < 1e-5);
}

/// In perspective, a curve through the images of the points is not what is seen.
#[test]
fn a_large_curve_in_perspective_does_not_jump() {
    for to in [Placement::Screen, Placement::Facing] {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, aim);
        sc.set(cam, |c| c.fov = 60.0 * DEGREES);
        let a = sc.add(Circle::new(3.0));
        let b = sc.add_hidden(placed(Circle::new(1.0).build(), to));
        sc.wait(1.0);
        sc.play(Transform::new(a, b));
        let tl = sc.finish();
        let frame = |t: f32| tl.frame_at(t).unwrap();
        let start = jump(&frame(0.5), &frame(1.0));
        assert!(start < 0.3, "{to:?}: {start} px");
    }
}

#[test]
fn a_mesh_keeps_its_relief_when_it_changes_place() {
    let ball = || {
        let mut v = Sphere::new(0.8).resolution(12, 6).build();
        v.points[40] = Vec3::NAN;
        v.root_mut().shift(Vec3::new(0.4, 0.2, 0.6));
        v
    };
    let cam = camera();
    let [x, y] = [Vec2::X, Vec2::Y].map(|p| cam.unproject(p) - cam.focus);
    let towards = x.cross(y).normalize();
    let relief = |v: &VItem| {
        let axis = match v.placement {
            Some(Placement::World) | None => towards,
            _ => OUT,
        };
        let finite = v.points.iter().filter(|p| p.is_finite());
        let mut near: Vec<f32> = finite.map(|p| p.dot(axis)).collect();
        near.sort_by(f32::total_cmp);
        near[near.len() - 1] - near[0]
    };
    let all = [Placement::World, Placement::Screen, Placement::Facing];
    for from in all {
        for to in all.into_iter().filter(|to| *to != from) {
            let mut sc = scene();
            let camera = sc.camera();
            sc.set(camera, aim);
            let a = sc.add(placed(ball(), from));
            let b = sc.add_hidden(placed(ball(), to));
            sc.wait(1.0);
            sc.play(Transform::new(a, b));
            let tl = sc.finish();
            let now = |t: f32| tl.frame_at(t).unwrap().items.swap_remove(0);
            let (start, next) = (now(0.5), now(1.0));
            assert_eq!((start.placement, next.placement), (Some(from), Some(to)));
            for (p, q) in start.points.iter().zip(&next.points) {
                assert_eq!(p.is_finite(), q.is_finite(), "{from:?} to {to:?}");
                if p.is_finite() {
                    let (p, q) = (seen(&start, *p, &cam), seen(&next, *q, &cam));
                    assert!(p.distance(q) < 2e-3, "{from:?} to {to:?}: {p} {q}");
                }
            }
            // what is seen larger is also deeper
            let ratio = relief(&next) / relief(&start);
            let zoom = match (from, to) {
                (Placement::World, _) => 8.0 / 6.0,
                (_, Placement::World) => 6.0 / 8.0,
                _ => 1.0,
            };
            assert!(
                (ratio / zoom - 1.0).abs() < 0.2,
                "{from:?} to {to:?}: {ratio}"
            );
        }
    }
}

/// `a` turns into `b` after its axes have moved in the same `play`: how far what is
/// seen jumps when that starts, and how far it is from `b` when it ends, in px.
fn after_the_axes_move(
    a: impl FnOnce(&mut Scene, Handle<Axes>) -> Target<VItem>,
    b: impl FnOnce(&mut Scene, Handle<Axes>) -> Target<VItem>,
    only_shift: bool,
) -> (f32, f32) {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, aim);
    let axes = sc.add_hidden(Axes::new());
    let (a, b) = (a(&mut sc, axes), b(&mut sc, axes));
    let mut steps = axes.anim().shift(RIGHT * 2.0);
    if !only_shift {
        steps = steps.scale(0.8).rotate(0.3);
    }
    sc.play(Succession::new(vec![
        steps.boxed(),
        ReplacementTransform::new(a, b).boxed(),
    ]));
    let tl = sc.finish();
    let frame = |t: f32| tl.frame_at(t).unwrap();
    let start = jump(&frame(0.9999), &frame(1.0));
    (start, jump(&frame(1.9999), &frame(2.0)))
}

#[test]
fn a_linked_item_whose_axes_have_moved_does_not_jump() {
    for from in ALL {
        for to in ALL {
            for pin in [true, false] {
                let link = |sc: &mut Scene, v: VItem, axes: Handle<Axes>| {
                    let h = if pin {
                        sc.add(v.pin(axes.at(2.0, 1.0)))
                    } else {
                        sc.add(v.attach(axes))
                    };
                    h.into_target()
                };
                let other = |v: VItem| move |sc: &mut Scene, _| sc.add_hidden(v).into_target();
                let mut b = figures();
                b.root_mut().shift(DOWN);
                let (a, b) = (placed(figures(), from), placed(b, to));
                let case = format!("{from:?}, {to:?}, {pin}");
                let ends =
                    after_the_axes_move(|sc, axes| link(sc, a.clone(), axes), other(b), false);
                assert!(ends.0 < 0.5 && ends.1 < 0.5, "{case}: {ends:?} px");
            }
        }
    }
}

/// The parent of a part is seen where its link has it, and so is what it faces from.
#[test]
fn a_part_of_a_linked_label_does_not_jump() {
    let label = || figures().facing();
    for to in ALL {
        let b = placed(figures().children.swap_remove(2), to);
        let ends = after_the_axes_move(
            |sc, axes| sc.add(label().attach(axes)).part(&[1]),
            |sc, _| sc.add_hidden(b).into_target(),
            false,
        );
        assert!(ends.0 < 0.5, "{to:?}: {ends:?} px");
        // what is pinned is only exact like this
        let b = placed(figures().children.swap_remove(2), to);
        let ends = after_the_axes_move(
            |sc, axes| sc.add(label().pin(axes.at(2.0, 1.0))).part(&[1]),
            |sc, _| sc.add_hidden(b).into_target(),
            true,
        );
        assert!(ends.0 < 0.5, "{to:?}, pinned: {ends:?} px");
    }
    // the same for the one that it turns into
    for from in ALL {
        for pin in [true, false] {
            let a = placed(figures().children.swap_remove(2), from);
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, aim);
            let axes = sc.add_hidden(Axes::new());
            let a = sc.add(a);
            let b = if pin {
                sc.add_hidden(label().pin(axes.at(2.0, 1.0)))
            } else {
                sc.add_hidden(label().attach(axes))
            };
            sc.play(Succession::new(vec![
                axes.anim().shift(RIGHT * 2.0).boxed(),
                Transform::new(a, b.part(&[1])).boxed(),
            ]));
            let want = flat(sc.get(b)).swap_remove(2);
            let cam = *sc.get(cam);
            let tl = sc.finish();
            let last = tl.frame_at(2.0).unwrap();
            let got = last.items.last().unwrap();
            for (p, q) in got.points.iter().zip(&want.points) {
                let off = seen(got, *p, &cam).distance(seen(&want, *q, &cam));
                assert!(off < 5e-3, "{from:?}, {pin}: {off}");
            }
        }
    }
}

/// Curves and areas made from the handle of some axes.
#[test]
fn what_is_plotted_goes_where_the_axes_are() {
    for placement in ALL {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, aim);
        let mut axes = Axes::new().size(5.0, 3.0);
        axes.root_mut().shift(UR * 0.5);
        let axes = sc.add(match placement {
            Placement::Screen => axes.fixed(),
            Placement::Facing => axes.facing(),
            _ => axes,
        });
        let f = |x: f32| 2.0 * x.sin();
        let curve = sc.add(axes.plot(f).samples(20));
        let area = sc.add(axes.area(f, 0.0..=2.0));
        for h in [curve, area] {
            let own = (placement != Placement::World).then_some(placement);
            assert_eq!(sc.get(h).root().placement, own);
        }
        sc.play(cam.anim().orbit(1.2, 0.4).zoom(1.7));
        sc.play((
            axes.anim().x_range(-1.0..=8.0, 1.0),
            cam.anim().orbit(0.3, 1.0),
        ));
        sc.play(axes.anim().shift(DL).scale(0.7).rotate(0.3));
        sc.play(axes.anim().x_range(-3.0..=3.0, 1.0).shift(RIGHT));
        let tl = sc.finish();
        for i in 0..=40 {
            let t = tl.duration() * i as f32 / 40.0;
            let cam = tl.frame_at(t).unwrap().camera;
            let axes = tl.eval_item(axes, t).unwrap();
            let map = axes.coord_map();
            let on_axes = |p: Vec3| {
                let mut root = VItem::empty();
                let own = axes.root();
                (root.placement, root.pivot) = (own.placement, own.pivot);
                seen(&root, p, &cam)
            };
            for h in [curve, area] {
                let graph = tl.eval_item(h, t).unwrap();
                let root = graph.root();
                assert!(!root.points.is_empty());
                for p in &root.points {
                    let off = seen(root, *p, &cam).distance(on_axes(*p));
                    assert!(off < 2e-3, "{placement:?}, {t}: {off}");
                }
            }
            let curve = tl.eval_item(curve, t).unwrap();
            let c = map.p2c(curve.root().points[0]).unwrap();
            assert!((c.y - f(c.x)).abs() < 1e-2, "{placement:?}, {t}: {c}");
        }
    }
}

#[test]
fn a_plot_takes_the_placement_when_it_is_added() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let before = sc.add(axes.plot(f32::sin));
    sc.set(axes, |a| a.root_mut().placement = Some(Placement::Screen));
    let after = sc.add(axes.plot(f32::cos));
    let of = |h: Handle<Graph>| sc.get(h).root().placement;
    assert_eq!((of(before), of(after)), (None, Some(Placement::Screen)));
    // by hand, the axes face the camera from the center they have
    sc.set(axes, |a| a.root_mut().placement = Some(Placement::Facing));
    let center = sc.get(axes).root().center();
    let facing = sc.add(axes.plot(f32::cos));
    assert_eq!(sc.get(facing).root().pivot, Some(center));
}

/// What a mesh and a curve draw while one fades into the other.
#[test]
fn a_cross_fade_between_placements_does_not_jump() {
    let ball = || {
        let mut v = Sphere::new(0.8).resolution(12, 6).build();
        v.root_mut().shift(Vec3::new(0.4, 0.2, 0.6));
        v
    };
    let disc = || {
        let mut v = Circle::new(0.6).fill(RED, 1.0).build();
        v.root_mut().rotate_axis(0.5, UP, ORIGIN).shift(DL);
        v
    };
    let cam = camera();
    for from in ALL {
        for to in ALL {
            for back in [false, true] {
                let ends = if back {
                    [disc(), ball()]
                } else {
                    [ball(), disc()]
                };
                let [a, b] = ends;
                let mut sc = scene();
                let camera = sc.camera();
                sc.set(camera, aim);
                let a = sc.add(placed(a, from));
                let b = sc.add_hidden(placed(b, to));
                sc.wait(1.0);
                sc.play(ReplacementTransform::new(a, b));
                sc.wait(1.0);
                let tl = sc.finish();
                // the box of what is seen of the only thing that is not clear
                let bounds = |t: f32| {
                    let frame = tl.frame_at(t).unwrap();
                    let shown = |v: &&VItem| v.fill.opacity > 0.5 && !v.points.is_empty();
                    let shown: Vec<_> = frame.items.iter().filter(shown).collect();
                    assert_eq!(shown.len(), 1, "{t}");
                    let v = shown[0];
                    let points = match v.kind {
                        Kind::Curves => {
                            let along = |c: &[Vec3]| {
                                let c = [c[0], c[1], c[2], c[3]];
                                (0..32).map(move |i| curve_at(&c, i as f32 / 31.0))
                            };
                            v.points.chunks_exact(4).flat_map(along).collect()
                        }
                        _ => v.points.clone(),
                    };
                    let points = points.iter().map(|p| seen(v, *p, &cam));
                    let start = (Vec2::INFINITY, Vec2::NEG_INFINITY);
                    points.fold(start, |(lo, hi), p| (lo.min(p), hi.max(p)))
                };
                for (t, u) in [(0.5, 1.0), (1.9999, 2.5)] {
                    let (x, y) = (bounds(t), bounds(u));
                    let off = x.0.distance(y.0).max(x.1.distance(y.1));
                    assert!(off < 5e-3, "{from:?}, {to:?}, {back}, {t}: {off}");
                }
            }
        }
    }
}

#[test]
fn a_transform_that_waits_takes_the_camera_of_when_it_starts() {
    for from in ALL {
        for to in ALL {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, aim);
            let a = sc.add(placed(figures(), from));
            let b = sc.add_hidden(placed(figures(), to));
            // the camera goes first, so that its way is known
            sc.play((
                cam.anim().orbit(1.6, 0.3).zoom(1.5).duration(3.0),
                Succession::new(vec![
                    Wait(1.5).boxed(),
                    Transform::new(a, b).duration(1.5).boxed(),
                ]),
            ));
            let tl = sc.finish();
            let frame = |t: f32| tl.frame_at(t).unwrap();
            let start = jump(&frame(1.5 - 1e-4), &frame(1.5));
            assert!(start < 0.5, "{from:?}, {to:?}: {start} px");
        }
    }
}

/// Moved on its own and with a change of the range, in any order, a curve on axes that
/// face the camera is seen like them, only shifted.
#[test]
fn a_shifted_curve_goes_with_axes_that_face_the_camera() {
    let f = |x: f32| x.sin();
    let zoomed = |cam: &mut Camera| cam.height = 4.0;
    for (name, set) in [("turned", aim as fn(&mut Camera)), ("zoomed", zoomed)] {
        for order in ["apart", "together", "range first", "shift first"] {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, set);
            let axes = sc.add(Axes::new().size(5.0, 3.0).facing());
            let curve = sc.add(axes.plot(f).samples(20));
            let range = axes.anim().x_range(0.0..=12.0, 1.0).boxed();
            let shift = curve.anim().shift(UP).boxed();
            match order {
                "apart" => {
                    sc.play(shift);
                    sc.play(range);
                }
                "together" => sc.play((range, shift)),
                "range first" => sc.play(Succession::new(vec![range, shift])),
                _ => sc.play(Succession::new(vec![shift, range])),
            }
            sc.play(axes.anim().x_range(-3.0..=3.0, 1.0).scale(0.8));
            let tl = sc.finish();
            for i in 0..=120 {
                let t = tl.duration() * i as f32 / 120.0;
                let case = format!("{name}, {order}, {t}");
                let cam = tl.frame_at(t).unwrap().camera;
                let axes = tl.eval_item(axes, t).unwrap();
                let map = axes.coord_map();
                let curve = tl.eval_item(curve, t).unwrap();
                let root = curve.root();
                let center = axes.root().pivot.unwrap();
                let by = root.pivot.unwrap() - center;
                assert!(by.x.abs().max(by.z.abs()) < 1e-3, "{case}: {by}");
                assert!((-1e-3..1.001).contains(&by.y), "{case}: {by}");
                let at = |p: Vec3| cam.project(p).unwrap().truncate();
                let moved = at(center + by) - at(center);
                for p in root.points.iter().step_by(4) {
                    let x = map.p2c(*p - by).unwrap().x;
                    let on_axes = map.c2p(Vec3::new(x, f(x), 0.0));
                    let want = seen(axes.root(), on_axes, &cam) + moved;
                    let off = seen(root, *p, &cam).distance(want);
                    assert!(off < 5e-3, "{case}: {off}");
                }
            }
        }
    }
}

#[test]
fn a_morph_into_a_curve_on_facing_axes_does_not_jump() {
    let zoomed = |cam: &mut Camera| cam.height = 2.0;
    for (name, set) in [("turned", aim as fn(&mut Camera)), ("zoomed", zoomed)] {
        for own in [true, false] {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, set);
            let axes = sc.add_hidden(Axes::new().size(5.0, 3.0).facing());
            let mut a = Square::new(1.0).build();
            a.root_mut().shift(Vec3::new(1.5, 0.5, 0.0));
            // with its own center, or as a part of the scene
            let a = sc.add(if own { a.facing() } else { a }.attach(axes));
            let b = sc.add_hidden(axes.plot(f32::sin).samples(20));
            sc.play(Succession::new(vec![
                axes.anim().x_range(0.0..=12.0, 1.0).boxed(),
                ReplacementTransform::new(a, b).boxed(),
            ]));
            sc.play(axes.anim().x_range(-3.0..=3.0, 1.0));
            let tl = sc.finish();
            let frame = |t: f32| tl.frame_at(t).unwrap();
            for t in [1.0, 2.0] {
                let px = jump(&frame(t - 1e-4), &frame(t));
                assert!(px < 0.5, "{name}, {own}, {t}: {px} px");
            }
            // the end of the morph, and what comes after it
            let at = |i: usize| 1.9 + i as f32 / 1000.0;
            let pivot = |i: usize| {
                let t = at(i);
                let pivot = if t < 2.0 {
                    tl.eval_item(a, t).unwrap().pivot
                } else {
                    tl.eval_item(b, t).unwrap().root().pivot
                };
                pivot.unwrap()
            };
            for i in 0..200 {
                let step = pivot(i).distance(pivot(i + 1));
                assert!(step < 0.01, "{name}, {own}, {}: {step}", at(i));
            }
        }
    }
}

#[test]
fn the_pivot_does_not_jump_in_an_indicate() {
    let mut sc = scene();
    let axes = sc.add(Axes::new().size(5.0, 3.0).facing());
    let curve = sc.add(axes.plot(|x| 0.3 * x).samples(20));
    sc.play((
        axes.anim().x_range(0.0..=12.0, 1.0).rate(linear),
        Indicate::new(curve),
    ));
    sc.play(axes.anim().x_range(-3.0..=3.0, 1.0).rate(linear));
    let tl = sc.finish();
    let pivot = |i: usize| {
        let t = tl.duration() * i as f32 / 400.0;
        tl.eval_item(curve, t).unwrap().root().pivot.unwrap()
    };
    for i in 0..400 {
        let step = pivot(i).distance(pivot(i + 1));
        assert!(step < 0.05, "{i}: {step}");
    }
}

/// What faces the camera from the same point as a number line goes on doing so.
#[test]
fn an_item_attached_to_a_facing_number_line_stays_on_it() {
    let zoomed = |cam: &mut Camera| cam.height = 4.0;
    for (name, set) in [("turned", aim as fn(&mut Camera)), ("zoomed", zoomed)] {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, set);
        let line = NumberLine::new().range(-4.0..=4.0, 1.0).length(6.0);
        let line = sc.add(line.facing());
        let mut mark = Square::new(0.2).build();
        mark.root_mut().shift(sc.get(line).n2p(2.0));
        mark.placement = Some(Placement::Facing);
        mark.pivot = sc.get(line).root().pivot;
        assert!(mark.pivot.is_some());
        let mark = sc.add(mark.attach(line));
        sc.play(line.anim().range(0.0..=12.0, 1.0));
        sc.play(line.anim().range(-3.0..=3.0, 1.0).scale(0.8));
        let tl = sc.finish();
        for i in 0..=100 {
            let t = tl.duration() * i as f32 / 100.0;
            let cam = tl.frame_at(t).unwrap().camera;
            let line = tl.eval_item(line, t).unwrap();
            let mark = tl.eval_item(mark, t).unwrap();
            let on_line = seen(line.root(), line.n2p(2.0), &cam);
            let off = seen(&mark, mark.center(), &cam).distance(on_line);
            assert!(off < 5e-3, "{name}, {t}: {off}");
        }
    }
}

/// It keeps the points that it has where its link has it.
#[test]
fn a_linked_item_that_went_behind_the_camera_does_not_come_back() {
    let tilted = || {
        let mut v = Square::new(1.5).build();
        v.root_mut()
            .rotate_axis(0.6, UR.normalize(), ORIGIN)
            .shift(UL * 0.5);
        v
    };
    for to in [Placement::Screen, Placement::Facing] {
        for pin in [true, false] {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, |c| c.fov = 40.0 * DEGREES);
            let axes = sc.add_hidden(Axes::new());
            let a = if pin {
                sc.add(tilted().pin(axes))
            } else {
                sc.add(tilted().attach(axes))
            };
            let b = sc.add_hidden(placed(tilted(), to));
            sc.play(Succession::new(vec![
                axes.anim().shift(OUT * 30.0).boxed(),
                Transform::new(a, b).boxed(),
            ]));
            let tl = sc.finish();
            let before = tl.eval_item(a, 0.9999).unwrap();
            let start = tl.eval_item(a, 1.0).unwrap();
            assert_eq!(start.placement, Some(to));
            for (p, q) in before.points.iter().zip(&start.points) {
                assert!(p.distance(*q) < 1e-2, "{to:?}, {pin}: {p} {q}");
            }
        }
    }
}
