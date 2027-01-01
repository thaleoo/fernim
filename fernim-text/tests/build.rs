//! Compiling `Tex` / `Text`: placement, cache, errors and color.

use fernim_core::prelude::*;
use fernim_text::{Align, Tex, Text, TextError, compile_count};

#[test]
fn centered_and_scaled() {
    let f = Tex::new("x").font_size(48.0);
    let (min, max) = f.root().bounding_box().expect("x has points");
    let center = (min + max) * 0.5;
    assert!(center.length() < 1e-3, "{center:?}");
    let h = max.y - min.y;
    assert!(h > 0.2 && h < 0.6, "{h}");
}

#[test]
fn same_source_same_tree() {
    // Two real compiles, not a cache hit: the tree must be bit-identical.
    for build in [
        || Tex::new("e^(i pi) + 1 = 0").font_size(36.0),
        || Tex::new("sqrt(x) + sin x + mat(1, 2; 3, 4)"),
    ] {
        let a = build().try_build_uncached().unwrap();
        let b = build().try_build_uncached().unwrap();
        assert_eq!(a.root(), b.root());
        assert_eq!(
            (0..a.piece_count())
                .map(|i| a.piece_range(i))
                .collect::<Vec<_>>(),
            (0..b.piece_count())
                .map(|i| b.piece_range(i))
                .collect::<Vec<_>>()
        );
    }
    let c = Text::new("Halo *world*").try_build_uncached().unwrap();
    let d = Text::new("Halo *world*").try_build_uncached().unwrap();
    assert_eq!(c.root(), d.root());
}

#[test]
fn fraction_line_is_a_filled_rectangle() {
    let f = Tex::new("a/b");
    let line = &f.root().children[1];
    assert_eq!(f.piece_range(1), Some(0..3));
    assert!(line.has_fill() && !line.has_stroke(), "{line:?}");
    assert_eq!(line.fill.paint.color(), WHITE);
    assert!(line.height() > 0.0 && line.width() > line.height() * 5.0);
}

#[test]
fn second_build_hits_cache() {
    let src = "a^2 + b^2 = c^2 // cache test";
    let first = Tex::new(src).try_build().unwrap();
    let count = compile_count();
    let second = Tex::new(src).try_build().unwrap();
    assert_eq!(compile_count(), count);
    assert_eq!(first.root(), second.root());
}

#[test]
fn syntax_error_try_new_is_err_with_line_and_caret() {
    // Typst 0.15 accepts an unclosed `(` in math and draws it literally, so
    // `x^(` is not an error; an unclosed function call is.
    assert!(Tex::try_new("x^(").is_ok());
    let err = Tex::try_new("x + frac(a").unwrap_err();
    let TextError::Compile { message } = &err else {
        panic!("{err:?}")
    };
    assert!(message.contains("unclosed delimiter"), "{message}");
    assert!(message.contains("1:9"), "{message}");
    assert!(message.contains('^'), "{message}");
    // The diagnostic quotes the user's source, not the preamble.
    assert!(message.contains("1 | x + frac(a"), "{message}");
    assert!(!message.contains("#set"), "{message}");
}

#[test]
fn syntax_error_reports_lines_of_the_user_source() {
    let err = Text::try_new("first line\\\n#foo").unwrap_err();
    let TextError::Compile { message } = &err else {
        panic!("{err:?}")
    };
    assert!(message.contains("unknown variable: foo"), "{message}");
    assert!(message.contains("2:2"), "{message}");
}

#[test]
#[should_panic(expected = "1:")]
fn syntax_error_new_panics() {
    let f = Tex::new("x + frac(a");
    let _ = f.root();
}

#[test]
fn unknown_font_is_error() {
    let t = Text::try_new("a").unwrap().font("No Such Font 123");
    match t.try_build() {
        Err(TextError::UnknownFont(family)) => assert_eq!(family, "No Such Font 123"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unknown_font_inside_source_is_error() {
    let err = Text::try_new("#set text(font: \"No Such Font 456\")\nhi").unwrap_err();
    assert!(
        matches!(err, TextError::UnknownFont(ref f) if f == "No Such Font 456"),
        "{err:?}"
    );
}

#[test]
fn bundled_fonts_need_no_system_scan() {
    for family in [
        "New Computer Modern",
        "Libertinus Serif",
        "DejaVu Sans Mono",
    ] {
        let t = Text::try_new("Ag").unwrap().font(family).try_build();
        assert!(t.is_ok(), "{family}: {t:?}");
    }
}

#[test]
fn color_default_white_typst_color_wins() {
    let t = Text::new("#text(red)[a]b");
    assert_eq!(t.piece_count(), 2);
    let a = &t.root().children[0];
    let b = &t.root().children[1];
    // Typst's `red` is #ff4136.
    assert!(
        (a.fill.paint.color().0 - 1.0).abs() < 1e-3,
        "{:?}",
        a.fill.paint.color()
    );
    assert!(
        (a.fill.paint.color().1 - 0x41 as f32 / 255.0).abs() < 1e-3,
        "{:?}",
        a.fill.paint.color()
    );
    assert!(
        (a.fill.paint.color().2 - 0x36 as f32 / 255.0).abs() < 1e-3,
        "{:?}",
        a.fill.paint.color()
    );
    assert_eq!(b.fill.paint.color(), WHITE);
    assert_eq!(b.fill.opacity, 1.0);
    assert!(!b.has_stroke());
}

#[test]
fn color_option_sets_the_default_fill() {
    let t = Text::new("ab").color(BLUE);
    for p in &t.root().children {
        assert!(
            (p.fill.paint.color().0 - BLUE.0).abs() < 1e-3,
            "{:?}",
            p.fill.paint.color()
        );
        assert!(
            (p.fill.paint.color().2 - BLUE.2).abs() < 1e-3,
            "{:?}",
            p.fill.paint.color()
        );
    }
}

#[test]
fn no_network_import_fails() {
    let err = Text::try_new("#import \"@preview/x:0.1.0\"").unwrap_err();
    assert!(matches!(err, TextError::Compile { .. }), "{err:?}");
}

#[test]
fn width_wraps_lines() {
    let one = Text::new("one two three four five six");
    let wrapped = Text::new("one two three four five six").wrap(2.0);
    assert!(wrapped.root().width() <= 2.0 + 1e-3);
    assert!(wrapped.root().height() > one.root().height() * 1.5);
}

#[test]
fn into_vitem_keeps_pieces() {
    let f = Tex::new("a + b");
    let n = f.piece_count();
    let v: VItem = f.into();
    assert_eq!(v.children.len(), n);
    assert!(v.points.is_empty());
}

#[test]
fn round_capped_line_stays_stroked() {
    let t = Text::new("#line(length: 2cm, stroke: (cap: \"round\"))");
    assert_eq!(t.piece_count(), 1);
    let line = &t.root().children[0];
    assert!(line.has_stroke() && !line.has_fill(), "{line:?}");

    let t = Text::new("#line(length: 2cm, stroke: (dash: \"dashed\"))");
    let line = &t.root().children[0];
    assert!(line.has_stroke() && !line.has_fill(), "{line:?}");

    // A butt-capped solid line becomes a filled rectangle.
    let t = Text::new("#line(length: 2cm)");
    let line = &t.root().children[0];
    assert!(line.has_fill() && !line.has_stroke(), "{line:?}");
}

#[test]
fn align_places_the_lines() {
    // Same letter everywhere, so the ink edges of the lines are comparable.
    let edges = |align: Align| {
        let t = Text::new("HHHH \\\nHH").align(align);
        let pieces = &t.root().children;
        assert_eq!(pieces.len(), 6);
        assert!(pieces[4].top().y < pieces[3].bottom().y, "two lines");
        let line = |a: usize, b: usize| (pieces[a].left().x, pieces[b].right().x);
        let ((l1, r1), (l2, r2)) = (line(0, 3), line(4, 5));
        (l2 - l1, r1 - r2)
    };
    let (left, right) = edges(Align::Left);
    assert!(left.abs() < 1e-4 && right > 0.1, "{left} {right}");
    let (left, right) = edges(Align::Center);
    assert!((left - right).abs() < 1e-4 && left > 0.1, "{left} {right}");
    let (left, right) = edges(Align::Right);
    assert!(right.abs() < 1e-4 && left > 0.1, "{left} {right}");
}

#[test]
fn backdrop_goes_to_every_piece_and_survives_a_rebuild() {
    let halo = Some(Stroke::new(BLACK, 9.0));
    let all = |v: &VItem| v.children.iter().all(|c| c.backdrop == halo);
    let text = Text::new("abc").backdrop(BLACK, 9.0);
    assert!(all(text.root()));
    // the compiled item is shared, and this one has none
    let plain = Text::new("abc");
    assert!(plain.root().children.iter().all(|c| c.backdrop.is_none()));
    assert!(all(text.font_size(30.0).t2c([("a", RED)]).root()));

    // after it is built, the edits are kept
    let mut tex = Tex::new("x^2").try_build().unwrap();
    tex.root_mut().shift(UP);
    let tex = tex.backdrop(BLACK, 9.0);
    assert!(all(tex.root()));
    assert!((tex.root().center() - UP).length() < 1e-3);
}

#[test]
fn the_cache_has_an_end() {
    let text = |i: usize| Text(format!("*{i}*")).font_size(31.0);
    let first = text(0).root().clone();
    for i in 1..=1100 {
        let _ = text(i).root();
        // one that is used now and then stays
        let count = compile_count();
        assert!(text(0).root() == &first);
        assert_eq!(compile_count(), count);
    }
    // and one that is not is made again, the same
    let count = compile_count();
    assert!(text(1).root().width() > 0.0);
    assert_eq!(compile_count(), count + 1);
}
