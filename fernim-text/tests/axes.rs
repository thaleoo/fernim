//! Numbers and labels of `Axes` and `NumberLine`.

#[path = "../../fernim-render/tests/common/mod.rs"]
mod common;

use common::{check_golden, gpu};
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{Image, RenderOptions, Renderer};
use fernim_text::{AxesTextExt, NumberLineTextExt, Tex, Text, compile_count};

const X: usize = 1;
const Y: usize = 2;
// children of each axis
const LINE: usize = 0;
const NUMBERS: usize = 2;
const TIP: usize = 3;
const LABEL: usize = 4;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn part<'a>(root: &'a VItem, path: &[usize]) -> &'a VItem {
    path.iter().fold(root, |v, i| &v.children[*i])
}

/// Whether both have the same shape and size, wherever they are.
fn same_shape(a: &VItem, b: &VItem) -> bool {
    let (from, to) = (a.center(), b.center());
    let near = |(p, q): (&Vec3, &Vec3)| (*p - from).distance(*q - to) < 1e-4;
    a.points.len() == b.points.len() && a.points.iter().zip(&b.points).all(near)
}

/// What the glyphs of `number` say, with a `?` for one that Typst does not
/// draw like any of these characters at `pt`.
fn read(number: &VItem, pt: f32) -> String {
    let glyph = |c: char| {
        let t = Text::new(c.to_string()).font_size(pt);
        (c, t.root().children[0].clone())
    };
    let known: Vec<(char, VItem)> = "0123456789.,\u{2212}".chars().map(glyph).collect();
    let name = |v: &VItem| known.iter().find(|(_, k)| same_shape(v, k));
    let glyphs = number.children.iter();
    glyphs.map(|v| name(v).map_or('?', |(c, _)| *c)).collect()
}

fn texts(root: &VItem, numbers: &[usize]) -> Vec<String> {
    let numbers = part(root, numbers).children.iter();
    numbers.map(|n| read(n, 24.0)).collect()
}

fn panic_message(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let err = std::panic::catch_unwind(f).unwrap_err();
    err.downcast_ref::<String>().cloned().unwrap()
}

/// Whether the boxes of all the glyphs and shapes of `a` are more than `gap`
/// away from those of `b`.
fn apart(a: &VItem, b: &VItem, gap: f32) -> bool {
    let boxes = |v: &VItem| -> Vec<(Vec3, Vec3)> {
        let shapes = v.family().into_iter().filter(|v| !v.points.is_empty());
        shapes.map(|v| v.bounding_box().unwrap()).collect()
    };
    boxes(a).iter().all(|(lo, hi)| {
        boxes(b).iter().all(|(l, h)| {
            let away = (*l - *hi).max(*lo - *h);
            away.x.max(away.y) > gap
        })
    })
}

// ---- Numbers ----

#[test]
fn numbers_are_placed() {
    let a = Axes::new().numbers();
    let below = &part(a.root(), &[X, NUMBERS]).children;
    let left = &part(a.root(), &[Y, NUMBERS]).children;
    // by default a unit measures 1, and the 0 is left out
    let xs = [
        -6.0, -5.0, -4.0, -3.0, -2.0, -1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ];
    assert_eq!((below.len(), left.len()), (12, 6));
    for (n, x) in below.iter().zip(xs) {
        assert!((n.center().x - x).abs() < 1e-4);
        // the tick reaches down to -0.1
        assert!((n.top().y + 0.25).abs() < 1e-4);
    }
    for (n, y) in left.iter().zip([-3.0, -2.0, -1.0, 1.0, 2.0, 3.0]) {
        assert!((n.center().y - y).abs() < 1e-4);
        assert!((n.right().x + 0.25).abs() < 1e-4);
    }
    assert_eq!(texts(a.root(), &[Y, NUMBERS])[3..], ["1", "2", "3"]);

    let l = NumberLine::new().range(0.0..=2.0, 1.0).numbers();
    assert_eq!(texts(l.root(), &[NUMBERS]), ["0", "1", "2"]);
    for (n, x) in part(l.root(), &[NUMBERS])
        .children
        .iter()
        .zip([-6.0, 0.0, 6.0])
    {
        assert!((n.center().x - x).abs() < 1e-4);
        assert!((n.top().y + 0.25).abs() < 1e-4);
    }
}

#[test]
fn decimals_follow_the_step() {
    let on_line = |min, max, step| {
        let l = NumberLine::new().range(min..=max, step).numbers();
        texts(l.root(), &[NUMBERS])
    };
    assert_eq!(on_line(0.0, 1.0, 0.5), ["0.0", "0.5", "1.0"]);
    assert_eq!(on_line(0.0, 0.5, 0.25), ["0.00", "0.25", "0.50"]);
    assert_eq!(on_line(0.0, 200.0, 100.0), ["0", "100", "200"]);
    assert_eq!(on_line(999.0, 1001.0, 1.0), ["999", "1,000", "1,001"]);
    assert_eq!(on_line(0.0, 2e-3, 1e-3), ["0.000", "0.001", "0.002"]);
    assert_eq!(on_line(0.0, 2e6, 1e6), ["0", "1,000,000", "2,000,000"]);
    // each axis has its own
    let a = Axes::new()
        .x_range(0.0..=2.0, 1.0)
        .y_range(0.0..=0.2, 0.1)
        .numbers();
    assert_eq!(texts(a.root(), &[X, NUMBERS]), ["1", "2"]);
    assert_eq!(texts(a.root(), &[Y, NUMBERS]), ["0.1", "0.2"]);
}

#[test]
fn minus_is_a_real_minus() {
    let a = Axes::new()
        .x_range(-1.0..=2.5, 0.4)
        .y_range(-2.0..=0.0, 1.0)
        .numbers();
    let xs = [
        "\u{2212}0.8",
        "\u{2212}0.4",
        "0.4",
        "0.8",
        "1.2",
        "1.6",
        "2.0",
        "2.4",
    ];
    assert_eq!(texts(a.root(), &[X, NUMBERS]), xs);
    let ys = ["\u{2212}2", "\u{2212}1"];
    assert_eq!(texts(a.root(), &[Y, NUMBERS]), ys);
}

#[test]
fn numbers_have_the_size_asked_for() {
    let height = |v: &VItem| v.height();
    let one = |pt: f32| height(Text::new("1").font_size(pt).root());
    let l = NumberLine::new().range(1.0..=2.0, 1.0);
    let first = |l: NumberLine| height(part(l.root(), &[NUMBERS, 0]));
    assert!((first(l.clone().numbers()) - one(24.0)).abs() < 1e-5);
    assert!((first(l.numbers_sized(40.0)) - one(40.0)).abs() < 1e-5);
    let a = Axes::new().x_range(1.0..=2.0, 1.0).numbers_sized(40.0);
    assert!((height(part(a.root(), &[X, NUMBERS, 0])) - one(40.0)).abs() < 1e-5);
}

#[test]
fn sizes_that_are_not_positive_panic() {
    for pt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        for m in [
            panic_message(move || drop(Axes::new().numbers_sized(pt))),
            panic_message(move || drop(NumberLine::new().numbers_sized(pt))),
        ] {
            assert!(m.starts_with("fernim: ") && m.contains("size"), "{m}");
        }
    }
}

#[test]
fn numbers_keep_their_style() {
    let mut sc = scene();
    let a = sc.add(Axes::new().numbers().labels("x", "y"));
    sc.play(a.part(&[X, NUMBERS]).anim().color(YELLOW));
    sc.play((
        a.part(&[Y, NUMBERS, 5]).anim().color(RED), // the 3
        a.part(&[X, LABEL]).anim().color(BLUE),
    ));
    sc.play(a.anim().x_range(0.0..=20.0, 5.0).y_range(0.0..=6.0, 1.0));
    let tl = sc.finish();
    let fills = |root: &VItem, path: &[usize]| -> Vec<Color> {
        let numbers = part(root, path).children.iter();
        numbers.map(|n| n.children[0].fill.paint.color()).collect()
    };
    for t in [2.0, 2.3, 2.5, 2.8, 3.0] {
        let a = tl.eval_item(a, t).unwrap();
        let mut below = fills(a.root(), &[X, NUMBERS]).into_iter();
        assert!(below.all(|c| c == YELLOW), "at {t}");
        let left = fills(a.root(), &[Y, NUMBERS]);
        assert_eq!(left.iter().filter(|c| **c == RED).count(), 1, "at {t}");
        assert_eq!(part(a.root(), &[X, LABEL, 0]).fill.paint.color(), BLUE);
        assert_eq!(part(a.root(), &[Y, LABEL, 0]).fill.paint.color(), WHITE);
    }
    let end = tl.eval_item(a, 3.0).unwrap();
    assert_eq!(texts(end.root(), &[Y, NUMBERS])[2], "3");
    assert_eq!(fills(end.root(), &[Y, NUMBERS])[2], RED);
}

#[test]
fn range_animation_does_not_compile() {
    let start = compile_count();
    let mut sc = scene();
    // sources that no other test has in the cache
    let a = sc.add(Axes::new().numbers().labels("x_17", "y_17"));
    let l = sc.add(NumberLine::new().numbers().label("z_17"));
    let _ = (sc.get(a).root(), sc.get(l).root());
    let built = compile_count();
    assert_eq!(built - start, 3, "one per label");

    sc.play((
        a.anim()
            .x_range(-1000.0..=1000.0, 250.0)
            .y_range(0.0..=0.1, 0.05),
        l.anim().range(-0.5..=0.5, 0.125),
    ));
    sc.set(a, |a| a.set_x_range(-7.0..=7.0, 0.5));
    let tl = sc.finish();
    for i in 0..=60 {
        let _ = tl.frame_at(i as f32 / 60.0).unwrap();
    }
    assert_eq!(compile_count(), built);
}

/// A number in a frame: its text, its opacity and where it is along the axis.
type Seen = (String, f32, [f32; 2]);

/// The numbers of a frame, and the ends of the range there.
type Frame = (Vec<Seen>, (f32, f32));

/// The `numbers` of size `pt` of an axis along `along`, turned by `angle`.
fn seen(numbers: &VItem, along: Vec3, angle: f32, pt: f32) -> Vec<Seen> {
    let see = |n: &VItem| {
        let mut upright = n.clone();
        upright.root_mut().rotate_about(-angle, ORIGIN);
        let (lo, hi) = n.bounding_box().unwrap();
        let ends = [lo.dot(along), hi.dot(along)];
        (read(&upright, pt), n.children[0].fill.opacity, ends)
    };
    numbers.children.iter().map(see).collect()
}

/// Fails if two numbers that can be seen overlap, if there is none, or if one
/// that is in the range changes a lot in a frame.
#[track_caller]
fn assert_readable(frames: &[Frame], most: f32) {
    let opacity = |frame: &[Seen], text: &str| {
        let found = frame.iter().find(|n| n.0 == text);
        found.map_or(0.0, |n| n.1)
    };
    for (i, (frame, range)) in frames.iter().enumerate() {
        let clear: Vec<&Seen> = frame.iter().filter(|n| n.1 > 0.1).collect();
        for (j, a) in clear.iter().enumerate() {
            for b in &clear[..j] {
                let gap = (a.2[0] - b.2[1]).max(b.2[0] - a.2[1]);
                assert!(gap > 0.0, "{a:?} and {b:?} overlap in frame {i}");
            }
        }
        let best = frame.iter().map(|n| n.1).fold(0.0, f32::max);
        assert!(best > 0.45, "only {best} in frame {i}");
        let Some((next, to)) = frames.get(i + 1) else {
            break;
        };
        // those at the ends have fades of their own
        let inside = |n: &&Seen| {
            let value: f32 = n.0.parse().unwrap();
            [range, to].iter().all(|r| r.0 <= value && value <= r.1)
        };
        for (text, ..) in frame.iter().chain(next).filter(inside) {
            let change = (opacity(frame, text) - opacity(next, text)).abs();
            assert!(change < most, "{text} changes by {change} in frame {i}");
        }
    }
}

/// A change of range and back in a second and a half each, frame by frame.
fn there_and_back<T: Item>(
    item: T,
    [to, back]: [fn(AnimBuilder<T>) -> AnimBuilder<T>; 2],
    see: impl Fn(&T) -> Frame,
) -> Vec<Frame> {
    let mut sc = scene();
    let h = sc.add(item);
    sc.play(to(h.anim()).duration(1.5));
    sc.play(back(h.anim()).duration(1.5));
    let tl = sc.finish();
    let frame = |i: u16| see(&tl.eval_item(h, f32::from(i) / 60.0).unwrap());
    (0..=180).map(frame).collect()
}

#[test]
fn numbers_wait_for_room_on_a_line() {
    let line = |angle: f32, scale: f32| {
        let mut l = NumberLine::new().range(1.0..=2.0, 0.1).numbers();
        l.root_mut()
            .rotate_about(angle, ORIGIN)
            .scale_about(scale, ORIGIN);
        l
    };
    for (angle, scale, along) in [(0.0, 1.0, RIGHT), (0.0, 0.5, RIGHT), (PI / 2.0, 2.0, UP)] {
        let frames = there_and_back(
            line(angle, scale),
            [|l| l.range(1.4..=1.5, 0.01), |l| l.range(1.0..=2.0, 0.1)],
            |l| {
                let numbers = part(l.root(), &[NUMBERS]);
                let range = l.coord_map().x_range();
                (seen(numbers, along, angle, 24.0 * scale), range)
            },
        );
        assert_readable(&frames, 0.35);
        let texts = |i: usize| frames[i].0.iter().map(|n| n.0.as_str()).collect::<Vec<_>>();
        assert_eq!((texts(0)[0], texts(90)[0]), ("1.0", "1.40"));
        assert_eq!((texts(0).len(), texts(90).len()), (11, 11));
    }
}

#[test]
fn numbers_wait_for_room_on_axes() {
    let axes = Axes::new()
        .x_range(1.0..=2.0, 0.1)
        .y_range(1.0..=2.0, 0.1)
        .numbers();
    for (axis, along) in [(X, RIGHT), (Y, UP)] {
        let frames = there_and_back(
            axes.clone(),
            [
                |a| a.x_range(1.4..=1.5, 0.01).y_range(1.4..=1.5, 0.01),
                |a| a.x_range(1.0..=2.0, 0.1).y_range(1.0..=2.0, 0.1),
            ],
            |a| {
                let numbers = part(a.root(), &[axis, NUMBERS]);
                (seen(numbers, along, 0.0, 24.0), a.coord_map().x_range())
            },
        );
        assert_readable(&frames, 0.35);
    }
}

#[test]
fn numbers_without_room_are_shown_if_asked_for() {
    // wider than their step at rest
    let frames = there_and_back(
        NumberLine::new().range(1.0..=1.1, 0.01).numbers(),
        [|l| l.range(1.0..=1.4, 0.01), |l| l.range(1.0..=1.1, 0.01)],
        |l| {
            let numbers = part(l.root(), &[NUMBERS]);
            (seen(numbers, RIGHT, 0.0, 24.0), l.coord_map().x_range())
        },
    );
    assert_eq!(frames[90].0.len(), 41);
    for (frame, _) in &frames {
        // those that are in both ranges never go
        for n in frame.iter().filter(|n| n.0.as_str() <= "1.10") {
            assert!(n.1 > 0.99, "{n:?}");
        }
    }
}

// ---- Labels ----

#[test]
fn labels_are_formulas_at_the_ends() {
    let a = Axes::new().labels("x", "f(x)");
    let expected = Tex::new("f(x)").font_size(36.0);
    let (x, y) = (part(a.root(), &[X, LABEL]), part(a.root(), &[Y, LABEL]));
    assert_eq!((x.children.len(), y.children.len()), (1, 4));
    for (drawn, glyph) in y.children.iter().zip(&expected.root().children) {
        assert!(same_shape(drawn, glyph));
    }
    let tip = part(a.root(), &[X, TIP]).right().x;
    assert!((x.left().x - tip - 0.15).abs() < 1e-4);
    assert!(x.center().y.abs() < 1e-4);
    let tip = part(a.root(), &[Y, TIP]).top().y;
    assert!((y.bottom().y - tip - 0.15).abs() < 1e-4);
    assert!(y.center().x.abs() < 1e-4);

    let l = NumberLine::new().label("t");
    let label = part(l.root(), &[LABEL]);
    assert!((label.left().x - 6.15).abs() < 1e-4);
    assert!(label.center().y.abs() < 1e-4);
}

#[test]
fn labels_stay_at_the_ends() {
    let mut sc = scene();
    let a = sc.add(Axes::new().size(8.0, 5.0).numbers().labels("x", "f(x)"));
    // the y axis goes from the middle to the left end, and x to the bottom
    sc.play(a.anim().x_range(0.0..=9.0, 3.0).y_range(0.0..=1.0, 0.25));
    sc.play(a.anim().rotate(PI / 2.0));
    sc.play(a.anim().x_range(-1.0..=1.0, 1.0).y_range(-1.0..=1.0, 1.0));
    let tl = sc.finish();
    // Where a point of the label is from the end of the line, along it and
    // across. Not the center: the box of a turned glyph has another one.
    let place = |a: &Axes, axis: usize| {
        let line = &part(a.root(), &[axis, LINE]).points;
        let along = (line[3] - line[0]).normalize();
        let from_end = part(a.root(), &[axis, LABEL, 0]).points[0] - line[3];
        (
            Vec2::new(from_end.dot(along), from_end.dot(OUT.cross(along))),
            along,
        )
    };
    let first = tl.eval_item(a, 0.0).unwrap();
    for i in 0..=30 {
        let a = tl.eval_item(a, i as f32 / 10.0).unwrap();
        for axis in [X, Y] {
            let (now, start) = (place(&a, axis).0, place(&first, axis).0);
            assert!(now.distance(start) < 1e-3, "at {i}: {now}, not {start}");
        }
    }
    let end = tl.eval_item(a, 3.0).unwrap();
    assert!(place(&end, X).1.distance(UP) < 1e-4);
    assert!(place(&end, Y).1.distance(LEFT) < 1e-4);
}

#[test]
fn labels_are_clear_and_in_the_frame() {
    let half = Vec3::new(4.0 * 16.0 / 9.0, 4.0, 1.0);
    let ranges = [
        ((-6.0, 6.0, 1.0), (-3.0, 3.0, 1.0)),
        ((0.0, 10.0, 1.0), (0.0, 100.0, 20.0)), // the y axis at the left end
        ((2.0, 4.0, 0.5), (-1.0, 1.0, 0.25)),
        ((-5.0, -1.0, 1.0), (-4.0, -1.0, 1.0)), // at the right end, x on top
        ((0.0, 1000.0, 200.0), (0.0, 1000.0, 200.0)),
    ];
    for tips in [true, false] {
        let base = Axes::new().tips(tips).numbers().labels("x", "f(x)");
        base.root();
        for (x, y) in ranges {
            let mut changed = base.clone();
            changed.set_x_range(x.0..=x.1, x.2);
            changed.set_y_range(y.0..=y.1, y.2);
            let built = base.clone().x_range(x.0..=x.1, x.2).y_range(y.0..=y.1, y.2);
            for a in [built, changed] {
                let (lo, hi) = a.root().bounding_box().unwrap();
                assert!(lo.cmpgt(-half).all(), "{lo} is out");
                assert!(hi.cmplt(half).all(), "{hi} is out");
                for axis in [X, Y] {
                    let label = part(a.root(), &[axis, LABEL]);
                    for other in [X, Y] {
                        for piece in LINE..=TIP {
                            let piece = part(a.root(), &[other, piece]);
                            assert!(apart(label, piece, 0.02), "{x:?} {y:?} {tips}");
                        }
                    }
                }
                let labels = [X, Y].map(|axis| part(a.root(), &[axis, LABEL]));
                assert!(apart(labels[0], labels[1], 0.02), "{x:?} {y:?}");
            }
        }
    }
}

#[test]
fn the_order_of_the_setters_does_not_matter() {
    let setters: [fn(Axes) -> Axes; 7] = [
        |a| a.numbers(),
        |a| a.labels("x", "f(x)"),
        |a| a.x_range(-3.0..=3.0, 1.0),
        |a| a.y_range(0.0..=9.0, 3.0),
        |a| a.size(8.0, 5.0),
        |a| a.tips(false),
        |a| a.tick_size(0.2),
    ];
    let forward = setters.iter().fold(Axes::new(), |a, f| f(a));
    let backward = setters.iter().rev().fold(Axes::new(), |a, f| f(a));
    assert_eq!(forward.root(), backward.root());
    assert_eq!(part(forward.root(), &[X]).children.len(), 5);

    let setters: [fn(NumberLine) -> NumberLine; 5] = [
        |l| l.numbers(),
        |l| l.label("t"),
        |l| l.range(0.0..=1.0, 0.5),
        |l| l.length(5.0),
        |l| l.tip(),
    ];
    let forward = setters.iter().fold(NumberLine::new(), |l, f| f(l));
    let backward = setters.iter().rev().fold(NumberLine::new(), |l, f| f(l));
    assert_eq!(forward.root(), backward.root());
}

#[test]
fn an_empty_label_draws_nothing() {
    let a = Axes::new().labels("", "y");
    assert!(part(a.root(), &[X, LABEL]).bounding_box().is_none());
    assert!(part(a.root(), &[Y, LABEL]).bounding_box().is_some());
}

#[test]
fn the_last_labels_win() {
    let a = Axes::new().labels("t", "v(t)").labels("x", "f(x)");
    assert_eq!(a.root(), Axes::new().labels("x", "f(x)").root());
    let l = NumberLine::new().label("t").label("x");
    assert_eq!(l.root(), NumberLine::new().label("x").root());
}

#[test]
fn label_error_shows_the_source() {
    for m in [
        panic_message(|| drop(Axes::new().labels("x", "frac(1"))),
        panic_message(|| drop(Axes::new().labels("frac(1", "y"))),
        panic_message(|| drop(NumberLine::new().label("frac(1"))),
    ] {
        assert!(m.starts_with("fernim: "), "{m}");
        assert!(m.contains("label"), "{m}");
        assert!(m.contains("1 | frac(1"), "the line of the source: {m}");
        assert!(m.contains("unclosed delimiter"), "{m}");
    }
}

// ---- Renders ----

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;

/// Records a scene at a size at which the numbers can be read.
fn record<T>(f: impl FnOnce(&mut Scene) -> T) -> (Timeline, T) {
    let mut sc = Scene::new(SceneConfig {
        width: WIDTH,
        height: HEIGHT,
        ..SceneConfig::default()
    });
    let out = f(&mut sc);
    (sc.finish(), out)
}

fn render(tl: &Timeline, t: f32) -> Option<Image> {
    let gpu = gpu()?;
    let mut renderer = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
    Some(renderer.render(&tl.frame_at(t).unwrap()).unwrap())
}

/// How many pixels in the box of `v` fulfil `test`.
fn count(img: &Image, v: &VItem, test: impl Fn([u8; 3]) -> bool) -> usize {
    let (lo, hi) = v.bounding_box().unwrap();
    let scale = HEIGHT as f32 / 8.0;
    let column = |x: f32| ((x * scale + WIDTH as f32 / 2.0).max(0.0) as u32).min(WIDTH - 1);
    let row = |y: f32| ((HEIGHT as f32 / 2.0 - y * scale).max(0.0) as u32).min(HEIGHT - 1);
    let pixels = (row(hi.y)..=row(lo.y))
        .flat_map(|y| (column(lo.x)..=column(hi.x)).map(move |x| (y * WIDTH + x) as usize * 4));
    pixels
        .filter(|i| test([img.rgba[*i], img.rgba[i + 1], img.rgba[i + 2]]))
        .count()
}

/// Brighter than the grid.
fn bright(p: [u8; 3]) -> bool {
    p.iter().all(|c| *c > 140)
}

fn bluish([r, g, b]: [u8; 3]) -> bool {
    b > 150 && r < 150 && g > 100
}

fn greenish([r, g, b]: [u8; 3]) -> bool {
    g > 60 && g > r.saturating_add(20) && g > b.saturating_add(10)
}

fn yellowish([r, g, b]: [u8; 3]) -> bool {
    r > 180 && g > 150 && b < 140
}

/// The golden allows 0.5 % of the pixels to differ, and all the numbers are
/// less than that, so each one is looked for where it should be.
/// Those that are fading are left out.
fn assert_numbers_and_labels(img: &Image, a: &Axes, least: [usize; 2]) {
    for (axis, least) in [X, Y].into_iter().zip(least) {
        let numbers = &part(a.root(), &[axis, NUMBERS]).children;
        let shown = numbers.iter().filter(|n| n.children[0].fill.opacity > 0.9);
        for n in shown.clone() {
            assert!(count(img, n, bright) >= 3, "{}", read(n, 24.0));
        }
        assert!(shown.count() >= least);
        let label = part(a.root(), &[axis, LABEL]);
        assert!(count(img, label, bright) >= 10, "label {axis}");
    }
}

#[test]
fn axes() {
    let (tl, (a, curve)) = record(|sc| {
        let axes = Axes::new()
            .x_range(-3.0..=3.0, 1.0)
            .y_range(-1.0..=1.0, 0.5)
            .grid()
            .numbers()
            .labels("x", "f(x)");
        let a = sc.add(axes);
        (a, sc.add(a.plot(|x| x.powi(3) / 27.0).stroke(BLUE, 4.0)))
    });
    let Some(img) = render(&tl, 0.0) else { return };
    assert_numbers_and_labels(&img, &tl.eval_item(a, 0.0).unwrap(), [6, 4]);
    let curve = tl.eval_item(curve, 0.0).unwrap();
    let blue = count(&img, curve.root(), bluish);
    println!("axes: blue {blue}");
    assert!(blue > 600, "blue ink {blue}");
    check_golden("axes", &img);
}

#[test]
fn axes_mid_range() {
    let (tl, (a, curve, area, dot, label)) = record(|sc| {
        let axes = Axes::new()
            .x_range(-3.0..=3.0, 1.0)
            .y_range(0.0..=9.0, 3.0)
            .size(8.0, 5.0)
            .numbers()
            .labels("x", "f(x)");
        let a = sc.add(axes);
        let area = sc.add(a.area(|x| x * x, 0.0..=2.0).fill(GREEN, 0.5));
        let curve = sc.add(a.plot(|x| x * x).stroke(BLUE, 4.0));
        let dot = sc.add(Dot::new(ORIGIN).color(YELLOW).pin(a.at(2.0, 4.0)));
        let mut text = Tex::new("(2, 4)").font_size(36.0).color(YELLOW);
        text.root_mut().next_to(sc.get(dot).root(), RIGHT, 0.15);
        let label = sc.add(text);
        sc.pin(label, a.at(2.0, 4.0));
        sc.play(a.anim().x_range(-4.0..=4.0, 1.0).y_range(0.0..=16.0, 4.0));
        (a, curve, area, dot, label)
    });
    // the ranges have changed a third of what they will
    let t = 0.4;
    let axes = tl.eval_item(a, t).unwrap();
    let ends = axes.coord_map().y_range();
    assert!(ends.1 > 10.0 && ends.1 < 13.0, "y up to {}", ends.1);
    let at = axes.c2p(2.0, 4.0);
    assert!(tl.eval_item(dot, t).unwrap().root().center().distance(at) < 1e-3);
    let Some(img) = render(&tl, t) else { return };
    // the steps of y, 3 and 4, share no number here
    assert_numbers_and_labels(&img, &axes, [6, 0]);
    let ink = |v: &VItem, test: fn([u8; 3]) -> bool| count(&img, v, test);
    let blue = ink(tl.eval_item(curve, t).unwrap().root(), bluish);
    let green = ink(tl.eval_item(area, t).unwrap().root(), greenish);
    let dot = ink(tl.eval_item(dot, t).unwrap().root(), yellowish);
    let text = ink(tl.eval_item(label, t).unwrap().root(), yellowish);
    println!("axes_mid_range: blue {blue} green {green} dot {dot} label {text}");
    assert!(blue > 500 && green > 500 && dot > 20 && text > 40);
    check_golden("axes_mid_range", &img);
}
