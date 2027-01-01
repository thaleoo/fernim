//! The baselines of a text, and changing its words.

use fernim_core::prelude::*;
use fernim_text::{Align, Text, TextError, TextHandleExt};
use glam::{Quat, vec3};

/// The error allowed for a place, in units of the scene: a tenth of a pixel in 1080p.
const EPS: f32 = 1e-3;

#[track_caller]
fn assert_near(a: Vec3, b: Vec3, case: &str) {
    assert!(a.distance(b) < EPS, "{case}: {a} is not {b}");
}

/// The bottom of piece `i`, which stands on its baseline if it is flat below.
fn foot(t: &Text, i: usize) -> f32 {
    t.root().children[i].bottom().y
}

/// The box of the pieces that `pattern` selects.
fn extent(t: &Text, pattern: &str) -> (Vec3, Vec3) {
    let pieces = t.pieces_for(pattern);
    assert!(!pieces.is_empty(), "{pattern:?}");
    let group = pieces.iter().map(|i| t.root().children[*i].clone());
    VItem::group(group.collect()).bounding_box().unwrap()
}

fn colors(t: &Text) -> Vec<Color> {
    let pieces = t.root().children.iter();
    pieces.map(|v| v.fill.paint.color()).collect()
}

fn outlines(t: &Text) -> Vec<Color> {
    let pieces = t.root().children.iter();
    pieces.map(|v| v.stroke.paint.color()).collect()
}

fn finite(t: &Text) -> bool {
    let family = t.root().family();
    let mut points = family.iter().flat_map(|v| v.points.iter().chain(&v.marks));
    points.all(|p| p.is_finite()) && t.baselines().iter().all(|p| p.is_finite())
}

/// The points of `a` are those of `b`.
#[track_caller]
fn assert_same_points(a: &VItem, b: &VItem, case: &str) {
    let (a, b) = (a.family(), b.family());
    assert_eq!(a.len(), b.len(), "{case}");
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.points.len(), b.points.len(), "{case}");
        for (p, q) in a.points.iter().zip(&b.points) {
            assert_near(*p, *q, case);
        }
    }
}

// ---- Baselines ----

#[test]
fn the_baseline_ignores_what_hangs() {
    // a letter of each word that is flat below
    for (word, flat) in [
        ("Curve", 2),
        ("Jalapeño", 2),
        ("née", 0),
        ("Épée", 0),
        ("H", 0),
    ] {
        for font in [None, Some("DejaVu Sans Mono"), Some("Libertinus Serif")] {
            let build = |src: &str| match font {
                Some(font) => Text::new(src).font(font).font_size(52.0),
                None => Text::new(src).font_size(52.0),
            };
            let t = build(word);
            let lines = t.baselines();
            assert_eq!(lines.len(), 1, "{word}");
            // serifs are not quite flat
            let off = lines[0].y - foot(&t, flat);
            assert!(off.abs() < 5e-3, "{word} {font:?}: {off}");
            assert_eq!(lines[0].z, 0.0);
            // and in the same line as a capital
            let t = build(&format!("H{word}"));
            let off = t.baselines()[0].y - foot(&t, 0);
            assert!(off.abs() < 5e-3, "{word} {font:?}: {off}");
            let capital = build("H").root().height();
            assert!((t.cap_height() - capital).abs() < 1e-5, "{word}");
        }
    }
}

#[test]
fn one_baseline_per_line() {
    let long = "There is a line that goes by that point and touches the curve";
    for align in [Align::Left, Align::Center, Align::Right] {
        let side = |(lo, hi): (Vec3, Vec3)| match align {
            Align::Left => lo.x,
            Align::Right => hi.x,
            _ => (lo.x + hi.x) / 2.0,
        };
        let case = format!("{align:?}");
        let t = Text::new("Halo H \\ H gauge \\ H").align(align);
        let lines = t.baselines();
        assert_eq!(lines.len(), 3, "{case}");
        for (line, words) in lines.iter().zip(["Halo H", "H gauge", "H"]) {
            // the last "H" is also in the others
            let pieces = match words {
                "H" => t.root().children.last().unwrap().bounding_box().unwrap(),
                words => extent(&t, words),
            };
            assert!((line.x - side(pieces)).abs() < EPS, "{case} {words}");
        }
        let feet = [0, 5, t.piece_count() - 1].map(|i| foot(&t, i));
        for (line, foot) in lines.iter().zip(feet) {
            assert!((line.y - foot).abs() < EPS, "{case}: {line} {foot}");
        }

        let t = Text::new(long).align(align).wrap(3.0);
        let lines = t.baselines();
        assert!(lines.len() > 3, "{case}: {lines:?}");
        let step = lines[0].y - lines[1].y;
        assert!(step > 0.4);
        for pair in lines.windows(2) {
            assert!((pair[0].y - pair[1].y - step).abs() < EPS, "{case}");
        }
        assert_eq!(lines[0].x < -1.0, align == Align::Left, "{case}");
        assert_eq!(lines[0].x > 1.0, align == Align::Right, "{case}");
    }
}

#[test]
fn what_counts_as_a_line() {
    let count = |src: &str| Text::new(src).baselines().len();
    assert_eq!(count("one\n\ntwo"), 2);
    assert_eq!(count("one \\ \\ three"), 3);
    assert_eq!(count("- one\n- two"), 2);
    // what is inside of a line is not another one
    assert_eq!(count("$x_1^2 / 3$ y $mat(1; 2; 3)$"), 1);
    assert_eq!(count("one #box[a \\ b] two"), 1);
    assert_eq!(count("#grid(columns: 2)[a \\ b][c \\ d]"), 2);
    assert_eq!(count("#super[a] b #text(size: 10pt)[c]"), 1);

    assert_eq!(count("a #box[b #box[c \\ d] \\ e] f \\ g"), 2);
    assert_eq!(count("a #box[#block[b \\ c] #block[d]] e"), 1);
    assert_eq!(count("a #box[#columns(2)[b \\ c #colbreak() d]] e"), 1);
    assert_eq!(count("a #box[#table(columns: 2)[b \\ c][d][e][f]] e"), 1);
    assert_eq!(count("- a #box[b \\ c]\n- #block[d \\ e]"), 3);
    assert_eq!(count("#grid(columns: 2)[a][#block(fill: red)[b \\ c]]"), 2);
    assert_eq!(count("*a \\ b* #box[c \\ d] _e \\ f_ #box[g \\ h]"), 3);
    assert_eq!(count("#rect[a \\ b]\n#block[c #box[d \\ e]]"), 3);
    // without numbers there is nothing that tells them apart
    let none = "#set par.line(numbering: none)\nHalo \\ H";
    assert_eq!(count(none), 1);
    let none = Text::new(none);
    assert!((none.baselines()[0].y - foot(&none, 4)).abs() < EPS);
    // whoever numbers them
    let numbered = "#set par.line(numbering: \"1\")\na #box[b \\ c] d \\ e";
    assert_eq!(count(numbered), 2);

    // boxes in equations, and equations in boxes
    assert_eq!(count("a $x / #box[b \\ c \\ d] + sqrt(#box[e \\ f])$ g"), 1);
    assert_eq!(count("a $1/#box[b \\ c]$ g"), 1);
    assert_eq!(count("$ x + #box[b \\ c] $"), 1);
    assert_eq!(count("a #box[$ x / y $] b"), 1);
    assert_eq!(count("#stack[a][$ x $][b]"), 3);

    let middle = Text::new("H #box(baseline: 50%)[a \\ b]");
    assert!((middle.baselines()[0].y - foot(&middle, 0)).abs() < EPS);
    // an equation in a line of its own
    let equation = Text::new("H\n$ x^2 = H / 2 $");
    let lines = equation.baselines();
    assert_eq!(lines.len(), 2);
    let (equals, _) = extent(&equation, "=");
    assert!(lines[1].y < lines[0].y && lines[1].y < equals.y);
    assert!(lines[1].y > extent(&equation, "2 $").0.y);
    let alone = Text::new("$ x^2 = y $");
    let x = extent(&alone, "x").0.y;
    assert!((alone.baselines()[0].y - x).abs() < 0.02);
    // that of a fraction is between the feet of its letters
    let fraction = Text::new("$ a / b $");
    let line = fraction.baselines()[0].y;
    assert!(line < extent(&fraction, "a").0.y - 0.1);
    assert!(line > extent(&fraction, "b").0.y + 0.1);
    // only a shape
    let shape = Text::new("#circle()");
    assert_near(shape.baselines()[0], shape.root().edge(DL), "shape");
}

/// A line can start with an equation, or in the middle of one.
#[test]
fn an_equation_at_the_start_of_a_line() {
    for align in [Align::Left, Align::Center, Align::Right] {
        for (source, words) in [
            ("a \\ $f(x) = x^2$", &["a", "x)"][..]),
            ("a \\ $x = y$ \\ b", &["a", "x", "b"]),
            ("a \\ $x = y$ b \\ $(z)$ \\ H", &["a", "x", "z", "H"]),
            ("a \\ $1/2 + x$ \\ b", &["a", "x", "b"]),
            ("$(x)$ \\ $(y)$ \\ $(z)$", &["x", "y", "z"]),
        ] {
            let t = Text::new(source).align(align);
            let lines = t.baselines();
            assert_eq!(lines.len(), words.len(), "{source:?} {align:?}: {lines:?}");
            for (line, word) in lines.iter().zip(words) {
                let off = extent(&t, word).0.y - line.y;
                // "y" and the parentheses hang
                assert!((-0.2..0.02).contains(&off), "{source:?} {word}: {off}");
            }
        }
        // cut by the width
        let t = Text::new("$a + b + c = d + e + f = g + h$ H").wrap(1.5);
        let lines = t.align(align).baselines();
        assert!(lines.len() > 2, "{lines:?}");
        let step = lines[0].y - lines[1].y;
        for pair in lines.windows(2) {
            assert!((pair[0].y - pair[1].y - step).abs() < 0.2, "{lines:?}");
        }
    }
    // a box in it is still not a line
    let count = |src: &str| Text::new(src).baselines().len();
    assert_eq!(count("$x^#box[b \\ c]$ g"), 1);
    assert_eq!(count("a \\ $1/#box[b \\ c] + x$ g"), 2);
    assert_eq!(count("$#box[b \\ c]/2 + x$ g"), 1);
    assert_eq!(count("$#box[b]/2$ g"), 1);
    assert_eq!(
        count("a $#box(width: 2cm)[b \\ c]_2 = #box(baseline: 50%)[d \\ e]$ g"),
        1
    );
}

/// Typst sets the words and the boxes of an equation as lines of their own.
#[test]
fn the_words_of_an_equation_are_not_a_line() {
    // how much the "g" hangs, which is the last letter of all of them
    let g = Text::new("g");
    let hangs = g.baselines()[0].y - foot(&g, 0);
    for align in [Align::Left, Align::Center, Align::Right] {
        for (source, count) in [
            ("$mat(delim: #none, #box[b]; c)$ g", 1),
            ("$\"total distance\"/t$ g", 1),
            ("$limits(sum)_\"halo and more\" x$ g", 1),
            ("$underbrace(x, \"sum of it all\")$ g", 1),
            ("$underbrace(x, #box[sum of it all])$ g", 1),
            ("a \\ $limits(sum)_\"halo and more\" x$ g", 2),
            ("a $\"b c\"/\"d e\"$ g", 1),
            ("$\"b c\"/2$ \\ $\"d e\"/2$ g", 2),
            // a paragraph with nothing else
            ("a\n\n$\"b c\"/2$\n\ng", 3),
            ("a\n\n#box[b \\ c]\n\ng", 3),
            ("- $\"b c\"/2$\n- $x^\"d e\"$ g", 2),
            ("- $x$ g", 1),
            ("- $1/2$ g", 1),
            ("- $sqrt(1/2)$ g", 1),
            ("- $limits(sum)_(i=1)^n x/2$ g", 1),
            ("- $x/#box[b \\ c]$ g", 1),
            ("- *a* g", 1),
            ("- #box[a] g", 1),
            ("$ x $\n- $x$ g", 2),
            ("$ x / \"b c\" $\ng", 2),
            ("#box[a #box[$\"b c\"/2$ \\ d] \\ e] g", 1),
            // numbers of the source in a line, and out of it
            ("a #box[#set par.line(numbering: \"1\"); b \\ c] g", 1),
            ("#set par.line(numbering: n => none)\n$\"b c\"/2$ g", 1),
        ] {
            let t = Text::new(source).align(align);
            let lines = t.baselines();
            assert_eq!(lines.len(), count, "{source:?} {align:?}: {lines:?}");
            let (lo, hi) = extent(&t, "g");
            let off = lines[count - 1].y - lo.y - hangs;
            assert!(off.abs() < EPS, "{source:?} {align:?}: {off}");
            if align == Align::Right {
                let off = lines[count - 1].x - hi.x;
                assert!(off.abs() < EPS, "{source:?}: {off}");
            }
        }
    }
}

/// An equation in a block stands where the same one stands in a line.
#[test]
fn the_baseline_of_an_equation() {
    // from the bottom of what is drawn to the last baseline
    let height = |t: &Text| t.baselines().last().unwrap().y - t.root().bottom().y;
    for align in [Align::Left, Align::Center, Align::Right] {
        for equation in [
            "f'(x) = lim_(h -> 0) (f(x + h) - f(x))/h",
            "m = (y_2 - y_1)/(x_2 - x_1)",
            "x = (-b plus.minus sqrt(b^2 - 4 a c))/(2 a)",
            "sum_(i=1)^n i = (n(n+1))/2",
            "(2 x h + h^2)/h = 2 x + h",
            "abs(x) = cases(x &\"if\" x > 0, -x &\"if\" x <= 0)",
            "f'(x) = 2 x",
            "v = d/t",
            "a/b = c",
            "a/b",
            "mat(1, 2; 3, 4; 5, 6)",
            "vec(a, b)",
            "x + #box[b \\ c]",
            "\"total distance\"/t",
        ] {
            let case = format!("{equation:?} {align:?}");
            let block = Text::new(format!("$ {equation} $")).align(align);
            let inline = Text::new(format!("$display({equation})$")).align(align);
            assert_eq!(block.baselines().len(), 1, "{case}");
            let off = height(&block) - height(&inline);
            assert!(off.abs() < EPS, "{case}: {off}");
            let edge = match align {
                Align::Left => block.root().left(),
                Align::Right => block.root().right(),
                _ => block.root().center(),
            };
            let side = block.baselines()[0].x - edge.x;
            assert!(side.abs() < EPS, "{case}: {side}");

            // after words, and in an item of a list
            let after = Text::new(format!("Halo\n$ {equation} $")).align(align);
            assert_eq!(after.baselines().len(), 2, "{case}");
            let off = height(&after) - height(&inline);
            assert!(off.abs() < EPS, "{case} after words: {off}");
            let item = Text::new(format!("- Halo\n  $ {equation} $")).align(align);
            assert_eq!(item.baselines().len(), 2, "{case}");
            let off = height(&item) - height(&inline);
            assert!(off.abs() < EPS, "{case} in a list: {off}");
        }
    }
}

/// One of several rows is a line, on the baseline of the first one.
#[test]
fn the_baseline_of_an_equation_of_several_rows() {
    for (source, row) in [
        ("$ m &= a/b \\ &= c/d $", "$display(m = a/b)$"),
        ("$ a/b \\ x + 1 \\ c $", "$display(a/b)$"),
    ] {
        let (t, row) = (Text::new(source), Text::new(row));
        assert_eq!(t.baselines().len(), 1, "{source}");
        let under = |t: &Text| t.root().top().y - t.baselines()[0].y;
        let off = under(&t) - under(&row);
        assert!(off.abs() < EPS, "{source}: {off}");
    }
}

/// The number of an equation is not a part of its line.
#[test]
fn the_baseline_of_an_equation_with_a_number() {
    for numbering in ["\"(1)\"", "n => [(#n)]", "n => [*#n* $x$ _a_ `b`]"] {
        for at in ["right", "left"] {
            let set = format!("#set math.equation(numbering: {numbering}, number-align: {at})");
            for align in [Align::Left, Align::Center, Align::Right] {
                let case = format!("{numbering} {at} {align:?}");
                let t = Text::new(format!("{set}\n$ m = a/b $")).align(align);
                let lines = t.baselines();
                assert_eq!(lines.len(), 1, "{case}");
                let (lo, hi) = extent(&t, "m = a/b");
                let inline = Text::new("$display(m = a/b)$");
                let inline = inline.baselines()[0].y - inline.root().bottom().y;
                let off = lines[0].y - lo.y - inline;
                assert!(off.abs() < EPS, "{case}: {off}");
                let x = match align {
                    Align::Left => lo.x,
                    Align::Right => hi.x,
                    _ => (lo.x + hi.x) / 2.0,
                };
                assert!((lines[0].x - x).abs() < EPS, "{case}: {} {x}", lines[0].x);
            }
        }
    }
}

/// The numbers that the source gives to its lines are drawn as if nobody asked for them.
#[test]
fn numbers_of_the_source() {
    let number = "#set par.line(numbering: \"1\")\n";
    let letter = "#show box: set par.line(numbering: \"a\")\n";
    let glyph = |c: &str| Text::new(c).root().children[0].points.len();
    for (source, pieces, lines) in [
        (format!("{number}a #box[b \\ c] d"), 6, 1),
        (format!("{number}a #box(width: 3cm)[b \\ c]"), 5, 1),
        (format!("{letter}a \\ b #box[c \\ d] e"), 7, 2),
        (format!("a\n\n{number}b"), 3, 2),
    ] {
        let t = Text::new(source.clone());
        assert_eq!(t.piece_count(), pieces, "{source}");
        assert_eq!(t.baselines().len(), lines, "{source}");
        assert!(
            (t.baselines()[0].x - extent(&t, "a").0.x).abs() < EPS,
            "{source}"
        );
    }
    // the first line without a number does not count
    let t = Text::new(format!("a\n\n{number}b"));
    let points = |v: &VItem| v.points.len();
    assert_eq!(points(t.root().children.last().unwrap()), glyph("1"));
}

/// The side of a line is that of what is in it, and not of what is drawn after it.
#[test]
fn a_shape_after_a_line_is_not_in_it() {
    let lines = [
        ("Halo", "Halo"),
        ("Halo a *b* $c/2$ _d_ e", "Halo"),
        ("Halo #underline[b]", "Halo"),
        ("One \\ Halo", "Halo"),
        ("= Halo", "Halo"),
    ];
    let shapes = [
        "#line(length: 5cm)",
        "#rect(width: 5cm)",
        "#move(dx: -2cm, line(length: 9cm))",
    ];
    for align in [Align::Left, Align::Center, Align::Right] {
        for (words, first) in lines {
            // from the first word to the point of the line
            let offset = |t: &Text| t.baselines().last().unwrap().x - extent(t, first).0.x;
            let alone = offset(&Text::new(words).align(align));
            for shape in shapes {
                let t = Text::new(format!("{words}\n\n{shape}")).align(align);
                let off = offset(&t) - alone;
                assert!(off.abs() < EPS, "{align:?} {words:?} {shape}: {off}");
            }
        }
        // and alone it is on its side
        let t = Text::new("Halo\n\n#line(length: 5cm)").align(align);
        let (lo, hi) = extent(&t, "Halo");
        let side = match align {
            Align::Left => lo.x,
            Align::Right => hi.x,
            _ => (lo.x + hi.x) / 2.0,
        };
        assert!((t.baselines()[0].x - side).abs() < EPS, "{align:?}");
    }
    // nor are the numbers of the lines, or what is in a stack
    for words in ["Halo \\ Adieu", "#stack[Halo]"] {
        let t = Text::new(format!("#set par.line(numbering: \"1\")\n{words}"));
        let x = extent(&t, "Halo").0.x;
        assert!((t.baselines()[0].x - x).abs() < EPS, "{words}");
    }
    for after in [
        "#line(length: 5cm)",
        "$ x + y + z + w + u + v $",
        "#rect(width: 5cm)",
    ] {
        let t = Text::new(format!("#stack[Halo][{after}]")).align(Align::Right);
        let x = extent(&t, "Halo").1.x;
        assert!((t.baselines()[0].x - x).abs() < EPS, "{after}");
    }
    // a line of several pieces with a box and an exponent
    let t = Text::new("a \\ b #box[ccc \\ c] d#super[2]").align(Align::Right);
    assert!((t.baselines()[1].x - extent(&t, "2").1.x).abs() < EPS);
}

#[test]
fn baselines_go_with_the_text() {
    let mut t = Text::new("Halo \\ H").align(Align::Right);
    let before = t.baselines();
    let cap = t.cap_height();
    let map = |p: Vec3| {
        let p = Quat::from_axis_angle(UP, 0.7) * Quat::from_axis_angle(OUT, 0.5) * p;
        p * 0.6 + vec3(3.0, -1.0, 0.5)
    };
    t.root_mut()
        .rotate_about(0.5, ORIGIN)
        .rotate_axis(0.7, UP, ORIGIN)
        .scale_about(0.6, ORIGIN)
        .shift(vec3(3.0, -1.0, 0.5));
    let after = t.baselines();
    assert_eq!(after.len(), 2);
    for (p, q) in before.iter().zip(&after) {
        assert_near(*q, map(*p), "moved");
    }
    assert!((t.cap_height() - 0.6 * cap).abs() < EPS);
    // turned upside down
    t.root_mut().scale_about(-1.0, ORIGIN);
    assert_near(t.baselines()[0], -after[0], "negative");
    assert!((t.cap_height() - 0.6 * cap).abs() < EPS);
    // some letters on their own do not change where the text is
    t.root_mut().children[0].root_mut().shift(UP);
    assert_near(t.baselines()[1], -after[1], "a letter");
    // and with nothing left, it is a point
    t.root_mut().scale_about(0.0, RIGHT);
    assert!(t.baselines().iter().all(|p| p.distance(RIGHT) < EPS));
    assert!(t.cap_height().abs() < EPS);
}

// ---- Other words ----

#[test]
fn reworded_keeps_the_look() {
    let t = Text::new("One curve")
        .font("DejaVu Sans Mono")
        .font_size(30.0)
        .color(BLUE)
        .wrap(4.0)
        .align(Align::Right)
        .t2c([("ratio", YELLOW)])
        .backdrop(BLACK, 12.0)
        .fixed();
    let new = t.reworded("Some ratio");
    let same = Text::new("Some ratio")
        .font("DejaVu Sans Mono")
        .font_size(30.0)
        .color(BLUE)
        .wrap(4.0)
        .align(Align::Right)
        .t2c([("ratio", YELLOW)])
        .backdrop(BLACK, 12.0)
        .fixed();
    assert_eq!(new.source(), "Some ratio");
    assert_eq!(colors(&new), colors(&same));
    assert_eq!(new.root().placement, Some(Placement::Screen));
    for (a, b) in new.root().children.iter().zip(&same.root().children) {
        assert_eq!(
            (&a.backdrop, &a.fill, &a.stroke),
            (&b.backdrop, &b.fill, &b.stroke)
        );
    }
    let shift = t.baselines()[0] - same.baselines()[0];
    let mut same = VItem::from(same);
    same.root_mut().shift(shift);
    assert_same_points(new.root(), &same, "look");
    // the options are there for the next words, and for the methods of a new text
    assert_eq!(colors(&new.reworded("ratio")), [YELLOW; 5]);
    let larger = new.font_size(60.0);
    assert_eq!(larger.root().placement, Some(Placement::Screen));
    assert!((larger.cap_height() - 2.0 * t.cap_height()).abs() < EPS);

    // it faces the camera from the same point
    let mut t = Text::new("Halo").facing();
    t.root_mut().shift(RIGHT);
    assert_eq!(t.reworded("A long text").root().pivot, t.root().pivot);
}

#[test]
fn reworded_keeps_place_turn_and_scale() {
    type Edit = fn(&mut VItem);
    let edits: [(&str, Edit); 7] = [
        ("nothing", |_| {}),
        ("moved", |v| {
            v.shift(vec3(2.0, 3.0, 0.0));
        }),
        ("turned", |v| {
            v.rotate_about(30.0 * DEGREES, ORIGIN);
        }),
        ("smaller", |v| {
            v.scale_about(0.6, UR);
        }),
        ("all", |v| {
            v.scale_about(0.6, UR).rotate_about(30.0 * DEGREES, ORIGIN);
            v.shift(vec3(2.0, 3.0, 0.0));
        }),
        ("out of the plane", |v| {
            v.rotate_axis(1.0, UP, RIGHT)
                .rotate_about(0.4, ORIGIN)
                .shift(OUT);
        }),
        ("negative and stretched", |v| {
            v.scale_about(-0.5, UP).stretch(2.0, 0);
        }),
    ];
    for align in [Align::Left, Align::Center, Align::Right] {
        for (case, edit) in edits {
            let case = format!("{case} {align:?}");
            let mut t = Text::new("Curve").align(align);
            let first = t.baselines()[0];
            edit(t.root_mut());
            let new = t.reworded("Jalapeño \\ Halo");
            assert_eq!(new.baselines().len(), 2);
            assert_near(new.baselines()[0], t.baselines()[0], &case);
            assert!((new.cap_height() - t.cap_height()).abs() < EPS, "{case}");
            // the same as if the new one had been there from the start
            let mut same = Text::new("Jalapeño \\ Halo").align(align);
            let shift = first - same.baselines()[0];
            same.root_mut().shift(shift);
            // `scale` and `rotate` take points, so they do the same to both
            if !case.starts_with("negative") {
                edit(same.root_mut());
                assert_same_points(new.root(), same.root(), &case);
            }
            // back to the first words, nothing has moved
            let back = new.reworded("Curve");
            assert_same_points(back.root(), t.root(), &case);
        }
    }
}

#[test]
fn reworded_keeps_the_current_color() {
    let mut sc = Scene::new(SceneConfig::default());
    let title = sc.add(Text::new("One curve").t2c([("curve", YELLOW)]));
    // of two colors, each word goes by the options
    let new = sc.get(title).reworded("No curve");
    assert_eq!(colors(&new), [[WHITE; 2].as_slice(), &[YELLOW; 5]].concat());

    sc.play(title.anim().color(RED));
    let new = sc.get(title).reworded("No curve");
    assert_eq!(colors(&new), [RED; 7]);
    assert_eq!(colors(&new.reworded("Some curve")), [RED; 9]);
    assert_eq!(colors(&new.reworded("").reworded("Halo")), [RED; 4]);
    // the new words may have colors of their own
    let own = new.reworded("#text(rgb(\"#0000ff\"))[a] b");
    assert_eq!(colors(&own), [Color(0.0, 0.0, 1.0, 1.0), RED]);

    // a color of the words themselves goes with them
    let red = Text::new("#text(rgb(\"#ff0000\"))[Halo]").reworded("Adieu");
    assert_eq!(colors(&red), [WHITE; 5]);

    // a color that is not exact in eight bits, and how much of it is seen
    let odd = Color(0.123_456, 0.3, 0.7, 0.9);
    sc.play(title.anim().color(odd).fill_opacity(0.4));
    let new = sc.get(title).reworded("Halo");
    assert_eq!(colors(&new), [odd; 4]);
    assert!(new.root().children.iter().all(|v| v.fill.opacity == 0.4));

    // some letters of another color
    let two = sc.add(Text::new("ab").color(GREEN));
    sc.play(two.part(&[0]).anim().color(RED));
    assert_eq!(colors(&sc.get(two).reworded("abc")), [GREEN; 3]);

    // a gradient over the whole text, and an outline
    let mut t = Text::new("Halo");
    let paint = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    t.root_mut().fill(paint.clone(), 1.0);
    t.root_mut().stroke(GREEN, 2.0);
    t.root_mut().shift(UP);
    let new = t.reworded("Adieu");
    for v in &new.root().children {
        assert_eq!(v.fill, t.root().children[0].fill);
        assert_eq!(v.stroke, Stroke::new(GREEN, 2.0));
    }
}

fn assert_gradient(a: &Paint, b: &Paint) {
    let ends = |p: &Paint| match p {
        Paint::Linear { from, to, stops } => (*from, *to, stops.clone()),
        other => panic!("{other:?}"),
    };
    let (a, b) = (ends(a), ends(b));
    assert_near(a.0, b.0, "from");
    assert_near(a.1, b.1, "to");
    assert_eq!(a.2, b.2);
}

/// A pair colors its words, and not those that come after them.
#[test]
fn the_color_of_a_pair_does_not_spread() {
    let t = Text::new("Halo")
        .color(BLUE)
        .t2c([("curve", YELLOW), ("x", RED)]);
    let curve = t.reworded("curve");
    assert_eq!(colors(&curve), [YELLOW; 5]);
    assert_eq!(colors(&curve.reworded("Halo")), [BLUE; 4]);
    assert_eq!(colors(&curve.reworded("").reworded("Halo")), [BLUE; 4]);
    assert_eq!(colors(&curve.reworded("x+1")), [RED, BLUE, BLUE]);
    let x = Text::new("x").t2c([("x", YELLOW)]);
    assert_eq!(colors(&x.reworded("x+1")), [YELLOW, WHITE, WHITE]);
    // nor does an outline of the source
    let outlined = Text::new("#text(stroke: 1pt + red)[Halo]").reworded("Adieu");
    assert!(
        outlined
            .root()
            .children
            .iter()
            .all(|v| v.stroke.width == 0.0)
    );
}

/// What was done to the whole text lasts, also through words that do not show it.
#[test]
fn a_new_color_lasts() {
    let through = |t: &Text| {
        ["curve", "", "curve x"].map(|words| {
            let mut other = t.reworded(words);
            // it goes with the text while it is not seen
            other.root_mut().shift(RIGHT);
            other.reworded("Halo")
        })
    };
    let build = || {
        Text::new("Halo")
            .color(BLUE)
            .t2c([("curve", YELLOW), ("x", GREEN)])
    };
    let odd = Color(0.123_456, 0.3, 0.7, 0.9);
    for color in [RED, odd] {
        let mut sc = Scene::new(SceneConfig::default());
        let t = sc.add(build());
        sc.play(t.anim().color(color).fill_opacity(0.4));
        assert_eq!(colors(&sc.get(t).reworded("curve")), [YELLOW; 5]);
        for new in through(sc.get(t)) {
            assert_eq!(colors(&new), [color; 4]);
            assert!(new.root().children.iter().all(|v| v.fill.opacity == 0.4));
        }
    }

    let mut t = build();
    let paint = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    t.root_mut().fill(paint, 0.5).stroke(GREEN, 2.0);
    let moved = Paint::gradient(ORIGIN, RIGHT * 2.0, [RED, BLUE]);
    for new in through(&t) {
        for v in &new.root().children {
            assert_gradient(&v.fill.paint, &moved);
            assert_eq!(v.fill.opacity, 0.5);
            assert_eq!(v.stroke, Stroke::new(GREEN, 2.0));
        }
    }

    // over the words of a pair, and then through other words
    let mut t = build().reworded("curve");
    t.root_mut().fill(RED, 1.0);
    for new in through(&t) {
        assert_eq!(colors(&new), [RED; 4]);
        assert_eq!(colors(&new.reworded("curve")), [RED; 5]);
    }
    // letter by letter
    let mut t = build();
    for v in &mut t.root_mut().children {
        v.fill(RED, 1.0);
    }
    for new in through(&t) {
        assert_eq!(colors(&new), [RED; 4]);
    }
    // turned and scaled while it is not seen
    let mut t = build();
    t.root_mut()
        .fill(Paint::gradient(LEFT, RIGHT, [RED, BLUE]), 1.0);
    let edit = |v: &mut VItem| {
        v.scale_about(0.5, UR)
            .rotate_axis(1.0, vec3(1.0, 2.0, 3.0), ORIGIN);
    };
    let mut hidden = t.reworded("curve");
    edit(hidden.root_mut());
    edit(t.root_mut());
    let (new, same) = (hidden.reworded("Halo"), &t.root().children[0]);
    assert_gradient(&new.root().children[0].fill.paint, &same.fill.paint);
    // an option starts again
    assert_eq!(
        colors(&t.reworded("").color(GREEN).reworded("Halo")),
        [GREEN; 4]
    );

    // one letter of another color later on
    let mut t = build();
    t.root_mut().fill(RED, 0.4);
    let mut t = t.reworded("Halo");
    t.root_mut().children[0]
        .root_mut()
        .root_mut()
        .fill(GREEN, 1.0);
    let new = t.reworded("Adieu");
    assert_eq!(colors(&new), [RED; 5]);
    assert!(new.root().children.iter().all(|v| v.fill.opacity == 0.4));
}

/// Also if the new color is the one of the options, which a pair hid.
#[test]
fn the_color_of_the_options_over_a_pair() {
    for words in ["no x", "x"] {
        let mut t = Text::new(words).color(BLUE).t2c([("x", YELLOW)]);
        t.root_mut().fill(BLUE, 1.0);
        let new = t.reworded("x y");
        assert_eq!(colors(&new), [BLUE; 2], "{words}");
        for between in ["x", "", "y"] {
            let later = new.reworded(between).reworded("y x");
            assert_eq!(colors(&later), [BLUE; 2], "{words} {between}");
        }
    }
    let mut sc = Scene::new(SceneConfig::default());
    let t = sc.add(Text::new("no x").t2c([("x", YELLOW)]));
    sc.play(t.anim().color(WHITE));
    let new = sc.get(t).reworded("x y");
    assert_eq!(colors(&new), [WHITE; 2]);
    assert_eq!(colors(&new.reworded("x")), [WHITE]);

    // back to it from another color, and back to opaque and without an outline
    let mut t = Text::new("no x").color(BLUE).t2c([("x", YELLOW)]);
    t.root_mut().fill(RED, 0.4).stroke(GREEN, 2.0);
    let mut t = t.reworded("no x");
    t.root_mut().fill(BLUE, 1.0).stroke(GREEN, 0.0);
    for new in [t.reworded("x y"), t.reworded("").reworded("x y")] {
        assert_eq!(colors(&new), [BLUE; 2]);
        for v in &new.root().children {
            assert_eq!((v.fill.opacity, v.stroke.width), (1.0, 0.0));
        }
    }
    // and without the backdrop of the options
    let mut t = Text::new("no x").backdrop(BLACK, 12.0);
    for v in &mut t.root_mut().children {
        v.backdrop = None;
    }
    for new in [t.reworded("x y"), t.reworded("").reworded("x y")] {
        assert!(new.root().children.iter().all(|v| v.backdrop.is_none()));
    }
}

/// One letter of a pair with another color does not take the pair away.
#[test]
fn a_letter_of_a_pair_is_not_the_whole_text() {
    let mut t = Text::new("no curve").t2c([("curve", YELLOW)]);
    for v in &mut t.root_mut().children[..2] {
        v.fill(RED, 1.0).stroke(RED, 2.0);
    }
    let mut t = t.reworded("no curve");
    t.root_mut().children[3]
        .root_mut()
        .root_mut()
        .fill(GREEN, 1.0)
        .stroke(GREEN, 1.0);
    let new = t.reworded("y curve");
    assert_eq!(colors(&new), [[RED].as_slice(), &[YELLOW; 5]].concat());
    assert_eq!(outlines(&new), [[RED].as_slice(), &[YELLOW; 5]].concat());
}

/// An outline over the words of a pair stays, and the pair still fills them.
#[test]
fn an_outline_over_a_pair_lasts() {
    for words in ["no x", "x"] {
        let mut t = Text::new(words).t2c([("x", YELLOW)]);
        t.root_mut().stroke(GREEN, 2.0);
        for between in ["no x", "x", "", "y"] {
            let new = t.reworded(between).reworded("no x");
            assert_eq!(colors(&new), [WHITE, WHITE, YELLOW], "{words} {between}");
            assert_eq!(outlines(&new), [GREEN; 3], "{words} {between}");
            assert!(new.root().children.iter().all(|v| v.stroke.width == 2.0));
        }
        // a pair that comes later is over the outline
        let new = t.reworded("no x").t2c([("n", RED)]);
        for new in [new.reworded("no x"), new.reworded("").reworded("no x")] {
            assert_eq!(colors(&new), [RED, WHITE, YELLOW], "{words}");
            assert_eq!(outlines(&new), [RED, GREEN, GREEN], "{words}");
        }
    }
    // also if there are no pairs left from before
    let mut t = Text::new("x").t2c([("x", YELLOW)]);
    t.root_mut().fill(BLUE, 1.0).stroke(GREEN, 2.0);
    let new = t.reworded("no").t2c([("x", RED)]).reworded("no x");
    assert_eq!(colors(&new), [BLUE, BLUE, RED]);
    assert_eq!(outlines(&new), [GREEN, GREEN, RED]);
    // an outline that is not seen is not over anything
    let mut t = Text::new("x").t2c([("x", YELLOW)]);
    t.root_mut().stroke(GREEN, 0.0);
    let mut t = t.reworded("no");
    t.root_mut().stroke(GREEN, 2.0);
    assert_eq!(outlines(&t.reworded("no x")), [GREEN, GREEN, YELLOW]);
    // the source has the last word on its own outlines
    let mut t = Text::new("x").t2c([("x", YELLOW)]);
    t.root_mut().stroke(GREEN, 2.0);
    let new = t.reworded("#text(stroke: 1pt + rgb(\"#0000ff\"))[a] x");
    assert_eq!(outlines(&new), [Color(0.0, 0.0, 1.0, 1.0), GREEN]);
}

#[test]
fn a_pair_colors_what_is_not_seen() {
    let mut t = Text::new("no x").color(BLUE).t2c([("x", YELLOW)]);
    t.root_mut().scale_opacity(0.0);
    let new = t.reworded("x y");
    assert_eq!(colors(&new), [YELLOW, BLUE]);
    assert!(new.root().children.iter().all(|v| v.fill.opacity == 0.0));
    // nor is the pair taken for a change later
    assert_eq!(colors(&new.reworded("y x")), [BLUE, YELLOW]);
}

#[test]
fn reworded_to_a_longer_text_wraps() {
    let mut t = Text::new("Halo").wrap(4.0).align(Align::Center);
    t.root_mut().scale_about(0.5, ORIGIN).shift(UP * 3.0);
    let new = t.reworded("A title that is much longer than the one there was");
    assert!(new.baselines().len() >= 3);
    assert!(new.root().width() <= 2.0 + EPS);
    assert_near(new.baselines()[0], t.baselines()[0], "longer");
    assert!(new.root().center().x.abs() < EPS);
    // the rest goes down
    assert!(new.baselines()[1].y < t.baselines()[0].y);
}

#[test]
fn empty_texts() {
    for src in ["", "   "] {
        let empty = Text::new(src);
        assert!(empty.baselines().is_empty());
        assert!(empty.cap_height() > 0.2);
        let mut t = Text::new("Halo").align(Align::Right).fixed();
        t.root_mut()
            .rotate_about(0.3, ORIGIN)
            .scale_about(0.6, UR)
            .shift(UP);
        let mut gone = t.reworded(src);
        assert!(gone.baselines().is_empty() && gone.piece_count() == 0);
        assert!((gone.cap_height() - t.cap_height()).abs() < EPS);
        assert_eq!(gone.root().placement, Some(Placement::Screen));
        // it remembers where it was, also through another empty one, and moves
        assert_same_points(gone.reworded("Halo").root(), t.root(), "back");
        assert_same_points(
            gone.reworded(" ").reworded("Halo").root(),
            t.root(),
            "twice",
        );
        gone.root_mut().shift(RIGHT);
        t.root_mut().shift(RIGHT);
        assert_same_points(gone.reworded("Halo").root(), t.root(), "moved");
        assert!(finite(&gone));
        // from a new one, it is a new text
        let new = empty.reworded("Halo");
        assert_same_points(new.root(), Text::new("Halo").root(), "new");
        assert!(finite(&new));
    }
}

#[test]
fn without_a_size() {
    let mut t = Text::new("Halo");
    t.root_mut().scale_about(0.0, RIGHT);
    let new = t.reworded("Adieu");
    assert!(finite(&new) && new.root().center().distance(RIGHT) < EPS);
    assert!(finite(&new.reworded("Halo")) && finite(&new.reworded("").reworded("a")));
    // one that is seen as a line
    let mut t = Text::new("Halo");
    t.root_mut().stretch(0.0, 1);
    assert!(finite(&t) && finite(&t.reworded("Adieu")));
}

#[test]
fn after_a_transform() {
    let mut sc = Scene::new(SceneConfig::default());
    let t = sc.add(Text::new("Halo"));
    let height = Text::new("Halo").root().height();
    let circle = Circle::new(height)
        .fill(RED, 0.5)
        .shift(vec3(3.0, 1.0, 0.0));
    sc.play(Transform::new(t, circle));
    // twice as high, around the center of the circle
    let now = sc.get(t).clone();
    assert!((now.cap_height() - 2.0 * Text::new("Halo").cap_height()).abs() < EPS);
    let same = now.reworded("Halo");
    assert_near(same.root().center(), vec3(3.0, 1.0, 0.0), "center");
    assert!((same.root().height() - 2.0 * height).abs() < EPS);
    let new = now.reworded("Jalapeño");
    assert_near(new.baselines()[0], now.baselines()[0], "circle");
    assert!(finite(&new) && new.root().points.is_empty());
    assert_eq!(new.piece_count(), new.root().children.len());

    // into other words, which keep their color
    let t = sc.add(Text::new("Halo"));
    let other = Text::new("Some other").color(RED).shift(UP * 2.0);
    sc.play(Transform::new(t, other.clone()));
    let new = sc.get(t).reworded("Adieu");
    assert_eq!(colors(&new), [RED; 5]);
    assert!((new.root().center().y - 2.0).abs() < 0.2);

    // into nothing, or something without a height
    for target in [VItem::empty(), Line::new(LEFT, RIGHT).build()] {
        let t = sc.add(Text::new("Halo"));
        sc.play(Transform::new(t, target));
        let new = sc.get(t).reworded("Halo");
        assert!(finite(sc.get(t)) && finite(&new));
        assert!((new.root().height() - height).abs() < EPS);
    }

    // bent, so no scale and turn explains it
    let mut bent = Text::new("Halo");
    bent.root_mut()
        .apply_fn(&|p| vec3(p.x, p.y + p.x * p.x, 0.0));
    let new = bent.reworded("Halo");
    let (a, b) = (new.root().center(), bent.root().center());
    assert!((a.y - b.y).abs() < EPS && (a.x - b.x).abs() < EPS);
}

#[test]
fn the_new_words_can_be_selected() {
    let mut sc = Scene::new(SceneConfig::default());
    let title = sc.add(Text::new("The derivative"));
    sc.play(title.anim().scale(0.6).move_to(UL));
    let new = sc.get(title).reworded("The tangent line");
    sc.set(title, |t| *t = new);
    assert_eq!(sc.get(title).source(), "The tangent line");
    let cap = Text::new("The derivative").cap_height();
    assert!((sc.get(title).cap_height() - 0.6 * cap).abs() < EPS);
    sc.play(title.select("tangent").anim().color(YELLOW));
    let now = colors(sc.get(title));
    assert_eq!(now[..3], [WHITE; 3]);
    assert_eq!(now[3..10], [YELLOW; 7]);
    assert_eq!(now[10..], [WHITE; 4]);
}

#[test]
fn the_errors_are_the_usual_ones() {
    let message = |f: &dyn Fn()| {
        let f = std::panic::AssertUnwindSafe(f);
        let panic = std::panic::catch_unwind(f).unwrap_err();
        panic.downcast_ref::<String>().unwrap().clone()
    };
    let t = Text::new("a").font("No Such Font");
    let wanted = TextError::UnknownFont("No Such Font".into()).to_string();
    assert_eq!(message(&|| drop(t.baselines())), wanted);
    assert_eq!(message(&|| drop(t.reworded("b"))), wanted);
    assert_eq!(message(&|| assert!(t.cap_height() > 0.0)), wanted);
    let wanted = Text::try_new("#foo").unwrap_err().to_string();
    assert_eq!(message(&|| drop(Text::new("a").reworded("#foo"))), wanted);
}
