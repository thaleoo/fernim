//! Each constructor without `::new` gives the same as its `new`.

use fernim_core::prelude::*;
use fernim_core::timeline::Frame;
use std::fmt::Debug;

fn same<T: Debug>(short: T, long: T) {
    assert_eq!(format!("{short:?}"), format!("{long:?}"));
}

fn frame(build: impl FnOnce(&mut Scene), t: f32) -> Frame {
    let mut sc = Scene::new(SceneConfig::default());
    build(&mut sc);
    let frame = sc.finish().frame_at(t).unwrap();
    assert!(!frame.items.is_empty(), "nothing to compare");
    frame
}

/// For items that are not `Debug`.
fn same_item<T: Visual>(short: T, long: T) {
    let (short, long) = (
        frame(
            |sc| {
                sc.add(short);
            },
            0.0,
        ),
        frame(
            |sc| {
                sc.add(long);
            },
            0.0,
        ),
    );
    assert_eq!(short, long);
}

/// Plays one of the two on a pair of shapes and returns a frame in the middle.
fn played<A: Animation + 'static>(make: impl FnOnce(Handle<VItem>, Handle<VItem>) -> A) -> Frame {
    frame(
        |sc| {
            let a = sc.add(Square::new(1.0).fill(BLUE, 0.5).build());
            let b = sc.add_hidden(Circle::new(0.5).shift(RIGHT * 3.0 + UP));
            let anim = make(a, b);
            sc.play(anim);
        },
        0.3,
    )
}

macro_rules! same_animation {
    (|$a:ident, $b:ident| $short:expr, $long:expr) => {
        assert_eq!(
            played(|$a, $b| {
                let _ = $b;
                $short
            }),
            played(|$a, $b| {
                let _ = $b;
                $long
            }),
            "{}",
            stringify!($short)
        );
    };
}

#[test]
fn animations_of_one_item() {
    same_animation!(|a, b| Create(a), Create::new(a));
    same_animation!(|a, b| Uncreate(a), Uncreate::new(a));
    same_animation!(|a, b| DrawBorderThenFill(a), DrawBorderThenFill::new(a));
    same_animation!(|a, b| Write(a), Write::new(a));
    same_animation!(|a, b| GrowFromCenter(a), GrowFromCenter::new(a));
    same_animation!(
        |a, b| GrowFromPoint(a, UP * 2.0),
        GrowFromPoint::new(a, UP * 2.0)
    );
    same_animation!(|a, b| GrowFromEdge(a, LEFT), GrowFromEdge::new(a, LEFT));
    same_animation!(
        |a, b| Homotopy(a, |p, t| p + UP * t * p.x),
        Homotopy::new(a, |p, t| p + UP * t * p.x)
    );
    same_animation!(|a, b| ApplyWave(a), ApplyWave::new(a));
    same_animation!(|a, b| FadeIn(a), FadeIn::new(a));
    same_animation!(|a, b| FadeOut(a), FadeOut::new(a));
    same_animation!(|a, b| Flash(a), Flash::new(a));
    same_animation!(|a, b| FocusOn(a), FocusOn::new(a));
    same_animation!(|a, b| Circumscribe(a), Circumscribe::new(a));
    same_animation!(|a, b| ShowPassingFlash(a), ShowPassingFlash::new(a));
    same_animation!(|a, b| Indicate(a), Indicate::new(a));
    same_animation!(|a, b| Wiggle(a), Wiggle::new(a));
    same_animation!(|a, b| Broadcast(a), Broadcast::new(a));
    same_animation!(|a, b| Blink(a), Blink::new(a));
    same_animation!(|a, b| Add(a), Add::new(a));
}

#[test]
fn animations_of_two_items() {
    same_animation!(|a, b| MoveAlongPath(a, b), MoveAlongPath::new(a, b));
    same_animation!(|a, b| Swap(a, b), Swap::new(a, b));
    same_animation!(|a, b| Cycle((a, b)), Cycle::new((a, b)));
    same_animation!(|a, b| FadeTransform(a, b), FadeTransform::new(a, b));
    same_animation!(|a, b| TransformFromCopy(a, b), TransformFromCopy::new(a, b));
    same_animation!(
        |a, b| TransformMatchingShapes(a, b),
        TransformMatchingShapes::new(a, b)
    );
    same_animation!(|a, b| Transform(a, b), Transform::new(a, b));
    same_animation!(
        |a, b| ReplacementTransform(a, b),
        ReplacementTransform::new(a, b)
    );
}

#[test]
fn groups() {
    let both = |a: Handle<VItem>| (a.anim().shift(UP), Indicate::new(a).duration(0.5));
    let two = |a: Handle<VItem>, b: Handle<VItem>| (a.anim().shift(UP), FadeIn::new(b));
    same_animation!(|a, b| Succession(both(a)), Succession::new(both(a)));
    same_animation!(
        |a, b| LaggedStart(two(a, b), 0.2),
        LaggedStart::new(two(a, b), 0.2)
    );
    let speeds = [(0.3, 0.5), (0.8, 2.0)];
    same_animation!(
        |a, b| ChangeSpeed(two(a, b), speeds),
        ChangeSpeed::new(two(a, b), speeds)
    );
}

#[test]
fn traces() {
    let traced = |short: bool| {
        frame(
            |sc| {
                let dot = sc.add(Dot::new(ORIGIN));
                let point = move |cx: &mut UpdateCx| cx.get(dot).center();
                sc.add(if short {
                    Trace(point)
                } else {
                    Trace::new(point)
                });
                sc.play(dot.anim().shift(RIGHT * 2.0));
            },
            0.5,
        )
    };
    assert_eq!(traced(true), traced(false));
}

#[test]
fn shapes() {
    same(Arc(2.0, 0.3, 1.0), Arc::new(2.0, 0.3, 1.0));
    same(
        ArcBetweenPoints(LEFT, UP, 1.0),
        ArcBetweenPoints::new(LEFT, UP, 1.0),
    );
    same(Circle(2.0), Circle::new(2.0));
    same(Dot(UP), Dot::new(UP));
    same(Line(LEFT, UP), Line::new(LEFT, UP));
    same(DashedLine(LEFT, UP), DashedLine::new(LEFT, UP));
    same(Arrow(LEFT, UP), Arrow::new(LEFT, UP));
    same(ArrowTip(), ArrowTip::new());
    same(Vector(UP), Vector::new(UP));
    same(
        Polyline(vec![LEFT, UP, RIGHT]),
        Polyline::new(vec![LEFT, UP, RIGHT]),
    );
    same(
        Polygon(vec![LEFT, UP, RIGHT]),
        Polygon::new(vec![LEFT, UP, RIGHT]),
    );
    same(RegularPolygon(5, 2.0), RegularPolygon::new(5, 2.0));
    same(Triangle(2.0), Triangle::new(2.0));
    same(Circ(2.0), Circle::new(2.0));
    same(Rect(3.0, 1.0), Rectangle::new(3.0, 1.0));
    same(ABP(LEFT, UP, 1.0), ArcBetweenPoints::new(LEFT, UP, 1.0));
    same(Tri(2.0), Triangle::new(2.0));
    same(Rectangle(3.0, 1.0), Rectangle::new(3.0, 1.0));
    same(Square(2.0), Square::new(2.0));
    same(
        RoundedRectangle(3.0, 1.0, 0.2),
        RoundedRectangle::new(3.0, 1.0, 0.2),
    );
    same(Ellipse(2.0, 1.0), Ellipse::new(2.0, 1.0));
    same(Sector(2.0, 0.3, 1.0), Sector::new(2.0, 0.3, 1.0));
    same(Annulus(1.0, 2.0), Annulus::new(1.0, 2.0));
    same(
        AnnulusSector(1.0, 2.0, 0.3, 1.0),
        AnnulusSector::new(1.0, 2.0, 0.3, 1.0),
    );
}

#[test]
fn functions_surfaces_dots_and_trackers() {
    let spiral = |t: f32| Vec3::new(t.cos(), t.sin(), 0.0) * t;
    same_item(
        ParametricFunction(spiral).build(),
        ParametricFunction::new(spiral).build(),
    );
    same_item(
        FunctionGraph(f32::sin).build(),
        FunctionGraph::new(f32::sin).build(),
    );
    let saddle = |u: f32, v: f32| Vec3::new(u, v, u * v);
    same_item(Surface(saddle).build(), Surface::new(saddle).build());
    same(Sphere(2.0), Sphere::new(2.0));
    same(Line3D(LEFT, UP), Line3D::new(LEFT, UP));
    same(Arrow3D(LEFT, UP), Arrow3D::new(LEFT, UP));
    same(Dot3D(UP), Dot3D::new(UP));
    same(GlowDot(UP), GlowDot::new(UP));
    same(Dots([UP, LEFT]), Dots::new([UP, LEFT]));
    same_item(
        ImplicitFunction(|x, y| x + y).build(),
        ImplicitFunction::new(|x, y| x + y).build(),
    );
    same(Star(5, 2.0), Star::new(5, 2.0));
    let corners = [ORIGIN, RIGHT, UP];
    same(
        Polyhedron(corners, [[0, 1, 2]]),
        Polyhedron::new(corners, [[0, 1, 2]]),
    );
    same(ValueTracker(2.0), ValueTracker::new(2.0));
    same(ComplexTracker(2.0, 3.0), ComplexTracker::new(2.0, 3.0));
}

#[test]
fn axes() {
    same(Axes(), Axes::new());
    same(NumberLine(), NumberLine::new());
}
