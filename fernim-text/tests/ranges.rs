//! Source ranges of the pieces of `Tex` / `Text`. No GPU involved.

use fernim_core::prelude::*;
use fernim_text::{Tex, Text};

/// The source text each selected piece maps to.
fn texts(src: &str, ranges: impl IntoIterator<Item = Option<std::ops::Range<usize>>>) -> Vec<&str> {
    ranges
        .into_iter()
        .map(|r| &src[r.expect("selected piece has a range")])
        .collect()
}

#[test]
fn math_ranges_select_repeated_variable() {
    let f = Tex::new("x^2 + x");
    assert_eq!(f.pieces_for("x").len(), 2);
    assert!(
        f.pieces_for("x")
            .iter()
            .all(|&i| f.piece_range(i).map(|r| &f.source()[r]) == Some("x"))
    );
    assert_eq!(f.pieces_for("2").len(), 1);
}

#[test]
fn math_ranges_pi_is_one_piece() {
    let f = Tex::new("e^(i pi)");
    let pi = f.pieces_for("pi");
    assert_eq!(pi.len(), 1);
    assert_eq!(f.piece_range(pi[0]), Some(5..7));
}

#[test]
fn math_ranges_skip_empty_matches() {
    let f = Tex::new("e^(i pi)");
    let i = f.pieces_for("i");
    assert_eq!(i.len(), 1);
    assert_eq!(f.piece_range(i[0]), Some(3..4));
}

#[test]
fn math_ranges_numbers_split_per_digit() {
    let f = Tex::new("x^12");
    let one = f.pieces_for("1");
    assert_eq!(one.len(), 1);
    assert_eq!(f.piece_range(one[0]), Some(2..3));
    assert_eq!(f.pieces_for("12").len(), 2);
    assert_eq!(
        texts(
            f.source(),
            f.pieces_for("12").iter().map(|&i| f.piece_range(i))
        ),
        ["1", "2"]
    );
}

#[test]
fn math_ranges_decimal_number_split_per_char() {
    let f = Tex::new("3.25");
    assert_eq!(f.piece_count(), 4);
    let all: Vec<_> = (0..f.piece_count()).map(|i| f.piece_range(i)).collect();
    assert_eq!(texts(f.source(), all), ["3", ".", "2", "5"]);
}

#[test]
fn math_ranges_quoted_text_split_per_char() {
    let f = Tex::new(r#"x "ab" y"#);
    let a = f.pieces_for("a");
    assert_eq!(a.len(), 1);
    assert_eq!(f.piece_range(a[0]), Some(3..4));
    assert_eq!(f.pieces_for("ab").len(), 2);
}

#[test]
fn math_ranges_fraction_line_needs_whole_expr() {
    let f = Tex::new("a/b");
    assert_eq!(f.piece_count(), 3);
    assert_eq!(f.pieces_for("a").len(), 1);
    assert_eq!(f.pieces_for("a/b").len(), 3);
}

#[test]
fn markup_escapes_keep_ranges_in_source() {
    let t = Text::new(r"a \* b -- c");
    let src = t.source();
    assert!(t.piece_count() >= 5);
    for i in 0..t.piece_count() {
        if let Some(r) = t.piece_range(i) {
            assert!(r.start <= r.end && r.end <= src.len(), "piece {i}: {r:?}");
            assert!(src.is_char_boundary(r.start) && src.is_char_boundary(r.end));
        }
    }
    let b = t.pieces_for("b");
    assert_eq!(b.len(), 1);
    assert_eq!(t.piece_range(b[0]), Some(5..6));
    // The escape and the shorthand map to their whole source text.
    assert_eq!(t.pieces_for(r"\*").len(), 1);
    assert_eq!(t.pieces_for("--").len(), 1);
    assert_eq!(t.pieces_for("c").len(), 1);
}

/// The source text of every piece, in piece order (`None` for no range).
fn all_texts<'a>(
    src: &'a str,
    f: &impl Fn(usize) -> Option<std::ops::Range<usize>>,
    n: usize,
) -> Vec<Option<&'a str>> {
    (0..n).map(|i| f(i).map(|r| &src[r])).collect()
}

#[test]
fn pieces_are_in_source_order() {
    let f = Tex::new("a/b + c");
    let got = all_texts(f.source(), &|i| f.piece_range(i), f.piece_count());
    assert_eq!(
        got,
        [Some("a"), Some("a/b"), Some("b"), Some("+"), Some("c")]
    );

    let f = Tex::new("sqrt(x)");
    let got = all_texts(f.source(), &|i| f.piece_range(i), f.piece_count());
    assert_eq!(got, [Some("sqrt(x)"), Some("sqrt(x)"), Some("x")]);
    // The radical sign comes before the bar.
    let kids = &f.root().children;
    assert!(kids[0].left().x < kids[1].left().x);

    let f = Tex::new("e^(i pi)");
    let got = all_texts(f.source(), &|i| f.piece_range(i), f.piece_count());
    assert_eq!(got, [Some("e"), Some("i"), Some("pi")]);
}

#[test]
fn closing_delimiter_goes_after_its_content() {
    // Both brackets of `mat` carry the range of the whole call; the closing
    // one is right of everything it contains, so it goes last.
    let f = Tex::new("mat(1, 2; 3, 4)");
    let got = all_texts(f.source(), &|i| f.piece_range(i), f.piece_count());
    let whole = Some("mat(1, 2; 3, 4)");
    assert_eq!(
        got,
        [whole, Some("1"), Some("2"), Some("3"), Some("4"), whole]
    );
    let kids = &f.root().children;
    assert!(kids[0].center().x < 0.0 && kids[5].center().x > 0.0);
}

#[test]
fn wrapped_text_keeps_lines_in_order() {
    let src = "aa bb $a/b$ cc dd ee ff gg hh";
    let t = Text::new(src).wrap(2.5);
    let words: Vec<(usize, f32)> = ["aa", "bb", "cc", "dd", "ee", "ff", "gg", "hh"]
        .iter()
        .map(|w| {
            let i = t.pieces_for(w)[0];
            (i, t.root().children[i].center().y)
        })
        .collect();
    assert!(
        words[0].1 - words[7].1 > 0.3,
        "text did not wrap: {words:?}"
    );
    // Source order, and never back up to a higher line.
    for w in words.windows(2) {
        assert!(w[0].0 < w[1].0, "{words:?}");
        assert!(w[1].1 <= w[0].1 + 0.15, "{words:?}");
    }
    // The first line (with the fraction) is complete before the second
    // line starts: every piece before `cc` is above it, every piece from
    // `cc` on is below the first line.
    let (cc, cc_y) = words[2];
    let first_y = words[0].1;
    assert!(first_y - cc_y > 0.3, "{words:?}");
    let ys: Vec<f32> = t.root().children.iter().map(|p| p.center().y).collect();
    assert!(ys[..cc].iter().all(|&y| y > cc_y + 0.3), "{ys:?}");
    assert!(ys[cc..].iter().all(|&y| y < first_y - 0.3), "{ys:?}");
}

#[test]
fn operators_get_their_identifier_range() {
    let f = Tex::new("sin x + sin y");
    let sin = f.pieces_for("sin");
    assert_eq!(sin.len(), 6);
    let starts: Vec<_> = sin.iter().map(|&i| f.piece_range(i).unwrap()).collect();
    assert_eq!(starts, [0..3, 0..3, 0..3, 8..11, 8..11, 8..11]);

    // The `i` of `sin` is not a piece of its own, so "i" picks the lone i.
    let f = Tex::new("sin x + i");
    let i = f.pieces_for("i");
    assert_eq!(i.len(), 1);
    assert_eq!(f.piece_range(i[0]), Some(8..9));

    let f = Tex::new("lim_(x -> 0) f(x)");
    assert_eq!(f.pieces_for("lim").len(), 3);
    let f = Tex::new("liminf_n a_n");
    assert_eq!(f.pieces_for("liminf").len(), 6);
    let f = Tex::new("integral f dif x");
    assert_eq!(f.pieces_for("dif").len(), 1);
}

#[test]
fn operators_without_matching_counts_stay_unranged() {
    // `#let` reuses one `sin` twice: one identifier, two drawn runs.
    let f = Text::new("#let s = $sin$\n#s #s");
    assert!(f.pieces_for("sin").is_empty());
    assert_eq!(f.piece_count(), 6);
}

#[test]
fn quoted_numbers_split_per_char() {
    let f = Tex::new(r#""3.5""#);
    let got = all_texts(f.source(), &|i| f.piece_range(i), f.piece_count());
    assert_eq!(got, [Some("3"), Some("."), Some("5")]);
    assert_eq!(f.piece_range(0), Some(1..2));
}

#[test]
fn utf8_ranges() {
    let t = Text::new("ñandú x");
    let n = t.pieces_for("ñ");
    assert_eq!(n.len(), 1);
    assert_eq!(t.piece_range(n[0]), Some(0..2));
    assert_eq!(t.pieces_for("ú").len(), 1);
    for i in 0..t.piece_count() {
        let r = t.piece_range(i).unwrap();
        assert!(t.source().is_char_boundary(r.start) && t.source().is_char_boundary(r.end));
    }

    let f = Tex::new("α + x");
    let a = f.pieces_for("α");
    assert_eq!(
        a.iter().map(|&i| f.piece_range(i)).collect::<Vec<_>>(),
        [Some(0..2)]
    );
}

#[test]
fn ranges_exclude_wrapper() {
    for src in [
        "x",
        "a/b",
        "sqrt(x) + 1",
        "sum_(i=0)^n i",
        "(a + b)^2",
        "mat(1, 2; 3, 4)",
    ] {
        let f = Tex::new(src);
        assert!(f.piece_count() > 0);
        for i in 0..f.piece_count() {
            if let Some(r) = f.piece_range(i) {
                assert!(r.end <= src.len(), "{src:?} piece {i}: {r:?}");
            }
        }
        let inline = Tex::inline(src);
        for i in 0..inline.piece_count() {
            if let Some(r) = inline.piece_range(i) {
                assert!(r.end <= src.len(), "{src:?} piece {i}: {r:?}");
            }
        }
    }
}

#[test]
fn pieces_in_selects_contained_ranges() {
    let f = Tex::new("x^2 + x");
    // "x^2" covers the first x and the 2, not the plus or the second x.
    assert_eq!(f.pieces_in(0..3).len(), 2);
    assert!(f.pieces_in(1..2).is_empty());
}

/// Checks that every piece ranged on an operator identifier sits just left
/// of the glyph of the variable written right after that identifier
/// (`sin a`: the `s`, `i`, `n` ranged on this `sin` are left of this `a`).
/// A swapped pairing puts them next to another variable and fails.
fn assert_operators_next_to_their_argument(f: &Tex) {
    let src = f.source();
    let kids = &f.root().children;
    for i in 0..f.piece_count() {
        let Some(r) = f.piece_range(i) else { continue };
        if &src[r.clone()] != "sin" {
            continue;
        }
        let arg = r.end + 1..r.end + 2;
        let j = (0..f.piece_count())
            .find(|&j| f.piece_range(j) == Some(arg.clone()))
            .expect("argument piece");
        let (p, q) = (kids[i].center(), kids[j].center());
        assert!(
            q.x > p.x && q.x - p.x < 1.0 && (q.y - p.y).abs() < 0.15,
            "{src:?}: piece {i} ranged {r:?} is not next to {arg:?}: {p:?} vs {q:?}"
        );
    }
}

#[test]
fn operators_in_matrix_cells_are_not_mispaired() {
    // Typst pushes matrix cells column by column.
    let f = Tex::new("mat(sin a, sin b; sin c, sin d)");
    assert_operators_next_to_their_argument(&f);
}

#[test]
fn operators_in_scripts_are_not_mispaired() {
    // Typst pushes the superscript before the subscript.
    for src in ["x_(sin a)^(sin b)", "sum_(sin a)^(sin b) c"] {
        let f = Tex::new(src);
        assert_operators_next_to_their_argument(&f);
    }
}

#[test]
fn shadowed_operator_is_not_paired() {
    // `sin` is rebound to show `x`; the only drawn "sin" is the `op`.
    let t = Text::new("#let sin = $x$\n$sin + op(\"sin\")$");
    let src = t.source();
    for i in 0..t.piece_count() {
        if let Some(r) = t.piece_range(i) {
            assert_ne!(&src[r.clone()], "sin", "piece {i} ranged {r:?}");
        }
    }
    assert!(t.pieces_for("sin").is_empty());
}

/// Asserts that no piece has a range whose source text is `name`.
fn assert_no_piece_ranged_on(t: &Text, name: &str) {
    let src = t.source();
    for i in 0..t.piece_count() {
        if let Some(r) = t.piece_range(i) {
            assert_ne!(&src[r.clone()], name, "piece {i} ranged {r:?}");
        }
    }
}

#[test]
fn text_font_markers_are_not_operator_candidates() {
    // The fourth marker draws "d" in the text font; the only `dif` is never
    // drawn. The marker must not take its range.
    let t = Text::new("#set enum(numbering: \"a\")\n#let g = $dif$\n+ one\n+ two\n+ three\n+ four");
    assert_no_piece_ranged_on(&t, "dif");
}

#[test]
fn escaped_operator_string_blocks_pairing() {
    // `op("s\u{69}n")` draws "sin"; the `sin` identifier is never drawn.
    let t = Text::new("#let f = $sin$\n$op(\"s\\u{69}n\")$");
    assert_eq!(t.piece_count(), 3);
    assert_no_piece_ranged_on(&t, "sin");
    assert!((0..3).all(|i| t.piece_range(i).is_none()));
}
