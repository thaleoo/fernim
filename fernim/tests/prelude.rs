//! The prelude is enough to write a scene with each optional feature.

use fernim::core::coords::{Anchor, Area, AxisLine, Place, Riemann, SlopeLine};
use fernim::core::item::{ImageError, IntoMatrix, Kind, MeshError, MeshTopology};
use fernim::core::scene::Linked;
use fernim::core::timeline::Frame;
use fernim::prelude::*;

#[test]
fn shapes_need_no_feature() {
    let mut sc = Scene::new(SceneConfig::default());
    let c = sc.add(Circle::new(1.0));
    sc.play(c.anim().shift(RIGHT));
    assert_eq!(sc.time(), 1.0);
}

/// Only reading files needs one.
#[test]
fn images_and_dots_need_no_feature() {
    let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
    let mut sc = Scene::new(SceneConfig::default());
    let image = sc.add(ImageItem::from_pixels(pixels).width(2.0));
    let dots = sc.add(Dots::new([UP, DOWN]).fill(RED, 1.0));
    sc.play((image.anim().shift(LEFT), Create::new(dots)));
    assert!((sc.get(image).center() - LEFT).length() < 1e-5);
}

#[cfg(feature = "images")]
#[test]
fn image_files_are_read() {
    let error: ImageError = ImageItem::open("there/is/no/such.png").unwrap_err();
    assert!(error.to_string().contains("no/such.png"));
}

#[test]
fn the_camera_and_placements_need_no_feature() {
    let mut sc = Scene::new(SceneConfig {
        light: Light::new(0.5, 0.5),
        ..SceneConfig::default()
    });
    let fixed = sc.add(Square::new(1.0).fixed());
    let label = sc.add(Dot::new(UP).facing());
    assert_eq!(sc.get(fixed).placement, Some(Placement::Screen));
    assert_eq!(sc.get(label).placement, Some(Placement::Facing));

    let cam: Handle<Camera> = sc.camera();
    sc.play(cam.anim().zoom(2.0).move_to(RIGHT));
    sc.play(cam.anim().frame(label, 0.5));
    sc.play(cam.anim().orbit(PI, 1.0).fov(0.5).roll(0.1));
    sc.play(cam.anim().orbit_by(-PI, 0.0).shift(LEFT));
    sc.play(cam.anim().reset());
    assert_eq!(*sc.get(cam), Camera::default());
    let frame: Frame = sc.finish().frame_at(0.0).unwrap();
    assert_eq!(frame.light, Light::new(0.5, 0.5));
}

#[test]
fn insets_need_no_feature() {
    let mut sc = Scene::new(SceneConfig::default());
    let dot = sc.add(Dot::new(LEFT));
    let lens: Inset = Inset::new(4.0, 3.0).to_edge(DR, 0.4).look_at(dot, 0.5);
    let lens = lens.on(&mut sc);
    sc.play((lens.open(), FadeIn(lens.frame()), FadeIn(lens.lines())));
    sc.play(lens.anim().height(1.0).move_to(ORIGIN));
    sc.play(lens.close().duration(2.0).rate(linear));
    assert_eq!(sc.time(), 4.0);
    assert!(sc.finish().frame_at(4.0).is_ok());
}

#[test]
fn paints_and_surfaces_need_no_feature() {
    let paint = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    let square = Square::new(1.0)
        .fill(paint.clone(), 1.0)
        .stroke(Paint::per_point([RED, BLUE]), 4.0)
        .cap(Cap::Butt)
        .join(Join::Bevel)
        .backdrop(BLACK, 8.0)
        .build();
    let _: (&Fill, &Stroke, FillRule) = (&square.fill, &square.stroke, square.fill.rule);
    assert_eq!(square.fill.paint, paint);

    let flat = Surface::new(|u, v| Vec3::new(u, v, 0.0)).resolution(2, 2);
    let mut sc = Scene::new(SceneConfig::default());
    let flat = sc.add(flat.fill(GREEN, 1.0));
    assert!(matches!(sc.get(flat).kind, Kind::Mesh(_)));
    let ball = sc.add_hidden(Sphere::new(1.0));
    sc.play(ReplacementTransform::new(flat, ball));
    let error: MeshError = MeshTopology::new(2, vec![[0, 1, 2]]).unwrap_err();
    assert!(!error.to_string().is_empty());
}

/// Every public name of the axes, without `text`.
#[test]
fn axes_need_no_feature() {
    fn width(system: &impl CoordSystem) -> f32 {
        let map: CoordMap = system.coord_map();
        map.x_range().1 - map.x_range().0
    }
    let mut sc = Scene::new(SceneConfig::default());
    let axes: Handle<Axes> = sc.add(Axes::new().grid().x_label_with(Square::new(0.2)));
    let line: Handle<NumberLine> = sc.add(NumberLine::new().label_with(Dot::new(ORIGIN)));
    let two: CoordPoint = axes.at(2.0, 1.0);
    let dot = sc.add(Dot::new(ORIGIN).pin(two));
    let bar: Linked<Line> = Line::new(ORIGIN, UP).attach(axes);
    sc.add(bar);

    let curve: Curve<Handle<Axes>> = axes.plot(f32::sin);
    let curve: Handle<Graph> = sc.add(curve);
    let area: Area<Handle<Axes>> = axes.area(f32::sin, 0.0..=PI);
    sc.add(area);
    let sum: Riemann<Handle<Axes>> = axes.riemann(f32::sin, 0.0..=PI, 8).side(RiemannSide::Mid);
    sc.add(sum);
    let tangent: SlopeLine<Handle<Axes>> = axes.tangent(f32::sin, 1.0);
    sc.add(tangent);
    let down: AxisLine<Handle<Axes>> = axes.vertical_line(2.0, 1.0);
    sc.add(down);

    let axis: Target<VItem> = axes.x_axis();
    let place: Place = axes.at(1.0, 0.0).into();
    let anchor: Anchor = line.into();
    sc.play((axis.anim().color(RED), dot.anim().move_to(place)));
    sc.pin(curve, anchor);
    sc.play(axes.anim().x_range(0.0..=4.0, 1.0));
    assert_eq!((width(sc.get(axes)), width(sc.get(line))), (4.0, 12.0));
    let at = sc.get(axes).c2p(1.0, 0.0);
    assert!((sc.get(dot).center() - at).length() < 1e-4);
}

/// What moves, bends and highlights, without `text`.
#[test]
fn motion_needs_no_feature() {
    let mut sc = Scene::new(SceneConfig::default());
    let a = sc.add(Square::new(1.0));
    let b = sc.add(Circle::new(0.5).shift(RIGHT * 3.0));
    let trail: Trace = a.trace().last(1.0);
    sc.add(trail);
    sc.add(Trace::new(move |cx| cx.get(b).center()));
    sc.play(MoveAlongPath::new(a, Circle::new(2.0)).even_speed());
    sc.play(Swap::new(a, b).path_arc(1.0));
    assert!((sc.get(b).center() - RIGHT * 2.0).length() < 1e-4);

    sc.play(Homotopy::new(a, |p, t| p + UP * t));
    sc.play(a.anim().apply_fn(|p| p * 2.0).path_arc(1.0));
    sc.play(
        a.anim()
            .rotate_about(PI, ORIGIN)
            .rotate_axis(PI, UP, ORIGIN),
    );
    fn double<M: IntoMatrix>(m: M) -> VItem {
        Square::new(1.0).build().apply_matrix(m).clone()
    }
    assert!((double([[2.0, 0.0], [0.0, 1.0]]).width() - 2.0).abs() < 1e-4);

    let before = sc.get(b).clone();
    sc.play((
        Flash::new(b),
        FocusOn::at(UP),
        Circumscribe::new(b).circle(),
    ));
    sc.play((ShowPassingFlash::new(b), ApplyWave::new(b)));
    assert_eq!(*sc.get(b), before);

    let grow = |rate: fn(f32) -> f32| GrowFromPoint::new(Dot::new(UP), ORIGIN).rate(rate);
    sc.play((grow(ease_out_elastic), grow(ease_out_quint)));
    sc.play(GrowFromEdge::new(Square::new(1.0), DOWN).rate(ease_out_bounce));
    assert!(sc.finish().frame_at(1.5).is_ok());
}

#[cfg(feature = "text")]
#[test]
fn axes_have_numbers_and_labels() {
    let axes = Axes::new().numbers().labels("x", "f(x)");
    let line = NumberLine::new().numbers_sized(30.0).label("t");
    assert_eq!(axes.root().children[1].children[2].children.len(), 12);
    assert_eq!(line.root().children.len(), 5);
}

#[cfg(feature = "text")]
#[test]
fn text_is_exported() {
    let mut sc = Scene::new(SceneConfig::default());
    let title = sc.add_hidden(Text::new("Halo").wrap(5.0).align(Align::Center));
    sc.play(AddTextLetterByLetter::new(title));
    sc.play(RemoveTextLetterByLetter::new(title));
    let a = sc.add(Tex::new("x + 1"));
    let b = sc.add_hidden(Tex::new("1 + x"));
    let x = a.select("x");
    sc.play(x.anim().color(RED));
    sc.play(TransformMatchingStrings::new(a, b));
    let n = sc.add(DecimalNumber::new(0.0));
    sc.play(n.anim().value(2.0));
    assert_eq!(sc.get(n).text(), "2.00");
    let error: fernim::text::TextError = Tex::try_new("nope").unwrap_err();
    assert!(!error.to_string().is_empty());
}

#[cfg(feature = "text")]
#[test]
fn texts_are_placed() {
    let title = Text::new("Halo").backdrop(BLACK, 8.0).fixed();
    assert_eq!(title.root().placement, Some(Placement::Screen));
    let mut sc = Scene::new(SceneConfig::default());
    let axes = sc.add(Axes::new());
    let label = sc.add(Tex::new("x").facing().pin(axes.at(2.0, 1.0)));
    assert_eq!(sc.get(label).root().placement, Some(Placement::Facing));
}

#[cfg(feature = "svg")]
#[test]
fn svg_is_exported() {
    let source = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
        <rect id="box" width="10" height="10"/>
    </svg>"#;
    let mut sc = Scene::new(SceneConfig::default());
    let item = sc.add(SvgItem::from_str(source).unwrap());
    let part = sc.resolve(item.select_id("box"));
    sc.play(part.anim().shift(UP));
    assert!(sc.get(part).center().y > 0.9);
    let error: fernim::svg::SvgError = SvgItem::from_str("<svg").unwrap_err();
    assert!(!error.to_string().is_empty());
}

#[cfg(feature = "audio")]
#[test]
fn sounds_go_along_with_what_is_played() {
    let mut sc = Scene::new(SceneConfig::default());
    let square = sc.add(Square::new(1.0));
    let playing = sc.add_sound(Sound::ding().volume(0.5));
    sc.play((AddSound::new(Sound::pop()), square.anim().shift(UP)));
    sc.wait_until(playing.end());
    assert_eq!(sc.time(), playing.end());
    assert_eq!(sc.finish().soundtrack().cues().len(), 2);
}

#[cfg(feature = "video")]
#[test]
fn a_video_that_is_not_there_is_an_error() {
    use fernim::video::VideoError;
    let error: VideoError = VideoItem::open("no such file.mp4").unwrap_err();
    assert_eq!(error.to_string(), "cannot read no such file.mp4");
}
