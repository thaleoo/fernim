//! Scenes in files: every frame of what comes back is the same, and what cannot be saved is told.
#![cfg(all(feature = "files", feature = "text", feature = "svg"))]

use fernim::core::scene::{Follow, Recorder};
use fernim::core::timeline::Frame;
use fernim::file::{
    LeftOut, Object, Registry, SavedAnimation, SceneFile, Step, Written, json, registry, written,
};
#[test]
fn a_slide_of_an_older_file_has_its_name() {
    let text = r#"{"fernim": 4, "objects": [], "steps": [{"wait": 1.0}, {"slide": "proof"}, {"wait": 1.0}]}"#;
    let file = SceneFile::parse(text).unwrap();
    assert!(
        file.to_string()
            .contains(r#"{"next_slide": {"name": "proof"}}"#)
    );
    let timeline = opened(&file).finish();
    assert_eq!(timeline.slides()[1].name.as_deref(), Some("proof"));
}

#[cfg(feature = "fourier")]
use fernim::fourier::{Epicycles, FourierDrawing};
use fernim::prelude::*;
use fernim::recipes::*;
use serde::{Deserialize, Serialize};

fn config() -> SceneConfig {
    SceneConfig {
        fps: 12,
        ..SceneConfig::default()
    }
}

/// An object of one's own.
#[derive(Clone, Serialize, Deserialize)]
struct Gear {
    teeth: usize,
}

impl Object for Gear {
    const NAME: &'static str = "tests/gear";
    type Item = VItem;
    fn draw(&self) -> VItem {
        let n = 2 * self.teeth;
        let corner = |i: usize| {
            let r = if i.is_multiple_of(2) { 1.0 } else { 0.8 };
            let angle = TAU * i as f32 / n as f32;
            Vec3::new(r * angle.cos(), r * angle.sin(), 0.0)
        };
        Polygon((0..n).map(corner)).color(ORANGE).build()
    }
}
fernim::core::object!(Gear); // only as an item, so that a file may not know it

/// An animation of one's own.
#[derive(Serialize, Deserialize)]
struct Hop {
    item: Target<VItem>,
    height: f32,
    rate: Rate,
}

impl Animation for Hop {
    fn duration(&self) -> f32 {
        0.5
    }
    fn prepare(&mut self, sc: &mut Scene) {
        self.item = sc.resolve(&self.item).into_target();
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.item);
        let (from, height) = (rec.state(h).clone(), self.height);
        rec.animate(h, 0.0, 0.5, self.rate, move |a: f32| {
            from.clone().shift(UP * height * 4.0 * a * (1.0 - a))
        });
    }
    fn written(&self) -> Written {
        written(self)
    }
}

impl SavedAnimation for Hop {
    const NAME: &'static str = "tests/hop";
}

fn all() -> Registry {
    let mut r = registry();
    r.object::<Gear>().animation::<Hop>();
    r
}

fn frames(sc: Scene) -> Vec<Frame> {
    let tl = sc.finish();
    let all = 0..tl.frame_count();
    all.map(|k| tl.frame_at(tl.frame_time(k)).unwrap())
        .collect()
}

/// Saves the scene and opens it from its text.
fn opened(file: &SceneFile) -> Scene {
    let text = file.to_string();
    let read = SceneFile::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(read, *file, "{text}");
    let opened = read
        .record(&all())
        .unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(opened.missing().is_empty(), "{:?}", opened.missing());
    opened.scene
}

/// Saves a scene that a file can have whole, opens it and compares every frame. Returns the file.
#[track_caller]
fn comes_back(scene: impl Fn(&mut Scene)) -> SceneFile {
    let mut plain = Scene::new(config());
    scene(&mut plain);
    let saved = SceneFile::of(config(), scene);
    assert!(saved.left_out.is_empty(), "{:#?}", saved.left_out);
    let again = opened(&saved.file);
    let (a, b, c) = (frames(plain), frames(saved.scene), frames(again));
    assert!(a == b, "saving it changes it");
    assert_eq!(a.len(), c.len());
    if let Some(k) = (0..a.len()).find(|&k| a[k] != c[k]) {
        panic!("frame {k} of {} is not the same\n{}", a.len(), saved.file);
    }
    saved.file
}

/// The steps of the file, one in each line.
fn steps(file: &SceneFile) -> Vec<String> {
    let text = file.to_string();
    let (_, steps) = text.split_once("\"steps\": [\n").unwrap();
    let steps = steps.lines().take(file.steps.len());
    steps
        .map(|s| s.trim().trim_end_matches(',').to_owned())
        .collect()
}

#[test]
fn every_animation_comes_back() {
    let file = comes_back(|sc| {
        let c = Circle(1.0).fill(BLUE, 0.5).on(sc);
        let s = Square(1.0).shift(RIGHT * 2.0).on(sc);
        let t = Tex("a + b = c").shift(UP * 2.0).on(sc);
        sc.play((Create(c), Write(t), DrawBorderThenFill(s).duration(0.5)));
        sc.play(Indicate(c).scale(1.4).color(RED).duration(0.3));
        sc.play(Transform(c, s).path_arc(1.0).rate(linear).duration(0.4));
        sc.play((
            Flash(s).lines(5).length(0.4).color(GREEN),
            FocusOn(t).opacity(0.4).duration(0.5),
            Flash::at((1.0, 2.0)),
        ));
        sc.play((
            Circumscribe(t).circle().buff(0.3).duration(0.5),
            ShowPassingFlash(s).time_width(0.5).stroke_width(3.0),
        ));
        sc.play(ApplyWave(t).direction(RIGHT).amplitude(0.1).duration(0.6));
        let path = Arc(2.0, 0.0, PI).on(sc);
        sc.play(MoveAlongPath(s, path).even_speed().duration(0.4));
        sc.play(Swap(s, c).duration(0.4));
        sc.play(Cycle((s, c, t)).path_arc(-1.0).duration(0.4));
        sc.play(Cycle((s, t.part(&[0]))).duration(0.4));
        sc.play((
            Wiggle(s).times(3.0).angle(0.2).scale(1.3).duration(0.5),
            Broadcast(c).waves(3).radius(1.0).color(RED).lag_ratio(0.4),
            Broadcast::at((1.0, 2.0)).duration(0.5),
        ));
        sc.play(ChangeSpeed(
            LaggedStart((s.anim().shift(UP), Indicate(c)), 0.5),
            [(0.2, 1.0), (0.3, 0.4), (0.3, 2.0)],
        ));
        sc.play(ChangeSpeed((s.anim().shift(DOWN), Wiggle(c)), [(0.5, 3.0)]).duration(0.6));
        sc.play(FadeOut((s, c)).shift(UP).scale(0.5).duration(0.3));
        sc.play((FadeIn(s).shift(LEFT), FadeIn(c).scale(2.0)));
        let sum = sc.add_hidden(Tex("b + a = c"));
        sc.play(TransformMatchingShapes(t, sum).path_arc(1.0).duration(0.4));
        sc.play(FadeTransform(sum, t).duration(0.4));
        sc.play(TransformFromCopy(t, sum).path_arc(0.5).duration(0.4));
        sc.play(Succession((
            Blink(sum).times(3),
            Add(Dot(UP)),
            Add(Dot(DOWN)).duration(0.2),
        )));
        sc.play(FadeOut(sum));
        sc.play(TransformMatchingShapes(
            vgroup![Dot(LEFT), Square(0.3)],
            Text("x"),
        ));
        sc.play((FadeOut(s), Uncreate(c).rate(smooth)));
        let grown = [Dot(LEFT).on(sc), Dot(RIGHT).on(sc), Dot(UP).on(sc)];
        sc.play((
            GrowFromCenter(grown[0]),
            GrowFromPoint(grown[1], DOWN),
            GrowFromEdge(grown[2], UL),
        ));
        sc.play(ReplacementTransform(grown[0], Text("a dot").shift(DOWN)));
        sc.play(Clear().keep(t));
    });
    let steps = steps(&file);
    assert_eq!(
        steps[0],
        r#"{"play": [{"Create": {"item": "circle"}}, {"Write": {"item": "tex"}}, {"DrawBorderThenFill": {"item": "square", "duration": 0.5}}]}"#
    );
    assert_eq!(
        steps[steps.len() - 1],
        r#"{"play": {"Clear": {"keep": ["tex"]}}}"#
    );
}

#[test]
fn every_group_comes_back() {
    comes_back(|sc| {
        let row = || vgroup![Dot(LEFT), Square(0.5), Dot(RIGHT)];
        let (a, b) = (row().on(sc), row().shift(DOWN).on(sc));
        sc.play(LaggedStart((FadeIn(a), Create(b), Wait(1.5)), 0.3).duration(1.0));
        sc.play(Succession((FadeOut(a), FadeIn(a).duration(0.2))));
        sc.play(vec![a.anim().shift(UP), b.anim().shift(UP)].duration(0.3));
        sc.play((a.anim().scale(2.0), FadeOut(b).duration(0.3)).duration(0.5));
        sc.play(Indicate([a.part(&[0]), a.part(&[2])]).duration(0.4));
        // each child of what was hidden appears in its turn
        sc.play(LaggedStartMap(
            GrowFromCenter,
            vgroup![Dot(UP), Dot(DOWN)],
            0.5,
        ));
        sc.play(LaggedStartMap(
            |x| x.anim().shift(UP).duration(0.4).boxed(),
            b,
            0.1,
        ));
    });
}

#[test]
fn every_step_of_anim_comes_back() {
    let file = comes_back(|sc| {
        let axes = Axes().on(sc);
        let c = sc.add(vgroup![Circle(1.0), Square(0.4)]);
        let line = sc.add(Line(LEFT, RIGHT));
        sc.play(c.anim().shift(RIGHT).rotate(0.4).scale(1.3).path_arc(0.7));
        sc.play(c.anim().move_to((1.0, 2.0)).color(RED).duration(0.3));
        sc.play(c.anim().move_to(axes.at(1.0, 1.0)).opacity(0.4));
        sc.play(c.anim().to_edge(UR, 0.3).stroke(GREEN, 9.0));
        sc.play(c.anim().next_to(line, UP, 0.1).fill(BLUE, 0.8));
        sc.play(c.anim().next_to((0.0, -1.0), DOWN, 0.1).fit_width(3.0));
        sc.play(c.anim().fit_height(1.0).rotate_about(PI, ORIGIN));
        sc.play(
            c.anim()
                .rotate_axis(1.0, UP + OUT, LEFT)
                .match_style(&Dot(UP).color(RED).build()),
        );
        sc.play(line.anim().match_style(axes).duration(0.2));
        sc.play(
            line.anim()
                .shift(UP)
                .match_style(c.part(&[1]))
                .duration(0.2),
        );
        sc.play(c.anim().align_to(line, LEFT).stretch(1.5, 1));
        sc.play(c.anim().align_to((0.0, -1.0), DOWN).backdrop(BLACK, 6.0));
        sc.play(c.anim().align_to(axes.at(2.0, 1.0), RIGHT).z_index(2));
        sc.play(c.anim().scale_about(0.5, axes.at(1.0, 0.0)));
        sc.play(line.anim().put_start_on(UP).put_end_on((2.0, 1.0)));
        sc.play(
            line.anim()
                .stroke_color(YELLOW)
                .stroke_width(2.0)
                .fill_color(RED)
                .fill_opacity(0.2)
                .apply_matrix([[1.0, 0.5], [0.0, 1.0]]),
        );
        sc.play(axes.anim().x_range(0.0..=10.0, 2.0).scale(0.5));
        let line = sc.add(NumberLine().range(0.0..=5.0, 1.0));
        sc.play(line.anim().range(0.0..=50.0, 10.0));
        let n = sc.add(DecimalNumber(1.0).shift(DOWN));
        sc.play(n.anim().value(7.5));
    });
    let steps = steps(&file);
    let has = |text: &str| assert!(steps.iter().any(|s| s.contains(text)), "{steps:#?}");
    has(r#"{"move_to": {"on": "axes", "at": [1.0, 1.0]}}"#);
    has(r#"{"next_to": ["line", "UP", 0.1]}"#);
    has(r#"{"next_to": [[0.0, -1.0], "DOWN", 0.1]}"#);
    has(r#"{"align_to": ["line", "LEFT"]}"#);
    has(r#"{"align_to": [{"on": "axes", "at": [2.0, 1.0]}, "RIGHT"]}"#);
    has(r#"{"value": 7.5}"#);
}

#[test]
fn how_an_item_is_described_comes_back() {
    let file = comes_back(|sc| {
        let paint = Paint::linear(LEFT, RIGHT, [(0.0, RED), (1.0, YELLOW)]);
        let title = Text("place")
            .color(BLUE)
            .scale_about(2.0, UP)
            .fill_opacity(0.7);
        let title = title.stroke(RED, 1.0).stroke_width(0.5).z_index(1).on(sc);
        let sphere = Sphere(0.5)
            .color(GREEN)
            .opacity(0.5)
            .rotate_axis(1.0, UP, ORIGIN);
        sc.add(sphere.align_to(title, LEFT));
        sc.add(
            Dot(LEFT)
                .color(paint.clone())
                .stretch(2.0, 0)
                .fit_width(1.5),
        );
        sc.add(Arrow(LEFT, UP).color(paint.clone()).rotate_about(0.5, DOWN));
        let square = Square(1.0).shift(DOWN).fill(paint, 1.0).stroke_color(RED);
        sc.add(
            square
                .align_to((1.0, 2.0), UP)
                .fit_height(0.5)
                .fill_color(BLUE),
        );
        sc.add(Text("under").backdrop(BLACK, 4.0).shift(DOWN * 2.0));
        sc.play(FadeIn(title));
    });
    let text = file.to_string();
    for step in [
        "scale_about",
        "fill_opacity",
        "z_index",
        "rotate_axis",
        "stretch",
        "fit_height",
    ] {
        assert!(text.contains(&format!("\"{step}\"")), "{step}\n{text}");
    }
}

#[test]
fn items_as_places_come_back() {
    let file = comes_back(|sc| {
        let square = sc.add(Square(2.0).shift(LEFT * 2.0));
        sc.name(square, "square");
        let pair = sc.add(vgroup![Dot(LEFT), Dot(RIGHT)]);
        sc.name(pair, "pair");
        let dot = sc.add(Dot(ORIGIN));
        sc.name(dot, "dot");
        sc.play(dot.anim().move_to(square));
        sc.play(dot.anim().move_to(square.edge(UR)));
        sc.play(dot.anim().rotate_about(PI, pair.part(&[1])));
        sc.play(dot.anim().rotate_axis(1.0, UP, square.center()));
        sc.play(dot.anim().scale_about(2.0, &Square(1.0)));
        sc.play(dot.anim().next_to(square.edge(LEFT), DOWN, 0.1));
        let new = Dot(ORIGIN).on(sc);
        sc.play(GrowFromPoint(new, square));
        sc.play(Flash::at(square.edge(DOWN)));
        let cam = sc.camera();
        sc.play(cam.anim().move_to(square));
        sc.play(cam.anim().follow(square.edge(UP)));
        sc.play(square.anim().shift(RIGHT));
        // it cannot be written, so what is in the file is where it was
        sc.play(dot.anim().move_to(Follow(|_| UP)));
    });
    let text = file.to_string();
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    for part in [
        r#""move_to":"square""#,
        r#""move_to":{"edge":["square","UR"]}"#,
        r#""move_to":[0.0,1.0]"#,
    ] {
        assert!(text.contains(part), "no {part} in {text}");
    }
}

#[test]
fn axes_in_space_come_back() {
    let file = comes_back(|sc| {
        let camera = sc.camera();
        sc.play(camera.anim().orbit(0.5, 1.2));
        let axes = Axes3D().numbers().labels("x", "y", "z").on(sc);
        let ball = Sphere(0.1).pin(axes.at(1.0, 2.0, 0.5)).on(sc);
        sc.play((Create(axes), FadeIn(ball)));
        sc.play(
            axes.anim()
                .x_range(0.0..=5.0, 1.0)
                .y_range(-2.0..=2.0, 1.0)
                .z_range(0.0..=50.0, 10.0)
                .scale(0.5),
        );
        sc.play(ball.anim().move_to(axes.at(1.0, 1.0, 30.0)));
        sc.play(axes.z_axis().anim().color(RED));
        let arrow = Arrow3D(ORIGIN, (1.0, 1.0, 1.0)).attach(axes).on(sc);
        sc.play(Create(arrow));
        sc.play(arrow.anim().put_end_on(axes.at(2.0, 0.0, 20.0)));
    });
    let steps = steps(&file);
    let has = |text: &str| assert!(steps.iter().any(|s| s.contains(text)), "{steps:#?}");
    has(r#"{"z_range": [0.0, 50.0, 10.0]}"#);
    has(r#"{"move_to": {"on": "axes_3d", "at": [1.0, 1.0, 30.0]}}"#);
}

#[test]
fn lights_come_back() {
    let file = comes_back(|sc| {
        let ball = sc.add(Sphere(1.0).shine(0.5));
        let lamp = sc.add_hidden(PointLight(OUT * 3.0).color(YELLOW).shadows());
        sc.play((FadeIn(lamp), ball.anim().shine(1.0)));
        sc.play(lamp.anim().move_to(UP).intensity(0.5).reach(4.0));
        let spot = sc.add(SpotLight(OUT * 3.0, ORIGIN));
        sc.play(spot.anim().aim_at(RIGHT).color(RED));
    });
    let steps = steps(&file);
    for step in ["shine", "intensity", "reach", "aim_at"] {
        assert!(steps.iter().any(|s| s.contains(step)), "{steps:#?}");
    }
}

#[test]
fn parts_come_back_as_they_were_picked() {
    let file = comes_back(|sc| {
        let t = sc.add(Tex("x^2 + y^2 = z^2"));
        sc.play(t.select("x").anim().color(RED));
        sc.play(Indicate(t.select_nth("2", 1)));
        sc.play(t.glyphs(0..2).anim().shift(UP));
        sc.play(t.part(&[3]).anim().scale(2.0));
        sc.play(FadeOut(t.parts(&[&[0], &[4]])));
        sc.remove(t.part(&[1]));
        sc.wait(0.2);
        let grid = sc.add(
            VItem::group((0..6).map(|_| Square(0.5).build()).collect()).arrange_in_grid(3, 0.2),
        );
        sc.play(grid.column(1).anim().color(BLUE));
        sc.play(Indicate(grid.row(0)));
        let svg = r#"<svg viewBox="0 0 10 10"><rect id="a" width="4" height="4"/><circle id="b" cx="7" cy="7" r="2"/></svg>"#;
        let svg = sc.add(SvgItem::from_str(svg).unwrap());
        sc.play(svg.select_id("b").anim().color(GREEN));
    });
    let steps = steps(&file);
    let has = |text: &str| assert!(steps.iter().any(|s| s.contains(text)), "{steps:#?}");
    has(r#"{"of": "tex", "select": "x"}"#);
    has(r#"{"of": "tex", "select_nth": ["2", 1]}"#);
    has(r#"{"of": "tex", "glyphs": [0, 2]}"#);
    has(r#"{"of": "tex", "part": [3]}"#);
    has(r#"{"of": "tex", "parts": [[0], [4]]}"#);
    has(r#"{"remove": {"of": "tex", "part": [1]}}"#);
    has(r#"{"of": "svg_item", "id": "b"}"#);
}

#[test]
fn polar_and_complex_planes_come_back() {
    let file = comes_back(|sc| {
        let plane = PolarPlane().numbers().on(sc);
        sc.name(plane, "plane");
        let curve = plane.plot_expr("1 + cos(x)").color(YELLOW).on(sc);
        let spiral = plane.plot_expr("x/pi").domain(0.0..=9.0).on(sc);
        let dot = Dot(plane.at(1.0, 2.0)).color(RED).on(sc);
        sc.play((Create(plane), Create(curve), Create(spiral), FadeIn(dot)));
        let k = sc.add(ValueTracker(1.0));
        sc.name(k, "k");
        let end = plane.plot_expr("2").live("domain", "(0, k)").on(sc);
        let tip = Dot(ORIGIN).live("move_to", "plane(2, k)").on(sc);
        sc.play((FadeIn(end), FadeIn(tip)));
        sc.play((
            k.anim().value(3.0),
            plane.anim().radius(5.0),
            dot.anim().move_to(plane.at(4.0, 0.5)),
        ));
        let (d, tip) = (sc.get(plane).c2p(2.0, 3.0), sc.get(tip).center());
        assert!((d - tip).length() < 1e-3);
        sc.play(FadeOut((plane, curve, spiral, dot, end)));

        let z = ComplexPlane().numbers().on(sc);
        let dot = Dot(z.at(Complex::new(1.0, 2.0))).on(sc);
        sc.play((Create(z), FadeIn(dot)));
        let zoom = z.anim().x_range(-4.0..=4.0, 1.0);
        sc.play(zoom.y_range(-2.0..=2.0, 0.5).shift(UP));
        sc.play(dot.anim().move_to(z.at(Complex::I)));
    });
    let text = file.to_string();
    for has in [
        r#""PolarPlane""#,
        r#""PolarCurve""#,
        r#""ComplexPlane""#,
        r#""radius": 5.0"#,
    ] {
        assert!(text.contains(has), "{has} is not in\n{text}");
    }
}

#[test]
fn what_explains_a_curve_comes_back_in_the_planes() {
    let file = comes_back(|sc| {
        let plane = PolarPlane().on(sc);
        sc.name(plane, "plane");
        let k = sc.add(ValueTracker(1.0));
        sc.name(k, "k");
        let f = "1 + cos(x)";
        let area = plane.area_expr(f, 0.0..=2.0).fill(TEAL, 0.5).on(sc);
        let between = plane.area_between_expr(f, "1/2", 0.0..=1.0).on(sc);
        let sum = plane.riemann_expr(f, 2.0..=4.0, 5).on(sc);
        let line = plane.tangent_expr(f, 1.0).length(2.0).live("x", "k").on(sc);
        let other = plane.secant_expr(f, 1.0, 2.0).color(RED).on(sc);
        sc.play((FadeIn(area), FadeIn(between), Create(sum)));
        sc.play((Create(line), Create(other)));
        sc.play((k.anim().value(3.0), plane.anim().radius(3.0).shift(UP)));
        let at = sc.get(plane).c2p(1.0 + 3f32.cos(), 3.0);
        assert!((sc.get(line).root().center() - at).length() < 1e-3);
        let numbers = ComplexPlane().on(sc);
        let z = Complex::new(2.0, 1.0);
        let lines = (
            numbers.vertical_line(z),
            numbers.horizontal_line(z).dashed(),
        );
        sc.play((Create(lines.0), Create(lines.1)));
        sc.play(numbers.anim().shift(DOWN));
    });
    let text = file.to_string();
    for name in ["Area", "Riemann", "Tangent", "Secant"] {
        assert!(text.contains(&format!("\"Polar{name}\"")), "{name}");
    }
    assert!(text.contains("\"ComplexAxisLine\""));
}

#[test]
fn tables_networks_and_charts_come_back() {
    let file = comes_back(|sc| {
        let m = Matrix([[1, 2], [3, 4]]).on(sc);
        sc.name(m, "m");
        sc.remove(m.cell(1, 1));
        sc.play(Create(m));
        sc.play((m.row(0).anim().color(RED), m.cell(1, 0).anim().color(BLUE)));
        sc.play(FadeIn(m.cell(1, 1)));
        sc.play(FadeOut(m.column(1)));
        sc.play(m.anim().shift(UP));

        let net = Network(4, [(0, 1), (1, 2), (2, 3)]).directed().on(sc);
        sc.name(net, "net");
        sc.play(Create(net));
        sc.play(net.anim().layout(Layout::Tree(1)).shift(RIGHT));
        sc.play((
            net.vertex(3).anim().shift(DOWN),
            net.edge_between(0, 1).anim().color(RED),
        ));
        sc.play(net.anim().layout(Layout::at([UP, DOWN, LEFT, RIGHT])));
        sc.play(net.anim().layout(Layout::Spring).scale(0.5));

        let chart = BarChart([1.0, 2.0]).names(["a", "b"]).show_values(0).on(sc);
        sc.play(FadeIn(chart));
        sc.play(chart.anim().values([2.0, 0.5]).shift(LEFT));
        sc.play(chart.bar(0).anim().color(TEAL));
    });
    let text = file.to_string();
    for has in [
        r#"{"of": "m", "cell": [1, 0]}"#,
        r#"{"of": "net", "vertex": 3}"#,
        r#"{"of": "net", "edge": [0, 1]}"#,
        r#""layout": {"Tree": 1}"#,
        r#""values": [2.0, 0.5]"#,
    ] {
        assert!(text.contains(has), "{has} is not in\n{text}");
    }
}

#[test]
fn the_logo_comes_back() {
    let file = comes_back(|sc| {
        let logo = FernimLogo().scale(0.3).to_edge(DR, 0.5).on(sc);
        sc.play(Create(logo));
        let banner = FernimBanner().light_background().on(sc);
        sc.play(Create(banner));
        sc.play(banner.anim().expand().duration(1.5));
        sc.play(banner.anim().scale(0.5).shift(UP));
        sc.play(Uncreate(banner));
    });
    let text = file.to_string();
    for has in [
        r#""FernimLogo""#,
        r#""light_background": true"#,
        r#""expand""#,
    ] {
        assert!(text.contains(has), "{has} is not in\n{text}");
    }
}

#[test]
fn the_scene_itself_comes_back() {
    let saved = |sc: &mut Scene| {
        sc.next_slide().name("first").notes("Slowly").looped();
        let camera = sc.camera();
        let axes = Axes().numbers().on(sc);
        let curve = axes
            .plot_expr("sin(x)")
            .color(YELLOW)
            .domain(-2.0..=3.0)
            .on(sc);
        let dot = Dot(ORIGIN).pin(axes.at(1.0, 0.5)).on(sc);
        sc.name(dot, "point");
        sc.play((FadeIn(axes), Create(curve), FadeIn(dot)));
        sc.play(camera.anim().zoom(2.0).move_to(axes.at(1.0, 1.0)));
        sc.next_slide();
        sc.play(camera.anim().frame(curve, 0.5).roll(0.1));
        sc.play(camera.anim().orbit(0.3, 0.2).fov(0.5).shift(UP));
        sc.play(camera.anim().orbit_by(0.1, 0.1));
        sc.play(axes.anim().shift(RIGHT).x_range(-4.0..=4.0, 1.0));
        sc.detach(dot);
        sc.play(axes.anim().shift(LEFT));
        sc.set(dot, |v| {
            v.fill.opacity = 0.5;
            v.shift(UP);
        });
        sc.wait(0.3);
        let word = sc.add(Text("a word"));
        sc.attach(word, axes);
        sc.play(axes.anim().scale(0.5));
        sc.pin(word, axes.at(0.0, 1.0));
        sc.play(axes.anim().shift(UP));
        sc.remove(curve);
        sc.play(camera.anim().reset());
        sc.show(curve);
        sc.wait(0.2);
    };
    let file = comes_back(saved);
    let again = opened(&file).finish();
    let [first, second] = again.slides() else {
        panic!("{:?}", again.slides());
    };
    assert_eq!(first.name.as_deref(), Some("first"));
    assert_eq!((&*first.notes, first.end), ("Slowly", SlideEnd::Loop));
    assert_eq!((&second.name, second.frames.start), (&None, 24));
    let ids: Vec<&str> = file.objects.iter().map(|o| &*o.id).collect();
    assert_eq!(ids, ["axes", "curve", "point", "text"]);
}

#[cfg(feature = "fourier")]
#[test]
fn what_goes_on_by_itself_comes_back() {
    comes_back(|sc| {
        let arms = sc.add(Epicycles::new(&Square(3.0).build(), 12).vectors(4));
        sc.add(arms.curve().stroke(YELLOW, 3.0).fading(0.2));
        sc.play(arms.anim().turn(0.3).vectors(12));
        sc.play(arms.spin(0.4));
        sc.wait(0.5);
        sc.play(arms.anim().shift(RIGHT));
        sc.play(arms.spin_until(2.0));
        let x = sc.add(ValueTracker(0.0));
        sc.play(x.anim().value(2.0));
        sc.play(x.run(1.5).duration(0.4));
        sc.play(x.run(0.5).until(4.0));
        sc.play(x.run(0.0));
    });
}

#[test]
fn a_vector_field_is_saved_as_it_is_drawn() {
    let field = |x: f32, y: f32| (y, -x);
    let saved = SceneFile::of(config(), |sc| {
        let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0));
        let arrows = sc.add(axes.vector_field(field).count([5, 5]));
        let lines = sc.add(axes.stream_lines(field).spacing(1.0));
        sc.play(lines.flow(1.0));
        let square = sc.add(Square(1.0).shift(RIGHT));
        sc.play(axes.phase_flow(square, field));
        // only the lines are not the same, as they do not flow in the file
        sc.play(FadeOut((arrows, lines)));
        sc.wait(0.5);
    });
    let left: Vec<String> = saved.left_out.iter().map(LeftOut::to_string).collect();
    assert_eq!(left.len(), 4, "{left:#?}");
    let again = opened(&saved.file);
    assert_eq!(again.time(), saved.scene.time());
    let last = |sc: Scene| frames(sc).pop().unwrap().items;
    assert_eq!(last(again), last(saved.scene));
}

#[test]
fn a_camera_that_turns_and_what_is_restored_come_back() {
    let file = comes_back(|sc| {
        let cam = sc.camera();
        let square = sc.add(Square(1.0).fill(BLUE, 0.5));
        let dots = [LEFT, RIGHT].map(|p| sc.add(Dot(p)));
        let formula = sc.add(Tex("a + b").shift(UP * 2.0));
        let axes = sc.add(Axes().x_range(-2.0..=2.0, 1.0).size(4.0, 3.0));
        let x = sc.add(ValueTracker(1.0));
        sc.save(square);
        dots.iter().for_each(|&dot| sc.save(dot));
        sc.save(formula);
        sc.save(axes);
        sc.save(x);
        sc.save(cam);
        sc.play((cam.spin(0.2), cam.anim().orbit_by(0.0, 1.0)));
        sc.play((
            Transform(square, Circle(2.0)),
            formula.anim().shift(DOWN).color(RED),
            axes.anim().x_range(-4.0..=4.0, 1.0),
            x.anim().value(3.0),
        ));
        sc.play((Restore(square).duration(0.5), Restore(dots), Restore(x)));
        sc.play((Restore(formula).rate(linear), Restore(axes)));
        sc.play(cam.anim().orbit_by(0.5, 0.0));
        sc.play(cam.spin(0.5).until(1.0));
        sc.play(Restore(cam).duration(1.5));
        let part = sc.resolve(square.part(&[]));
        sc.save(part);
    });
    let steps = steps(&file);
    for step in [
        r#"{"save": "square"}"#,
        r#"{"save": "camera"}"#,
        r#"{"play": {"Restore": {"item": "camera", "duration": 1.5}}}"#,
    ] {
        assert!(steps.iter().any(|s| s == step), "{step}\n{steps:#?}");
    }
}

#[cfg(feature = "fourier")]
#[test]
fn what_the_camera_follows_comes_back() {
    let file = comes_back(|sc| {
        let axes = sc.add(Axes().size(6.0, 4.0));
        let dots = sc.add(vgroup![Dot(LEFT), Dot(RIGHT)]);
        let brace = sc.add(Brace(&Square(1.0), DOWN));
        let arms = sc.add(Epicycles(&Square(2.0).build(), 20));
        let cam = sc.camera();
        sc.play(cam.anim().zoom(2.0).follow(dots));
        sc.play((dots.anim().shift(UP), cam.anim().shift(RIGHT)));
        // it still follows them
        sc.set(cam, |cam| cam.height = 5.0);
        sc.play(dots.anim().shift(DOWN));
        let first = sc.resolve(dots.part(&[0]));
        sc.play(cam.anim().follow(first));
        sc.play(cam.anim().follow(axes.at(2.0, 1.0)).zoom(0.5));
        sc.play((axes.anim().shift(LEFT), cam.anim().follow(arms.tip())));
        sc.play((arms.anim().turn(0.5), cam.anim().follow(arms.tip_of(3))));
        sc.play(cam.anim().follow(brace.tip()));
        sc.play(cam.anim().follow(UP));
        // and not from here on
        sc.set(cam, |cam| cam.focus = RIGHT);
        sc.play((dots.anim().shift(UP), cam.anim().reset()));
    });
    let text = file.to_string();
    for follow in [
        r#""follow": "group""#,
        r#""follow": {"of": "group", "part": [0]}"#,
        r#""follow": {"on": "axes", "at": [2.0, 1.0]}"#,
        r#""follow": {"tip": "epicycles"}"#,
        r#""follow": {"tip": ["epicycles", 3]}"#,
        r#""follow": {"tip": "brace_item"}"#,
        r#""follow": [0.0, 1.0]"#,
    ] {
        assert!(text.contains(follow), "{follow}\n{text}");
    }
}

#[cfg(feature = "fourier")]
#[test]
fn traces_and_insets_come_back() {
    let file = comes_back(|sc| {
        let dots = sc.add(vgroup![Dot(LEFT), Dot(RIGHT)]);
        let word = sc.add(Text("abc").move_to(DOWN));
        let trail = sc.add(dots.trace().stroke(YELLOW, 4.0));
        sc.set(trail, |v| v.z_index = -1);
        let short = sc.add_hidden(dots.part(&[1]).trace().last(0.5));
        let letters = sc.add(word.trace());
        sc.play((
            dots.anim().rotate_about(PI, UP),
            word.anim().shift(RIGHT),
            FadeIn(short),
        ));
        sc.play((dots.anim().shift(UP), trail.anim().color(RED)));

        let drawing = FourierDrawing(Square(2.0), 9).on(sc);
        let lens = Inset(4.0, 3.0).look_at(dots, 0.8).framed();
        let lens = sc.add_hidden(lens.border(BLUE, 3.0).to_edge(UR, 0.5));
        sc.play((lens.open(), Uncreate(letters)));
        sc.play((dots.anim().shift(LEFT), lens.anim().height(2.0).shift(DOWN)));
        let other = Inset(2.0, 2.0).look_at(drawing.tip(), 0.5).background(GRAY);
        let other = sc.add_hidden(other.move_to((-4.0, 2.0)));
        sc.set(other, |lens| lens.root_mut().z_index = 1);
        let guide = sc.add(other.frame());
        sc.add(other.lines().stroke(RED, 2.0));
        sc.play((other.open().duration(0.5), drawing.spin(0.5)));
        sc.play((FadeOut(guide), lens.close().rate(linear)));
        sc.play((other.close(), lens.open()));
    });
    let text = file.to_string();
    for what in [
        r#"{"Trace": {"item": "group", "stroke": {"paint": "YELLOW", "width": 4.0}}}"#,
        r#"{"Trace": {"item": {"of": "group", "part": [1]}, "stroke": {"paint": "WHITE", "width": 4.0}, "last": 0.5}}"#,
        r#""look_at": ["group", 0.8]"#,
        r#""look_at": [{"tip": "fourier_drawing"}, 0.5]"#,
        r#"{"InsetMotion": {"item": "inset", "opens": true}}"#,
    ] {
        assert!(text.contains(what), "{what}\n{text}");
    }
}

#[cfg(feature = "fourier")]
#[test]
fn a_drawing_comes_back() {
    comes_back(|sc| {
        sc.set_theme(Theme().accent(PINK).color(YELLOW));
        let g = FourierDrawing(Text("G"), 30).vectors(3).outline(0.2).on(sc);
        sc.play((FadeIn(g), g.spin(0.4)));
        sc.play((g.restart().duration(0.5), g.anim().vectors(30)));
        sc.play(g.spin_until(1.0));
        sc.play(g.anim().shift(RIGHT).scale(0.5));
        sc.play(g.finish().fill(0.3).rate(linear));
        let square = FourierDrawing(Square(2.0), 9).largest_first().glow(false);
        let square = sc.add(square.height(2.0).move_to(LEFT * 4.0).fading(1.0));
        sc.play(square.spin(1.0).until(1.0));
        sc.play((g.restart(), square.finish()));
    });
}

#[test]
fn effects_solids_and_recipes_come_back() {
    comes_back(|sc| {
        let ball = sc.add(Sphere(1.0));
        let title = sc.add(Title("A title that is saved"));
        sc.add(Subtitle("and what is under it", title));
        let glow = sc.add(FrameEffect(ball, Shader::glow().param("radius", 0.5)));
        sc.play(glow.anim().param("strength", 0.2));
        let hole = Circle(1.0).fill(WHITE, 1.0).on(sc);
        sc.add(Mask(title, hole).feather(0.3).invert());
        sc.play(hole.anim().shift(UP * 3.0));
        sc.play(title.retitle("Another one"));
        let steps = Steps(["one", "two $x^2$", "three"]).side(DL).on(sc);
        sc.play(steps.step(1));
        sc.play(steps.step(3).duration(0.3));
        let (a, b) = (Tex("a + b").on(sc), Tex("b + a").shift(DOWN).on(sc));
        sc.play(FadeIn(a));
        sc.play(
            TransformMatchingStrings::new(a, b)
                .map([("+", "+")])
                .path_arc(1.0),
        );
        sc.play(AddTextLetterByLetter::new(Text("letters").shift(UP)).time_per_char(0.1));
        let word = Text("more").on(sc);
        sc.play(AddTextLetterByLetter(word).cursor());
        sc.play(RemoveTextLetterByLetter(word).blinks(1));
        sc.play(RemoveTextLetterByLetter(Tex("x + 1")).time_per_char(0.1));
    });
}

#[test]
fn blocks_of_code_come_back() {
    comes_back(|sc| {
        let source = "fn f() {\n    let x = 1;\n    x\n}";
        let theme = CodeTheme {
            keyword: RED,
            ..CodeTheme::light()
        };
        let code = Code(source).line_numbers().room(20, 6).theme(theme);
        let code = sc.add_hidden(code.shift(LEFT));
        sc.play(code.type_in());
        sc.play(code.focus(2..=3).rate(linear));
        sc.play(code.find("x").anim().color(GREEN));
        sc.play(Indicate(code.line(3)));
        let edit = code.edit().replace(2, "    let x = 2;").remove(3);
        sc.play(edit.insert_after(2, "    x + x").duration(0.5));
        sc.play(code.anim().scale(0.5));
        sc.play(code.edit().to("let y = 3;"));
        sc.play((code.unfocus(), FadeIn(Code("x = 1").language("python"))));
        sc.wait(0.2);
    });
}

#[test]
fn code_of_ones_own_comes_back() {
    let late = || Rate::new(|t: f32| t.powi(4)).with_name("tests/late");
    let scene = |sc: &mut Scene| {
        let gear = sc.add(Gear { teeth: 7 });
        // it adds its item, once
        sc.play(Hop {
            item: Circle(0.5).into_target(),
            height: 1.0,
            rate: late(),
        });
        sc.play((
            Hop {
                item: gear.into_target(),
                height: 2.0,
                rate: smooth.into(),
            },
            FadeIn(Dot(LEFT)).rate(late()).duration(0.2),
        ));
    };
    let saved = SceneFile::of(config(), scene);
    assert!(saved.left_out.is_empty(), "{:#?}", saved.left_out);
    let mut with = all();
    with.rate(late());
    let again = saved.file.record(&with).unwrap();
    let whole = frames(saved.scene);
    assert!(whole == frames(again.scene));

    // without the code of the object and the animation it opens, and lasts as long
    let mut without = registry();
    without.rate(late());
    let other = saved.file.record(&without).unwrap();
    assert_eq!(other.missing(), ["tests/gear", "tests/hop"]);
    assert_eq!(frames(other.scene).len(), whole.len());

    // a rate is part of an animation, so the file says which one it needs
    let e = saved.file.record(&all()).unwrap_err();
    assert_eq!(e.step(), Some(2));
    assert!(e.to_string().contains("tests/late"), "{e}");
}

#[test]
fn what_is_code_is_told_with_its_line() {
    let first = line!();
    let saved = SceneFile::of(config(), |sc| {
        let axes = Axes().on(sc);
        let curve = axes.plot(|x| x.sin()).on(sc);
        sc.play(FadeIn(curve));
        let c = sc.add(Circle(1.0));
        sc.play((
            c.anim().apply_fn(|p| p * 2.0),
            FadeOut(curve).rate(|t: f32| t * t),
        ));
        sc.always(c, |v, cx| {
            v.shift(UP * cx.t());
        });
        sc.wait(0.5);
        sc.clear_updaters(c);
        sc.wait(0.5);
    });
    let told: Vec<String> = saved.left_out.iter().map(LeftOut::to_string).collect();
    let at = |by: u32| format!("fernim/tests/scene_files.rs:{}: ", first + by);
    assert_eq!(told.len(), 4, "{told:#?}");
    assert!(told[0].starts_with(&at(3)), "{told:#?}");
    assert!(
        told[1].starts_with(&at(6)) && told[1].contains("closure"),
        "{told:#?}"
    );
    assert!(told[2].contains("with_name"), "{told:#?}");
    assert!(
        told[3].starts_with(&at(10)) && told[3].contains("always"),
        "{told:#?}"
    );

    // the frames where nothing that is code goes on are the same
    let (a, b) = (frames(saved.scene), frames(opened(&saved.file)));
    assert_eq!(a.len(), b.len());
    let other: Vec<usize> = (0..a.len()).filter(|&k| a[k] != b[k]).collect();
    let code: Vec<usize> = (12..30).collect();
    assert_eq!(other, code);
    assert!(a[31..] == b[31..]);
}

#[test]
fn a_wrong_file_says_where() {
    let file = SceneFile::of(config(), |sc| {
        let c = sc.add(Circle(1.0));
        sc.wait(0.5);
        sc.play(c.anim().shift(UP));
    });
    let error = |edit: &dyn Fn(&mut SceneFile)| {
        let mut f = file.file.clone();
        edit(&mut f);
        f.record(&registry()).unwrap_err().to_string()
    };
    let e = error(&|f| f.objects[0].is.make["Circle"]["radius"] = json!("big"));
    assert!(e.starts_with("object `circle`: "), "{e}");
    let e = error(&|f| f.steps.insert(1, Step::Show(json!("nobody"))));
    assert_eq!(e, "step 2: there is no object `nobody` in the scene");
    let e = error(&|f| f.steps[1] = Step::Wait(-1.0));
    assert!(e.starts_with("step 2: "), "{e}");
    let e = error(&|f| f.steps[2] = Step::Play(json!({"Create": {"item": "circle", "speed": 2}})));
    assert_eq!(e, "step 3: Create: it has no field `speed`");
    let e = error(&|f| f.steps[2] = Step::Play(json!({"Craete": {"item": "circle"}})));
    assert_eq!(e, "step 3: there is no animation `Craete`");
    let e = error(&|f| {
        let twist = json!([{"twist": 2}]);
        f.steps[2] = Step::Play(json!({"anim": {"item": "circle", "do": twist}}));
    });
    assert!(e.contains("no step `twist`"), "{e}");
    let e = error(&|f| {
        f.steps[2] = Step::Play(json!({"Flash": {"item": "circle", "lines": 0}}));
    });
    assert!(
        e.starts_with("step 3: ") && e.contains("at least one"),
        "{e}"
    );
    // an arc of a full turn has no ends
    let e = error(&|f| {
        f.steps[2] =
            Step::Play(json!({"Swap": {"item": "circle", "with": "circle", "path_arc": 7}}));
    });
    assert!(e.starts_with("step 3: ") && e.contains("turn"), "{e}");
    let mut file = SceneFile::of(config(), |sc| _ = sc.add(Arrow(LEFT, RIGHT))).file;
    file.objects[0].is.make["Arrow"]["angle"] = json!(7);
    let e = file.record(&registry()).unwrap_err().to_string();
    assert!(e.contains("less than a turn"), "{e}");
}

#[test]
fn what_the_code_of_the_scene_sets_comes_back() {
    let file = comes_back(|sc| {
        let camera = sc.camera();
        sc.set(camera, |c| c.height = 5.0);
        let x = sc.add(ValueTracker(1.0));
        sc.set(x, |x| x.value = 3.0);
        let row = sc.add(vgroup![Dot(LEFT), Square(1.0), Dot(RIGHT)]);
        sc.set(row.part(&[1]), |v| {
            v.scale_about(2.0, ORIGIN);
        });
        let axes = sc.add(Axes());
        sc.play(axes.anim().shift(UP));
        // it is no longer as its parameters say, and it still has coordinates
        sc.set(axes, |a| {
            a.root_mut().shift(DOWN * 0.5);
        });
        sc.add(axes.plot_expr("x"));
        sc.play(axes.anim().scale(0.5));
        let word = sc.add(Text("changed"));
        sc.set(word, |t| t.root_mut().children[0].fill.opacity = 0.3);
        sc.play(word.select("ch").anim().color(RED));
        // the names of the user go first, and two are never the same
        let (a, b) = (sc.add(Dot(UP)), sc.add(Dot(DOWN)));
        sc.name(b, "dot");
        sc.name(a, "camera");
        sc.play((FadeOut(a), FadeOut(b)));
    });
    let ids: Vec<&str> = file.objects.iter().map(|o| &*o.id).collect();
    assert_eq!(
        ids,
        [
            "value_tracker",
            "group",
            "axes",
            "curve",
            "text",
            "camera2",
            "dot"
        ]
    );
}

#[test]
fn what_a_missing_object_did_is_left_out() {
    let saved = SceneFile::of(config(), |sc| {
        let gear = sc.add(Gear { teeth: 7 });
        let (dot, arms) = (sc.add(Dot(UP)), sc.add(ValueTracker(0.0)));
        sc.play(gear.anim().shift(UP));
        sc.play(gear.part(&[]).anim().scale(2.0));
        sc.play(dot.anim().next_to(gear, RIGHT, 0.1));
        sc.play(Transform(dot, gear));
        sc.play(ReplacementTransform(gear, Square(1.0)));
        sc.play(arms.run(1.0));
    });
    assert!(saved.left_out.is_empty(), "{:#?}", saved.left_out);
    let mut file = saved.file;
    let count = frames(saved.scene).len();
    // as if its code were not here, and as if it had more in it than a box
    let text = file.to_string().replace("\"part\": []", "\"part\": [3, 1]");
    file = SceneFile::parse(&text).unwrap();
    file.steps.insert(
        2,
        Step::Play(json!({"anim": {"item": "gear", "do": [{"teeth": 9}, {"scale": 0.5}]}})),
    );
    file.steps.insert(
        2,
        Step::Attach {
            item: json!("dot"),
            to: "gear".into(),
        },
    );
    let opened = file
        .record(&registry())
        .unwrap_or_else(|e| panic!("{e}\n{file}"));
    assert_eq!(opened.missing(), ["tests/gear"]);
    assert_eq!(frames(opened.scene).len(), count + 12);
    // the file still has it
    assert!(file.to_string().contains("tests/gear"));
}

#[test]
fn pieces_of_a_missing_object_change_at_the_same_time() {
    let saved = SceneFile::of(config(), |sc| {
        let two = sc.add(Group([Circle(0.5), Circle(1.0)]));
        sc.play((Indicate(two.part(&[0])), Indicate(two.part(&[1]))));
        sc.play((two.part(&[1]).anim().shift(UP), FadeOut(two.part(&[0]))));
        sc.play(FadeOut(two));
    });
    assert!(saved.left_out.is_empty(), "{:#?}", saved.left_out);
    let count = frames(saved.scene).len();
    let mut file = saved.file;
    file.objects[0].is.make = json!({"tests/two": {}});
    let opened = file
        .record(&registry())
        .unwrap_or_else(|e| panic!("{e}\n{file}"));
    assert_eq!(opened.missing(), ["tests/two"]);
    assert_eq!(frames(opened.scene).len(), count);
}

/// It adds something by itself, and gives it to whoever asks.
struct Adds(std::sync::Arc<std::sync::Mutex<Option<Handle<VItem>>>>);

impl Animation for Adds {
    fn duration(&self) -> f32 {
        0.5
    }
    fn prepare(&mut self, sc: &mut Scene) {
        *self.0.lock().unwrap() = Some(sc.add(Dot(UP)));
    }
    fn record(self: Box<Self>, _: &mut Recorder) {}
}

#[test]
fn an_item_that_is_not_in_the_file_is_told() {
    let first = line!();
    let saved = SceneFile::of(config(), |sc| {
        let there = std::sync::Arc::default();
        let c = sc.add(Circle(1.0));
        sc.play(Adds(std::sync::Arc::clone(&there)));
        let dot = there.lock().unwrap().unwrap();
        sc.play((dot.anim().shift(UP), c.anim().shift(UP)).duration(2.0));
        sc.remove(dot);
        sc.play(FadeOut(c));
    });
    let told: Vec<String> = saved.left_out.iter().map(LeftOut::to_string).collect();
    assert_eq!(told.len(), 3, "{told:#?}");
    assert!(told[0].contains("`Adds` does not say how"), "{told:#?}");
    assert!(
        told[1].contains(&format!("scene_files.rs:{}:", first + 6)),
        "{told:#?}"
    );
    // the file opens, and lasts as long
    assert_eq!(opened(&saved.file).time(), saved.scene.time());
}

#[cfg(feature = "fourier")]
#[test]
fn a_drawing_in_space_comes_back() {
    comes_back(|sc| {
        let camera = sc.camera();
        let axes = Axes3D().numbers().on(sc);
        let drawing = FourierDrawing(Square(2.0), 9).vectors(3).on(sc);
        sc.play((Create(axes), FadeIn(drawing)));
        sc.play((camera.anim().orbit(0.5, 1.0), drawing.spin(0.4)));
        sc.play((
            axes.anim().z_range(0.0..=9.0, 3.0),
            drawing.anim().vectors(9),
        ));
        sc.play((drawing.restart(), camera.anim().reset()));
        sc.play((drawing.finish().fill(0.3), axes.anim().shift(IN)));
    });
}

// ---- Formulas ----

/// `x` and `r` go from 1 to 2 while something else is played.
fn trackers(sc: &mut Scene) -> [Handle<ValueTracker>; 2] {
    ["x", "r"].map(|name| {
        let tracker = sc.add_hidden(ValueTracker(1.0));
        sc.name(tracker, name);
        tracker
    })
}

#[test]
fn parameters_that_follow_a_formula_come_back() {
    let file = comes_back(|sc| {
        let [x, r] = trackers(sc);
        let axes = Axes().on(sc);
        sc.name(axes, "axes");
        let circle = Circle(1.0)
            .fill(BLUE, 0.4)
            .shift(LEFT)
            .live("radius", "2 r");
        let circle = circle.on(sc);
        sc.name(circle, "ball");
        let line = DashedLine(ORIGIN, UP)
            .live("start", "axes(x, 0)")
            .live("end", "axes(x, x^2)")
            .live("stroke.width", "4 + 2 sin(3t)");
        let gear = Gear { teeth: 5 }.live("teeth", "floor(4 r)");
        let number = DecimalNumber(0.0)
            .live("value", "ball.width")
            .live("next_to", "ball.top, UP, 0.2");
        let number = number.on(sc);
        sc.play((FadeIn(axes), Create(circle), FadeIn(number)));
        sc.add(line);
        let gear = sc.add(gear);
        sc.play((x.anim().value(2.0), r.anim().value(2.0)));
        sc.play((gear.anim().shift(RIGHT), r.anim().value(1.0)));
        sc.wait(0.5);
        sc.clear_updaters(circle);
        sc.play(r.anim().value(1.5));
        sc.play(circle.anim().shift(UP).color(RED));
    });
    let ball = file.objects.iter().find(|o| o.id == "ball").unwrap();
    assert_eq!(ball.is.live["radius"], "2 r");
    assert!(steps(&file).contains(&r#"{"clear_updaters": "ball"}"#.to_owned()));
}

#[test]
fn steps_that_follow_a_formula_come_back() {
    let file = comes_back(|sc| {
        let [x, _] = trackers(sc);
        let axes = Axes().on(sc);
        sc.name(axes, "axes");
        let dot = Dot(ORIGIN).pin(axes.at(1.0, 1.0)).on(sc);
        sc.name(dot, "dot");
        sc.play((FadeIn(axes), FadeIn(dot)));
        sc.live(dot, "move_to", "axes(x, x^2 / 2)");
        let words = Tex("a + b").on(sc);
        sc.show(words);
        sc.live(words, "next_to", "dot, UR, 0.1");
        sc.live(words.part(&[0]), "rotate", "t");
        let square = Square(1.0).move_to((-3.0, 0.0)).on(sc);
        sc.live(square, "rotate", "1.5 t");
        sc.live(square, "opacity", "(1 + cos(t)) / 2");
        sc.play((Create(square), x.anim().value(2.0)));
        let camera = sc.camera();
        sc.live(camera, "zoom", "1 + 0.2 t");
        sc.live(camera, "move_to", "dot / 2");
        let twice = sc.add_hidden(ValueTracker(0.0));
        sc.name(twice, "twice");
        sc.live(twice, "value", "2 x(1) + camera.height");
        sc.add(DecimalNumber(0.0).live("value", "twice"));
        sc.play((axes.anim().scale(0.5), x.anim().value(0.0)));
        sc.clear_updaters(camera);
        sc.play(camera.anim().reset());
    });
    let live = r#"{"live": {"item": "dot", "do": {"move_to": "axes(x, x^2 / 2)"}}}"#;
    assert!(steps(&file).contains(&live.to_owned()), "{file}");
}

#[test]
fn a_complex_number_comes_back_with_its_turns() {
    let file = comes_back(|sc| {
        let plane = ComplexPlane().on(sc);
        sc.name(plane, "plane");
        let z = sc.add_hidden(ComplexTracker(1.0, 0.0));
        sc.name(z, "z");
        let dot = Dot(ORIGIN).live("move_to", "plane(z.re, z.im)").on(sc);
        sc.play((FadeIn(plane), FadeIn(dot)));
        sc.play(z.anim().value((1.0, 2.0)).increment(Complex::I));
        sc.play(z.anim().turn_to((-2.0, 0.5)));
        sc.play(z.anim().rotate(-TAU).increment(1.0));
    });
    let has = |step: &str| assert!(steps(&file).iter().any(|s| s.contains(step)), "{file}");
    has(r#""do": [{"value": [1.0, 2.0]}, {"increment": [0.0, 1.0]}]"#);
    has(r#"{"turn_to": [-2.0, 0.5]}"#);
    has(r#"{"rotate": -6.2831855}, {"increment": [1.0, 0.0]}"#);
}

/// It is saved with its parameters and where it is, and not point by point.
#[test]
fn a_text_with_an_option_after_its_place_comes_back() {
    let file = comes_back(|sc| {
        let title = Text("title").to_edge(UL, 0.5).font_size(80.0).color(RED);
        let title = title.shift(DOWN).on(sc);
        let sum = Tex("a + b")
            .rotate(0.5)
            .fixed()
            .z_index(3)
            .font_size(60.0)
            .on(sc);
        let number = DecimalNumber(2.0).shift(DOWN).decimals(4).on(sc);
        sc.play((Write(title), FadeIn(sum), FadeIn(number)));
        sc.play(number.anim().value(3.0));
        let size = sc.add_hidden(ValueTracker(48.0));
        sc.name(size, "size");
        let live = Text("live").shift(UP).color(BLUE).live("font_size", "size");
        let live = live.on(sc);
        sc.show(live);
        sc.play(size.anim().value(96.0));
        let (big, title) = (sc.get(live).cap_height(), sc.get(title).cap_height());
        assert!(big > 0.8 * title, "{big} and {title}");
    });
    assert!(!file.to_string().contains("drawn"), "{file}");
}

/// The same for axes and planes.
#[test]
fn axes_with_an_option_after_their_place_come_back() {
    let file = comes_back(|sc| {
        let axes = Axes().rotate(0.3).color(RED).shift(UP);
        let axes = axes.size(4.0, 2.0).numbers().on(sc);
        let space = Axes3D().scale(0.5).fixed().size(4.0, 3.0, 2.0).on(sc);
        let line = NumberLine().to_edge(DL, 0.5).length(3.0).on(sc);
        let plane = PolarPlane().z_index(2).shift(LEFT).radius(2.0).on(sc);
        sc.play((Create(axes), Create(space), Create(line), Create(plane)));
        sc.play(axes.anim().x_range(0.0..=3.0, 1.0));
    });
    assert!(!file.to_string().contains("drawn"), "{file}");
}

/// The same scene with closures is seen the same.
#[test]
fn a_formula_is_as_its_closure() {
    let scene = |with_text: bool| {
        let mut sc = Scene::new(config());
        let [x, _] = trackers(&mut sc);
        let axes = sc.add(Axes());
        sc.name(axes, "axes");
        let (line, dot) = (Line(ORIGIN, UP), Dot(ORIGIN));
        if with_text {
            let line = line.live("start", "axes(x, 0)").live("end", "axes(x, x^2)");
            let line = line.on(&mut sc);
            let dot = sc.add(dot);
            sc.live(dot, "move_to", "axes(x, x^2)");
            sc.play(Create(line));
        } else {
            let line = Redraw(move |cx| {
                let (x, axes) = (cx.value(x), cx.get(axes));
                Line(axes.c2p(x, 0.0), axes.c2p(x, x * x))
            });
            let line = line.on(&mut sc);
            let dot = sc.add(dot);
            sc.always(dot, move |dot, cx| {
                let x = cx.value(x);
                dot.move_to(cx.get(axes).c2p(x, x * x));
            });
            sc.play(Create(line));
        }
        sc.play((x.anim().value(1.7), axes.anim().shift(DOWN)));
        frames(sc)
    };
    let (text, closure) = (scene(true), scene(false));
    assert_eq!(text.len(), closure.len());
    for (a, b) in text.iter().zip(&closure) {
        let points = |f: &Frame| -> Vec<Vec3> {
            let items = f.items.iter();
            items.flat_map(|item| item.points.iter().copied()).collect()
        };
        let (a, b) = (points(a), points(b));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(p, q)| p.distance(*q) < 1e-3));
    }
}

/// Areas, rectangles, tangents, secants and lines to the axes, with all that can be told to them.
#[test]
fn what_explains_a_curve_comes_back() {
    let file = comes_back(|sc| {
        let axes = Axes().fixed().on(sc);
        let f = "x^2 / 2";
        let area = axes
            .area_expr(f, 2.0..=-1.0)
            .fill(RED, 0.5)
            .stroke(WHITE, 2.0)
            .samples(50)
            .discontinuities([0.5])
            .smoothing(false);
        let lens = axes.area_between_expr("sqrt(x)", "x^2", 0.0..=1.0);
        let sums = axes
            .riemann_expr(f, 0.0..=2.0, 5)
            .side(RiemannSide::Mid)
            .gradient(BLUE, GREEN)
            .stroke(RED, 2.0);
        let plain = axes.riemann_expr(f, -2.0..=0.0, 3);
        let tangent = axes.tangent_expr(f, 1.0).length(3.0).color(YELLOW);
        let secant = axes
            .secant_expr(f, 2.0, -1.0)
            .stroke(ORANGE, 3.0)
            .backdrop(BLACK, 4.0);
        let down = axes.vertical_line(2.0, 2.0).dashed();
        let left = axes.horizontal_line(2.0, 2.0).stroke(GREEN, 1.0);
        let area = sc.add(area);
        sc.play((FadeIn(axes), FadeIn(lens), Create(secant), Create(tangent)));
        sc.play((FadeIn(sums), FadeIn(plain), Create(down), Create(left)));
        sc.play(
            axes.anim()
                .x_range(-2.0..=4.0, 1.0)
                .y_range(-1.0..=3.0, 1.0),
        );
        sc.play((axes.anim().shift(UP), area.anim().color(BLUE)));
    });
    let text = file.to_string();
    for is in [
        r#""Area": {"on": "axes", "expr": "x^2 / 2", "from": -1.0, "to": 2.0, "samples": 50"#,
        r#""other": "x^2""#,
        r#""side": "mid""#,
        r#""Tangent": {"on": "axes", "expr": "x^2 / 2", "x": 1.0, "length": 3.0"#,
        r#""Secant": {"on": "axes", "expr": "x^2 / 2", "x1": 2.0, "x2": -1.0"#,
        r#""AxisLine": {"on": "axes", "x": 2.0, "y": 2.0, "vertical": true, "dashed": true}"#,
    ] {
        assert!(text.contains(is), "{is}\n{text}");
    }
}

/// All of it follows a tracker, and the axes when they change at the same time.
#[test]
fn what_explains_a_curve_follows_a_formula() {
    let file = comes_back(|sc| {
        let [x, r] = trackers(sc);
        let axes = Axes().on(sc);
        sc.name(axes, "axes");
        let f = "x^2 / 2";
        let curve = axes.plot_expr(f).live("domain", "(1, x)").on(sc);
        let area = axes.area_expr(f, 0.0..=1.0).live("from", "1");
        let area = area.live("to", "x").on(sc);
        sc.name(area, "area");
        let tangent = axes
            .tangent_expr(f, 1.0)
            .color(YELLOW)
            .live("x", "x")
            .live("length", "1 + r")
            .live("opacity", "1 / (1 + t)")
            .on(sc);
        sc.play((FadeIn(axes), FadeIn((curve, area)), Create(tangent)));
        sc.add(axes.secant_expr(f, 0.0, 1.0).live("x2", "x"));
        sc.add(
            axes.riemann_expr(f, 0.0..=1.0, 4)
                .live("count", "ceil(4 r)"),
        );
        sc.add(
            axes.vertical_line(0.0, 0.0)
                .live("x", "x")
                .live("y", "x^2 / 2"),
        );
        let zoom = axes.anim().x_range(-2.0..=4.0, 1.0).shift(DOWN);
        sc.play((zoom, x.anim().value(2.5), r.anim().value(3.0)));
        sc.play((axes.anim().rotate(0.3), x.anim().value(-1.0)));
        sc.play(tangent.anim().shift(UP));
        sc.clear_updaters(tangent);
        sc.play(x.anim().value(0.0));
    });
    let area = file.objects.iter().find(|o| o.id == "area").unwrap();
    assert_eq!(area.is.kind(), Some("Area"));
    assert_eq!(area.is.live["to"], "x");
}

/// The same with closures is seen the same.
#[test]
fn a_tangent_with_a_formula_is_as_its_closure() {
    let scene = |with_text: bool| {
        let mut sc = Scene::new(config());
        let [x, _] = trackers(&mut sc);
        let axes = sc.add(Axes().fixed());
        if with_text {
            let line = axes.tangent_expr("sin(x)", 1.0).live("x", "x");
            sc.add(axes.area_expr("sin(x)", 0.0..=1.0).live("to", "x"));
            sc.play(Create(line));
        } else {
            // the same numbers, which `f32::sin` rounds in another way
            let sin = Expr::parse("sin(x)").unwrap();
            let f = sin.to_fn();
            let line = Redraw(move |cx| {
                let x = cx.value(x);
                cx.get(axes).tangent(f.clone(), x).fixed()
            });
            sc.add(Redraw(move |cx| {
                let x = cx.value(x);
                cx.get(axes).area(sin.to_fn(), 0.0..=x).fixed()
            }));
            sc.play(Create(line));
        }
        sc.play((x.anim().value(2.0), axes.anim().shift(DOWN)));
        sc.play(axes.anim().x_range(-1.0..=4.0, 1.0));
        frames(sc)
    };
    let (text, closure) = (scene(true), scene(false));
    assert_eq!(text.len(), closure.len());
    for (k, (a, b)) in text.iter().zip(&closure).enumerate() {
        assert!(a == b, "frame {k}");
    }
}

#[test]
fn a_wrong_formula_of_a_tangent_says_why() {
    let on_tangent = |what: &'static str, formula: &'static str| {
        panics(move |sc| {
            trackers(sc);
            let axes = sc.add(Axes());
            sc.name(axes, "axes");
            sc.add(axes.tangent_expr("x^2", 1.0).live(what, formula));
        })
    };
    for (what, formula, why) in [
        ("x1", "r", "unknown field `x1`"),
        ("on", "r", "unknown field `on`"),
        ("length", "0", "must be positive"),
        ("x", "axes", "invalid type"),
        ("x", "1 / (r - 1)", "it gives inf, which is not a number"),
    ] {
        let said = on_tangent(what, formula);
        assert!(said.contains(why), "{what} = {formula}: {said}");
    }
    let said = panics(|sc| {
        let axes = sc.add(Axes());
        let _ = axes.tangent(|x| x * x, 1.0).live("x", "t");
    });
    assert!(said.contains("give the function as text"), "{said}");
    let said = panics(|sc| {
        let axes = sc.add(Axes());
        let _ = axes.area_expr("x^", 0.0..=1.0);
    });
    assert!(said.starts_with("fernim: "), "{said}");

    let file = SceneFile::of(config(), |sc| {
        trackers(sc);
        let axes = sc.add(Axes());
        sc.add(axes.tangent_expr("x^2", 1.0).live("x", "r"));
    });
    let text = file.file.to_string();
    let e = |from: &str, to: &str| {
        assert!(text.contains(from), "{text}");
        let file = SceneFile::parse(&text.replace(from, to)).unwrap();
        file.record(&all()).unwrap_err().to_string()
    };
    let said = e(r#"{"x": "r"}"#, r#"{"x": "k"}"#);
    assert!(said.starts_with("object `tangent`: `x`: "), "{said}");
    let said = e(r#""expr": "x^2""#, r#""expr": "x^""#);
    assert!(said.starts_with("object `tangent`: "), "{said}");
    let said = e(r#""on": "axes", "#, "");
    assert!(said.contains("missing field `on`"), "{said}");
}

/// What the scene says when it panics.
fn panics(f: impl FnOnce(&mut Scene)) -> String {
    let run = std::panic::AssertUnwindSafe(|| f(&mut Scene::new(config())));
    let e = std::panic::catch_unwind(run).unwrap_err();
    match e.downcast::<String>() {
        Ok(said) => *said,
        Err(e) => (*e.downcast::<&str>().unwrap()).to_owned(),
    }
}

#[test]
fn a_formula_that_is_wrong_says_why() {
    let on_circle = |what: &'static str, formula: &'static str| {
        panics(move |sc| {
            trackers(sc);
            let dot = sc.add(Dot(ORIGIN));
            sc.name(dot, "dot");
            sc.add(Circle(1.0).live(what, formula));
        })
    };
    for (what, formula, why) in [
        ("radius", "2 r +", "there is nothing after `+`"),
        ("radius", "2 radius", "nothing has the name `radius`"),
        (
            "radius",
            "dott.x",
            "there is no `dott`; did you mean `dot`?",
        ),
        ("radius", "dot.size", "it has no `size`; it has `x`"),
        ("radius", "r.width", "it has no `width`"),
        ("radius", "dot(1, 2)", "it has no coordinates"),
        (
            "radius",
            "1 / (x - 1)",
            "it gives inf, which is not a number",
        ),
        ("radius", "(1, 2)", "invalid type"),
        ("radio", "r", "unknown field `radio`"),
        ("move_to", "r", "`move_to`: "),
        ("rotate", "dot", "`rotate`: "),
    ] {
        let said = on_circle(what, formula);
        assert!(said.contains(why), "{what} = {formula}: {said}");
    }
    let said = panics(|sc| {
        let t = sc.add(ValueTracker(0.0));
        sc.name(t, "t");
        sc.add(Circle(1.0).live("radius", "2t"));
    });
    assert!(
        said.contains("`t` is always the same in a formula"),
        "{said}"
    );
    let said = panics(|sc| {
        let dot = sc.add(Dot(ORIGIN));
        sc.name(dot, "dot");
        sc.live(dot, "move_to", "dot + t UP");
    });
    assert!(said.contains("it would follow itself"), "{said}");
    let said = panics(|sc| {
        let dot = sc.add(Dot(ORIGIN));
        sc.live(dot, "radius", "t");
    });
    assert!(said.contains("`radius`: it has no step `radius`"), "{said}");
}

#[test]
fn a_wrong_formula_in_a_file_says_where() {
    let file = SceneFile::of(config(), |sc| {
        trackers(sc);
        let ball = sc.add(Circle(1.0).live("radius", "2 r"));
        sc.name(ball, "ball");
        sc.live(ball, "move_to", "(x, 0)");
    });
    let text = file.file.to_string();
    let e = |from: &str, to: &str| {
        assert!(text.contains(from), "{text}");
        let file = SceneFile::parse(&text.replace(from, to)).unwrap();
        file.record(&all()).unwrap_err().to_string()
    };
    let said = e("\"2 r\"", "\"2 k\"");
    assert!(said.starts_with("object `ball`: `radius`: "), "{said}");
    let said = e("\"2 r\"", "3");
    assert!(said.contains("3 is not the text of a formula"), "{said}");
    let said = e("(x, 0)", "(x, 0");
    assert!(
        said.starts_with("step ") && said.contains("is not closed"),
        "{said}"
    );
}

/// Two items with the same name have others in the file, and the formulas know it.
#[test]
fn a_formula_follows_its_item_when_the_name_changes() {
    let file = comes_back(|sc| {
        let first = sc.add_hidden(ValueTracker(1.0));
        sc.name(first, "r");
        sc.add(Circle(1.0).live("radius", "r"));
        let second = sc.add_hidden(ValueTracker(2.0));
        sc.name(second, "r");
        sc.add(Square(1.0).live("side", "r"));
        sc.play((first.anim().value(3.0), second.anim().value(1.0)));
    });
    let live: Vec<_> = file
        .objects
        .iter()
        .flat_map(|o| o.is.live.values())
        .collect();
    assert_eq!(live, ["r", "r2"]);
}

/// A program without the plugin opens the scene too: a box in its place, and it lasts as long.
#[cfg(feature = "fourier")]
#[test]
fn a_drawing_without_the_plugin() {
    let saved = SceneFile::of(config(), |sc| {
        let g = FourierDrawing(Square(2.0), 9).vectors(3).on(sc);
        let arms = sc.add(Epicycles(&Square(2.0).build(), 5));
        sc.play((g.spin(0.4), arms.spin(0.2)));
        sc.play(sc.camera().anim().follow(g.tip_of(2)));
        sc.play((g.restart(), g.anim().vectors(9)));
        sc.play((g.finish(), arms.spin_until(1.0).duration(3.0)));
    });
    assert!(saved.left_out.is_empty(), "{:#?}", saved.left_out);
    let mut without = Registry::default();
    fernim::text::register(&mut without);
    let opened = saved.file.record(&without);
    let opened = opened.unwrap_or_else(|e| panic!("{e}\n{}", saved.file));
    for name in ["FourierDrawing", "Epicycles"] {
        let is_told = opened.missing().iter().any(|m| m == name);
        assert!(is_told, "{name}: {:?}", opened.missing());
    }
    assert_eq!(opened.scene.time(), saved.scene.time());
}

/// Without its code there is a box, and the file keeps the formula.
#[test]
fn a_formula_of_a_missing_object() {
    let saved = SceneFile::of(config(), |sc| {
        trackers(sc);
        let gear = sc.add(Gear { teeth: 4 }.live("teeth", "floor(4 r)"));
        sc.live(gear, "shift", "(x, 0)");
        sc.wait(1.0);
    });
    let opened = saved.file.record(&registry()).unwrap();
    assert_eq!(opened.missing(), ["tests/gear"]);
    let gear: Handle<VItem> = opened.get("gear").unwrap();
    assert!((opened.scene.get(gear).center().x - 1.0).abs() < 1e-4);
}

// ---- Registered by the macros ----

#[cfg(feature = "auto-register")]
mod by_itself {
    use super::*;
    use fernim::core::scene::Recorder;

    #[derive(Clone, Serialize, Deserialize)]
    struct Pair {
        apart: f32,
    }
    impl Object for Pair {
        const NAME: &'static str = "tests/pair";
        type Item = VItem;
        fn draw(&self) -> VItem {
            vgroup![Dot(LEFT * self.apart), Dot(RIGHT * self.apart)]
        }
    }

    #[derive(Serialize, Deserialize)]
    struct Blink {
        item: Handle<VItem>,
    }
    impl Animation for Blink {
        fn duration(&self) -> f32 {
            0.5
        }
        fn record(self: Box<Self>, rec: &mut Recorder) {
            let from = rec.state(self.item).clone();
            rec.animate(
                self.item,
                0.0,
                0.5,
                Rate::new(there_and_back),
                move |a: f32| from.clone().scale(1.0 - 0.5 * a),
            );
        }
        fn written(&self) -> Written {
            written(self)
        }
    }
    impl SavedAnimation for Blink {
        const NAME: &'static str = "tests/blink";
    }

    fernim::object!(Pair);
    fernim::animation!(Blink);

    #[test]
    fn the_registry_has_them() {
        let saved = SceneFile::of(config(), |sc| {
            let pair = sc.add(Pair { apart: 1.0 });
            sc.play(Blink { item: pair });
        });
        assert!(saved.left_out.is_empty());
        let mut registry = registry();
        let opened = saved.file.record(&registry).unwrap();
        assert!(opened.missing().is_empty(), "{:?}", opened.missing());
        assert!(frames(saved.scene) == frames(opened.scene));
        // by hand too it is the same one
        registry.object::<Pair>().animation::<Blink>();
    }
}

#[test]
fn a_file_of_the_first_format_opens() {
    let file = comes_back(|sc| {
        let axes = Axes3D().on(sc);
        let c = sc.add(Circle(1.0));
        sc.play(c.anim().color(RED).fill(BLUE, 0.5).stroke_width(2.0));
        sc.play(c.anim().fit_width(3.0).move_to(axes.at(1.0, 1.0, 1.0)));
        let n = sc.add(DecimalNumber(1.0));
        sc.play(n.anim().value(7.5));
        sc.live(n, "value", "2 t");
    });
    let mut old = file.to_string();
    for (now, before) in [
        ("fernim\": 5", "fernim\": 1"),
        ("\"Axes3D\"", "\"ThreeDAxes\""),
        ("\"fit_width\"", "\"set_width\""),
        ("{\"color\"", "{\"set_color\""),
        ("{\"fill\": [", "{\"set_fill\": ["),
        ("{\"stroke_width\"", "{\"set_stroke_width\""),
        ("{\"value\"", "{\"set_value\""),
    ] {
        assert!(old.contains(now), "{now}\n{old}");
        old = old.replace(now, before);
    }
    assert_eq!(SceneFile::parse(&old).unwrap(), file);
}
