//! Objects in files: what comes back is the same, and what cannot be saved is told.
#![cfg(all(
    feature = "files",
    feature = "text",
    feature = "svg",
    feature = "images"
))]

use fernim::core::item::Kind;
use fernim::file::{FORMAT, Object, Registry, SceneFile, registry};
use fernim::prelude::*;
use serde::{Deserialize, Serialize};
use std::panic::{AssertUnwindSafe, RefUnwindSafe, UnwindSafe, catch_unwind};

/// An object of one's own, with an item among its parameters.
#[derive(Clone, Serialize, Deserialize)]
struct Gear {
    teeth: usize,
    radius: f32,
    color: Color,
    at: Vec3,
    label: Option<VItem>,
}

impl Object for Gear {
    const NAME: &'static str = "tests/gear";
    type Item = VItem;
    fn draw(&self) -> VItem {
        let n = 2 * self.teeth;
        let corner = |i: usize| {
            let r = self.radius * if i.is_multiple_of(2) { 1.0 } else { 0.8 };
            let angle = TAU * i as f32 / n as f32;
            Vec3::new(r * angle.cos(), r * angle.sin(), 0.0) + self.at
        };
        let mut v = vgroup![Polygon((0..n).map(corner)).color(self.color)];
        v.children.extend(self.label.clone());
        v
    }
}
fernim::core::object!(Gear); // only as an item, so that a file may not know it

fn gear() -> Gear {
    Gear {
        teeth: 9,
        radius: 1.5,
        color: ORANGE,
        at: Vec3::new(1.0, 0.5, 0.0),
        label: None,
    }
}

/// Axes of one's own, which are still axes.
#[derive(Clone, Serialize, Deserialize)]
struct Percent {
    width: f32,
}

impl Object for Percent {
    const NAME: &'static str = "tests/percent";
    type Item = Axes;
    fn draw(&self) -> Axes {
        let axes = Axes().x_range(0.0..=1.0, 0.25).y_range(0.0..=100.0, 25.0);
        axes.size(self.width, 5.0).numbers()
    }
}
fernim::object!(Percent);

fn all() -> Registry {
    let mut r = registry();
    r.object::<Gear>().object::<Percent>();
    r
}

/// Saves `item`, opens it and compares them. Returns the file.
#[track_caller]
fn comes_back<I: IntoItem<Item: Visual>>(item: I) -> SceneFile {
    let item = item.into_item();
    let mut file = SceneFile::new();
    if let Err(e) = file.add("x", item.clone()) {
        panic!("{e}");
    }
    let text = file.to_string();
    let read = SceneFile::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(read, file, "{text}");
    let opened = read.open(&all()).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(opened.missing().is_empty(), "{:?}", opened.missing());
    let back: VItem = opened.get("x").unwrap();
    assert!(back == *item.root(), "it is not the same\n{text}");
    file
}

/// Like [`comes_back`], for one that keeps its type and its parameters.
#[track_caller]
fn comes_back_as<I: IntoItem<Item: Visual>>(name: &str, item: I) -> I::Item {
    let file = comes_back(item);
    assert_eq!(file.objects[0].is.kind(), Some(name), "{file}");
    let opened = file.open(&all()).unwrap();
    let back: I::Item = opened.get("x").expect("its type is another one");
    // what was opened can be saved again
    let mut again = SceneFile::new();
    again.add("x", back.clone()).unwrap();
    assert_eq!(again, file);
    back
}

#[test]
fn every_shape_keeps_its_parameters() {
    macro_rules! each {
        ($($name:ident = $shape:expr;)*) => {$(
            comes_back_as(stringify!($name), $shape);
        )*};
    }
    each! {
        Arc = Arc(1.0, 0.3, 2.0).stroke(RED, 3.0);
        ArcBetweenPoints = ArcBetweenPoints(LEFT, (1.0, 0.1), 1.2).color(TEAL);
        Circle = Circle(0.1).fill(Color(0.1, 0.2, 0.3, 0.4), 0.7).backdrop(BLACK, 9.0);
        Dot = Dot((1.0, 2.0)).radius(0.3).color(GREEN);
        Line = Line(LEFT, Vec3::new(1.0, 2.0, 3.0)).cap(Cap::Butt).join(Join::Bevel);
        DashedLine = DashedLine(LEFT, RIGHT).dash_length(0.3).dash_ratio(0.4);
        Polyline = Polyline([(0.0, 0.0), (1.0, 0.5), (2.0, -1.0)]);
        Polygon = Polygon([(0.0, 0.0), (1.0, 0.5), (2.0, -1.0)]).fill(BLUE_D, 0.2);
        RegularPolygon = RegularPolygon(7, 1.1).start_angle(0.2);
        Triangle = Triangle(0.7).color(PINK).fill_opacity(0.5);
        Rectangle = Rectangle(3.0, 1.0).stroke(Paint::gradient(LEFT, RIGHT, [RED, BLUE]), 6.0);
        Square = Square(1.7).fill(YELLOW, 1.0).stroke_width(0.0);
        RoundedRectangle = RoundedRectangle(3.0, 1.0, 0.2);
        Arrow = Arrow(ORIGIN, (2.0, 1.0)).tip_size(0.4, 0.2).stroke(RED, 8.0);
        Vector = Vector((2.0, 1.0)).color(YELLOW);
        ArrowTip = ArrowTip().length(0.5).fill(RED, 0.8);
        Arrow = DoubleArrow(ORIGIN, (2.0, 1.0)).tip_size(0.4, 0.2);
        Arrow = CurvedDoubleArrow(ORIGIN, (2.0, 1.0), -1.2).color(TEAL);
        Star = Star(7, 1.0).inner_radius(0.3).start_angle(0.2).fill(YELLOW, 0.8);
        Combined = Difference(Circle(1.0), Square(1.0)).fill(RED, 0.4).stroke(BLUE, 2.0);
        Combined = Intersection(Circle(1.0), Circle(1.0).shift(RIGHT * 5.0));
        Ellipse = Ellipse(2.0, 1.0);
        Sector = Sector(1.0, 0.0, 2.0).fill(RED, 1.0);
        Annulus = Annulus(0.5, 1.0).fill(RED, 1.0);
        AnnulusSector = AnnulusSector(0.5, 1.0, 0.1, 1.4);
        Angle = Angle(UP, LEFT, (1.0, 2.0)).radius(0.7).reflex().fill(RED, 0.5);
        Angle = RightAngle(UP, ORIGIN, RIGHT).color(BLUE);
        Network = Network(3, [(0, 1), (1, 2)]).directed().color(RED).edge_stroke(BLUE, 2.0);
        Network = Network(2, []).layout(Layout::at([UP, OUT])).labels([Tex("a"), Tex("b")]);
        FernimLogo = FernimLogo().light_background().scale(0.5);
        FernimBanner = FernimBanner();
        FernimBanner = FernimBanner().light_background().expanded().shift(UP);
        Matrix = Matrix([[1, 2], [3, 4]]).brackets("(").color(YELLOW).font_size(30.0);
        Table = Table([[Cell::from("a"), Circle(0.2).build().into()]]).border().gaps(1.0, 0.2);
        BarChart = BarChart([1.0, -2.0]).names(["a", "b"]).colors([RED]).show_values(1);
        Dots = Dots([(0.0, 0.0), (1.0, 0.5)]).radius(7.0).fill(RED, 0.5);
        Sphere = Sphere(1.0).resolution(12, 6).fill(GREEN, 0.9);
        Torus = Torus(2.0, 0.5).resolution(12, 6).fill(GREEN, 0.9);
        Cylinder = Cylinder(1.0, 2.0).resolution(12, 6).checkerboard([RED, BLUE]);
        Cone = Cone(1.0, 2.0).resolution(12, 6).fill(TEAL, 1.0);
        Line3D = Line3D(LEFT, (1.0, 2.0, 3.0)).radius(0.1).color(RED);
        Arrow3D = Arrow3D(LEFT, OUT).radius(0.05).tip_size(0.4, 0.3).fill(TEAL, 0.5);
        Dot3D = Dot3D((1.0, 2.0, 3.0)).radius(0.2).resolution(12, 6);
        GlowDot = GlowDot((1.0, 2.0, 3.0)).radius(0.5).glow_factor(3.0).fill(RED, 0.5);
        Cube = Cube(2.0).fill(YELLOW, 0.5).shine(0.4);
        Polyhedron = Dodecahedron(1.0).fill(YELLOW, 0.5).shine(0.4);
        Polyhedron = Polyhedron([ORIGIN, RIGHT, UP], [[0, 1, 2]]);
        PointLight = PointLight((1.0, 2.0, 3.0)).color(RED).reach(5.0).shadows().bulb(9.0);
        SpotLight = SpotLight(OUT, (1.0, 2.0)).angle(0.3).edge(0.5).intensity(2.0);
        DirectionalLight = DirectionalLight(OUT + LEFT).color(RED).soft_shadows(0.2);
        AmbientLight = AmbientLight(0.2).color(BLUE);
    }
}

#[test]
fn a_sphere_can_be_a_chessboard() {
    let ball = || Sphere(1.0).resolution(12, 6);
    let text = comes_back(ball()).to_string();
    assert!(!text.contains("checkerboard"), "{text}");
    comes_back_as("Sphere", ball().checkerboard([RED, BLUE]));
}

#[test]
fn what_was_done_to_it_is_kept_in_order() {
    let item = Square(1.0)
        .shift(RIGHT)
        .rotate(0.3)
        .scale(1.7)
        .to_edge(UL, 0.5);
    let item = item
        .move_to((1.0, -2.0))
        .next_to((0.3, 0.2), DOWN, 0.1)
        .fixed();
    comes_back_as("Square", item.clone().next_to(&Circle(2.0), RIGHT, 0.4));
    let sc = Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..SceneConfig::default()
    });
    comes_back_as("Square", item.to_edge_of(sc.frame(), LEFT, 0.2));
    // it turns around where it faced the camera from
    let facing = Circle(1.0).shift(UP).facing().shift(RIGHT);
    let file = comes_back_as("Circle", facing);
    assert_eq!(file.pivot, Some(UP + RIGHT));
}

#[test]
fn beside_something_of_the_scene_it_knows_where_it_went() {
    let mut sc = Scene::new(SceneConfig::default());
    let square = sc.add(Square(2.0).shift(LEFT));
    let dot = sc.add(Dot(ORIGIN).next_to(square, RIGHT, 0.5));
    comes_back_as("Dot", sc.get(dot).clone());
}

#[test]
fn at_the_edge_of_a_vertical_video_it_knows_how_it_got_there() {
    let config = SceneConfig {
        width: 1080,
        height: 1920,
        ..SceneConfig::default()
    };
    let mut sc = Scene::new(config.clone());
    let square = Square(1.0).to_edge(LEFT, 0.5);
    let dot = sc.add(Dot(ORIGIN).next_to(&square, RIGHT, 0.5));
    let square = sc.add(square);
    comes_back_as("Square", sc.get(square).clone());
    comes_back_as("Dot", sc.get(dot).clone());

    let saved = SceneFile::of(config, |sc| {
        let square = sc.add(Square(1.0).to_edge(LEFT, 0.5));
        sc.play(
            square
                .anim()
                .to_edge(RIGHT, 0.5)
                .rate(squish(wiggle(3.0), 0.5, 1.0)),
        );
        sc.play(square.anim().to_edge(RIGHT, 0.5));
    });
    let text = saved.file.to_string();
    assert!(text.contains("squish(wiggle(3), 0.5, 1)"), "{text}");
    assert!(!text.contains("shape") && !text.contains("code"), "{text}");
}

#[test]
fn a_group_keeps_what_is_inside() {
    let row = vgroup![Square(1.0), Circle(0.5).scale(1.3), Tex("x^2")];
    let row = row.arrange(RIGHT, 0.4).shift(UP);
    let both = vgroup![row.clone(), Triangle(1.0).shift(DOWN)].arrange(UP, 0.1);
    let file = comes_back(both.clone().scale(0.5));
    let text = file.to_string();
    assert!(!text.contains("shape"), "{text}");
    for name in ["Square", "Circle", "Tex", "Triangle"] {
        assert!(text.contains(name), "{text}");
    }
    // inside of one that was moved, nothing says how what was changed was before
    let mut changed = both;
    changed.children[1].points[2] += UP;
    let text = comes_back(changed).to_string();
    assert!(text.contains("shape"), "{text}");
}

#[test]
fn a_grid_is_a_step() {
    let grid = VItem::group(vec![Square(1.0).into(); 6]).arrange_in_grid(3, 0.2);
    let text = comes_back(grid).to_string();
    assert!(text.contains("arrange_in_grid"), "{text}");
    assert!(!text.contains("shape"), "{text}");
}

#[test]
fn a_part_that_was_changed_leaves_the_others_as_they_were() {
    let mut pair = vgroup![Square(1.0), Circle(0.5).shift(UP)];
    pair.children[0].stroke.paint = RED.into();
    let file = comes_back(pair);
    let children = &file.objects[0].is.make["group"];
    assert!(children[0]["make"]["shape"].is_object(), "{file}");
    assert!(children[1]["make"]["Circle"].is_object(), "{file}");
}

#[test]
fn what_was_changed_by_hand_is_its_points() {
    let mut bent = Square(1.0).into_item();
    bent.points[1].x += 0.37;
    let kind = |file: SceneFile| file.objects[0].is.kind().unwrap().to_owned();
    assert_eq!(kind(comes_back(bent)), "shape");
    // two paths, a rule of its own, marks, a placement and children
    let mut ring = Annulus(0.5, 1.0).fill(RED, 1.0).build();
    ring.fill.rule = FillRule::EvenOdd;
    (ring.z_index, ring.marks) = (3, vec![UP]);
    ring.add(Circle(0.1).build());
    assert_eq!(kind(comes_back(ring.facing().shift(UP))), "shape");
    // closures were never parameters
    assert_eq!(kind(comes_back(FunctionGraph(|x| x.sin()))), "shape");
    let around = SurroundingRectangle(&Square(1.0)).corner_radius(0.1);
    assert_eq!(kind(comes_back(around)), "shape");
}

#[test]
fn an_animation_gives_what_it_left() {
    let mut sc = Scene::new(SceneConfig::default());
    let ball = sc.add(Circle(1.0));
    sc.play(ball.anim().shift(UP).color(RED));
    let file = comes_back(sc.get(ball).clone());
    assert_eq!(file.objects[0].is.kind(), Some("shape"));
}

#[test]
fn one_that_moves_without_end_does_not_remember_every_step() {
    let mut v = Square(1.0).into_item();
    for _ in 0..3000 {
        v = v.shift(RIGHT * 1e-3);
    }
    let file = comes_back(v);
    assert_eq!(file.objects[0].is.kind(), Some("shape"));
    // but what drew it stays, for one that is where it was
    let v = (0..3000).fold(Square(1.0).into_item(), |v, _| v.fixed());
    comes_back_as("Square", v);
}

#[test]
fn axes_are_still_axes() {
    let axes = Axes()
        .x_range(-1.0..=4.0, 0.5)
        .y_range(0.0..=0.3, 0.1)
        .size(8.0, 5.0);
    let axes = axes.stroke(GRAY, 3.0).tick_size(0.2).tips(false);
    comes_back_as("Axes", axes.clone().grid().faded_lines(2));
    let axes = axes
        .grid_stroke(TEAL, 1.5)
        .numbers_sized(20.0)
        .labels("t", "v(t)");
    let axes = axes.exclude_x([1.0]).exclude_y([0.1]);
    let back = comes_back_as("Axes", axes.shift(UP));
    assert!((back.c2p(4.0, 0.3) - Vec3::new(4.0, 3.5, 0.0)).length() < 1e-4);
    comes_back_as("Axes", NumberPlane().numbers());
    let log = Axes().x_log().x_range(0.01..=1e4, 2.0).y_log_base(2.0);
    comes_back_as("Axes", log.numbers().faded_lines(1));
    comes_back_as("Axes", Axes().y_log_base(std::f32::consts::E));
    comes_back_as("Axes3D", Axes3D().z_log().z_range(1.0..=100.0, 1.0));
    comes_back_as("NumberLine", NumberLine().log().numbers());
    comes_back_as("Axes", NumberPlane().fixed().ticks(true));

    comes_back_as("PolarPlane", PolarPlane());
    let polar = PolarPlane().radius(0.02).step(0.004).size(5.0).rays(8);
    let polar = polar.stroke(RED, 1.0).grid_stroke(GRAY, 1.5).faded_lines(2);
    let back = comes_back_as("PolarPlane", polar.numbers_sized(20.0).shift(UP));
    assert!((back.c2p(0.02, PI) - Vec3::new(-2.5, 1.0, 0.0)).length() < 1e-4);
    comes_back_as("PolarPlane", PolarPlane().angles());
    comes_back_as("ComplexPlane", ComplexPlane());
    let complex = ComplexPlane().x_range(-2.0..=2.0, 0.5).numbers();
    let complex = complex.labels("\"Re\"", "\"Im\"").faded_lines(1);
    let back = comes_back_as("ComplexPlane", complex.exclude_y([1.0]).shift(RIGHT));
    assert!((back.c2p(Complex::I) - UR).length() < 1e-4);
    let line = NumberLine().range(0.0..=5.0, 1.0).length(7.0).tip();
    let line = line.exclude([2.0]).numbers().label("x").rotate(0.5);
    let back = comes_back_as("NumberLine", line);
    assert!(
        back.p2n(back.n2p(3.0))
            .is_some_and(|x| (x - 3.0).abs() < 1e-4)
    );
    // as a drawing in a group
    let text = comes_back(vgroup![Axes(), NumberLine()].arrange(DOWN, 0.3)).to_string();
    assert!(
        text.contains("Axes") && text.contains("NumberLine"),
        "{text}"
    );
}

#[test]
fn axes_in_space_are_still_axes() {
    comes_back_as("Axes3D", Axes3D());
    let axes = Axes3D()
        .x_range(-1.0..=4.0, 0.5)
        .y_range(0.0..=0.3, 0.1)
        .z_range(0.0..=60.0, 20.0)
        .size(5.0, 6.0, 4.0)
        .stroke(GRAY, 3.0)
        .numbers_sized(20.0)
        .labels("x", "y", "f(x, y)")
        .exclude_x([1.0])
        .exclude_z([60.0]);
    let back = comes_back_as("Axes3D", axes.clone().shift(UP));
    assert!((back.c2p(4.0, 0.3, 60.0) - Vec3::new(2.5, 4.0, 2.0)).length() < 1e-4);
    comes_back_as("Axes3D", axes.ticks(false).tips(false).rotate(0.5));
}

#[test]
fn a_range_that_changes_nothing_that_is_seen_is_saved() {
    let mut axes = Axes().ticks(false).y_range(-1.0..=1.0, 1.0);
    let before = axes.root().clone();
    axes.set_x_range(-60.0..=60.0, 10.0);
    assert_eq!(*axes.root(), before);
    let back = comes_back_as("Axes", axes);
    assert_eq!(back.coord_map().x_range(), (-60.0, 60.0));
    // also if they are of an object with other ranges
    let mut own = Percent { width: 4.0 }.into_item();
    own.set_x_range(0.0..=2.0, 0.5);
    let back = comes_back_as("Axes", own);
    assert_eq!(back.coord_map().x_range(), (0.0, 2.0));
}

#[test]
fn text_is_its_source() {
    let tex = Tex("e^(i pi) + 1 = 0").font_size(72.0).color(YELLOW);
    let back = comes_back_as("Tex", tex.t2c([("pi", RED), ("1", BLUE)]).shift(UP));
    assert_eq!(back.pieces_for("pi").len(), 1);
    comes_back_as("Tex", Tex::inline("sum_i x_i").backdrop(BLACK, 9.0));
    let text = Text("One \\ and *another*").wrap(4.0).align(Align::Center);
    comes_back_as("Text", text.clone().rotate(1.0));
    // the new words go where the old ones were, which no parameter says
    comes_back(text.reworded("Another \\ one"));
    // a color that comes after it was moved
    comes_back_as("Text", Text("One").shift(UP).t2c([("O", RED)]));
}

#[test]
fn numbers_are_their_value() {
    let n = DecimalNumber(1234.5).decimals(3).include_sign().unit(" cm");
    let n = n.color(TEAL).anchor(RIGHT).font_size(60.0);
    assert_eq!(comes_back_as("DecimalNumber", n.shift(UP)).value(), 1234.5);
    let tenth = f64::from(0.1_f32);
    assert_eq!(
        comes_back_as("DecimalNumber", DecimalNumber(tenth)).value(),
        tenth
    );
    // another value with the same digits
    let mut n = DecimalNumber(0.5);
    n.root();
    n.set_value(0.501);
    assert_eq!(comes_back_as("DecimalNumber", n).value(), 0.501);
}

#[test]
fn svgs_and_images_come_from_their_files() {
    let dir = std::env::temp_dir().join(format!("fernim-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (svg, png) = (dir.join("a.svg"), dir.join("a.png"));
    let source = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
        <rect id="box" width="10" height="5" fill="#ff0000" stroke="blue"/></svg>"##;
    std::fs::write(&svg, source).unwrap();
    let mut encoder = png::Encoder::new(std::fs::File::create(&png).unwrap(), 2, 1);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[255, 0, 0, 0, 0, 255]).unwrap();
    writer.finish().unwrap();

    let item = SvgItem::from_file(&svg)
        .unwrap()
        .height(3.0)
        .backdrop(BLACK, 4.0);
    let back = comes_back_as("SvgItem", item.width(1.0).shift(UP));
    assert!(back.part("box").is_some());
    comes_back_as("SvgItem", SvgItem::from_str(source).unwrap());
    let image = ImageItem::open(&png).unwrap().height(2.0).opacity(0.5);
    comes_back_as("ImageItem", image.shift(UP));
    let photo = ImageItem::open(&png).unwrap();
    let globe = Sphere(1.0).fill(photo.clone(), 0.5);
    comes_back_as("Sphere", globe.shift(UP));
    // all that has the same file shares its pixels, or it could not turn into the other
    let mut file = SceneFile::new();
    let again = ImageItem::open(&png).unwrap().opacity(0.5);
    file.add("a", Sphere(1.0).fill(photo.clone(), 1.0)).unwrap();
    file.add("b", Cube(1.0).fill(again, 1.0)).unwrap();
    file.add("c", photo).unwrap();
    let opened = file.open(&registry()).unwrap();
    let pixels = ["a", "b"].map(|name| match opened.get::<VItem>(name).unwrap().fill.paint {
        Paint::Image(picture) => picture.layers()[0].pixels.clone(),
        paint => panic!("{paint:?} is not an image"),
    });
    assert!(std::sync::Arc::ptr_eq(&pixels[0], &pixels[1]));
    let photo = opened.get::<VItem>("c").unwrap().kind;
    assert!(matches!(photo, Kind::Image(of) if std::sync::Arc::ptr_eq(&of, &pixels[0])));

    let mut file = SceneFile::new();
    file.add("photo", ImageItem::open(&png).unwrap()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let e = file.open(&registry()).unwrap_err();
    assert_eq!(e.object(), Some("photo"));
    assert!(e.to_string().contains("a.png"), "{e}");
    let pixels = Pixels::from_rgba(1, 1, vec![0; 4]).unwrap();
    let e = file
        .add("pixels", ImageItem::from_pixels(pixels))
        .unwrap_err();
    assert!(e.to_string().contains("do not come from a file"), "{e}");
    let pixels = ImageItem::from_pixels(Pixels::from_rgba(1, 1, vec![0; 4]).unwrap());
    let e = file.add("ball", Sphere(1.0).fill(pixels, 1.0)).unwrap_err();
    assert!(e.to_string().contains("do not come from a file"), "{e}");
}

#[test]
fn a_relative_path_goes_from_the_folder_of_the_file() {
    let dir = std::env::temp_dir().join(format!("fernim-folder-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><circle r="4"/></svg>"#;
    std::fs::write(dir.join("a.svg"), svg).unwrap();
    let png = std::fs::File::create(dir.join("a.png")).unwrap();
    let mut encoder = png::Encoder::new(png, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[255, 0, 0]).unwrap();
    writer.finish().unwrap();
    let text = r#"{"fernim": 1, "objects": [
        {"id": "svg", "make": {"SvgItem": {"path": "a.svg", "changes": [{"height": 3.0}]}}},
        {"id": "png", "make": {"ImageItem": {"path": "a.png", "opacity": 1.0}}}
    ]}"#;
    let file = SceneFile::parse(text).unwrap();
    assert_eq!(file.open(&registry()).unwrap_err().object(), Some("svg"));
    let opened = file.open(registry().folder(&dir)).unwrap();
    // it can be saved again from anywhere, with the same paths
    let mut again = SceneFile::new();
    again
        .add("svg", opened.get::<SvgItem>("svg").unwrap())
        .unwrap();
    again
        .add("png", opened.get::<VItem>("png").unwrap())
        .unwrap();
    assert_eq!(again, file);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_of_the_format_2_has_other_names() {
    let text = r#"{"fernim": 2, "objects": [{"id": "dot", "make": {"SmallDot":
        {"point": [1, 2], "color": "M_BG"}}}]}"#;
    let file = SceneFile::parse(text).unwrap();
    let opened = file.open(&registry()).unwrap();
    let dot = Dot((1.0, 2.0)).radius(0.04).color(BACKGROUND).build();
    assert_eq!(opened.get::<VItem>("dot").unwrap(), dot);
    let mut again = SceneFile::new();
    again.add("dot", dot).unwrap();
    assert!(again.to_string().contains("BACKGROUND"), "{again}");
    assert_eq!(again.fernim, file.fernim);
}

#[test]
fn a_shape_has_whole_curves() {
    let mut two = Annulus(0.5, 1.0).build();
    let mut file = SceneFile::new();
    file.add("two", two.clone()).unwrap();
    file.objects[0].is.make["shape"]["paths"] = vec![0, 1].into();
    let e = file.open(&registry()).unwrap_err().to_string();
    assert!(e.starts_with("object `two`: the points of a shape"), "{e}");
    // a path that is not finished is drawn, so it is kept, also before another one
    two.start_new_path(ORIGIN);
    two.add_line_to(UP).start_new_path(RIGHT);
    two.add_line_to(DOWN);
    comes_back(two);
}

#[test]
fn a_brace_still_has_a_tip() {
    let brace = Brace(&Square(2.0), DOWN).color(YELLOW);
    let back = comes_back_as("BraceItem", brace.shift(LEFT));
    assert_eq!(back.direction(), DOWN);
    assert_eq!(back.tip().x, -1.0);
}

#[test]
fn objects_of_your_own_come_back() {
    comes_back_as("tests/gear", gear());
    let labeled = Gear {
        label: Some(vgroup![Tex("G"), Circle(0.4)].shift(UP)),
        ..gear()
    };
    comes_back_as("tests/gear", labeled.rotate(0.3).shift(LEFT));
    let back = comes_back_as("tests/percent", Percent { width: 4.0 }.shift(UP));
    assert_eq!(back.coord_map().y_range(), (0.0, 100.0));
    let text = comes_back(vgroup![gear(), Square(1.0)].arrange(RIGHT, 0.2)).to_string();
    assert!(
        text.contains("tests/gear") && !text.contains("shape"),
        "{text}"
    );
}

#[test]
fn without_its_code_there_is_a_box_and_nothing_is_lost() {
    let mut file = SceneFile::new();
    file.add("gear", gear().shift(UP)).unwrap();
    file.add("pair", vgroup![gear(), Square(1.0)].arrange(RIGHT, 0.2))
        .unwrap();
    let opened = file.open(&registry()).unwrap();
    assert_eq!(opened.missing(), ["tests/gear"]);
    let (stand_in, real) = (
        opened.get::<VItem>("gear").unwrap(),
        VItem::from(gear()).shift(UP),
    );
    assert!((stand_in.center() - real.center()).length() < 1e-4);
    assert!((stand_in.width() - real.width()).abs() < 1e-4);
    // saved from there it is the same file, also if it is moved
    let mut again = SceneFile::new();
    for id in opened.ids() {
        again.add(id, opened.get::<VItem>(id).unwrap()).unwrap();
    }
    assert_eq!(again, file);
    let moved = stand_in.shift(RIGHT);
    let mut again = SceneFile::new();
    again.add("gear", moved).unwrap();
    let back: VItem = again.open(&all()).unwrap().get("gear").unwrap();
    assert_eq!(back, real.shift(RIGHT));
}

#[test]
fn what_cannot_be_saved_says_why() {
    let why = |item: &dyn Fn(&mut SceneFile) -> Result<(), fernim::file::NotSaved>| {
        let mut file = SceneFile::new();
        let e = item(&mut file).unwrap_err().to_string();
        assert!(file.objects.is_empty());
        e
    };
    let dots = |_: f64, _: usize| Dot(ORIGIN).into();
    let e = why(&|f| f.add("x", Axes().numbers_with(dots)));
    assert!(e.contains("closure"), "{e}");
    let mut axes = Axes();
    axes.root_mut().children[1].children[0].stroke.paint = RED.into();
    let e = why(&|f| f.add("x", axes.clone()));
    assert_eq!(e, "it was changed after `Axes` drew it");
    let e = why(&|f| f.add("x", Surface(|u, v| Vec3::new(u, v, u * v))));
    assert!(e.contains("not made of curves"), "{e}");
    let e = why(&|f| f.add("x", Circle(f32::NAN)));
    assert!(e.contains("not finite"), "{e}");
    let deep = |n: usize| (0..n).fold(Dot(ORIGIN).into_item(), |v, _| vgroup![v]);
    comes_back(deep(29));
    let e = why(&|f| f.add("x", deep(200)));
    assert!(e.contains("too many groups"), "{e}");

    let mut file = SceneFile::new();
    file.add("x", Circle(1.0)).unwrap();
    let e = file.add("x", Circle(1.0)).unwrap_err().to_string();
    assert_eq!(e, "there is another object `x`");
}

#[test]
fn a_wrong_file_says_where() {
    let mut good = SceneFile::new();
    good.add("ball", Circle(1.0).shift(UP)).unwrap();
    good.add("poly", Polygon([ORIGIN, UP, RIGHT])).unwrap();
    good.add("f", Tex("x^2")).unwrap();
    let error = |edit: &dyn Fn(&mut SceneFile)| {
        let mut file = good.clone();
        edit(&mut file);
        file.open(&registry()).unwrap_err().to_string()
    };
    let e = error(&|f| f.objects[0].is.make["Circle"]["stroke"]["paint"] = "REDD".into());
    assert_eq!(e, "object `ball`: there is no color `REDD`");
    let e = error(&|f| f.objects[0].is.make["Circle"]["radios"] = 1.into());
    assert!(
        e.starts_with("object `ball`: unknown field `radios`"),
        "{e}"
    );
    let e = error(&|f| f.objects[0].is.then[0] = "up".into());
    assert!(e.contains("\"up\" is nothing to do to an item"), "{e}");
    let e = error(&|f| f.objects[1].is.make["Polygon"]["vertices"] = vec![0; 0].into());
    assert_eq!(e, "object `poly`: it needs at least 3 vertices");
    let e = error(&|f| f.objects[2].is.make["Tex"]["source"] = "x^".into());
    assert!(
        e.starts_with("object `f`: ") && e.contains("expected"),
        "{e}"
    );
    let e = error(&|f| f.objects[1].id = "ball".into());
    assert_eq!(e, "object `ball`: there are two with this name");

    let text = good.to_string();
    let parse = |text: &str| SceneFile::parse(text).unwrap_err().to_string();
    let newer = text.replace(
        &format!("\"fernim\": {FORMAT}"),
        &format!("\"fernim\": {}", FORMAT + 1),
    );
    assert!(parse(&newer).contains("newer fernim"));
    let e = parse(&text.replace("\"then\"", "\"thne\""));
    assert!(e.contains("object `ball`: unknown field `thne`"), "{e}");
    assert!(parse("{}").contains("fernim"));
}

#[test]
fn all_of_them_go_to_a_scene() {
    let mut original = Scene::new(SceneConfig::default());
    original.add(Axes().numbers());
    original.add(gear());
    original.wait(0.1);
    let mut file = SceneFile::new();
    file.add("axes", Axes().numbers()).unwrap();
    file.add("gear", gear()).unwrap();
    let mut copy = Scene::new(SceneConfig::default());
    file.open(&all()).unwrap().add_to(&mut copy);
    copy.wait(0.1);
    let (a, b) = (original.finish(), copy.finish());
    assert!(a.frame_at(0.0).unwrap() == b.frame_at(0.0).unwrap());
}

#[test]
fn two_objects_cannot_have_the_same_name() {
    #[derive(Clone, Serialize, Deserialize)]
    struct Other;
    impl Object for Other {
        const NAME: &'static str = Gear::NAME;
        type Item = VItem;
        fn draw(&self) -> VItem {
            VItem::empty()
        }
    }
    let mut registry = all();
    registry.object::<Gear>().object::<Gear>(); // the same one is no other
    let add = AssertUnwindSafe(|| {
        registry.object::<Other>();
    });
    let panic = catch_unwind(add).unwrap_err();
    let message = panic.downcast_ref::<String>().unwrap();
    assert!(message.contains("two objects with the name `tests/gear`"));

    // the first one stays
    let mut file = SceneFile::new();
    file.add("gear", gear()).unwrap();
    let opened = file.open(&registry).unwrap();
    assert!(opened.get::<VItem>("gear") == Some(gear().into()));
}

/// What a file writes, it can read: there is no `null` for a size that is not a number.
#[test]
fn a_size_that_is_not_finite_is_not_written() {
    // each point is finite, but not the distance between them
    let mut large = gear();
    large.radius = f32::MAX;
    let file = comes_back(large);
    assert_eq!(file.objects[0].is.kind(), Some(Gear::NAME));
    assert_eq!(file.objects[0].is.seen, None);

    let mut infinite = gear();
    infinite.radius = f32::INFINITY;
    let e = SceneFile::new().add("gear", infinite).unwrap_err();
    assert_eq!(e.to_string(), "it has points that are not finite");
}

/// An item can still go through a `catch_unwind`, whatever it remembers.
#[test]
fn items_are_unwind_safe() {
    fn safe<T: UnwindSafe + RefUnwindSafe>(_: &T) {}
    safe(&Circle(1.0).build());
    safe(&VItem::from(gear()));
    safe(&VItem::from(Axes()));
}
