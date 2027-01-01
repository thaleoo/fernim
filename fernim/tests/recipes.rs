//! Titles, subtitles, captions, changing the words of a title, and numbered steps.
#![cfg(feature = "text")]

use fernim::core::timeline::Timeline;
use fernim::prelude::*;
use fernim::recipes::*;

/// The error allowed for a place, in units of the scene: a tenth of a pixel in 1080p.
const EPS: f32 = 1e-3;

const LONG: &str = "The derivative gives the slope that the tangent line has at every point";

const TANGENT: &str = "The tangent line touches the curve and has the same slope";

/// A first line that is much taller than its letters.
const TALL: &str = "$display(((a/b)/(c/d))/((a/b)/(c/d)))$ and more";

fn scene(width: u32, height: u32) -> Scene {
    Scene::new(SceneConfig {
        width,
        height,
        ..SceneConfig::default()
    })
}

fn hd() -> Scene {
    scene(1920, 1080)
}

#[track_caller]
fn assert_near(a: Vec3, b: Vec3, case: &str) {
    assert!(a.distance(b) < EPS, "{case}: {a} is not {b}");
}

#[track_caller]
fn assert_close(a: f32, b: f32, case: &str) {
    assert!((a - b).abs() < EPS, "{case}: {a} is not {b}");
}

/// The top of the capitals of the first line.
fn cap_top(t: &Text) -> f32 {
    t.baselines()[0].y + t.cap_height()
}

fn colors(t: &Text) -> Vec<Color> {
    let pieces = t.root().children.iter();
    pieces.map(|v| v.fill.paint.color()).collect()
}

/// Checks that `t` does not go into the margins at the sides.
#[track_caller]
fn assert_between_sides(sc: &Scene, t: &Text, case: &str) {
    let (lo, hi) = t.root().bounding_box().unwrap();
    let most = sc.frame().right().x - 0.4 + EPS;
    assert!(lo.x > -most && hi.x < most, "{case}: {lo} {hi}");
}

/// Checks that `t` is a margin away from the edges of the frame, but for what sticks out of
/// the capitals.
#[track_caller]
fn assert_inside(sc: &Scene, t: &Text, case: &str) {
    let margin = 0.4;
    let (lo, hi) = t.root().bounding_box().unwrap();
    let (min, max) = (sc.frame().corner(DL), sc.frame().corner(UR));
    let is_inside = lo.x > min.x + margin - EPS
        && hi.x < max.x - margin + EPS
        && lo.y > min.y + margin / 2.0 - EPS
        && hi.y < max.y - margin / 2.0 + EPS;
    assert!(is_inside, "{case}: {lo} {hi}");
}

/// The points of `a` are those of `b`.
#[track_caller]
fn assert_same_points(a: &Text, b: &Text, case: &str) {
    let (a, b) = (a.root().family(), b.root().family());
    assert_eq!(a.len(), b.len(), "{case}");
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.points.len(), b.points.len(), "{case}");
        for (p, q) in a.points.iter().zip(&b.points) {
            assert_near(*p, *q, case);
        }
    }
}

// ---- Titles ----

#[test]
fn the_title_is_inside_the_frame() {
    // a word wider than a vertical frame, and one formula much higher than the letters
    let formulas = "Sum $ sum_(i=0)^n (a/b)/(c/d) $";
    let sources = [
        "Curve",
        "Épée",
        LONG,
        "Electroencephalography",
        formulas,
        TALL,
    ];
    for (width, height) in [(1920, 1080), (1080, 1920), (1000, 1000)] {
        for source in sources {
            for (name, edge) in [
                ("UP", UP),
                ("UL", UL),
                ("UR", UR),
                ("DL", DL),
                ("DR", DR),
                ("DOWN", DOWN),
                ("LEFT", LEFT),
                ("RIGHT", RIGHT),
            ] {
                let case = format!("{source:?} at {name} in {width}x{height}");
                let mut sc = scene(width, height);
                let title = sc.add(Title(source).side(edge));
                let (t, frame) = (sc.get(title), sc.frame());
                assert_inside(&sc, t, &case);
                assert_eq!(t.root().placement, Some(Placement::Screen));
                // it goes to its edge
                let drawn = t.root().edge(edge);
                let corner = frame.corner(edge);
                if edge.x != 0.0 {
                    let gap = (corner.x - drawn.x).abs();
                    assert_close(gap, 0.4, &case);
                } else {
                    assert_close(drawn.x, 0.0, &case);
                }
                if edge.y > 0.0 && source != TALL {
                    assert_close(corner.y - cap_top(t), 0.4, &case);
                } else if edge.y < 0.0 {
                    assert_close(drawn.y - corner.y, 0.4, &case);
                }
            }
        }
    }
    // the long one takes several lines, and is not smaller for it
    let mut sc = scene(1080, 1920);
    let [long, short] = [LONG, "Curve"].map(|source| sc.add(Title(source)));
    assert!(sc.get(long).baselines().len() > 2);
    let caps = [long, short].map(|t| sc.get(t).cap_height());
    assert_close(caps[0], caps[1], "size");
}

#[test]
fn titles_share_their_height() {
    for edge in [UP, UL, UR] {
        let mut sc = hd();
        let titles = ["Curve", "Jalapeño", "née", "Épée"].map(|s| sc.add(Title(s).side(edge)));
        let y = titles.map(|t| sc.get(t).baselines()[0].y);
        assert!(y.iter().all(|v| (v - y[0]).abs() < EPS), "{y:?}");
    }
}

#[test]
fn the_theme_dresses_what_comes_after() {
    let mut sc = hd();
    let before = sc.add(Title("Curve"));
    let theme = Theme().color(YELLOW).muted(GREEN).background(BLACK);
    let theme = theme
        .title_size(60.0)
        .subtitle_size(30.0)
        .caption_size(20.0);
    sc.set_theme(theme.margin(0.6).font("Libertinus Serif"));
    let title = sc.add(Title("Curve"));
    let subtitle = sc.add(Subtitle("Curve", title));
    let caption = sc.add(Caption("Curve", ORIGIN));

    let cap = |size: f32, font: &str| Text("Curve").font_size(size).font(font).cap_height();
    let font = "Libertinus Serif";
    for (h, size, color) in [
        (title, 60.0, YELLOW),
        (subtitle, 30.0, GREEN),
        (caption, 20.0, GREEN),
    ] {
        let t = sc.get(h);
        assert_eq!(colors(t), [color; 5]);
        assert_close(t.cap_height(), cap(size, font), "size");
    }
    assert_close(cap_top(sc.get(title)), 4.0 - 0.6, "margin");
    // the outline is that of the background, and only on the screen
    let backdrop = |h: Handle<Text>| sc.get(h).root().children[0].backdrop.clone();
    assert_eq!(backdrop(title), Some(Stroke::new(BLACK, 12.0)));
    assert_eq!(backdrop(subtitle), Some(Stroke::new(BLACK, 12.0)));
    assert_eq!(backdrop(caption), None);

    // what was there is as it was
    let t = sc.get(before);
    assert_eq!(colors(t), [WHITE; 5]);
    assert_eq!(backdrop(before), Some(Stroke::new(BACKGROUND, 12.0)));
    assert_close(t.cap_height(), cap(52.0, "New Computer Modern"), "before");
}

#[test]
fn the_theme_is_that_of_when_it_is_added() {
    let mut sc = hd();
    let title = Title("Curve");
    let caption = Caption("Curve", ORIGIN);
    sc.set_theme(Theme().color(RED).muted(GREEN).background(BLACK));
    let (title, caption) = (sc.add(title), sc.add(caption));
    assert_eq!(colors(sc.get(title)), [RED; 5]);
    assert_eq!(colors(sc.get(caption)), [GREEN; 5]);
    let backdrop = sc.get(title).root().children[0].backdrop.clone();
    assert_eq!(backdrop, Some(Stroke::new(BLACK, 12.0)));
}

#[test]
fn one_setting_wins_over_the_theme() {
    let mut sc = hd();
    sc.set_theme(Theme().color(YELLOW).muted(YELLOW).font("DejaVu Sans Mono"));
    let font = "Libertinus Serif";
    let title = sc.add(Title("Curve").color(RED).font(font).font_size(70.0));
    let subtitle = Subtitle("Curve", title).color(RED).font(font);
    let subtitle = sc.add(subtitle.font_size(70.0));
    let caption = Caption("Curve", ORIGIN).color(RED).font(font);
    let caption = sc.add(caption.font_size(70.0));
    let cap = Text("Curve").font(font).font_size(70.0).cap_height();
    for h in [title, subtitle, caption] {
        assert_eq!(colors(sc.get(h)), [RED; 5]);
        assert_close(sc.get(h).cap_height(), cap, "size");
    }
    // the rest is that of the theme
    let title = sc.add(Title("Curve").color(RED));
    let cap = Text("Curve").font("DejaVu Sans Mono").font_size(52.0);
    assert_close(sc.get(title).cap_height(), cap.cap_height(), "theme");
}

#[test]
fn title_and_subtitle_stay_when_the_camera_moves() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    sc.add(Subtitle("Jalapeño", title));
    sc.add(Caption("below", ORIGIN));
    sc.play(sc.camera().anim().zoom(2.0).shift(RIGHT));
    let tl = sc.finish();
    // where the letters are seen, without the roots of the texts
    let seen = |t: f32| -> Vec<Vec3> {
        let frame = tl.frame_at(t).unwrap();
        let letters = frame.items.iter().filter(|v| !v.points.is_empty());
        let see = |v: &VItem| match v.placement {
            Some(Placement::Screen) => v.center(),
            _ => frame.camera.project(v.center()).unwrap(),
        };
        letters.map(see).collect()
    };
    let (before, after) = (seen(0.0), seen(1.0));
    assert!(before.len() > 11);
    // only the letters of the caption
    let moved = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a.distance(**b) > EPS);
    assert_eq!(moved.count(), Text("below").piece_count());
}

#[test]
fn an_empty_title() {
    for edge in [UP, UL, UR] {
        for source in ["", "  "] {
            let mut sc = hd();
            let title = sc.add(Title(source).side(edge));
            let subtitle = sc.add(Subtitle(source, title));
            let caption = sc.add(Caption(source, ORIGIN));
            for h in [title, subtitle, caption] {
                assert_eq!(sc.get(h).piece_count(), 0);
            }
            // each one keeps its place for the words that come later
            sc.play((
                title.retitle("Curve"),
                subtitle.retitle("Jalapeño"),
                caption.retitle("née"),
            ));
            let same = sc.add(Title("Curve").side(edge));
            assert_same_points(sc.get(title), sc.get(same), "title");
            assert_eq!(sc.get(title).root().placement, Some(Placement::Screen));
            let same = sc.add(Subtitle("Jalapeño", same));
            assert_same_points(sc.get(subtitle), sc.get(same), "subtitle");
            let same = sc.add(Caption("née", ORIGIN));
            assert_same_points(sc.get(caption), sc.get(same), "caption");
        }
    }
}

#[test]
fn a_font_that_does_not_exist() {
    let panic = std::panic::catch_unwind(|| {
        let mut sc = hd();
        sc.set_theme(Theme().font("No Such Font"));
        sc.add(Title("Curve"));
    });
    let wanted = fernim::text::TextError::UnknownFont("No Such Font".into()).to_string();
    assert_eq!(*panic.unwrap_err().downcast::<String>().unwrap(), wanted);
}

// ---- Subtitles ----

#[test]
fn the_subtitle_follows_the_side_of_the_title() {
    let formula = "Sum $ sum_(i=0)^n (a/b)/(c/d) $";
    let titles = ["Curve", "Jalapeño", "One \\ piñata", LONG, formula];
    for (width, height) in [(1920, 1080), (1080, 1920)] {
        for source in titles {
            for (edge, name) in [(UP, "UP"), (UL, "UL"), (UR, "UR")] {
                for words in ["née", "Épée", LONG, TALL] {
                    let case = format!("{words:?} under {source:?} at {name}, {width}");
                    let mut sc = scene(width, height);
                    let title = sc.add(Title(source).side(edge));
                    let subtitle = sc.add(Subtitle(words, title));
                    let (t, s) = (sc.get(title), sc.get(subtitle));
                    assert_between_sides(&sc, s, &case);
                    assert!(s.root().top().y < t.root().bottom().y, "{case}");
                    // that side of the last line
                    let last = *t.baselines().last().unwrap();
                    assert_close(s.root().edge(edge).x, last.x, &case);
                    // each line too, so its own side stays when its words change
                    let first = s.baselines()[0];
                    assert!((first.x - last.x).abs() < 0.03, "{case}");
                }
            }
        }
    }
}

#[test]
fn subtitles_share_their_height() {
    let mut sc = hd();
    let y = ["Curve", "Jalapeño"].map(|title| {
        let title = sc.add(Title(title));
        ["née", "Épée"].map(|s| {
            let s = sc.add(Subtitle(s, title));
            sc.get(s).baselines()[0].y
        })
    });
    let y = y.concat();
    assert!(y.iter().all(|v| (v - y[0]).abs() < EPS), "{y:?}");
}

#[test]
fn a_subtitle_goes_where_the_title_is() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    sc.play(title.anim().scale(0.6).move_to((-5.5, 2.0)));
    let subtitle = sc.add(Subtitle(LONG, title));
    let (t, s) = (sc.get(title), sc.get(subtitle));
    assert_close(s.root().center().x, -5.5, "center");
    assert!(s.root().top().y < t.root().bottom().y);
    assert!(s.root().top().y > t.root().bottom().y - 0.3);
    assert_inside(&sc, s, "moved");
}

#[test]
fn a_subtitle_near_an_edge() {
    for (width, height) in FORMATS {
        let mut sc = scene(width, height);
        let title = sc.add(Title("One"));
        let most = sc.frame().width() / 2.0 - 0.1;
        for i in 0..=(most / 0.1) as usize {
            for x in [0.1 * i as f32, -0.1 * i as f32] {
                sc.set(title, |t| {
                    t.root_mut().move_to((x, 2.0));
                });
                let subtitle = sc.add(Subtitle("The chain rule", title));
                assert_between_sides(&sc, sc.get(subtitle), &format!("{x} in {width}"));
            }
        }
    }
}

#[test]
fn a_subtitle_of_an_emptied_title() {
    for edge in [UP, UL, UR] {
        let mut sc = hd();
        let title = sc.add(Title("Curve").side(edge));
        let before = sc.add(Subtitle("Jalapeño", title));
        sc.play(title.retitle(""));
        let after = sc.add(Subtitle("Jalapeño", title));
        let (a, b) = (sc.get(before), sc.get(after));
        assert_near(a.baselines()[0], b.baselines()[0], "emptied");
    }
}

#[test]
fn a_subtitle_of_a_turned_title() {
    let mut sc = hd();
    let title = sc.add(Title("One curve"));
    sc.play(title.anim().move_to(UP).rotate(0.4));
    let subtitle = sc.add(Subtitle("Jalapeño", title));
    let (t, s) = (sc.get(title), sc.get(subtitle));
    // upright, and under all of it
    assert!(s.root().top().y < t.root().bottom().y);
    assert!(s.root().top().y > t.root().bottom().y - 0.3);
    assert_close(s.root().center().x, t.baselines()[0].x, "middle");
    let flat = Text("Jalapeño").font_size(36.0);
    assert_close(s.root().width(), flat.root().width(), "upright");
}

#[test]
fn a_subtitle_of_a_title_near_a_quarter_turn() {
    for edge in [UL, UR] {
        let mut x = [0.0; 2];
        for (x, by) in x.iter_mut().zip([-0.02, 0.02]) {
            let mut sc = hd();
            let title = sc.add(Title("One curve").side(edge));
            sc.set(title, |t| {
                t.root_mut().move_to(UP).rotate_about(PI / 2.0 + by, UP);
            });
            let subtitle = sc.add(Subtitle("Jalapeño", title));
            let (t, s) = (sc.get(title), sc.get(subtitle));
            *x = s.root().center().x;
            assert_close(*x, t.baselines()[0].x, "middle");
        }
        // little turns make little difference
        assert!((x[0] - x[1]).abs() < 0.1, "{x:?}");
    }
}

// ---- Captions ----

#[test]
fn a_caption_next_to_anything() {
    let mut sc = hd();
    let square = Square(2.0).shift(RIGHT * 2.0);
    let h = sc.add(square.clone());
    let group = sc.add(vgroup![Circle(1.0), square.clone()]);
    let axes = sc.add(Axes());
    let origin = sc.get(axes).c2p(1.0, 1.0);
    let (bottom, top) = (square.bottom(), square.top());
    let cases = [
        ("handle", Caption("Here", h), bottom, top),
        ("part", Caption("Here", group.part(&[1])), bottom, top),
        ("item", Caption("Here", &square), bottom, top),
        ("point", Caption("Here", (1.0, 2.0)), UR + UP, UR + UP),
        (
            "coordinates",
            Caption("Here", axes.at(1.0, 1.0)),
            origin,
            origin,
        ),
    ];
    for (name, caption, bottom, top) in cases {
        let below = sc.add(caption.clone());
        let t = sc.get(below);
        assert_close(cap_top(t), bottom.y - 0.25, name);
        assert_close(t.root().center().x, bottom.x, name);
        assert_eq!(t.root().placement, None, "{name}");
        let above = sc.add(caption.side(UP).buff(0.5));
        let t = sc.get(above);
        assert_close(t.baselines()[0].y, top.y + 0.5, name);
        assert_close(t.root().center().x, top.x, name);
    }
    // as a new item of an animation
    sc.play((FadeIn(Caption("Here", &square)), Write(Title("Here"))));
}

#[test]
fn captions_share_their_height() {
    let mut sc = hd();
    for side in [DOWN, UP, LEFT, RIGHT, DR] {
        let y = ["Here", "goat", "Épée"].map(|s| {
            let caption = sc.add(Caption(s, &Square(2.0)).side(side));
            sc.get(caption).baselines()[0].y
        });
        assert!(y.iter().all(|v| (v - y[0]).abs() < EPS), "{side}: {y:?}");
    }
}

#[test]
fn a_caption_on_each_side() {
    let mut sc = hd();
    // of any length: only where it points to counts
    for side in [LEFT, RIGHT * 3.0, DL, UR * 0.5] {
        let caption = sc.add(Caption("One \\ piñata", &Square(2.0)).side(side));
        let t = sc.get(caption);
        let (inner, sign) = (t.root().edge(-side.signum()), side.x.signum());
        assert_close(inner.x, sign * 1.25, "side");
        // it stays by that side when its words change
        let before = t.baselines()[0];
        assert!((before.x - inner.x).abs() < 0.03);
        if side.y == 0.0 {
            let last = t.baselines()[1].y;
            assert_close(cap_top(t) + last, 0.0, "middle");
        }
    }
    // a formula does not go over the figure
    let below = sc.add(Caption(TALL, &Square(2.0)));
    assert!(sc.get(below).root().top().y < -1.1);
    let above = sc.add(Caption(TALL, &Square(2.0)).side(UP));
    assert!(sc.get(above).root().bottom().y > 1.1);
    // at the depth of the figure
    let caption = sc.add(Caption("Here", &Square(2.0).shift(OUT)));
    assert_close(sc.get(caption).root().center().z, 1.0, "depth");
}

#[test]
fn a_caption_wraps_inside_the_frame() {
    for (width, height) in [(1920, 1080), (1080, 1920)] {
        for x in [0.0, 0.8, -1.2] {
            for words in [LONG, "Electroencephalography"] {
                let case = format!("{words:?} at {x} in {width}");
                let mut sc = scene(width, height);
                let caption = sc.add(Caption(words, &Square(1.0).shift(RIGHT * x)));
                assert_between_sides(&sc, sc.get(caption), &case);
                // it is under the figure if there is room for a few words
                if sc.frame().width() / 2.0 - 0.4 - x.abs() > 0.75 {
                    assert_close(sc.get(caption).root().center().x, x, &case);
                }
            }
        }
    }
    // out of the frame there is no room to go by
    let mut sc = hd();
    let far = sc.add(Caption("One curve", RIGHT * 20.0));
    assert_eq!(sc.get(far).baselines().len(), 1);
    assert_close(
        sc.get(far).cap_height(),
        Text("x").font_size(32.0).cap_height(),
        "far",
    );
}

const FORMATS: [(u32, u32); 3] = [(1920, 1080), (1080, 1920), (1000, 1000)];

#[test]
fn a_caption_near_an_edge() {
    let words = "One parabola";
    let size = Text("x").font_size(32.0).cap_height();
    for (width, height) in FORMATS {
        let mut sc = scene(width, height);
        // from the middle until the figure touches the edge
        let most = sc.frame().width() / 2.0 - 0.5;
        for (y, side) in [(0.0, DOWN), (0.0, UP), (3.4, DOWN), (-3.4, UP)] {
            for sign in [-1.0, 1.0] {
                let mut last: Option<f32> = None;
                for i in 0..=(most / 0.1) as usize {
                    let x = sign * 0.1 * i as f32;
                    let case = format!("({x}, {y}) towards {side} in {width}x{height}");
                    let square = Square(1.0).move_to((x, y));
                    let caption = sc.add(Caption(words, &square).side(side));
                    let t = sc.get(caption);
                    assert_inside(&sc, t, &case);
                    // it goes little by little, with the same size, a word in each line at least
                    assert!(t.baselines().len() <= 2, "{case}");
                    assert_close(t.cap_height(), size, &case);
                    let now = t.root().center().x;
                    let step = last.map_or(0.0, |last| (now - last).abs());
                    assert!(step < 0.12, "{case}: {step}");
                    assert!(now.abs() < x.abs() + 0.02, "{case}: {now}");
                    last = Some(now);
                }
                // with more words, and in the corner
                let x = sign * most;
                let caption = Caption(LONG, &Square(1.0).move_to((x, y))).side(side);
                let caption = sc.add(caption);
                assert_between_sides(&sc, sc.get(caption), "long");
                assert!(sc.get(caption).root().width() > 1.0);
            }
        }
        // towards a corner of the figure, as under it
        for side in [UL, UR, DL, DR] {
            let square = Square(1.0).move_to((side.x * most, 0.0));
            let caption = sc.add(Caption(words, &square).side(side));
            assert_inside(&sc, sc.get(caption), "corner");
            assert_close(sc.get(caption).cap_height(), size, "corner");
        }
    }
}

#[test]
fn captions_of_two_figures_side_by_side() {
    let mut sc = scene(1080, 1920);
    let [left, right] = [-1.1, 1.1].map(|x| {
        let square = Square(1.4).shift(RIGHT * x);
        sc.add(Caption("One parabola", &square))
    });
    for h in [left, right] {
        assert_inside(&sc, sc.get(h), "one of two");
        assert_close(
            sc.get(h).cap_height(),
            Text("x").font_size(32.0).cap_height(),
            "size",
        );
    }
    let gap = sc.get(right).root().left().x - sc.get(left).root().right().x;
    assert!(gap > 0.3, "{gap}");
}

#[test]
fn a_caption_in_a_very_narrow_frame() {
    // 2.25 units wide
    let mut sc = scene(540, 1920);
    for x in [0.0, 0.5] {
        let caption = sc.add(Caption(LONG, &Square(1.0).shift(RIGHT * x)));
        assert_between_sides(&sc, sc.get(caption), "narrow");
    }
}

#[test]
fn a_caption_at_the_side_of_a_wide_figure() {
    for (width, height) in FORMATS {
        for side in [LEFT, RIGHT] {
            let mut sc = scene(width, height);
            let most = sc.frame().width();
            for i in 1..=(most / 0.1) as usize {
                let figure = Rectangle(0.1 * i as f32, 2.0);
                for words in ["One parabola", "Here"] {
                    let case = format!("{words:?}, {i} towards {side} in {width}x{height}");
                    let caption = sc.add(Caption(words, &figure).side(side));
                    let t = sc.get(caption);
                    assert_inside(&sc, t, &case);
                    // next to the figure while there is a unit for it
                    let room = most / 2.0 - 0.4 - 0.05 * i as f32 - 0.25;
                    let inner = t.root().edge(-side).x.abs();
                    if room > 1.0 {
                        // a word can be 1% wider than its line
                        let gap = inner - 0.05 * i as f32;
                        assert!((gap - 0.25).abs() < 0.02, "{case}: {gap}");
                    } else if words == "One parabola" {
                        assert!(t.root().width() > 0.8, "{case}");
                    }
                }
            }
            // as wide as the frame, and wider: then its side is not in the frame
            let caption = sc.add(Caption("Here", &Rectangle(most, 2.0)).side(side));
            assert_inside(&sc, sc.get(caption), "whole");
            let caption = sc.add(Caption("Here", &Rectangle(most + 1.0, 2.0)).side(side));
            let inner = sc.get(caption).root().edge(-side).x.abs();
            assert_close(inner, (most + 1.0) / 2.0 + 0.25, "wider");
        }
    }
    // the default axes
    let mut sc = hd();
    let axes = sc.add(Axes());
    for side in [LEFT, RIGHT] {
        let caption = sc.add(Caption("One parabola", axes).side(side));
        assert_inside(&sc, sc.get(caption), "axes");
    }
}

#[test]
fn a_caption_when_the_camera_has_moved() {
    let square = Square(1.0).move_to((6.5, 0.0));
    let beside = || Caption("One parabola", &square).side(RIGHT);
    let below = || Caption(LONG, &square);
    let mut sc = hd();
    let camera = sc.camera();
    let before = sc.add(beside());
    sc.play(camera.anim().shift(RIGHT * 7.0));
    let caption = sc.add(beside());
    let t = sc.get(caption);
    assert_close(t.root().left().x, 7.25, "beside");
    assert_eq!(t.baselines().len(), 1);
    let caption = sc.add(below());
    let t = sc.get(caption);
    assert_close(t.root().center().x, 6.5, "below");
    assert!(t.root().width() > 5.0);
    // what is fixed goes by the frame wherever the camera is
    let fixed = sc.add(beside().fixed());
    assert_same_points(sc.get(fixed), sc.get(before), "fixed");
    // and so does the rest once the camera is back, but for the rounding
    sc.play(camera.anim().zoom(1.7).shift(LEFT * 0.7));
    sc.play(camera.anim().zoom(1.0 / 1.7).shift(LEFT * 6.3));
    let after = sc.add(beside());
    assert_same_points(sc.get(after), sc.get(before), "back");
}

#[test]
fn a_caption_of_what_is_fixed() {
    let mut sc = hd();
    let badge = sc.add(Square(1.0).to_edge(DR, 1.0).fixed());
    let caption = sc.add(Caption("Here", badge).fixed());
    assert_eq!(sc.get(caption).root().placement, Some(Placement::Screen));
    let same = sc.add(Caption("Here", badge));
    assert_same_points(sc.get(caption), sc.get(same), "place");
}

// ---- retitle ----

#[test]
fn retitle_keeps_the_variable() {
    let mut sc = hd();
    let title = Title("The derivative").on(&mut sc);
    sc.play(Write(title));
    let start = sc.time();
    let line = sc.get(title).baselines()[0];
    sc.play(title.retitle("The tangent line"));
    assert_close(sc.time() - start, 0.6, "duration");
    let t = sc.get(title);
    assert_eq!(t.source(), "The tangent line");
    assert_near(t.baselines()[0], line, "baseline");
    assert_eq!(colors(t), [WHITE; 14]);
    assert!(t.root().children.iter().all(|v| v.fill.opacity == 1.0));
    sc.play(title.select("tangent").anim().color(YELLOW));
    assert_eq!(colors(sc.get(title))[3..10], [YELLOW; 7]);

    // it is that of a title that had those words from the start
    let same = sc.add(Title("The tangent line"));
    assert_same_points(sc.get(title), sc.get(same), "same");
}

#[test]
fn retitle_fades_one_after_the_other() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    sc.play(title.retitle("Jalapeño").duration(2.0).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    for (t, words, opacity) in [
        (0.0, "Curve", 1.0),
        (0.25, "Curve", 0.75),
        (0.75, "Curve", 0.25),
        (1.25, "Jalapeño", 0.25),
        (1.75, "Jalapeño", 0.75),
        (2.0, "Jalapeño", 1.0),
        (2.5, "Jalapeño", 1.0),
    ] {
        let seen = tl.eval_item(title, t).unwrap();
        assert_eq!(seen.source(), words, "{t}");
        for v in &seen.root().children {
            assert_close(v.fill.opacity, opacity, "fill");
            let backdrop = v.backdrop.as_ref().unwrap();
            assert_close(backdrop.paint.color().3, opacity, "backdrop");
        }
    }
    // nothing is seen when the words change
    let seen = tl.eval_item(title, 1.0).unwrap();
    assert!(seen.root().children.iter().all(|v| v.fill.opacity < EPS));
}

#[test]
fn retitle_of_a_moved_title() {
    for edge in [UP, UL, UR] {
        let mut sc = hd();
        let title = sc.add(Title("Curve").side(edge));
        let cap = sc.get(title).cap_height();
        let to = title.anim().scale(0.6).move_to((2.0, -1.0)).color(RED);
        sc.play(to.rotate(0.3));
        let line = sc.get(title).baselines()[0];
        sc.play(title.retitle("Jalapeño two").rate(linear));
        let t = sc.get(title);
        assert_eq!(colors(t), [RED; 11]);
        assert_close(t.cap_height(), 0.6 * cap, "size");
        let tl = sc.finish();
        for i in 0..=60 {
            let seen = tl.eval_item(title, 1.0 + 0.01 * i as f32).unwrap();
            assert_near(seen.baselines()[0], line, "place");
            assert_close(seen.cap_height(), 0.6 * cap, "size");
        }
    }
}

#[test]
fn retitle_of_any_text() {
    let mut sc = hd();
    let axes = sc.add(Axes());
    let caption = sc.add(Caption("One parabola", axes));
    let line = sc.get(caption).baselines()[0];
    sc.play(caption.retitle("Other"));
    assert_near(sc.get(caption).baselines()[0], line, "caption");
    let label = sc.add(Text("a").facing().pin(axes.at(2.0, 1.0)));
    sc.play(label.retitle("b").duration(0.0));
    assert_eq!(sc.get(label).source(), "b");
    assert_eq!(sc.get(label).root().placement, Some(Placement::Facing));
    // it goes on with the axes, also if they had moved it
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    let line = sc.get(label).baselines()[0];
    sc.play(label.retitle("d"));
    assert_near(sc.get(label).baselines()[0], line, "moved");
    let line = sc.get(label).baselines()[0];
    sc.play((axes.anim().shift(UP), label.retitle("c")));
    assert_near(sc.get(label).baselines()[0], line + UP, "linked");
}

#[test]
fn retitle_under_an_updater() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    let line = sc.get(title).baselines()[0];
    let down = sc.add(ValueTracker(0.0));
    sc.always(title, move |t, cx| {
        t.root_mut().shift(DOWN * cx.value(down));
    });
    sc.play((
        title.retitle("Jalapeño").duration(1.0),
        down.anim().value(2.0).rate(linear),
    ));
    assert_near(sc.get(title).baselines()[0], line + DOWN * 2.0, "end");
    let tl = sc.finish();
    for (t, words) in [(0.25, "Curve"), (0.75, "Jalapeño")] {
        let seen = tl.eval_item(title, t).unwrap();
        assert_eq!(seen.source(), words);
        assert_near(seen.baselines()[0], line + DOWN * 2.0 * t, words);
    }
}

#[test]
fn two_retitles_in_a_succession() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    let line = sc.get(title).baselines()[0];
    sc.play(Succession((
        title.retitle("Jalapeño"),
        title.anim().scale(0.5),
        title.retitle("Ratio"),
    )));
    let t = sc.get(title);
    assert_eq!((t.source(), colors(t)), ("Ratio", vec![WHITE; 5]));
    let cap = Text("x").font_size(52.0).cap_height();
    assert_close(t.cap_height(), 0.5 * cap, "size");
    let tl = sc.finish();
    let words = |t: f32| tl.eval_item(title, t).unwrap().source().to_owned();
    let seen = [0.1, 0.5, 1.0, 1.7, 2.1].map(words);
    assert_eq!(seen, ["Curve", "Jalapeño", "Jalapeño", "Jalapeño", "Ratio"]);
    let seen = tl.eval_item(title, 0.6).unwrap();
    assert_near(seen.baselines()[0], line, "first");
}

#[test]
fn retitle_in_a_stretched_group() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    let square = sc.add(Square(1.0));
    let group = (
        title.retitle("Jalapeño"),
        square.anim().shift(UP).duration(0.6),
    );
    sc.play(group.duration(7.0 / 3.0));
    let tl = sc.finish();
    let words = |t: f32| tl.eval_item(title, t).unwrap().source().to_owned();
    assert_eq!([1.1, 1.2].map(words), ["Curve", "Jalapeño"]);
}

#[test]
fn retitle_of_a_hidden_title() {
    let mut sc = hd();
    let title = Title("Curve").on(&mut sc);
    sc.play(title.retitle("Jalapeño").duration(1.0));
    sc.play(FadeOut(title));
    sc.play(title.retitle("Ratio").duration(1.0));
    sc.wait(1.0);
    assert_eq!(colors(sc.get(title)), [WHITE; 5]);
    let tl = sc.finish();
    for (from, words) in [(0.0, "Jalapeño"), (2.0, "Ratio")] {
        for t in [0.0, 0.2, 0.45] {
            assert!(tl.eval_item(title, from + t).is_none(), "{words} {t}");
        }
        let seen = tl.eval_item(title, from + 0.75).unwrap();
        assert_eq!(seen.source(), words);
    }
    let seen = tl.eval_item(title, 3.5).unwrap();
    assert!(seen.root().children.iter().all(|v| v.fill.opacity == 1.0));
}

#[test]
fn retitle_of_a_faint_title() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    sc.set(title, |t| {
        t.root_mut().scale_opacity(0.4);
    });
    sc.play(title.retitle("Ratio"));
    assert_eq!(sc.get(title).source(), "Ratio");
    let is_faint = |v: &VItem| (v.fill.opacity - 0.4).abs() < EPS;
    assert!(sc.get(title).root().children.iter().all(is_faint));
}

#[test]
fn retitle_at_the_bottom_with_more_lines() {
    for (width, height) in FORMATS {
        for (name, edge) in [("DOWN", DOWN), ("DL", DL), ("DR", DR)] {
            for words in [TANGENT, LONG, "One \\ $ sum_(i=0)^n (a/b)/(c/d) $"] {
                let case = format!("{words:?} at {name} in {width}x{height}");
                let mut sc = scene(width, height);
                let title = sc.add(Title("The derivative").side(edge));
                let line = sc.get(title).baselines()[0];
                sc.play(title.retitle(words));
                let same = sc.add(Title(words).side(edge));
                let t = sc.get(title);
                assert!(t.baselines().len() > 1, "{case}");
                // a letter of another line may stick out a little at the side
                let most = sc.frame().right().x - 0.38;
                let (lo, hi) = t.root().bounding_box().unwrap();
                assert!(lo.x > -most && hi.x < most, "{case}: {lo} {hi}");
                // at the height of a new one
                let height = sc.get(same).baselines()[0].y;
                assert_close(t.baselines()[0].y, height, &case);
                assert_close(t.root().bottom().y, -3.6, &case);
                // only up
                assert_close(t.baselines()[0].x, line.x, &case);
                assert!(t.baselines()[0].y > line.y + 0.5, "{case}");
            }
        }
    }
}

#[test]
fn retitle_at_the_bottom_with_the_same_lines() {
    for (width, height) in FORMATS {
        let mut sc = scene(width, height);
        let title = sc.add(Title("Curve").side(DOWN));
        let line = sc.get(title).baselines()[0];
        for words in ["Jalapeño", "née", "$f(x)$", "$x_1^2$", "Épée", "Curve"] {
            sc.play(title.retitle(words));
            assert_near(sc.get(title).baselines()[0], line, words);
        }
        // nearer to the edge than the margin
        sc.play(title.anim().shift(DOWN * 0.35));
        for words in ["Jalapeño", "Curve", "", "goat"] {
            sc.play(title.retitle(words));
        }
        let near = sc.get(title).baselines()[0];
        assert_near(near, line + DOWN * 0.35, "near");
        // with one line more it has the margin of the others
        sc.play(title.retitle(TANGENT));
        assert_inside(&sc, sc.get(title), "near");
        assert_close(sc.get(title).root().bottom().y, -3.6, "near");
    }
}

#[test]
fn retitle_back_to_fewer_lines() {
    let mut sc = hd();
    let title = sc.add(Title("The derivative").side(DOWN));
    sc.play(title.retitle("One \\ two \\ and three"));
    let line = sc.get(title).baselines()[0];
    for words in [
        "One \\ two",
        "",
        "The derivative",
        "One \\ two \\ and three",
    ] {
        sc.play(title.retitle(words));
        if let Some(now) = sc.get(title).baselines().first() {
            assert_near(*now, line, words);
        }
    }
    // a formula lower than the letters
    let title = sc.add(Title("Curve").side(DOWN));
    sc.play(title.retitle("$display((a/b)/(c/d))$"));
    assert_close(sc.get(title).root().bottom().y, -3.6, "formula");
    // from no words at all
    let title = sc.add(Title("").side(DOWN));
    sc.play(title.retitle(LONG));
    assert_close(sc.get(title).root().bottom().y, -3.6, "empty");
}

#[test]
fn growing_retitles_in_a_succession() {
    let mut sc = hd();
    let title = sc.add(Title("Curve").side(DOWN));
    let first = sc.get(title).baselines()[0];
    let (two, three) = ("One \\ two", "One \\ two \\ and three");
    sc.play(Succession((title.retitle(two), title.retitle(three))));
    let same = [two, three].map(|words| {
        let same = sc.add(Title(words).side(DOWN));
        first.with_y(sc.get(same).baselines()[0].y)
    });
    assert_near(sc.get(title).baselines()[0], same[1], "end");
    let tl = sc.finish();
    // each one is still while it is seen
    for (t, line) in [
        (0.0, first),
        (0.29, first),
        (0.31, same[0]),
        (0.59, same[0]),
        (0.89, same[0]),
        (0.91, same[1]),
        (1.19, same[1]),
    ] {
        let seen = tl.eval_item(title, t).unwrap();
        assert_near(seen.baselines()[0], line, &format!("{t}"));
    }
}

#[test]
fn retitle_of_a_turned_title_at_the_bottom() {
    for (width, height) in FORMATS {
        for turn in [0.2, -0.2, PI / 2.0, -PI / 2.0, PI] {
            let case = format!("{turn} in {width}x{height}");
            let mut sc = scene(width, height);
            let title = sc.add(Title("Curve"));
            sc.set(title, |t| {
                let root = t.root_mut();
                root.scale_about(0.6, ORIGIN).rotate_about(turn, ORIGIN);
                root.shift(DOWN * (3.6 + root.bottom().y));
            });
            let line = sc.get(title).baselines()[0];
            let cap = sc.get(title).cap_height();
            // shorter
            sc.play(title.retitle("one"));
            assert_near(sc.get(title).baselines()[0], line, &case);
            sc.play(title.retitle("The chain \\ rule"));
            let t = sc.get(title);
            let bottom = t.root().bottom().y;
            assert!(bottom > -3.6 - EPS, "{case}: {bottom}");
            assert_close(t.cap_height(), cap, &case);
            let now = t.baselines()[0];
            assert_close(now.x, line.x, &case);
            // upside down the lines go up
            if turn == PI {
                assert_near(now, line, &case);
            } else {
                assert_close(bottom, -3.6, &case);
            }
        }
    }
}

#[test]
fn retitle_with_more_lines_than_the_frame() {
    let many = ["One line"; 20].join(" \\ ");
    for (width, height) in FORMATS {
        for edge in [DOWN, UP, DL, UR] {
            let mut sc = scene(width, height);
            let title = sc.add(Title("Curve").side(edge));
            sc.play(title.retitle(&many));
            let t = sc.get(title);
            assert!(t.root().height() > 8.0);
            // its start is what is seen
            assert_close(cap_top(t), 3.6, "start");
        }
    }
}

#[test]
fn retitle_that_does_not_reach_the_bottom() {
    let mut sc = hd();
    let title = sc.add(Title("Curve"));
    for y in [3.8, 2.0, 0.0] {
        sc.set(title, |t| {
            t.root_mut().move_to((0.0, y));
        });
        let line = sc.get(title).baselines()[0];
        sc.play(title.retitle("One \\ two \\ three"));
        assert_near(sc.get(title).baselines()[0], line, "still");
        sc.play(title.retitle("Curve"));
    }
    // what moves with the camera, and what waits out of the frame
    let caption = sc.add(Caption("Curve", (0.0, -3.0)));
    let above = sc.add(Caption("Curve", (0.0, -3.0)).side(UP));
    let below = sc.add(Title("Curve"));
    let beside = sc.add(Title("Curve").side(DOWN));
    sc.set(below, |t| {
        t.root_mut().shift(DOWN * 8.0);
    });
    sc.set(beside, |t| {
        t.root_mut().shift(RIGHT * 10.0);
    });
    for h in [caption, above, below, beside] {
        let line = sc.get(h).baselines()[0];
        sc.play(h.retitle("One \\ two \\ three"));
        assert_near(sc.get(h).baselines()[0], line, "still");
    }
}

#[test]
fn retitle_at_the_bottom_has_the_margin_of_the_theme() {
    let mut sc = hd();
    sc.set_theme(Theme().margin(0.8));
    let title = sc.add(Title("Curve").side(DOWN));
    let label = sc.add(Text("Curve").to_edge(DOWN, 0.1).fixed());
    sc.play((title.retitle("One \\ two"), label.retitle("One \\ two")));
    for h in [title, label] {
        assert_close(sc.get(h).root().bottom().y, -3.2, "margin");
    }
}

// ---- Steps ----

const THREE: [&str; 3] = ["Take two points", "Bring them close", "Look at the slope"];

/// The points of `a` are those of `b`.
#[track_caller]
fn assert_same_list(a: &StepList, b: &StepList, case: &str) {
    let points = |l: &StepList| -> Vec<Vec3> {
        let family = l.root().family();
        family.iter().flat_map(|v| v.points.clone()).collect()
    };
    let (a, b) = (points(a), points(b));
    assert_eq!(a.len(), b.len(), "{case}");
    for (p, q) in a.iter().zip(&b) {
        assert_near(*p, *q, case);
    }
}

/// How much is seen of each step at `t`, if there is only `list` in the scene, or nothing if
/// it is hidden.
#[track_caller]
fn seen(tl: &Timeline, list: &StepList, t: f32) -> Vec<f32> {
    let frame = tl.frame_at(t).unwrap();
    let mut drawn = frame.items.iter().filter(|v| !v.points.is_empty());
    if drawn.clone().next().is_none() {
        return Vec::new();
    }
    let steps = list.root().children.iter().map(|step| {
        let count = step
            .family()
            .iter()
            .filter(|v| !v.points.is_empty())
            .count();
        let mut letters = drawn.by_ref().take(count).map(|v| v.fill.opacity);
        let first = letters.next().unwrap();
        assert!(letters.all(|k| k == first), "at {t}");
        first
    });
    steps.collect()
}

/// The box of the number `i`, from 0, and that of its words.
fn number_and_words(list: &StepList, i: usize) -> [(Vec3, Vec3); 2] {
    [0, 1].map(|part| {
        let part = &list.root().children[i].children[part];
        part.bounding_box().unwrap()
    })
}

/// Checks that the list is between the four margins of the frame.
#[track_caller]
fn assert_list_inside(sc: &Scene, list: &StepList, case: &str) {
    let (lo, hi) = list.root().bounding_box().unwrap();
    let most = sc.frame().corner(UR) - Vec3::new(0.4, 0.4, 0.0) + EPS;
    let is_inside = lo.x > -most.x && lo.y > -most.y && hi.x < most.x && hi.y < most.y;
    assert!(
        is_inside && lo.is_finite() && hi.is_finite(),
        "{case}: {lo} {hi}"
    );
}

/// Checks that each step is under the one before, without touching it.
#[track_caller]
fn assert_apart(list: &StepList, case: &str) {
    for pair in list.root().children.windows(2) {
        let gap = pair[0].bottom().y - pair[1].top().y;
        let digit = pair[0].children[0].children[0].height();
        assert!(gap > 0.4 * digit, "{case}: {gap}");
    }
}

#[test]
fn the_place_of_every_step_is_kept() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    let before = sc.get(steps).clone();
    assert_eq!(before.root().children.len(), 3);
    assert!(before.root().center().length() < EPS);
    for n in [1, 3] {
        sc.play(steps.step(n));
        assert_same_list(sc.get(steps), &before, "after");
    }
    let tl = sc.finish();
    for t in [0.0, 0.2, 0.5, 0.7, 1.0] {
        assert_same_list(&tl.eval_item(steps, t).unwrap(), &before, "during");
    }
}

#[test]
fn step_by_step() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.wait(1.0);
    sc.play(steps.step(1).rate(linear));
    assert_close(sc.time(), 1.5, "duration");
    sc.play(steps.step(2).rate(linear).duration(1.0));
    sc.play(steps.step(3).rate(linear));
    sc.wait(1.0);
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    assert!(seen(&tl, &list, 0.5).is_empty());
    for (t, opacities) in [
        (1.25, [0.5, 0.0, 0.0]),
        (1.5, [1.0, 0.0, 0.0]),
        (1.75, [1.0, 0.25, 0.0]),
        (2.5, [1.0, 1.0, 0.0]),
        (2.75, [1.0, 1.0, 0.5]),
        (3.5, [1.0, 1.0, 1.0]),
    ] {
        assert_eq!(seen(&tl, &list, t), opacities, "{t}");
    }
}

#[test]
fn several_steps_at_once() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(2).rate(linear));
    sc.wait(1.0);
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    assert_eq!(seen(&tl, &list, 0.25), [0.5, 0.5, 0.0]);
    assert_eq!(seen(&tl, &list, 1.0), [1.0, 1.0, 0.0]);
}

#[test]
fn back_to_the_first() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(3));
    sc.play(steps.step(1).rate(linear));
    sc.play(steps.step(2).rate(linear));
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    assert_eq!(seen(&tl, &list, 0.75), [1.0, 0.5, 0.5]);
    assert_eq!(seen(&tl, &list, 1.0), [1.0, 0.0, 0.0]);
    assert_eq!(seen(&tl, &list, 1.25), [1.0, 0.5, 0.0]);
}

#[test]
fn the_same_step_twice() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(2));
    sc.play(steps.step(2));
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    for i in 0..=10 {
        let t = 0.5 + 0.05 * i as f32;
        assert_eq!(seen(&tl, &list, t), [1.0, 1.0, 0.0], "{t}");
    }
}

#[test]
fn from_a_list_in_sight() {
    let mut sc = hd();
    let steps = sc.add(Steps(THREE));
    sc.wait(1.0);
    sc.play(steps.step(1).rate(linear).duration(1.0));
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    assert_eq!(seen(&tl, &list, 0.5), [1.0; 3]);
    for i in 0..=8 {
        let a = 0.125 * i as f32;
        assert_eq!(seen(&tl, &list, 1.0 + a), [1.0, 1.0 - a, 1.0 - a]);
    }
}

#[test]
fn all_at_once() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(FadeIn(steps).rate(linear));
    sc.wait(1.0);
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    assert_eq!(seen(&tl, &list, 0.5), [0.5; 3]);
    assert_eq!(seen(&tl, &list, 1.5), [1.0; 3]);

    let mut sc = hd();
    sc.play((FadeIn(Steps(["one"])), Write(Steps(["two"]))));
}

#[test]
fn steps_of_a_hidden_list() {
    let mut sc = hd();
    let steps = sc.add(Steps(THREE));
    sc.play(steps.step(2));
    sc.play(FadeOut(steps).duration(0.5).rate(linear));
    // none is seen, so all of them come in
    sc.play(steps.step(3).rate(linear));
    sc.play(steps.step(1));
    sc.play(Clear().rate(linear));
    sc.play(FadeIn(steps).rate(linear));
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    for (t, opacities) in [
        (0.75, vec![0.5, 0.5, 0.0]),
        (1.25, vec![0.5; 3]),
        (2.25, vec![0.5, 0.0, 0.0]),
        (2.5, vec![0.0; 3]),
        // as it was
        (3.0, vec![0.5, 0.0, 0.0]),
        (3.5, vec![1.0, 0.0, 0.0]),
    ] {
        let seen = seen(&tl, &list, t);
        assert_eq!(seen.len(), 3, "{t}");
        assert!(
            seen.iter()
                .zip(&opacities)
                .all(|(a, b)| (a - b).abs() < EPS),
            "{t}: {seen:?}"
        );
    }
}

#[test]
fn ten_steps_line_up() {
    // what hangs or sticks out does not count
    let sources = ["H", "Hg", "H $x^2$", "HÁ", "H"].repeat(2);
    let mut sc = hd();
    let steps = sc.add(Steps(sources));
    let list = sc.get(steps);
    assert_list_inside(&sc, list, "ten");
    let rows: Vec<[f32; 4]> = (0..10)
        .map(|i| {
            let [number, words] = number_and_words(list, i);
            let step = &list.root().children[i];
            let dot = step.children[0].children.last().unwrap();
            let h = &step.children[1].children[0];
            [number.1.x, words.0.x, dot.bottom().y, h.bottom().y]
        })
        .collect();
    let pitch = rows[0][3] - rows[1][3];
    for (i, [number, words, dot, h]) in rows.iter().enumerate() {
        assert_close(*number, rows[0][0], "numbers");
        assert_close(*words, rows[0][1], "words");
        assert!((dot - h).abs() < 0.01, "baseline of {i}: {dot} {h}");
        assert_close(rows[0][3] - h, pitch * i as f32, "pitch");
    }
    assert!(rows[0][0] + 0.1 < rows[0][1]);
    // "10." is wider, to the left
    let left = |i: usize| number_and_words(list, i)[0].0.x;
    assert!(left(9) < left(8) - 0.05);
    assert_eq!(list.root().children[9].children[0].children.len(), 3);
}

#[test]
fn a_step_with_a_formula() {
    let mut sc = hd();
    let tall = "Deriva $display(((a/b)/(c/d))/((a/b)/(c/d)))$";
    let steps = sc.add(Steps([
        "Deriva $x^2$",
        tall,
        "$2 x$",
        "$ sum_(i=0)^n i $",
        "y",
    ]));
    let list = sc.get(steps);
    assert_apart(list, "formulas");
    let step = |i: usize| &list.root().children[i];
    for i in [0, 1] {
        let dot = step(i).children[0].children.last().unwrap();
        let d = &step(i).children[1].children[0];
        assert!((dot.bottom().y - d.bottom().y).abs() < 0.01, "{i}");
    }
    let (one, two) = (
        step(0).children[0].bottom().y,
        step(1).children[0].bottom().y,
    );
    assert!(one - two > 1.0, "{one} {two}");
}

/// The number goes with the line and not with the words that are over or under it.
#[test]
fn a_step_with_words_in_its_formula() {
    let mut sc = hd();
    let plain = Steps(["H g"; 3]).on(&mut sc);
    let plain = sc.get(plain);
    let number = |list: &StepList, i: usize| {
        let (lo, _) = number_and_words(list, i)[0];
        lo.y
    };
    // from the foot of the number to that of the last letter
    let hangs = |list: &StepList, i: usize| {
        let words = &list.root().children[i].children[1];
        number(list, i) - words.children.last().unwrap().bottom().y
    };
    let pitch = number(plain, 1) - number(plain, 2);
    for source in [
        "$\"total distance\"/t$ is the speed g",
        "$underbrace(x, #box[sum of it all])$ g",
    ] {
        let mut sc = hd();
        let list = Steps(["H g", source, "H g"]).on(&mut sc);
        let list = sc.get(list);
        let off = hangs(list, 1) - hangs(plain, 1);
        assert!(off.abs() < 0.01, "{source}: {off}");
        // no farther than what they draw needs
        let next = number(list, 1) - number(list, 2);
        let steps = &list.root().children;
        let gap = steps[1].bottom().y - steps[2].top().y;
        let digit = steps[0].children[0].children[0].height();
        assert!(next < pitch + 0.01 || gap < digit, "{source}: {next} {gap}");
    }
}

/// The number of a step that is only an equation stands with it, as if it were in a line.
#[test]
fn steps_that_are_equations() {
    let equations = [
        "f'(x) = lim_(h -> 0) (f(x + h) - f(x))/h",
        "f'(x) = lim_(h -> 0) (2 x h + h^2)/h",
        "f'(x) = 2 x",
    ];
    // from the foot of each number to that of its "=", which is the first one
    let feet = |sources: [String; 3]| {
        let mut sc = hd();
        let list = Steps(sources).on(&mut sc);
        let list = sc.get(list);
        [0, 1, 2].map(|i| {
            let (lo, _) = number_and_words(list, i)[0];
            let equals = &list.root().children[i].children[1].children[5];
            lo.y - equals.bottom().y
        })
    };
    let block = feet(equations.map(|e| format!("$ {e} $")));
    let inline = feet(equations.map(|e| format!("$display({e})$")));
    for (a, b) in block.iter().zip(inline) {
        assert!((a - b).abs() < EPS, "{block:?} {inline:?}");
        // the foot of "3" is a bit lower
        assert!((a - block[0]).abs() < 0.02, "{block:?}");
    }
}

#[test]
fn long_steps_fit() {
    let word = "Electroencephalography";
    let formula = "$a + b + c + d + e + f + g + h + i + j + k = 0$";
    for (width, height) in FORMATS {
        for sources in [
            vec![LONG; 3],
            vec!["One", LONG, "Three"],
            vec![word, "Two"],
            vec![formula, "Two"],
            vec![LONG; 12],
            vec!["One"; 25],
        ] {
            for (name, steps) in [
                ("middle", Steps(sources.clone())),
                ("side", Steps(sources.clone()).move_to((1.0, 1.0))),
                ("edge", Steps(sources.clone()).side(LEFT).shift(UR)),
                ("corner", Steps(sources.clone()).side(DR)),
            ] {
                let case = format!("{sources:?} {name} in {width}x{height}");
                let mut sc = scene(width, height);
                let steps = sc.add(steps);
                let list = sc.get(steps);
                assert_list_inside(&sc, list, &case);
                assert_apart(list, &case);
                // all with the same size, and the number by the first line
                let size = |i: usize| {
                    let number = &list.root().children[i].children[0];
                    number.children.last().unwrap().height()
                };
                for i in 0..sources.len() {
                    assert_close(size(i), size(0), &case);
                    let [number, words] = number_and_words(list, i);
                    assert!((number.1.y - words.1.y).abs() < 0.15, "{case}");
                }
            }
        }
    }
    // a list that is made smaller to fit still takes all the room
    let mut sc = scene(1080, 1920);
    let steps = sc.add(Steps([LONG; 10]));
    let root = sc.get(steps).root();
    assert!(root.height() > 6.5, "{}", root.height());
    assert!(root.width() > 2.9, "{}", root.width());
    // a long one is not made smaller, it takes another line
    let mut sc = scene(1080, 1920);
    let [short, long] = ["One", LONG].map(|s| sc.add(Steps([s])));
    let size = |h| sc.get::<StepList>(h).root().children[0].children[0].height();
    assert_close(size(short), size(long), "size");
}

#[test]
fn where_the_steps_go() {
    let mut sc = hd();
    let mut at = |steps: Steps| {
        let h = sc.add(steps);
        let root = sc.get(h).root();
        (root.center(), root.left().x, root.top().y)
    };
    let steps = || Steps(THREE);
    assert_near(at(steps()).0, ORIGIN, "middle");
    assert_near(
        at(steps().move_to((2.0, 1.0))).0,
        Vec3::new(2.0, 1.0, 0.0),
        "moved",
    );
    assert_near(at(steps().shift(UP).shift(LEFT)).0, UL, "shifted");
    let both = steps().shift(UP).move_to(RIGHT).shift(DOWN);
    assert_near(at(both).0, DR, "moved and shifted");
    let (_, left, top) = at(steps().shift(DOWN).side(UL * 3.0));
    assert_close(left, -64.0 / 9.0 + 0.4, "left");
    assert_close(top, 3.6, "top");
    let (center, left, _) = at(steps().side(LEFT).shift(DR));
    assert_close(left, -64.0 / 9.0 + 1.4, "shifted from the edge");
    assert_close(center.y, -1.0, "shifted from the edge");
    // too near an edge it is moved, and out of the frame it is not
    let (center, left, _) = at(steps().move_to((-6.5, 3.5)));
    assert_close(left, -64.0 / 9.0 + 0.4, "near");
    assert!(center.y < 3.0);
    assert_near(at(steps().move_to((20.0, 0.0))).0, RIGHT * 20.0, "out");
    sc.play(sc.camera().anim().shift(RIGHT * 7.0));
    let far = sc.add(steps().move_to((7.0, 0.0)));
    assert_near(sc.get(far).root().center(), RIGHT * 7.0, "camera");
}

#[test]
fn the_theme_dresses_the_steps() {
    let look = |list: &StepList| {
        let parts = &list.root().children[0].children;
        let color = |i: usize| parts[i].children[0].fill.paint.color();
        (color(0), color(1), parts[1].height())
    };
    let height = |size: f32, font: &str| Text("H").font_size(size).font(font).cap_height();
    let mut sc = hd();
    let plain = sc.add(Steps(["H"]));
    let usual = "New Computer Modern";
    let font = "Libertinus Serif";
    let theme = Theme().color(GREEN).accent(YELLOW).step_size(30.0);
    sc.set_theme(theme.font(font));
    let themed = sc.add(Steps(["H"]));
    let own = Steps(["H"]).color(RED).accent(WHITE).font(usual);
    let own = sc.add(own.font_size(60.0));
    for (h, number, words, height) in [
        (plain, BLUE, WHITE, height(40.0, usual)),
        (themed, YELLOW, GREEN, height(30.0, font)),
        (own, WHITE, RED, height(60.0, usual)),
    ] {
        let seen = look(sc.get(h));
        assert_eq!((seen.0, seen.1), (number, words));
        assert_close(seen.2, height, "size");
    }
}

#[test]
fn steps_in_a_succession() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    let both = Succession((steps.step(1), steps.step(3), steps.step(2)));
    sc.play((both, Wait(1.5)).duration(3.0));
    sc.wait(1.0);
    let list = sc.get(steps).clone();
    let tl = sc.finish();
    for (t, opacities) in [
        (0.5, [0.5, 0.0, 0.0]),
        (1.0, [1.0, 0.0, 0.0]),
        (1.5, [1.0, 0.5, 0.5]),
        (2.5, [1.0, 1.0, 0.5]),
        (3.5, [1.0, 1.0, 0.0]),
    ] {
        assert_eq!(seen(&tl, &list, t), opacities, "{t}");
    }
}

#[test]
#[should_panic(expected = "fernim: there are 3 steps")]
fn a_step_that_is_not_there() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(4));
}

#[test]
#[should_panic(expected = "fernim: there are 3 steps")]
fn there_is_no_step_zero() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(0));
}

#[test]
fn no_steps_at_all() {
    let mut sc = hd();
    for steps in [Steps([""; 0]), Steps([""; 0]).side(UL)] {
        let steps = sc.add(steps);
        assert!(sc.get(steps).root().children.is_empty());
        sc.play(steps.anim().shift(UP).scale(2.0));
        sc.play(FadeOut(steps));
        sc.play(Write(steps));
    }
    sc.finish().frame_at(0.5).unwrap();
}

#[test]
fn a_step_without_words() {
    for blank in ["", "  "] {
        let mut sc = hd();
        let steps = sc.add(Steps(["One", blank, "Three"]));
        let list = sc.get(steps);
        let step = |i: usize| &list.root().children[i];
        assert!(step(1).children[1].bounding_box().is_none());
        assert!(list.root().center().length() < EPS);
        // it takes a line as any other
        let dot = |i: usize| step(i).children[0].children[1].bottom().y;
        assert_close(dot(0) - dot(1), dot(1) - dot(2), "pitch");
        sc.play(steps.step(2));
        let only = sc.add(Steps([blank]));
        assert!(sc.get(only).root().center().length() < EPS);
    }
}

#[test]
fn a_step_of_several_paragraphs() {
    // in lines, in paragraphs, and with a number of its own
    for source in ["One \\ two", "One\n\ntwo", "1. One\n2. two"] {
        let mut sc = hd();
        let steps = sc.add(Steps(["H", source, "H"]));
        let list = sc.get(steps);
        assert_apart(list, source);
        let [number, words] = number_and_words(list, 1);
        // it is by the first line
        assert!((number.1.y - words.1.y).abs() < 0.05, "{source}");
        assert!(number.0.y - words.0.y > 0.4, "{source}");
        // the next step is as far from the last line as from a line alone
        let next = number_and_words(list, 2)[1];
        let [_, first] = number_and_words(list, 0);
        let gap = words.0.y - next.0.y;
        assert!(
            (gap - (first.0.y - number.0.y)).abs() < 0.02,
            "{source}: {gap}"
        );
    }
}

#[test]
fn recolored_steps_keep_their_color() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(1));
    sc.play(
        steps
            .anim()
            .color(RED)
            .scale(0.5)
            .move_to((-3.0, 1.0))
            .rotate(0.2),
    );
    let before = sc.get(steps).clone();
    // painting it does not bring the others back
    sc.play(steps.anim().fill_opacity(0.5));
    sc.play(steps.part(&[1, 1]).anim().color(GREEN));
    let start = sc.time();
    sc.play(steps.step(2).rate(linear));
    sc.play(steps.step(3).rate(linear));
    let list = sc.get(steps).clone();
    assert_same_list(&list, &before, "place");
    let color = |i: usize, part: usize| {
        let part = &list.root().children[i].children[part];
        part.children[0].fill.paint.color()
    };
    assert_eq!([color(0, 0), color(2, 1), color(1, 0)], [RED; 3]);
    assert_eq!(color(1, 1), GREEN);
    let tl = sc.finish();
    assert_eq!(seen(&tl, &list, start - 2.0), [1.0, 0.0, 0.0]);
    assert_eq!(seen(&tl, &list, start), [0.5, 0.0, 0.0]);
    assert_eq!(seen(&tl, &list, start + 0.25), [0.5, 0.25, 0.0]);
    assert_eq!(seen(&tl, &list, start + 0.75), [0.5, 0.5, 0.25]);
}

#[test]
fn steps_under_an_updater() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    let before = sc.get(steps).root().center();
    let up = sc.add(ValueTracker(0.0));
    sc.always(steps, move |list, cx| {
        list.root_mut().shift(UP * cx.value(up));
    });
    sc.play((
        steps.step(1),
        up.anim().value(2.0).rate(linear).duration(0.5),
    ));
    let tl = sc.finish();
    let half = tl.eval_item(steps, 0.25).unwrap();
    assert_near(half.root().center(), before + UP, "half");
}

#[test]
fn steps_that_turn_into_something_else() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(1));
    let end = sc.add_hidden(Text("Fin"));
    sc.play(Transform(steps, end).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    let letters = |t: f32| {
        let mut items = tl.frame_at(t).unwrap().items;
        items.retain(|v| !v.points.is_empty() && v.fill.opacity > 0.0);
        items
    };
    // all the letters, also those in the place of a step that was not seen
    assert_eq!(letters(2.0).len(), 3);
    assert!(letters(2.0).iter().all(|v| v.fill.opacity == 1.0));
    // nothing appears at once when it starts
    let ink = |t: f32| letters(t).iter().map(|v| v.fill.opacity).sum::<f32>();
    assert!(ink(0.5) > 10.0);
    assert!(
        (ink(0.5) - ink(0.51)).abs() < 0.3,
        "{} {}",
        ink(0.5),
        ink(0.51)
    );
}

/// A list that has taken the shape of another one has the steps of that one.
#[test]
fn steps_of_a_list_that_is_longer_now() {
    let mut sc = hd();
    let three = Steps(THREE).on(&mut sc);
    let five = Steps(["H"; 5]).on(&mut sc);
    let end = sc.get(five).clone();
    sc.play(Transform(three, five));
    sc.wait(1.0);
    sc.play(three.step(1).duration(1.0).rate(linear));
    sc.wait(1.0);
    sc.play(three.step(4).duration(1.0).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    let at = |t: f32| seen(&tl, &end, t);
    assert_eq!(at(1.5), [1.0; 5]);
    assert_eq!(at(2.5), [1.0, 0.5, 0.5, 0.5, 0.5]);
    assert_eq!(at(3.5), [1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(at(5.5), [1.0, 1.0, 1.0, 1.0, 0.0]);
}

#[test]
fn steps_of_a_list_that_is_shorter_now() {
    let mut sc = hd();
    let five = Steps(["H"; 5]).on(&mut sc);
    let three = Steps(THREE).on(&mut sc);
    let end = sc.get(three).clone();
    sc.play(Transform(five, three));
    sc.wait(1.0);
    sc.play(five.step(2));
    sc.wait(1.0);
    sc.play(five.step(3));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(seen(&tl, &end, 3.0), [1.0, 1.0, 0.0]);
    assert_eq!(seen(&tl, &end, 4.5), [1.0; 3]);
}

#[test]
#[should_panic(expected = "fernim: there are 3 steps")]
fn a_step_that_is_not_there_any_more() {
    let mut sc = hd();
    let five = Steps(["H"; 5]).on(&mut sc);
    let three = Steps(THREE).on(&mut sc);
    sc.play(Transform(five, three));
    sc.play(five.step(4));
}

#[test]
#[should_panic(expected = "fernim: there is 1 step, counted from 1, and none is the number 2")]
fn a_list_of_one_step() {
    let mut sc = hd();
    let steps = Steps(["H"]).on(&mut sc);
    sc.play(steps.step(2));
}

#[test]
fn between_two_lists() {
    let mut sc = hd();
    let steps = Steps(THREE).on(&mut sc);
    sc.play(steps.step(1));
    let one = sc.get(steps).clone();
    sc.play(steps.step(3));
    sc.play(steps.anim().shift(UP * 2.0));
    let half = one.interpolate(sc.get(steps), 0.5);
    let mut sc = hd();
    let half = sc.add(half);
    assert_near(sc.get(half).root().center(), UP, "half");
    sc.wait(1.0);
    let list = sc.get(half).clone();
    assert_eq!(seen(&sc.finish(), &list, 0.5), [1.0, 0.5, 0.5]);

    // without the same steps there is nothing in between
    let mut sc = hd();
    let [two, three] = [Steps(vec!["H"; 2]), Steps(vec!["H"; 3])].map(|s| sc.add(s));
    let (two, three) = (sc.get(two), sc.get(three));
    let count = |t: f32| two.interpolate(three, t).root().children.len();
    assert_eq!([0.0, 0.5, 1.0].map(count), [2, 2, 3]);
}

// ---- All together ----

fn the_design(sc: &mut Scene) {
    sc.set_theme(Theme().color(WHITE).accent(YELLOW));

    let title = Title("The derivative").on(sc);
    sc.play(Write(title));

    let width = (sc.frame().width() - 1.4).min(8.0);
    let axes = Axes()
        .x_range(-1.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
        .size(width, 4.2)
        .numbers()
        .on(sc);
    let curve = axes.plot(|x| x * x).stroke(BLUE, 5.0);
    let caption = Caption("One parabola", axes);
    sc.play((Create(axes), Create(curve), FadeIn(caption)));

    sc.play(title.retitle("The tangent"));
    sc.play(Clear().keep(title));

    let steps = Steps(["Take two points", "Bring them close", "Look at the slope"]).on(sc);
    sc.play(steps.step(1));
    sc.play(steps.step(2));
}

#[test]
fn the_scene_of_the_design() {
    for (width, height) in [(1920, 1080), (1080, 1920)] {
        let mut sc = scene(width, height);
        the_design(&mut sc);
        sc.wait(1.0);
        let end = sc.time() - 0.5;
        let left = sc.finish().frame_at(end).unwrap();
        // the title is left, as if it had always had those words, and two steps
        let mut sc = scene(width, height);
        sc.set_theme(Theme().accent(YELLOW));
        let title = sc.add(Title("The tangent"));
        let steps = sc.add(Steps(THREE));
        assert_list_inside(&sc, sc.get(steps), "design");
        let bottom = sc.get(title).root().bottom().y;
        assert!(sc.get(steps).root().top().y < bottom - 0.3);
        sc.play(steps.step(2).duration(0.0));
        sc.wait(1.0);
        let title = sc.finish().frame_at(0.5).unwrap();
        assert_eq!(left.items.len(), title.items.len());
        for (a, b) in left.items.iter().zip(&title.items) {
            // in two lines, the middle of the first one is not exactly that of the text
            let far = a.center().distance(b.center());
            assert!(far < 0.02, "{far}");
            assert_eq!(a.fill.opacity, b.fill.opacity);
        }
    }
}

/// Each line is seen while it is said, in the middle, at the foot of the screen and on it.
#[test]
fn subtitles_are_seen_in_their_time() {
    use fernim::core::sound::Spoken;
    let line = |from, to, text: &str| Spoken {
        from,
        to,
        text: text.into(),
    };
    for (width, height) in [(1920, 1080), (1080, 1920)] {
        let mut sc = scene(width, height);
        let lines = [
            line(0.5, 1.0, "It costs $5, *not* #six"),
            line(1.5, 2.5, LONG),
        ];
        sc.add(Subtitles(lines));
        sc.play(sc.camera().anim().shift(RIGHT * 3.0).duration(3.0));
        let frame = sc.frame();
        let tl = sc.finish();
        let letters = |t: f32| {
            let mut items = tl.frame_at(t).unwrap().items;
            items.retain(|v| !v.points.is_empty());
            items
        };
        let seen = |t: f32| letters(t).len();
        assert_eq!([0.2, 1.2, 2.7].map(seen), [0; 3]);
        // the signs are there, as they are not markup, and each letter with its edge behind
        assert_eq!(seen(0.7), 2 * "Itcosts$5,*not*#six".len());
        let items = letters(2.0);
        let boxes = items.iter().filter_map(|v| v.bounding_box());
        let (low, high) = boxes.reduce(|(a, b), (c, d)| (a.min(c), b.max(d))).unwrap();
        let (left, right) = (frame.corner(DL), frame.corner(UR));
        assert!((low.x + high.x).abs() < 0.05, "{low} {high}");
        assert!(low.x > left.x && high.x < right.x && low.y > left.y);
        assert!(high.y < 0.0 && items[0].placement == Some(Placement::Screen));
    }
}
