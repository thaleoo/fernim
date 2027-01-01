//! `Target`: references resolved by the scene when they are used.

use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::Timeline;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn row() -> VItem {
    let mut g = vgroup![Square::new(1.0), Circle::new(0.5), Square::new(1.0)];
    g.root_mut().arrange(RIGHT, 0.5);
    g
}

/// A target for `h` that stores, each time it is resolved, how many children
/// `h` has, and counts the calls.
fn spy(h: Handle<VItem>) -> (Target<VItem>, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let (seen, calls) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (s, c) = (seen.clone(), calls.clone());
    let target = Target::new(move |sc| {
        s.store(sc.get(h).children.len(), Ordering::Relaxed);
        c.fetch_add(1, Ordering::Relaxed);
        Ok(h)
    });
    (target, seen, calls)
}

/// Forwards everything except `prepare`.
struct NoPrepare<A>(A);

impl<A: Animation> Animation for NoPrepare<A> {
    fn duration(&self) -> f32 {
        self.0.duration()
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        Box::new(self.0).record(rec);
    }
}

#[test]
fn a_reference_to_a_handle_is_a_target() {
    let mut sc = scene();
    let h = sc.add(row());
    let handles = [h];
    for h in &handles {
        sc.play(FadeOut::new(h));
        sc.set(h, |v| v.stroke.width = 1.0);
        sc.show(h);
        assert_eq!(sc.resolve(h), *h);
    }
    assert_eq!(sc.get(h).stroke.width, 1.0);
}

#[test]
fn lazy_part_animates_like_a_part() {
    let (mut lazy, mut fixed) = (scene(), scene());
    let g = lazy.add(row());
    lazy.play(g.part(&[1]).anim().shift(UP));
    let h = fixed.add(row());
    let part = fixed.resolve(h.part(&[1]));
    fixed.play(part.anim().shift(UP));
    assert_eq!(lazy.get(g), fixed.get(h));
    assert_ne!(lazy.get(g), &row());

    let part = lazy.resolve(g.part(&[1]));
    assert_eq!(lazy.resolve(g.part(&[1])), part);
    let (tl, tf) = (lazy.finish(), fixed.finish());
    for t in [0.0, 0.3, 0.7, 1.0] {
        assert_eq!(tl.eval_item(g, t), tf.eval_item(h, t));
    }
}

#[test]
fn lazy_parts_are_the_same_as_parts() {
    let mut sc = scene();
    let g = sc.add(row());
    let ends = sc.resolve(g.parts(&[&[2], &[0]]));
    assert_eq!(sc.resolve(g.parts(&[&[2], &[0]])), ends);
    sc.play(g.parts(&[&[2], &[0]]).anim().shift(UP));
    assert!((sc.get(g).children[0].center().y - 1.0).abs() < 1e-4);
    assert!(sc.get(g).children[1].center().y.abs() < 1e-4);
    assert!((sc.get(g).children[2].center().y - 1.0).abs() < 1e-4);
}

#[test]
fn every_animation_takes_a_target() {
    let mut sc = scene();
    let g = sc.add(row());
    let other = sc.add_hidden(Circle::new(1.0));
    let t = g.part(&[1]);

    macro_rules! play_all {
        ($($anim:ident),+) => {$(
            sc.play($anim::new(g.part(&[0])));
            sc.play($anim::new(&t));
            sc.play($anim::new(g));
        )+};
    }
    play_all!(
        Create,
        Uncreate,
        DrawBorderThenFill,
        Write,
        GrowFromCenter,
        FadeIn,
        FadeOut,
        Indicate,
        Wiggle,
        Blink,
        Broadcast,
        ApplyWave
    );
    sc.play(Transform::new(g.part(&[0]), other));
    sc.play(Transform::new(&t, g.part(&[0])));
    sc.play(ReplacementTransform::new(&t, g.part(&[2])));
    sc.play(MoveAlongPath::new(&t, g.part(&[0])));
    sc.play(Swap::new(&t, g.part(&[2])));
    sc.play(GrowFromPoint::new(&t, UP));
    sc.play(GrowFromEdge::new(&t, UP));
    sc.play(Homotopy::new(&t, |p, t| p + UP * t));
    sc.play(Transform::new(g, other));
    sc.play(ReplacementTransform::new(g, other));
    assert_eq!(sc.time(), 58.0);
}

#[test]
fn targets_resolve_before_anything_records() {
    let mut sc = scene();
    let g = sc.add(row());
    let flat = sc.add_hidden(Circle::new(1.0));
    let (target, seen, calls) = spy(g);
    sc.play(Succession::new(vec![
        Transform::new(g, flat).boxed(),
        FadeOut::new(target).boxed(),
    ]));
    assert_eq!(seen.load(Ordering::Relaxed), 3);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(sc.get(g).children.is_empty());
}

/// Plays `anim(target)` after a `Transform` of the target's item, in the same
/// `Succession`. The lookup must run once and before the `Transform` is recorded.
fn check_resolves_in_prepare(
    name: &str,
    anim: impl FnOnce(Target<VItem>, Handle<VItem>) -> Box<dyn Animation>,
) {
    let mut sc = scene();
    let g = sc.add(row());
    let flat = sc.add_hidden(Circle::new(1.0));
    let other = sc.add_hidden(Square::new(1.0));
    let (target, seen, calls) = spy(g);
    sc.play(Succession::new(vec![
        Transform::new(g, flat).boxed(),
        anim(target, other),
    ]));
    assert_eq!(calls.load(Ordering::Relaxed), 1, "lookups of {name}");
    assert_eq!(seen.load(Ordering::Relaxed), 3, "children seen by {name}");
}

#[test]
fn every_animation_resolves_in_prepare() {
    macro_rules! check_all {
        ($($anim:ident),+) => {$(
            check_resolves_in_prepare(stringify!($anim), |t, _| $anim::new(t).boxed());
        )+};
    }
    check_all!(
        Create,
        Uncreate,
        DrawBorderThenFill,
        Write,
        GrowFromCenter,
        FadeIn,
        FadeOut,
        Indicate,
        Wiggle,
        Blink,
        Broadcast,
        ApplyWave
    );
    check_resolves_in_prepare("AnimBuilder", |t, _| t.anim().shift(UP).boxed());
    check_resolves_in_prepare("Transform a", |t, o| Transform::new(t, o).boxed());
    check_resolves_in_prepare("Transform b", |t, o| Transform::new(o, t).boxed());
    check_resolves_in_prepare("ReplacementTransform a", |t, o| {
        ReplacementTransform::new(t, o).boxed()
    });
    check_resolves_in_prepare("ReplacementTransform b", |t, o| {
        ReplacementTransform::new(o, t).boxed()
    });
    check_resolves_in_prepare("MoveAlongPath h", |t, o| MoveAlongPath::new(t, o).boxed());
    check_resolves_in_prepare("MoveAlongPath path", |t, o| {
        MoveAlongPath::new(o, t).boxed()
    });
    check_resolves_in_prepare("GrowFromPoint", |t, _| GrowFromPoint::new(t, UP).boxed());
    check_resolves_in_prepare("GrowFromEdge", |t, _| GrowFromEdge::new(t, UP).boxed());
    check_resolves_in_prepare("Homotopy", |t, _| Homotopy::new(t, |p, _| p).boxed());
    check_resolves_in_prepare("Swap a", |t, o| Swap::new(t, o).boxed());
    check_resolves_in_prepare("Swap b", |t, o| Swap::new(o, t).boxed());
    check_resolves_in_prepare("Cycle a", |t, o| Cycle::new((t, o)).boxed());
    check_resolves_in_prepare("Cycle b", |t, o| Cycle::new((o.into_target(), t)).boxed());
    check_resolves_in_prepare("FadeTransform a", |t, o| FadeTransform::new(t, o).boxed());
    check_resolves_in_prepare("FadeTransform b", |t, o| FadeTransform::new(o, t).boxed());
    check_resolves_in_prepare("TransformFromCopy a", |t, o| {
        TransformFromCopy::new(t, o).boxed()
    });
    check_resolves_in_prepare("TransformFromCopy b", |t, o| {
        TransformFromCopy::new(o, t).boxed()
    });
    check_resolves_in_prepare("Add", |t, _| Add::new(t).boxed());
    check_resolves_in_prepare("TransformMatchingShapes a", |t, o| {
        TransformMatchingShapes::new(t, o).boxed()
    });
    check_resolves_in_prepare("TransformMatchingShapes b", |t, o| {
        TransformMatchingShapes::new(o, t).boxed()
    });
    check_resolves_in_prepare("ChangeSpeed", |t, _| {
        ChangeSpeed::new(FadeIn::new(t), [(0.5, 2.0)]).boxed()
    });
    check_resolves_in_prepare("match_style", |t, o| o.anim().match_style(t).boxed());
}

#[test]
fn tuples_and_boxes_resolve_their_targets_first() {
    let mut sc = scene();
    let g = sc.add(row());
    let flat = sc.add_hidden(Circle::new(1.0));
    let dot = sc.add(Dot::new(ORIGIN));
    let (target, seen, calls) = spy(g);
    let boxed = Succession::new(vec![Transform::new(g, flat).boxed(), target.anim().boxed()]);
    sc.play((dot.anim().shift(UP), boxed.boxed()));
    assert_eq!(seen.load(Ordering::Relaxed), 3);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[test]
fn without_prepare_targets_resolve_when_recording() {
    let mut sc = scene();
    let g = sc.add(row());
    let two = sc.add_hidden(vgroup![Square::new(1.0), Square::new(2.0)]);
    let (target, seen, calls) = spy(g);
    sc.play(Succession::new(vec![
        Transform::new(g, two).boxed(),
        NoPrepare(FadeOut::new(target)).boxed(),
    ]));
    assert_eq!(seen.load(Ordering::Relaxed), 2);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let h = sc.add(row());
    sc.play(NoPrepare(h.part(&[1]).anim().shift(UP)));
    assert!((sc.get(h).children[1].center().y - 1.0).abs() < 1e-4);
    sc.play(NoPrepare(Transform::new(h.part(&[0]), h.part(&[1]))));
    assert_eq!(sc.get(h).children[0], sc.get(h).children[1]);
}

/// `get` and `part` agree inside a lookup that runs while recording, even if
/// the item has an updater.
#[test]
fn lookup_while_recording_sees_the_recorded_state() {
    let mut sc = scene();
    let g = sc.add(row());
    sc.always(g, |v, _| v.stroke.width = 7.0);
    let two = sc.add_hidden(vgroup![Square::new(1.0), Square::new(2.0)]);
    let last = Target::new(move |sc| match sc.get(g).children.len() {
        0 => Err("the group is empty".into()),
        n => Ok(sc.resolve(g.part(&[n - 1]))),
    });
    sc.play(Succession::new(vec![
        Transform::new(g, two).boxed(),
        NoPrepare(last.anim().shift(UP)).boxed(),
    ]));
    assert!((sc.get(g).children[1].center() - UP).length() < 1e-4);
    assert_eq!(sc.get(g).stroke.width, 7.0);
}

#[test]
#[should_panic(expected = "fernim: a target's lookup must not play or wait")]
fn a_lookup_cannot_play() {
    let mut sc = scene();
    let g = sc.add(row());
    let t = Target::new(move |sc| {
        sc.play(FadeIn::new(g));
        Ok(g)
    });
    sc.play(t.anim().shift(UP));
}

/// Also when the lookup fails, and with `try_resolve`.
#[test]
#[should_panic(expected = "fernim: a target's lookup must not play or wait")]
fn a_failed_lookup_cannot_wait() {
    let mut sc = scene();
    let t: Target<VItem> = Target::new(|sc| {
        sc.wait(1.0);
        Err("no piece".into())
    });
    sc.try_resolve(t);
}

#[test]
fn a_target_resolves_again_on_every_use() {
    let mut sc = scene();
    let g = sc.add(row());
    let last = Target::new(move |sc| {
        let n = sc.get(g).children.len();
        Ok(sc.resolve(g.part(&[n - 1])))
    });
    let before = sc.resolve(&last);
    assert_eq!(before, sc.resolve(g.part(&[2])));
    sc.set(g, |v| v.children.truncate(2));
    assert_eq!(sc.resolve(&last), sc.resolve(g.part(&[1])));
}

#[test]
fn scene_methods_take_targets() {
    let mut sc = scene();
    let g = sc.add(row());
    let t = g.part(&[0]);
    let part = sc.resolve(&t);
    let x = sc.get(part).center().x;

    sc.remove(g.part(&[0]));
    sc.wait(1.0);
    sc.show(&t);
    sc.wait(1.0);
    sc.set(&t, |v| v.stroke.width = 9.0);
    assert_eq!(sc.get(g).children[0].stroke.width, 9.0);

    sc.always(&t, |v, _| {
        v.shift(UP);
    });
    assert!((sc.get(part).center() - Vec3::new(x, 1.0, 0.0)).length() < 1e-4);
    sc.clear_updaters(&t);
    sc.always_redraw(g.part(&[2]), |_| Dot::new(LEFT * 5.0));
    assert!((sc.get(g).children[2].center() - LEFT * 5.0).length() < 1e-4);
    sc.clear_updaters(g.part(&[2]));

    let tl = sc.finish();
    let stroke = |time: f32| {
        let items = tl.frame_at(time).unwrap().items;
        items[1].stroke.paint.color().3 // 0 is the root of the group
    };
    assert_eq!(stroke(0.5), 0.0);
    assert_eq!(stroke(1.5), 1.0);
}

#[test]
fn non_visual_items_have_targets_too() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(1.0));
    let t = Target::new(move |_| Ok(x));
    sc.play(t.anim().value(3.0));
    assert_eq!(sc.resolve(t), x);
    assert_eq!(sc.value(x), 3.0);
}

#[test]
#[should_panic(expected = "fernim: no piece")]
fn failed_target_panics_with_its_message() {
    let mut sc = scene();
    let t: Target<VItem> = Target::new(|_| Err("no piece".into()));
    assert_eq!(sc.try_resolve(&t), None);
    sc.play(FadeIn::new(t));
}

#[test]
fn try_resolve_does_not_panic() {
    let mut sc = scene();
    let g = sc.add(row());
    assert_eq!(sc.try_resolve(g), Some(g));
    assert!(sc.try_resolve(g.part(&[1])).is_some());
    assert_eq!(sc.try_resolve(g.part(&[7])), None);
    assert_eq!(sc.try_resolve(g.parts(&[])), None);
    assert_eq!(sc.try_resolve(g.parts(&[&[0], &[0]])), None);
    assert_eq!(sc.try_resolve(g.parts(&[&[1], &[]])), None);
}

#[test]
#[should_panic(expected = "fernim: VItem#0 has no part [7]")]
fn missing_lazy_part_panics_like_a_part() {
    let mut sc = scene();
    let g = sc.add(row());
    sc.play(g.part(&[7]).anim().shift(UP));
}

#[test]
#[should_panic(expected = "fernim: path [0] appears twice in parts")]
fn repeated_lazy_path_panics_like_parts() {
    let mut sc = scene();
    let g = sc.add(row());
    sc.remove(g.parts(&[&[0], &[0]]));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn a_target_cannot_give_a_handle_of_another_scene() {
    let (mut sc, mut other) = (scene(), scene());
    let foreign = other.add(Square::new(1.0));
    sc.try_resolve(Target::new(move |_| Ok(foreign)));
}

#[test]
fn write_duration_of_a_target() {
    let mut sc = scene();
    let leaves = (0..20).map(|_| VItem::from(Dot::new(ORIGIN))).collect();
    let g = sc.add_hidden(vgroup![Square::new(1.0), VItem::group(leaves)]);
    sc.play(Write::new(g.part(&[1])));
    assert_eq!(sc.time(), 2.0);
    sc.play(Write::new(g.part(&[0])));
    assert_eq!(sc.time(), 3.0);
}

// ---- items by value ----

/// How many items `sc` draws at `t`, once it is finished.
fn drawn(tl: &Timeline, t: f32) -> usize {
    tl.frame_at(t).unwrap().items.len()
}

#[test]
fn create_takes_an_item() {
    let mut sc = scene();
    sc.wait(1.0);
    sc.play(Create::new(Square::new(2.0)));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!((drawn(&tl, 0.0), drawn(&tl, 0.99)), (0, 0));
    let half = &tl.frame_at(1.5).unwrap().items[0];
    let whole = &tl.frame_at(2.5).unwrap().items[0];
    assert_eq!(whole.points, Square::new(2.0).build().points);
    assert!(half.points.len() < whole.points.len());
}

/// A dot at some coordinates, which needs the scene to be made.
#[derive(Clone)]
struct Mark(Handle<Axes>);

impl Addable for Mark {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        let at = scene.get(self.0).c2p(1.0, 2.0);
        Dot::new(at).add_to(scene, visible)
    }
}

/// Everything that `sc.add` takes can go straight into an animation, and gives the same
/// frames as if it had been added before, also if its axes move.
#[test]
fn every_addable_can_be_animated() {
    macro_rules! check {
        ($($axes:ident => $item:expr;)+) => {$({
            let mut by_value = scene();
            let $axes = by_value.add(Axes::new());
            by_value.wait(0.5);
            by_value.play(FadeIn::new($item));
            by_value.play($axes.anim().scale(0.5));

            let mut added = scene();
            let $axes = added.add(Axes::new());
            added.wait(0.5);
            let item = added.add_hidden($item);
            added.play(FadeIn::new(item));
            added.play($axes.anim().scale(0.5));

            let what = stringify!($item);
            let (by_value, added) = (by_value.finish(), added.finish());
            for t in [0.0, 0.5, 0.9, 1.5, 2.0, 2.5] {
                let (a, b) = (by_value.frame_at(t).unwrap(), added.frame_at(t).unwrap());
                assert_eq!(a.items.len(), b.items.len(), "{what} at {t}");
                assert!(a == b, "{what} at {t}");
            }
            assert!(drawn(&by_value, 2.5) > drawn(&by_value, 0.0), "{what}");
        })+};
    }
    let pixels = || Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
    let wave = |t: f32| Vec3::new(t, t.sin(), 0.0);
    check! {
        _axes => VItem::from(Square::new(1.0));
        _axes => vgroup![Square::new(1.0), Circle::new(1.0)];
        _axes => fernim_core::item::Arc::new(1.0, 0.0, 1.0);
        _axes => ArcBetweenPoints::new(LEFT, RIGHT, 1.0);
        _axes => Circle::new(1.0);
        _axes => Dot::new(UP);
        _axes => Line::new(LEFT, RIGHT);
        _axes => DashedLine::new(LEFT, RIGHT);
        _axes => Polyline::new(vec![LEFT, UP, RIGHT]);
        _axes => Polygon::new(vec![LEFT, UP, RIGHT]);
        _axes => RegularPolygon::new(5, 1.0);
        _axes => Triangle::new(1.0);
        _axes => Rectangle::new(2.0, 1.0);
        _axes => RoundedRectangle::new(2.0, 1.0, 0.2);
        _axes => Arrow::new(LEFT, RIGHT);
        _axes => Vector::new(UP);
        _axes => ArrowTip::new();
        _axes => Ellipse::new(2.0, 1.0);
        _axes => Sector::new(1.0, 0.0, 1.0);
        _axes => Annulus::new(1.0, 2.0);
        _axes => AnnulusSector::new(1.0, 2.0, 0.0, 1.0);
        _axes => ParametricFunction::new(wave);
        _axes => FunctionGraph::new(f32::sin);
        _axes => Surface::new(|x, y| Vec3::new(x, y, x * y));
        _axes => Sphere::new(1.0).resolution(4, 4);
        _axes => ImageItem::from_pixels(pixels());
        _axes => Dots::new([LEFT, RIGHT]);
        _axes => Axes::new().size(2.0, 2.0);
        _axes => NumberLine::new();
        axes => axes.plot(f32::sin);
        axes => axes.area(f32::cos, 0.0..=1.0);
        axes => axes.riemann(f32::cos, 0.0..=1.0, 4);
        axes => axes.tangent(f32::sin, 1.0);
        axes => axes.vertical_line(1.0, 2.0).dashed();
        axes => Dot::new(ORIGIN).pin(axes.at(1.0, 2.0));
        axes => Square::new(1.0).attach(axes);
        axes => Surface::new(|x, y| Vec3::new(x, y, 0.0)).attach(axes);
        axes => FunctionGraph::new(f32::sin).attach(axes);
        axes => Square::new(1.0).facing().pin(axes);
        axes => Mark(axes);
    }
}

/// Each one draws its own item while it plays, on top of those that the others left.
#[test]
fn every_animation_takes_an_item() {
    let mut sc = scene();
    let mut left = 0;
    let mut want = Vec::new();
    macro_rules! play_all {
        ($($anim:ident leaves $n:expr;)+) => {$(
            let start = sc.time();
            sc.play($anim::new(Square::new(1.0)));
            sc.wait(1.0);
            want.push((stringify!($anim), start, left + 1, left + $n));
            left += $n;
        )+};
    }
    play_all! {
        Create leaves 1;
        Uncreate leaves 0;
        DrawBorderThenFill leaves 1;
        Write leaves 1;
        GrowFromCenter leaves 1;
        FadeIn leaves 1;
        FadeOut leaves 0;
        Indicate leaves 1;
        Wiggle leaves 1;
        Blink leaves 1;
        ApplyWave leaves 1;
    }
    for anim in [
        GrowFromPoint::new(Square::new(1.0), UP).boxed(),
        GrowFromEdge::new(Square::new(1.0), UP).boxed(),
        Homotopy::new(Square::new(1.0), |p, t| p + UP * t).boxed(),
        Add::new(Square::new(1.0)).duration(1.0).boxed(),
    ] {
        let start = sc.time();
        sc.play(anim);
        sc.wait(1.0);
        left += 1;
        want.push((
            "GrowFromPoint, GrowFromEdge, Homotopy or Add",
            start,
            left,
            left,
        ));
    }
    let start = sc.time();
    sc.play(Square::new(1.0).into_target().anim().shift(UP));
    sc.wait(1.0);
    left += 1;
    want.push(("AnimBuilder", start, left, left));
    let start = sc.time();
    sc.play(MoveAlongPath::new(Square::new(1.0), Circle::new(1.0)));
    sc.wait(1.0);
    // the path is not seen
    left += 1;
    want.push(("MoveAlongPath", start, left, left));
    let start = sc.time();
    sc.play(Swap::new(Square::new(1.0), Circle::new(1.0)));
    sc.wait(1.0);
    left += 2;
    want.push(("Swap", start, left, left));
    let start = sc.time();
    let three = [Square::new(1.0), Square::new(2.0), Square::new(3.0)];
    sc.play(Cycle::new(three));
    sc.wait(1.0);
    left += 3;
    want.push(("Cycle", start, left, left));
    let start = sc.time();
    sc.play(sc.camera().anim().frame(Square::new(2.0), 0.0));
    sc.wait(1.0);
    assert_eq!(sc.get(sc.camera()).height, 2.0);
    // what the camera frames is not seen
    want.push(("frame", start, left, left));
    let tl = sc.finish();
    for (name, start, during, after) in want {
        assert_eq!(drawn(&tl, start + 0.5), during, "during {name}");
        assert_eq!(drawn(&tl, start + 1.5), after, "after {name}");
    }
}

#[test]
fn transform_into_a_new_item() {
    let mut sc = scene();
    let circle = sc.add(Circle::new(1.0));
    sc.play(Transform::new(circle, Square::new(3.0)));
    assert_eq!(sc.get(circle), &Square::new(3.0).build());
    sc.wait(1.0);
    // the square itself is never seen
    assert_eq!(drawn(&sc.finish(), 1.5), 1);
}

#[test]
fn replacement_into_a_new_item_stays() {
    let mut sc = scene();
    let circle = sc.add(Circle::new(1.0));
    sc.play(ReplacementTransform::new(circle, Square::new(3.0)));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.eval_item(circle, 1.5), None);
    let items = tl.frame_at(1.5).unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].points, Square::new(3.0).build().points);
}

#[test]
fn same_target_twice_is_one_item() {
    let mut sc = scene();
    let square = Square::new(1.0).into_target();
    let copy = square.clone();
    sc.play(Create::new(&square));
    sc.play(copy.anim().shift(UP));
    let h = sc.resolve(&square);
    assert_eq!(sc.resolve(copy), h);
    assert!((sc.get(h).center() - UP).length() < 1e-4);
    sc.play(FadeOut::new(square));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!((drawn(&tl, 1.5), drawn(&tl, 3.5)), (1, 0));

    // and in one `play`, inside of compositions
    let mut sc = scene();
    let square = Square::new(1.0).into_target();
    let copy = square.clone();
    let shift = vec![copy.anim().shift(UP).boxed()];
    sc.play((
        Create::new(&square),
        Succession::new(vec![Wait(1.0).boxed(), shift.boxed()]),
    ));
    let h = sc.resolve(square);
    assert!((sc.get(h).center() - UP).length() < 1e-4);
    let tl = sc.finish();
    let seen = [0.5, 1.5, 2.0].map(|t| drawn(&tl, t));
    assert_eq!(seen, [1, 1, 1]);
}

#[test]
fn equal_items_are_different_items() {
    let mut sc = scene();
    let (a, b) = (Square::new(1.0), Square::new(1.0));
    sc.play((FadeIn::new(a.clone()), FadeIn::new(a), FadeIn::new(b)));
    assert_eq!(drawn(&sc.finish(), 1.0), 3);
}

/// Each scene has its own.
#[test]
fn a_new_item_in_two_scenes() {
    let square = Square::new(1.0).into_target();
    let (mut a, mut b) = (scene(), scene());
    b.add(Circle::new(1.0));
    let (in_a, in_b) = (a.resolve(&square), b.resolve(&square));
    assert_ne!(in_a, in_b);
    assert_eq!(a.get(in_a), b.get(in_b));
}

#[test]
fn new_items_in_a_lagged_start_wait_hidden() {
    let mut sc = scene();
    let anims = (0..3).map(|_| FadeIn::new(Square::new(1.0)).boxed());
    sc.play(LaggedStart::new(anims.collect::<Vec<_>>(), 1.0));
    let tl = sc.finish();
    let seen = [0.5, 1.5, 2.5].map(|t| drawn(&tl, t));
    assert_eq!(seen, [1, 2, 3]);
}

#[test]
fn pinned_item_by_value() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = Dot::new(ORIGIN).pin(axes.at(2.0, 1.0)).into_target();
    sc.play(FadeIn::new(&dot));
    sc.play(axes.anim().scale(2.0).shift(UP));
    let dot = sc.resolve(dot);
    let at = sc.get(axes).c2p(2.0, 1.0);
    assert!((sc.get(dot).center() - at).length() < 1e-4);
    assert!(at.x > 3.0, "the axes have moved");
}

/// The drawing order is that in which the items are used.
#[test]
fn new_items_are_drawn_in_the_order_of_use() {
    let mut sc = scene();
    let (first, second) = (Circle::new(1.0), Square::new(1.0));
    sc.play((FadeIn::new(second), FadeIn::new(first)));
    let items = sc.finish().frame_at(1.0).unwrap().items;
    assert_eq!(items[0].points, Square::new(1.0).build().points);
    assert_eq!(items[1].points, Circle::new(1.0).build().points);
}

/// Without `prepare`, the item is added when the animation is recorded.
#[test]
fn a_new_item_without_prepare() {
    let mut sc = scene();
    sc.play(Succession::new(vec![
        Wait(1.0).boxed(),
        NoPrepare(FadeIn::new(Square::new(1.0))).boxed(),
    ]));
    let tl = sc.finish();
    assert_eq!((drawn(&tl, 0.5), drawn(&tl, 1.5)), (0, 1));
}
