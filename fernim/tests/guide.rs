//! The code of the guide and of the README, block by block, to see that it compiles and that
//! what does not need a file runs. The last test looks for each block here, so a change in
//! them has to be made here too.

#![cfg(all(feature = "auto-register", feature = "images"))]
#![cfg(all(feature = "text", feature = "svg"))]
#![allow(dead_code, unused_variables)]

use fernim::prelude::*;

#[rustfmt::skip] // as it is in the README
mod front {
    use fernim::prelude::*;

    /// A tangent goes along a sine, and its slope draws the cosine.
    #[scene]
    fn slope(sc: &mut Scene) {
        let axes = Axes()
            .x_range(0.0..=TAU, 1.0)
            .y_range(-1.5..=1.5, 1.0)
            .size(11.0, 5.4)
            .to_edge(DOWN, 0.5)
            .on(sc);
        let sine = axes.plot(f32::sin).stroke(BLUE, 7.0);
        let formula = Tex("dif / (dif x) sin(x) = cos(x)")
            .t2c([("sin(x)", BLUE), ("cos(x)", ORANGE)])
            .to_edge(UP, 0.5);

        // These two are drawn again in every frame, where `x` is.
        let x = sc.add(ValueTracker(0.0));
        let tangent = Redraw(move |cx| {
            let line = cx.get(axes).tangent(f32::sin, cx.value(x));
            line.stroke(YELLOW, 6.0)
        });
        let cosine = Redraw(move |cx| {
            let curve = cx.get(axes).plot(f32::cos);
            curve.domain(0.0..=cx.value(x).max(0.01)).stroke(ORANGE, 7.0)
        });

        sc.play((Create(axes), Create(sine), Write(formula)));
        sc.play((Create(tangent), FadeIn(cosine)));
        sc.play(x.anim().value(TAU).duration(5.0));
        sc.wait(1.0);
    }

    fn main() {
        fernim::run();
    }
}

mod registered {
    use fernim::prelude::*;

    #[scene]
    fn intro(sc: &mut Scene) {
        sc.add(Circle(1.0));
        sc.wait(1.0);
    }

    fn main() {
        fernim::run();
    }
}

mod by_hand {
    use fernim::prelude::*;

    fn intro(sc: &mut Scene) {
        sc.add(Circle(1.0));
        sc.wait(1.0);
    }

    fn main() {
        fernim::run_scenes(scenes![intro]);
    }
}

fn code(sc: &mut Scene) {
    let source = "
        fn double(x: i32) -> i32 {
            x * 2
        }
    ";
    let code = Code(source).line_numbers().to_edge(LEFT, 0.5).on(sc);
    sc.play(code.type_in()); // letter by letter, with a cursor
    sc.play(code.focus(2)); // a band goes behind the line, and the rest is dimmed
    sc.play(code.edit().replace(2, "    x + x"));
    sc.play(code.edit().insert_after(2, "    // the same"));
    sc.play(code.unfocus());
}

fn typing(sc: &mut Scene) {
    let command = Text("cargo run").on(sc);
    sc.play(AddTextLetterByLetter(command).blinks(2)); // the cursor stays and blinks twice
    sc.play(RemoveTextLetterByLetter(command).cursor());
}

fn items(sc: &mut Scene) {
    // Used once: the item is enough.
    let name = Text("Shapes").to_edge(UP, 0.5);
    sc.play(Write(name));

    // Used several times: `.on(sc)` at the end.
    let circle = Circle(1.0).fill(BLUE, 0.5).on(sc);
    sc.play(Create(circle));
    sc.play(Transform(circle, Triangle(2.0)));
    sc.play((circle.anim().shift(LEFT * 3.0), FadeIn(Square(1.0))).duration(2.0));
}

fn changes(sc: &mut Scene) {
    let square = Square(1.0).color(BLUE).fill_opacity(0.5).on(sc);
    let dots = [LEFT, RIGHT].map(|p| Dot(p * 4.0).on(sc));
    sc.play(FadeIn((square, dots[0], dots[1]))); // or an array, or a `Vec`
    sc.play(square.anim().shift(UP).rotate(PI / 4.0).opacity(0.3));
    sc.play(square.anim().next_to(dots[0], RIGHT, 0.5).fit_width(2.0));
    sc.play(square.anim().to(|s| {
        let width = s.width(); // what depends on how it is
        s.fit_height(width / 2.0);
    }));
    sc.play(FadeOut(dots).duration(0.5));
}

fn label(sc: &mut Scene, axes: Handle<Axes>) {
    let label = Tex("P")
        .color(YELLOW)
        .next_to(axes.at(2.0, 4.0), UP, 0.2)
        .on(sc);
    sc.pin(label, axes.at(2.0, 4.0));
}

mod formulas {
    use fernim::prelude::*;

    #[scene]
    fn square_of_a_sum(sc: &mut Scene) {
        let colors = [("a", BLUE), ("b", RED)];
        let a = Tex("(a + b)^2").t2c(colors).on(sc);
        let b = Tex("a^2 + 2 a b + b^2").t2c(colors).on(sc);
        sc.play(Write(a));
        sc.play(TransformMatchingStrings(a, b));
        sc.play(Indicate(b.select("2 a b")));
        sc.wait(1.0);
    }
}

fn selection(sc: &mut Scene) {
    let f = sc.add(Tex("e^(i pi) + 1 = 0"));
    let i = f.select("i"); // the lone i, not the one in `pi`
    let exponent = f.select("i pi");
    sc.play(exponent.anim().color(YELLOW));
}

mod recipes {
    use fernim::prelude::*;
    use fernim::recipes::*;

    #[scene]
    fn derivative(sc: &mut Scene) {
        let title = Title("The derivative").on(sc);
        let axes = Axes().size(9.0, 4.4).on(sc); // leaves room for the title
        sc.play((Write(title), Create(axes)));
        sc.play(FadeIn(Caption("The $x$ and the $y$ axes", axes)));

        // all but the title, which is the same variable with other words
        sc.play((Clear().keep(title), title.retitle("How to find it")));
        let steps = Steps(["Take two points", "Bring them closer"]).on(sc);
        sc.play(steps.step(1));
        sc.play(steps.step(2));
    }

    fn paper() -> Theme {
        Theme()
            .font("Libertinus Serif")
            .color(BLACK)
            .muted(GRAY)
            .accent(RED)
            .background(WHITE)
    }

    pub fn on_paper(sc: &mut Scene) {
        sc.set_theme(paper());
        derivative(sc);
    }
}

mod graphs {
    use fernim::prelude::*;

    #[scene]
    fn parabola(sc: &mut Scene) {
        let axes = Axes()
            .x_range(-3.0..=3.0, 1.0) // with a tick at each unit
            .y_range(0.0..=9.0, 3.0)
            .size(8.0, 5.0)
            .numbers()
            .labels("x", "f(x)")
            .on(sc);
        let curve = axes.plot(|x| x * x).stroke(BLUE, 4.0).on(sc);
        let dot = Dot(ORIGIN).pin(axes.at(2.0, 4.0)).on(sc);
        sc.play(Create(axes));
        sc.play((Create(curve), FadeIn(dot)));

        // The curve and the dot follow the axes...
        sc.play(
            axes.anim()
                .x_range(-4.0..=4.0, 1.0)
                .y_range(0.0..=16.0, 4.0),
        );
        // ...and can still change on their own.
        sc.play((
            curve.anim().color(RED),
            dot.anim().move_to(axes.at(3.0, 9.0)),
        ));
    }
}

fn redrawn(sc: &mut Scene, axes: Handle<Axes>) {
    let x = sc.add(ValueTracker(-2.0));
    let line = Redraw(move |cx| {
        let x = cx.value(x);
        cx.get(axes).tangent(f32::sin, x).stroke(YELLOW, 4.0)
    })
    .on(sc);
    sc.play(Create(line));
    sc.play(x.anim().value(2.0));
    sc.play(FadeOut(line));
}

fn slides(sc: &mut Scene) {
    let circle = Circle(1.0).on(sc);
    sc.play(Create(circle));
    sc.next_slide().notes("Where will it stop?");
    sc.play(circle.anim().shift(UP));
}

fn as_text(sc: &mut Scene, axes: Handle<Axes>) {
    let curve = axes.plot_expr("x^2/2 - 2").stroke(YELLOW, 5.0).on(sc);
    sc.play(Create(curve).rate(ease_out_bounce));
    assert_eq!(sc.get(curve).expr().unwrap().as_str(), "x^2/2 - 2");

    let rate = squish(smooth, 0.3, 0.7);
    assert_eq!(rate.name(), Some("squish(smooth, 0.3, 0.7)"));
    assert!(Rate::named("squish(smooth, 0.3, 0.7)").is_ok());
    assert_eq!(Rate::from(there_and_back).name(), Some("there_and_back"));
    sc.play(curve.anim().shift(UP).rate(rate));
}

fn following_a_formula(sc: &mut Scene, axes: Handle<Axes>) {
    let radius = sc.add(ValueTracker(1.0));
    sc.name(radius, "r"); // the name that the formulas know
    sc.name(axes, "axes");

    let circle = Circle(1.0).color(BLUE).live("radius", "2 r").on(sc);
    let height = Line(ORIGIN, UP)
        .live("start", "axes(r, 0)")
        .live("end", "axes(r, r^2)")
        .on(sc);
    let area = DecimalNumber(0.0)
        .live("value", "pi (2 r)^2")
        .live("move_to", "axes(r, r^2) + 0.4 UP");
    sc.play((Create(circle), Create(height), FadeIn(area)));

    let dot = sc.add(Dot(ORIGIN));
    sc.live(dot, "move_to", "axes(r, r^2)"); // one that is in the scene already
    sc.play(radius.anim().value(1.5));
    sc.clear_updaters(dot); // it stays there

    let x = sc.add(ValueTracker(0.0));
    sc.name(x, "a");
    let area = axes.area_expr("x^2", 0.0..=1.0).live("to", "a").on(sc);
    let tangent = axes.tangent_expr("x^2", 0.0).live("x", "a").on(sc);
    let height = axes
        .vertical_line(0.0, 0.0)
        .live("x", "a")
        .live("y", "a^2")
        .on(sc);
    sc.play((x.anim().value(1.5), axes.anim().x_range(-1.0..=4.0, 1.0)));
    let points = |h: Handle<Graph>| sc.get(h).root().points.len();
    assert!([area, tangent, height].map(points).iter().all(|n| *n > 0));
}

fn log_axes(sc: &mut Scene) {
    let axes = Axes()
        .x_log()
        .y_log()
        .x_range(1.0..=100.0, 1.0) // 1, 10, 100
        .y_range(1.0..=1e6, 2.0) // 1, 100, 10,000, 1,000,000
        .faded_lines(1) // a grid with lines at 2, 3... 9 too
        .numbers()
        .on(sc);
    let cube = axes.plot(|x| x.powi(3)).on(sc); // a straight line
    sc.play(axes.anim().x_range(0.01..=100.0, 1.0));
    let start = sc.get(axes).c2p(0.01, 1e-6);
    assert!((sc.get(cube).root().points[0] - start).length() < 1e-3);
}

fn planes(sc: &mut Scene) {
    let plane = NumberPlane().faded_lines(1).numbers().on(sc);
    let v = Vector((2.0, 1.0)).color(YELLOW).attach(plane).on(sc);
    sc.play((Create(plane), Create(v)));

    let brace = Brace([plane.at(0.0, 0.0), plane.at(2.0, 0.0)], DOWN)
        .buff(0.45)
        .on(sc);
    sc.play((GrowFromCenter(brace), FadeIn(brace.label(Tex("2")))));

    let sum = Tex("v = 2 i + 1 j").to_edge(UL, 0.6).on(sc);
    let frame = SurroundingRectangle(sum.select("2 i")).on(sc);
    sc.play((Write(sum), Create(frame)));
    sc.play(Transform(frame, SurroundingRectangle(sum.select("1 j")))); // to the other term
}

fn polar_and_complex(sc: &mut Scene) {
    let plane = PolarPlane().radius(2.0).numbers().on(sc);
    let heart = plane.plot(|angle| 1.0 + angle.cos()).color(YELLOW).on(sc);
    let dot = Dot(plane.at(2.0, PI / 3.0)).on(sc); // r and the angle
    sc.play((Create(plane), Create(heart), FadeIn(dot)));
    sc.play(plane.anim().radius(4.0)); // all of it goes with the plane

    let complex = ComplexPlane().numbers().on(sc); // 1, 2... and i, 2i...
    let z = Complex::new(1.0, 2.0);
    let dot = Dot(complex.at(z)).color(YELLOW).on(sc);
    sc.play((Create(complex), FadeIn(dot)));
    sc.play(dot.anim().move_to(complex.at(z * Complex::I))); // a quarter of a turn

    let heart = |angle: f32| 1.0 + angle.cos();
    sc.play(FadeIn(plane.area(heart, 0.0..=TAU))); // what a ray from the center sweeps
    sc.play(Create(plane.tangent(heart, PI / 2.0).color(RED)));
    sc.play(FadeIn(plane.vector_field(|r, _angle| (0.0, r)))); // it turns as a wheel

    let path = |t: f32| Complex::polar(2.0, t);
    sc.play(Create(complex.tangent(path, 1.0)));
    sc.play(Create(complex.vertical_line(path(1.0)).dashed())); // the imaginary part
    sc.play(FadeIn(complex.vector_field(|z| z * z - 1.0)));

    let z = sc.add(ComplexTracker(1.0, 0.0));
    let square = Redraw(move |cx| {
        let (z, plane) = (cx.value(z), cx.get(complex)); // `z` is a `Complex`
        Dot(plane.c2p(z * z))
    });
    sc.add(square);
    sc.play(z.anim().value(Complex::I)); // in a straight line
    sc.play(z.anim().turn_to((-2.0, 0.5))); // around 0, to the nearer side
    sc.play(z.anim().rotate(-TAU).duration(3.0)); // a whole turn
    sc.play(z.anim().increment(1.0));
}

fn angles(sc: &mut Scene) {
    let [a, b, c] = [DL * 2.0, DR * 2.0, UL * 2.0];
    let angle = Angle(c, b, a).radius(0.8).fill(BLUE, 0.4);
    let name = angle.label(Tex("beta")).on(sc);
    let corner = RightAngle(b, a, c).color(YELLOW).on(sc);
    sc.play((Create(Polygon([a, b, c])), Create(corner)));
    sc.play((FadeIn(angle), FadeIn(name)));
}

fn combined(sc: &mut Scene) {
    let (a, b) = (Circle(1.5).shift(LEFT), Square(2.5).shift(RIGHT));
    let both = Intersection(a.clone(), b.clone()).fill(YELLOW, 0.6).on(sc);
    sc.play(Create((a, b)));
    sc.play(FadeIn(both)); // or Union, Difference, Exclusion
    sc.play(both.anim().shift(DOWN * 2.0));

    sc.play(Create(Star(5, 1.0).fill(YELLOW, 1.0).to_edge(UL, 0.5)));
    sc.play(Create(CurvedArrow(LEFT * 3.0, RIGHT * 3.0, -PI / 2.0)));
    sc.play(Create(DoubleArrow(LEFT * 3.0, RIGHT * 3.0).color(BLUE)));

    let heart = |x: f32, y: f32| (x * x + y * y - 1.0).powi(3) - x * x * y.powi(3);
    sc.play(Create(ImplicitFunction(heart).fill(RED, 0.8)));

    let solid = Icosahedron(1.5).fill(BLUE, 1.0).shift(RIGHT * 4.0).on(sc);
    sc.play(FadeIn(solid));
    sc.play(solid.anim().rotate_axis(PI, UP, RIGHT * 4.0));
}

fn transitions(sc: &mut Scene, axes: Handle<Axes>) {
    let [a, b, c] = [LEFT, ORIGIN, RIGHT].map(|p| Square(1.0).shift(p * 3.0).on(sc));
    let word = Text("listen").to_edge(UP, 0.5).on(sc);
    sc.play((FadeIn((a, b, c)).shift(UP), FadeIn(word).scale(0.5))); // they come from below
    sc.play(Cycle((a, b, c))); // each one to the place of the next one
    sc.play(a.anim().match_style(axes)); // the colors and the width of another item
    let silent = Text("silent").to_edge(UP, 0.5);
    sc.play(TransformMatchingShapes(word, silent)); // the letters travel
    sc.play(FadeTransform(b, Tex("x^2").move_to(b)));
    sc.play((Broadcast(c), Wiggle(c)));
    // at a fifth of the speed around the middle
    let slow = [(0.4, 1.0), (0.45, 0.2), (0.55, 0.2), (0.6, 1.0)];
    sc.play(ChangeSpeed((a.anim().shift(DOWN * 2.0), Indicate(c)), slow));
}

fn tables(sc: &mut Scene) {
    let m = Matrix([[1, 2], [3, 4]]).on(sc); // formulas are cells too: "x^2"
    sc.play(Create(m));
    sc.play((m.row(0).anim().color(YELLOW), Indicate(m.cell(1, 0))));
    sc.play(FadeOut(m));

    let net = Network(5, [(0, 1), (0, 2), (2, 3), (2, 4)]).on(sc);
    sc.play(Create(net));
    sc.play(net.anim().layout(Layout::Tree(0)));
    sc.play(net.vertex(4).anim().shift(RIGHT).color(RED)); // its edge goes with it
    sc.play(FadeOut(net));

    let chart = BarChart([12.0, 19.0, 7.0]).names(["May", "June", "July"]);
    let chart = chart.range(0.0..=25.0, 5.0).show_values(0).on(sc);
    sc.play(Create(chart));
    sc.play(chart.anim().values([20.0, 11.0, 16.0]));
}

fn frame_effects(sc: &mut Scene) {
    let title = Text("Signal").font_size(120.0).on(sc);
    let glitch = FrameEffect(title, Shader::glitch()).on(sc);
    sc.play(FadeIn(title));
    sc.play(FadeIn(glitch)); // the opacity is how much of the effect there is
    sc.play(glitch.anim().param("strength", 0.06));
    sc.play(FadeOut(glitch)); // and the title is as it was
}

fn masks(sc: &mut Scene) {
    let photo = Rectangle(8.0, 4.0).fill(BLUE, 1.0).on(sc);
    let spot = Circle(1.0).on(sc);
    let mask = Mask(photo, spot).feather(0.3).on(sc); // with a soft edge
    sc.play(FadeIn(photo));
    sc.play(FadeIn(mask));
    sc.play(spot.anim().shift(RIGHT * 2.0));
    sc.play(mask.anim().param("invert", 1.0)); // all but the circle
}

fn own_shader(sc: &mut Scene) {
    let red = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let color = image(uv);
    return vec4<f32>(color.r * params.strength, 0.0, 0.0, color.a);
}";
    let circle = Circle(1.0).fill(WHITE, 1.0).on(sc);
    let shader = Shader::new(red).param("strength", 1.0);
    sc.play(FadeIn(FrameEffect(circle, shader)));
}

fn following(sc: &mut Scene, bar: Handle<VItem>) {
    let brace = Redraw(move |cx| Brace(&cx.get(bar), DOWN)).on(sc);
    let name = Tex("x");
    let label = Redraw(move |cx| cx.get(brace).label(name.clone())).on(sc);
    sc.play((GrowFromCenter(brace), FadeIn(label)));
}

fn many(sc: &mut Scene) {
    let dot = Dot(ORIGIN).radius(0.08).build();
    let dots = Group(vec![dot; 100]).arrange_in_grid(10, 0.4).on(sc);
    sc.play(LaggedStartMap(GrowFromCenter, dots, 0.02)); // one after another
    let up = |dot: Target<VItem>| dot.anim().shift(UP * 0.5);
    sc.play(LaggedStartMap(up, dots, 0.02));
    sc.play(dots.column(0).anim().color(RED));
    sc.play(dots.anim().fit_height(6.0));
    sc.play(
        dots.anim()
            .apply_complex_fn(|z| (z * 0.5).exp())
            .duration(3.0),
    );
}

fn at_random(sc: &mut Scene) {
    let mut random = Random(7);
    let sky = (0..80).map(|_| {
        let place = random.point(DL * 3.0, UR * 3.0);
        Dot(place).radius(random.uniform(0.02..=0.08))
    });
    sc.play(LaggedStartMap(FadeIn, Group(sky), 0.1));
}

#[cfg(feature = "audio")]
fn sounds(sc: &mut Scene) {
    use std::f32::consts::TAU;
    let square = Square(2.0).on(sc);
    sc.add_sound(Sound::pop()); // from this moment on, and what is played next goes along with it
    sc.play(GrowFromCenter(square));
    sc.play(Succession((
        square.anim().shift(RIGHT),
        AddSound(Sound::ding().volume(0.5)), // in its turn
        square.anim().shift(LEFT),
    )));

    let note = |t: f32| 0.2 * (TAU * 440.0 * t).sin() * (-3.0 * t).exp();
    let note = sc.add_sound(Sound::from_fn(2.0, note));
    let end = note.end();
    sc.add(Redraw(move |cx| Circle(0.5 + note.level(cx.t())))); // as large as it is loud
    sc.wait_until(end);
}

#[cfg(feature = "audio")]
fn from_files(sc: &mut Scene) -> Result<(), fernim::audio::AudioError> {
    let music = Sound::open("music.mp3")?.volume(0.3);
    sc.add_sound(music.from(12.0).lasting(30.0).fade_in(1.0).fade_out(3.0));

    let voice = Sound::open("voice.wav")?.says("This is a circle.");
    sc.narrate(voice, |sc, voice| {
        let circle = Circle(1.0).on(sc);
        sc.play(Create(circle));
        sc.wait_until(voice.end() - 1.0);
        sc.play(FadeOut(circle));
    });
    Ok(())
}

#[cfg(feature = "video")]
fn videos(sc: &mut Scene) {
    let clip = Video("clip.mp4").height(5.0).to_edge(LEFT, 0.5).on(sc);
    sc.play(FadeIn(clip)); // its first frame
    sc.play(clip.play().duration(3.0)); // three seconds of it
    let note = Text("Here it turns").to_edge(RIGHT, 1.0).on(sc);
    sc.play(Write(note)); // it waits where it was
    sc.play(clip.play()); // and goes on to its end

    sc.play(clip.start().from(0.0)); // it goes on by itself, through what comes next
    sc.play(clip.anim().scale(0.5).to_edge(UR, 0.4));
    sc.play(FadeOut(note));
    sc.play((clip.stop(), FadeOut(clip)));
}

fn motion(sc: &mut Scene, axes: Handle<Axes>) {
    let curve = axes.plot(f32::sin).stroke(BLUE, 4.0).on(sc);
    let dot = sc.add(Dot(ORIGIN).pin(axes.at(-6.0, 0.28))); // where the curve starts
    let trail = sc.add(dot.trace().stroke(YELLOW, 4.0)); // the line that it leaves
    sc.play((Create(curve), MoveAlongPath(dot, curve)).duration(3.0)); // at the tip of the curve
    sc.play((Flash(dot), FadeOut(trail)));
    sc.play(dot.anim().move_to(axes.at(0.0, 2.0)).path_arc(PI / 2.0)); // in an arc
    sc.play(curve.anim().apply_matrix([[1.0, 1.0], [0.0, 1.0]]));
    sc.play(ApplyWave(curve));
}

fn camera(sc: &mut Scene, axes: Handle<Axes>, curve: Handle<Graph>) {
    sc.play(sc.camera().anim().zoom(2.0).move_to(axes.at(2.0, 4.0)));
    sc.play(sc.camera().anim().frame(curve, 0.5)); // the curve and half a unit around it
    sc.play(sc.camera().anim().reset()); // back to the start
    sc.play(sc.camera().anim().orbit(30.0 * DEGREES, 60.0 * DEGREES));
    sc.play(sc.camera().anim().fov(40.0 * DEGREES));
    sc.play(sc.camera().anim().orbit_by(TAU, 0.0).duration(8.0)); // a full turn

    let dot = sc.add(Dot(ORIGIN));
    sc.play(sc.camera().anim().zoom(3.0).follow(dot));
    sc.play(dot.anim().shift(RIGHT * 4.0)); // the camera goes with it
    sc.play(sc.camera().anim().shift(RIGHT)); // still with it, but the dot is on the left now
    sc.play(sc.camera().anim().reset()); // and it lets go, from where it is
}

fn placed_camera(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-40.0 * DEGREES, 68.0 * DEGREES)
            .fov(30.0 * DEGREES),
    );
    sc.set_camera(sc.get(sc.camera()).zoom(1.5)); // from where it is
}

fn turning_camera(sc: &mut Scene, surface: Handle<VItem>) {
    let cam = sc.camera();
    // a turn each 10 s, and it leans meanwhile
    sc.play((cam.spin(0.1), cam.anim().orbit_by(0.0, 60.0 * DEGREES)));
    sc.play(Create(surface)); // it goes on
    sc.play(cam.anim().zoom(2.0)); // and here
    sc.wait(3.0); // and here
    sc.play(cam.spin(0.0)); // it stops
}

fn going_back(sc: &mut Scene, square: Handle<VItem>) {
    let cam = sc.camera();
    sc.save((square, cam));
    sc.play(square.anim().shift(RIGHT * 3.0).scale(2.0).color(RED));
    sc.play(cam.anim().zoom(3.0).move_to(RIGHT * 3.0));
    sc.play(Restore((square, cam)).duration(2.0)); // as they were
}

fn placement(sc: &mut Scene, axes: Handle<Axes>) {
    sc.add(Text("A helix").to_edge(UP, 0.5).fixed());
    sc.add(Tex("P").facing().pin(axes.at(2.0, 4.0)));
}

fn vector_fields(sc: &mut Scene, axes: Handle<Axes>) {
    // the angle of a pendulum, and how fast it changes
    let pendulum = |angle: f32, speed: f32| (speed, -angle.sin());

    let arrows = axes.vector_field(pendulum).on(sc);
    sc.play(LaggedStartMap(GrowFromCenter, arrows, 0.004));

    let lines = axes.stream_lines(pendulum).on(sc);
    sc.play((FadeOut(arrows), Create(lines)));
    sc.play(lines.flow(1.0)); // from here on they run by themselves
    sc.wait(2.0);

    let some = Circle(0.5).fill(YELLOW, 0.5).move_to((-3.0, 1.5)).on(sc);
    sc.play(axes.phase_flow(some, pendulum).duration(5.0)); // 5 s of the field
}

fn gradients(sc: &mut Scene) {
    let paint = Paint::gradient(LEFT, RIGHT, [BLUE, GREEN]);
    let square = sc.add(Square(2.0).fill(paint, 1.0));
    sc.play(square.anim().rotate(PI / 2.0)); // the gradient turns too

    let colors = Paint::per_point([RED, YELLOW, BLUE]); // along the stroke
    sc.add(Circle(2.0).stroke(colors, 8.0));
}

fn surfaces(sc: &mut Scene) {
    let ball = Sphere(1.0).fill(RED, 1.0);
    let saddle = Surface(|x, y| Vec3::new(x, y, x * x - y * y))
        .u_range(-1.0..=1.0)
        .v_range(-1.0..=1.0)
        .resolution(40, 40)
        .fill(Paint::gradient(IN, OUT, [BLUE, YELLOW]), 1.0);
    sc.add(ball);
    sc.add(saddle);
}

fn solids(sc: &mut Scene) {
    let ring = Torus(2.0, 0.6).fill(TEAL, 1.0).on(sc);
    let board = Cylinder(1.0, 3.0).checkerboard([BLUE_D, BLUE_E]).on(sc);
    let lines = Cone(1.5, 3.0).surface().wireframe().on(sc);
    let points = Torus(2.0, 0.6).surface().dots().on(sc);
    sc.play(Transform(ring, Cylinder(1.0, 3.0).fill(TEAL, 1.0)));
}

fn images_on_surfaces(sc: &mut Scene) {
    let earth = Image("earth.jpg");
    let globe = Sphere(2.0).fill(earth.clone(), 1.0).shine(0.3).on(sc);
    let map = Surface(|u, v| Vec3::new(8.0 * u - 4.0, 4.0 * v - 2.0, 0.0));
    let map = map.resolution(64, 32).fill(earth, 1.0); // as many cells as the ball
    sc.play(Transform(globe, map));
    sc.play(globe.anim().fill(BLUE, 1.0)); // from the image to a color
}

fn in_space(sc: &mut Scene) {
    let axes = Axes3D()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(-3.0..=3.0, 1.0)
        .z_range(-20.0..=20.0, 10.0)
        .size(6.0, 6.0, 4.0)
        .numbers()
        .labels("x", "y", "z")
        .on(sc);
    let waves = axes
        .plot_surface(|x, y| 12.0 * x.sin() * y.cos())
        .colorscale([BLUE, TEAL, YELLOW])
        .on(sc);
    let helix = axes
        .parametric(|t| (t.cos(), t.sin(), 3.0 * t), 0.0..=TAU)
        .stroke(RED, 4.0)
        .on(sc);
    let ball = Sphere(0.1).pin(axes.at(1.0, 0.0, 0.0)).on(sc);

    sc.set_camera(Camera::default().orbit(-40.0 * DEGREES, 70.0 * DEGREES));
    sc.play((Create(axes), Create(waves), Create(helix), FadeIn(ball)));
    sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(4.0));
    sc.play(axes.anim().z_range(-40.0..=40.0, 20.0)); // all of it follows
}

fn with_a_body(sc: &mut Scene) {
    let axes = Axes3D().on(sc);
    let arrow = Arrow3D(ORIGIN, (2.0, 1.0, 2.0))
        .color(YELLOW)
        .attach(axes)
        .on(sc);
    let line = Line3D((2.0, 1.0, 0.0), (2.0, 1.0, 2.0))
        .color(BLUE)
        .attach(axes)
        .on(sc);
    let dot = Dot3D(ORIGIN).color(RED).pin(axes.at(2.0, 1.0, 2.0)).on(sc);
    sc.play((Create(arrow), Create(line), FadeIn(dot)));

    let to = axes.at(-1.0, 2.0, 1.0);
    sc.play((
        arrow.anim().put_end_on(to),
        line.anim()
            .put_start_on(axes.at(-1.0, 2.0, 0.0))
            .put_end_on(to),
        dot.anim().move_to(to),
    ));
}

fn that_shine(sc: &mut Scene) {
    let light = GlowDot(LEFT * 3.0).color(YELLOW).radius(0.5).on(sc);
    sc.add(light.trace().stroke(YELLOW, 4.0).last(1.0)); // its tail
    sc.play(light.anim().shift(RIGHT * 6.0));
    sc.play(light.anim().scale(2.0).color(TEAL));
}

fn lights(sc: &mut Scene) {
    sc.add(Sphere(1.0).fill(WHITE, 1.0).shine(0.5));
    let lamp = PointLight((3.0, -2.0, 3.0)).color(YELLOW).bulb(8.0);
    let lamp = sc.add_hidden(lamp.shadows());
    let night = sc.add_hidden(AmbientLight(0.05));
    sc.play((FadeIn(lamp), FadeIn(night)));
    sc.play(lamp.anim().move_to((-3.0, -2.0, 3.0)).intensity(0.5));

    let spot = SpotLight((0.0, 0.0, 5.0), ORIGIN).angle(15.0 * DEGREES);
    let spot = sc.add(spot.reach(8.0).soft_shadows(0.2));
    sc.play(spot.anim().aim_at((2.0, 1.0)));
    sc.add(DirectionalLight(OUT + LEFT).intensity(0.3)); // as the sun
}

fn light() -> Scene {
    let config = SceneConfig {
        light: Light::new(0.5, 0.5),
        ..SceneConfig::default()
    };
    Scene::new(config)
}

fn images(sc: &mut Scene) {
    let photo = Image("photo.jpg");
    sc.play(FadeIn(photo.height(5.0)));

    let helix = (0..500).map(|i| {
        let a = i as f32 * 0.05;
        Vec3::new(a.cos(), a.sin(), a * 0.1)
    });
    sc.add(Dots(helix).radius(3.0).fill(YELLOW, 1.0));
}

#[derive(Clone, Visual)]
struct Eye {
    root: VItem,
    radius: f32,
}

#[allow(non_snake_case)] // to write it as those of fernim
fn Eye(radius: f32) -> Eye {
    let root = vgroup![Dot(ORIGIN), Circle(radius)];
    Eye { root, radius }
}

fn by_itself(sc: &mut Scene) {
    let x = sc.add(ValueTracker(-5.0));
    sc.add(Redraw(move |cx| {
        let x = cx.value(x);
        vgroup![Circle(1.0), Line(ORIGIN, UP)]
            .rotate(-x)
            .shift(RIGHT * x)
    }));
    sc.play(x.run(2.0)); // in 1 s it is at 2 units per second
    sc.wait(1.0); // here it goes on
    sc.play(Write(Text("It rolls").to_edge(UP, 0.5))); // and here
    sc.play(x.run_until(5.0)); // it slows down in the last second, and stops there
}

fn svg(sc: &mut Scene) {
    let logo = Svg("logo.svg").height(4.0).on(sc);
    sc.play(Write(logo));
    let star = logo.select_id("star");
    sc.play(star.anim().fill_color(YELLOW).shift(UP));
}

fn the_logo(sc: &mut Scene) {
    let banner = FernimBanner().on(sc);
    sc.play(Create(banner)); // only the f, written by a pen
    sc.play(banner.anim().expand().duration(1.5)); // the name comes out
    sc.play(Uncreate(banner));
}

fn an_inset(sc: &mut Scene) {
    let dot = sc.add(Dot(RIGHT * 2.0));
    let lens = Inset(4.2, 3.0)
        .to_edge(DR, 0.4)
        .look_at(dot, 0.6)
        .framed()
        .on(sc);
    sc.play(lens.open());
    sc.play(dot.anim().shift(LEFT * 4.0).duration(3.0)); // it goes along
    sc.play(lens.close());
}

#[cfg(feature = "fourier")]
mod epicycles {
    use fernim::fourier::FourierDrawing;
    use fernim::prelude::*;

    #[scene]
    fn letter(sc: &mut Scene) {
        let g = FourierDrawing(Text("G"), 100).vectors(5).on(sc);
        sc.play(FadeIn(g));
        sc.play(g.spin(0.1)); // turns per second, from now on
        sc.play(g.anim().vectors(100)); // the new ones grow from nothing
        sc.play(g.restart()); // the line goes out and another one begins

        // the tip of the last vector from near, in a corner of the screen
        let lens = Inset(4.2, 3.0)
            .to_edge(DR, 0.4)
            .look_at(g.tip(), 0.6)
            .framed()
            .on(sc);
        sc.play(lens.open());
        sc.play(g.spin_until(1.0)); // it stops when the figure is drawn
        sc.play((g.finish().fill(0.3), lens.close()));
    }
}

type Saved = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "files")]
fn saving_a_scene() -> Saved {
    use fernim::file::{SceneFile, registry};

    fn circles(sc: &mut Scene) {
        let circle = Circle(1.0).color(YELLOW).on(sc);
        sc.play(Create(circle));
        sc.next_slide().notes("Where will it stop?");
        sc.play(circle.anim().shift(RIGHT * 2.0).duration(2.0));
    }

    let saved = SceneFile::of(SceneConfig::default(), circles); // it records the scene
    for what in &saved.left_out {
        eprintln!("not saved: {what}");
    }
    let text = saved.file.to_string();

    let opened = SceneFile::parse(&text)?.record(&registry())?;
    let circle = opened.get::<VItem>("circle").unwrap(); // its handle
    let mut scene = opened.scene; // it can go on
    scene.play(FadeOut(circle));
    Ok(())
}

#[cfg(feature = "files")]
fn own_animation() -> Saved {
    use fernim::core::scene::Recorder;
    use fernim::file::{SavedAnimation, SceneFile, Written, registry, written};
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    struct Hop {
        item: Handle<VItem>,
        height: f32,
    }

    impl Animation for Hop {
        fn duration(&self) -> f32 {
            1.0
        }
        fn record(self: Box<Self>, rec: &mut Recorder) {
            let (from, height) = (rec.state(self.item).clone(), self.height);
            rec.animate(
                self.item,
                0.0,
                1.0,
                Rate::new(there_and_back),
                move |a: f32| from.clone().shift(UP * height * a),
            );
        }
        fn written(&self) -> Written {
            written(self) // so that a scene can save it
        }
    }

    impl SavedAnimation for Hop {
        const NAME: &'static str = "me/hop";
    }
    fernim::animation!(Hop); // for `registry()` to have it

    let saved = SceneFile::of(SceneConfig::default(), |sc| {
        let ball = sc.add(Circle(0.5));
        sc.play(Hop {
            item: ball,
            height: 2.0,
        });
    });
    let opened = saved.file.record(&registry())?;
    assert!(opened.missing().is_empty());
    Ok(())
}

#[cfg(feature = "files")]
fn saving(sc: &mut Scene, curve: Handle<Graph>) -> Saved {
    use fernim::file::{SceneFile, registry};

    let mut file = SceneFile::new();
    file.add("sun", Circle(1.0).fill(YELLOW, 1.0).shift(LEFT * 3.0))?;
    file.add("axes", Axes().numbers().labels("x", "y"))?;
    file.add("now", sc.get(curve).root().clone())?; // one that is in the scene, as it is now
    let text = file.to_string();

    let opened = SceneFile::parse(&text)?.open(&registry())?;
    let axes = opened.get::<Axes>("axes").unwrap().on(sc);
    opened.add_to(sc); // or all of them, shown
    assert_eq!(opened.ids().count(), 3);
    Ok(())
}

#[cfg(feature = "files")]
fn own_object(sc: &mut Scene) -> Saved {
    use fernim::file::{Object, SceneFile, registry};
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Serialize, Deserialize)]
    struct Plus {
        size: f32,
        color: Color,
    }

    impl Object for Plus {
        const NAME: &'static str = "me/plus"; // with a prefix, so that it is no one else's
        type Item = VItem;
        fn draw(&self) -> VItem {
            let s = self.size;
            let lines = vgroup![Line((-s, 0.0), (s, 0.0)), Line((0.0, -s), (0.0, s))];
            vgroup![lines, Circle(s).color(self.color)]
        }
    }
    fernim::object!(Plus); // to use it as an item, and for `registry()` to have it

    let plus = Plus {
        size: 0.5,
        color: RED,
    };
    sc.play(Create(plus.clone().shift(UP))); // as any other

    let mut file = SceneFile::new();
    file.add("plus", plus.shift(UP))?;
    let plus: VItem = file.open(&registry())?.get("plus").unwrap();
    assert!((plus.center() - UP).length() < 1e-5);
    Ok(())
}

#[cfg(feature = "dynamics")]
fn dynamics(sc: &mut Scene) {
    use fernim::dynamics::*;

    // a weight on a spring: its place and its speed
    let orbit = Orbit(|_, [x, v]| [v, -4.0 * x - 0.3 * v], [1.5, 0.0], 10.0);
    let axes = Axes().x_range(0.0..=10.0, 2.0).on(sc);
    sc.play(Create(axes.plot(orbit.coord(0)))); // its place over time
    let turns = orbit.turn_times(0); // when it turns

    let double = Pendulum([1.5, 1.5]).angles([2.0, 2.0]).hang_from(UP).on(sc);
    sc.add(double.bob(1).trace().stroke(YELLOW, 2.0).last(1.0));
    sc.play(Swing(double).duration(5.0));
}

#[cfg(feature = "stats")]
fn stats(sc: &mut Scene) {
    use fernim::stats::*;

    let axes = Axes()
        .x_range(-4.0..=4.0, 1.0)
        .y_range(0.0..=0.5, 0.1)
        .on(sc);
    let bell = Normal(0.0, 1.0);
    let data = bell.samples(2000, &mut Random(3));
    sc.play(FadeIn(Histogram(sc.get(axes), data, 40).density()));
    sc.play(Create(axes.plot(bell.curve()).stroke(YELLOW, 5.0)));
    sc.play(FadeIn(axes.area(bell.curve(), -1.0..=1.0)));
    let chance = bell.between(-1.0, 1.0); // 0.6827

    let board = GaltonBoard(10).on(sc);
    sc.play(DropBalls(board, 100, 7).duration(8.0)); // 100 balls, with the seed 7

    let grown = [(0.0, 1.1), (1.0, 1.4), (2.0, 2.4), (3.0, 3.1), (4.0, 5.2)];
    let fit = CurveFit(grown, Model::Exponential); // y = 1.0 e^(0.4 x)
    let (low, high) = fit.band(0.95); // where the real curve is, for axes.area_between
    let weight = MeanInterval([0.9, 1.1, 1.0, 1.3], 0.95); // from 0.80 to 1.35
    sc.play(FadeIn(ErrorBar(sc.get(axes), weight).at(0.2)));
    let test = TTest([4.7, 4.9, 4.6, 5.0], 5.0); // whether their mean is 5
    let is_not = test.rejects(0.05); // no: p is 0.12
}

#[cfg(feature = "rubik")]
fn rubik(sc: &mut Scene) {
    use fernim::rubik::*;

    sc.set_camera(Camera::default().orbit(35.0 * DEGREES, 62.0 * DEGREES));
    let cube = sc.add(RubikCube(3));
    sc.play(Twist(cube, "R U R' U'").each(0.4));

    let mix = Moves::random(3, 20, &mut Random(12)); // always the same ones
    let back = mix.inverse();
    sc.play(Twist(cube, mix).duration(3.0));
    sc.play(Twist(cube, back).duration(8.0));
}

#[cfg(feature = "chemistry")]
fn chemistry(sc: &mut Scene) {
    use fernim::chemistry::*;

    let coffee = Molecule("CN1C=NC2=C1C(=O)N(C(=O)N2C)C").colored().on(sc); // as it is written in SMILES
    sc.play(Create(coffee).duration(2.0));
    sc.play(Indicate(coffee.atom(1)));

    let fire: Reaction = "C3H8 + O2 -> CO2 + H2O".parse().unwrap();
    let fire = fire.balanced().unwrap(); // C3H8 + 5 O2 -> 3 CO2 + 4 H2O
    sc.play(Write(Tex(fire.tex()).to_edge(DOWN, 0.5)));

    let sodium = BohrAtom("Na").shift(LEFT * 5.0).on(sc);
    sc.play(FadeIn(sodium));
    sc.play(sodium.electron(2, 0).anim().shift(RIGHT * 2.0));

    let glucose = Molecule3D("OC[C@H]1OC(O)[C@H](O)[C@@H](O)[C@@H]1O")
        .unit(0.6)
        .on(sc); // in space
    sc.play(glucose.anim().rotate_axis(TAU, UP, ORIGIN).duration(4.0));
    let shape = Orbital("3d_xy").shift(RIGHT * 4.0).on(sc); // where nine of every ten electrons are
    sc.play(FadeIn(shape));
}

#[cfg(feature = "algorithms")]
fn algorithms(sc: &mut Scene) {
    use fernim::algorithms::*;

    let mut numbers: Vec<f32> = (1..=40).map(|x| x as f32).collect();
    Random(8).shuffle(&mut numbers);
    let bars = Bars(numbers).on(sc);
    sc.play(FadeIn(bars));
    sc.play(Sort(bars, Sorting::Quick).duration(6.0));
    sc.play(FadeOut(bars));

    let tree = BinaryTree([5, 2, 8, 1, 4]).balanced().on(sc);
    sc.play(tree.insert(3)); // it goes down from the top until it finds its place
    sc.play(tree.visit(Order::In)); // 1 2 3 4 5 8
    sc.play(FadeOut(tree));

    let list = LinkedList(["ant", "cat"]).on(sc);
    sc.play(list.insert(1, "bee"));
    sc.play(FadeOut(list));

    let maze = Maze(30, 16, 7).on(sc); // 30 columns, 16 rows, and the seed
    sc.play(Create(maze));
    sc.play(Flood(maze).duration(6.0)); // from a corner to the other one

    let edges = [(0, 1), (1, 2), (2, 3), (0, 3), (3, 4)];
    let way = Edges::new(5, edges).shortest(0).way_to(4); // [0, 3, 4]
}

#[cfg(feature = "circuits")]
fn circuits(sc: &mut Scene) {
    use fernim::circuits::*;

    let circuit = Circuit()
        .battery((-3.0, -2.0), (-3.0, 2.0), 5.0) // 0, with its positive end above
        .switch((-3.0, 2.0), (0.0, 2.0), false) // 1
        .resistor((0.0, 2.0), (3.0, 2.0), 1000.0) // 2
        .capacitor((3.0, 2.0), (3.0, -2.0), 0.001) // 3
        .wire((3.0, -2.0), (-3.0, -2.0)) // 4
        .on(sc);
    sc.play(Create(circuit));
    sc.play(Toggle(circuit, 1)); // it is closed
    let volts = sc.get(circuit).run(5.0).voltage(3); // over time, for axes.plot
    sc.play(Flow(circuit).duration(5.0)); // the charges move as the current
    let end = sc.get(circuit).solve().voltage(3); // 5 V, when nothing changes any more

    let gate = Gate::Nand.shift(RIGHT * 5.0).on(sc);
    sc.play(FadeIn(gate));

    // gates that are joined by their numbers: the sum of two bits
    let sum = Logic()
        .input((-3.0, 1.25)) // 0
        .input((-3.0, 0.75)) // 1
        .gate(Gate::Xor, (1.0, 1.0), [0, 1]) // 2
        .gate(Gate::And, (1.0, -1.0), [0, 1]) // 3
        .output((3.0, 1.0), 2)
        .output((3.0, -1.0), 3)
        .on(sc);
    sc.play(Feed(sum, [true, true])); // it goes from a gate to the next one
    let bits = sc.get(sum).outputs(); // [false, true]
}

#[cfg(feature = "physics")]
fn physics(sc: &mut Scene) {
    use fernim::physics::*;

    let gas = Balls(12.0, 6.0).many(80, 0.15, 3.0, &mut Random(4)).on(sc);
    sc.play(FadeIn(gas));
    sc.play(Bounce(gas).duration(5.0)); // on each other and on the walls

    let blocks = Blocks(100.0).on(sc); // one weighs 100 times as much
    sc.play((FadeOut(gas), FadeIn(blocks)));
    sc.play(Collide(blocks)); // 31 hits, the digits of π

    let bench = Bench()
        .glass([(-1.5, -1.0), (1.5, -1.0), (0.0, 1.6)], 1.5)
        .white((-6.0, -1.2), (-0.8, 0.2)) // towards the second point
        .dark() // until it shines
        .on(sc);
    sc.play((FadeOut(blocks), FadeIn(bench)));
    sc.play(Shine(bench));

    let charges = Charges([((-2.0, 0.0), 1.0), ((2.0, 0.0), -1.0)]);
    sc.play((FadeOut(bench), Create(charges.lines(16))));
    sc.play(FadeIn(charges));
}

#[cfg(feature = "geo")]
fn geo(sc: &mut Scene) {
    use fernim::geo::*;

    let (mexico, paris) = ((-99.13, 19.43), (2.35, 48.86)); // longitude and latitude
    let map = WorldMap(Projection::Globe(-50.0, 30.0)) // what is in the middle
        .paint("Mexico", GREEN)
        .paint("FRA", BLUE)
        .route(mexico, paris)
        .place(paris)
        .on(sc);
    sc.play(FadeIn(map));
    sc.play(Reproject(map, Projection::Globe(310.0, 30.0))); // a whole turn
    sc.play(Reproject(map, Projection::Robinson)); // it opens
    sc.play(map.country("Brazil").anim().fill(YELLOW, 1.0));

    let far = distance_km(mexico, paris); // 9200
    let at = sc.get(map).at(paris); // where it is in the scene, if it is seen
}

#[cfg(feature = "bio")]
fn bio(sc: &mut Scene) {
    use fernim::bio::*;

    let gene = "ATGGCTTGGCACTAA";
    let dna = Dna(gene).ladder().shift(UP * 2.0).on(sc);
    sc.play(FadeIn(dna));
    sc.play(Wind(dna, 1.0)); // into a double helix
    sc.play(Wind(dna, 1.0).turns(2.0).rate(linear)); // it turns

    let rna = Strand(&transcribe(gene)).on(sc); // letters
    sc.play(LaggedStartMap(FadeIn, rna, 0.2));
    let first = translate(gene)[0].name(); // "methionine"

    let square = Punnett("Aa", "Aa"); // AA, Aa and aa
    let shown = square.phenotypes(); // 3 with A, and 1 with a

    let tree = Phylogeny("((Human:6,Chimpanzee:6):2,Gorilla:8);");
    let years = tree.distance("Human", "Gorilla") / 2.0;

    let fern = Plant("X")
        .rule('X', "F+[[X]-X]-F[-FX]+X")
        .rule('F', "FF")
        .steps(5);
    sc.play((FadeOut(dna), FadeOut(rna), Create(fern)));
}

#[cfg(feature = "waves")]
fn waves(sc: &mut Scene) {
    use fernim::waves::*;

    let wave = Harmonics::of(square, 1.0, 15); // a function, its period and how many
    let axes = Axes().x_range(0.0..=2.0, 1.0).y_range(-1.5..=1.5, 1.0);
    let axes = axes.on(sc);
    sc.play(Create(axes.plot(wave.partial(3)))); // the sum of the first ones
    sc.play(Create(axes.plot(wave.wave(3)))); // the third one alone

    let circles = Phasors(&wave, 15).on(sc);
    sc.play(FadeIn(circles));
    sc.play(Roll(circles).turns(3.0)); // they turn, and draw the wave

    let signal = |t: f32| 1.0 + (TAU * 3.0 * t).cos();
    let winding = Winding(signal, 4.0).on(sc);
    sc.play((FadeOut(circles), FadeIn(winding)));
    sc.play(Tune(winding, 3.0)); // from 0 turns per second to 3
    let peaks = sc.get(winding).transform(); // for axes.plot
}

#[test]
fn the_code_runs() {
    let mut sc = light();
    let scenes = fernim::registered_scenes();
    assert_eq!(scenes.len(), 5 + usize::from(cfg!(feature = "fourier")));
    for scene in scenes {
        (scene.build)(&mut sc);
    }
    recipes::on_paper(&mut Scene::new(SceneConfig::default()));
    items(&mut sc);
    changes(&mut sc);
    by_itself(&mut sc);
    the_logo(&mut sc);
    an_inset(&mut sc);
    slides(&mut sc);
    selection(&mut sc);
    let axes = sc.add(Axes());
    let curve = sc.add(axes.plot(f32::sin));
    label(&mut sc, axes);
    #[cfg(feature = "files")]
    {
        saving_a_scene().unwrap();
        own_animation().unwrap();
        saving(&mut sc, curve).unwrap();
        own_object(&mut sc).unwrap();
    }
    redrawn(&mut sc, axes);
    as_text(&mut sc, axes);
    following_a_formula(&mut sc, axes);
    planes(&mut sc);
    let bar = sc.add(Rectangle(4.0, 1.0));
    following(&mut sc, bar);
    many(&mut sc);
    at_random(&mut sc);
    #[cfg(feature = "audio")]
    {
        sounds(&mut sc);
        assert!(from_files(&mut sc).is_err()); // there are no such files
    }
    #[cfg(feature = "dynamics")]
    dynamics(&mut sc);
    #[cfg(feature = "stats")]
    stats(&mut sc);
    #[cfg(feature = "rubik")]
    rubik(&mut sc);
    #[cfg(feature = "chemistry")]
    chemistry(&mut sc);
    #[cfg(feature = "algorithms")]
    algorithms(&mut sc);
    #[cfg(feature = "circuits")]
    circuits(&mut sc);
    #[cfg(feature = "physics")]
    physics(&mut sc);
    #[cfg(feature = "geo")]
    geo(&mut sc);
    #[cfg(feature = "bio")]
    bio(&mut sc);
    #[cfg(feature = "waves")]
    waves(&mut sc);
    #[cfg(feature = "video")]
    let _: fn(&mut Scene) = videos; // there is no such file
    motion(&mut sc, axes);
    camera(&mut sc, axes, curve);
    placed_camera(&mut sc);
    let surface = Sphere(1.0).fill(BLUE, 1.0).on(&mut sc);
    turning_camera(&mut sc, surface);
    let square = sc.add(Square(1.0));
    going_back(&mut sc, square);
    placement(&mut sc, axes);
    log_axes(&mut sc);
    polar_and_complex(&mut sc);
    angles(&mut sc);
    combined(&mut sc);
    transitions(&mut sc, axes);
    typing(&mut sc);
    tables(&mut sc);
    vector_fields(&mut sc, axes);
    frame_effects(&mut sc);
    code(&mut sc);
    masks(&mut sc);
    own_shader(&mut sc);
    gradients(&mut sc);
    surfaces(&mut sc);
    solids(&mut sc);
    in_space(&mut sc);
    with_a_body(&mut sc);
    that_shine(&mut sc);
    lights(&mut sc);
    let tl = sc.finish();
    assert!(!tl.frame_at(tl.duration()).unwrap().items.is_empty());
}

#[test]
fn it_is_that_of_the_guide() {
    fn trimmed(code: &str) -> String {
        code.lines().map(|l| l.trim().to_owned() + "\n").collect()
    }
    let here = trimmed(include_str!("guide.rs"));
    let readme = include_str!("../../README.md");
    let guide = include_str!("../../docs/guide.md");
    for (text, least) in [(readme, 1), (guide, 11)] {
        let blocks = text.split("```rust\n").skip(1);
        let blocks: Vec<&str> = blocks.filter_map(|b| b.split("```").next()).collect();
        assert_eq!(blocks.len(), text.matches("```rust").count());
        assert!(blocks.len() >= least);
        for block in blocks {
            assert!(here.contains(&trimmed(block)), "not in guide.rs:\n{block}");
        }
    }
}
