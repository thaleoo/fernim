//! Selection of pieces in a scene and `t2c`. No GPU involved.

use fernim_core::prelude::*;
use fernim_text::{Tex, Text, TextHandleExt};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn panic_message(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let err = std::panic::catch_unwind(f).unwrap_err();
    err.downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap()
}

#[test]
fn named_operator_gives_three_pieces() {
    assert_eq!(Text::new("$sin x$").pieces_for("sin").len(), 3);
}

#[test]
fn select_colors_only_matches() {
    let mut sc = scene();
    let f = sc.add(Tex::new("x^2 + x"));
    let xs = f.select("x");
    sc.play(xs.anim().color(RED));
    let item = sc.get(f);
    let color_of = |p: &str| {
        let i = item.pieces_for(p)[0];
        item.root().children[i].fill.paint.color()
    };
    assert_eq!(color_of("2"), WHITE);
    for i in item.pieces_for("x") {
        assert_eq!(item.root().children[i].fill.paint.color(), RED);
    }
    assert_eq!(item.pieces_for("x").len(), 2);
}

#[test]
fn select_nth_picks_one() {
    let mut sc = scene();
    let f = sc.add(Tex::new("x + x + x"));
    let second = f.select_nth("x", 1);
    sc.play(second.anim().color(RED));
    let item = sc.get(f);
    let fills: Vec<Color> = item
        .root()
        .children
        .iter()
        .map(|c| c.fill.paint.color())
        .collect();
    let reds: Vec<usize> = (0..fills.len()).filter(|&i| fills[i] == RED).collect();
    assert_eq!(reds, vec![item.pieces_for("x")[1]]);
}

#[test]
fn select_nth_past_the_end_panics() {
    let msg = panic_message(|| {
        let mut sc = scene();
        let f = sc.add(Tex::new("x + x"));
        sc.resolve(f.select_nth("x", 2));
    });
    assert!(msg.contains("\"x\"") && msg.contains("\"x + x\""), "{msg}");
}

#[test]
fn select_range_by_bytes() {
    let mut sc = scene();
    let f = sc.add(Tex::new("a + b"));
    let h = f.select_range(4..5);
    sc.play(h.anim().color(BLUE));
    let item = sc.get(f);
    let b = item.pieces_for("b")[0];
    assert_eq!(item.root().children[b].fill.paint.color(), BLUE);
    assert_eq!(
        item.root().children[item.pieces_for("a")[0]]
            .fill
            .paint
            .color(),
        WHITE
    );
}

#[test]
fn glyphs_by_index() {
    // Pieces are in source order, so piece 0 of `a/b` is the `a`.
    let mut sc = scene();
    let f = sc.add(Tex::new("a/b"));
    let h = f.glyphs(0..1);
    sc.play(h.anim().color(RED));
    let item = sc.get(f);
    assert_eq!(item.root().children[0].fill.paint.color(), RED);
    assert_eq!(item.root().children[1].fill.paint.color(), WHITE);
    assert_eq!(item.root().children[2].fill.paint.color(), WHITE);
}

#[test]
fn glyphs_out_of_bounds_panics() {
    let msg = panic_message(|| {
        let mut sc = scene();
        let f = sc.add(Tex::new("a/b"));
        sc.resolve(f.glyphs(2..9));
    });
    assert!(msg.contains("3 pieces"), "{msg}");
}

#[test]
fn no_match_panics_quoting_pattern_and_source() {
    let msg = panic_message(|| {
        let mut sc = scene();
        let f = sc.add(Tex::new("x^2"));
        sc.resolve(f.select("zz"));
    });
    assert!(msg.contains("\"zz\"") && msg.contains("\"x^2\""), "{msg}");
}

#[test]
fn match_without_pieces_is_skipped() {
    // The `i` inside `pi` contains no piece, so only the lone `i` is picked.
    let mut sc = scene();
    let f = sc.add(Tex::new("e^(i pi)"));
    assert!(sc.try_resolve(f.select("i")).is_some());
    assert_eq!(sc.get(f).pieces_for("i").len(), 1);
    // `^(` draws nothing at all.
    assert!(sc.try_resolve(f.select("^(")).is_none());
}

#[test]
fn unmatched_selection_does_not_resolve() {
    let mut sc = scene();
    let t = sc.add(Text::new("Halo"));
    assert!(sc.try_resolve(t.select("zzz")).is_none());
    assert!(sc.try_resolve(t.select("")).is_none());
    assert!(sc.try_resolve(t.select("al")).is_some());
}

#[test]
fn removed_children_panic_clearly() {
    let msg = panic_message(|| {
        let mut sc = scene();
        let f = sc.add(Tex::new("a + b"));
        sc.set(f, |t| {
            t.root_mut().children.pop();
        });
        sc.resolve(f.select("a"));
    });
    assert!(msg.contains("children"), "{msg}");
}

#[test]
fn t2c_wins_over_typst_color() {
    let t = Text::new("#text(red)[x]").t2c([("x", BLUE)]);
    let i = t.pieces_for("x")[0];
    assert_eq!(t.root().children[i].fill.paint.color(), BLUE);
}

#[test]
fn t2c_leaves_other_pieces_and_later_pairs_win() {
    let t = Tex::new("a + b").t2c([("a", RED), ("a", YELLOW)]);
    let a = t.pieces_for("a")[0];
    let b = t.pieces_for("b")[0];
    assert_eq!(t.root().children[a].fill.paint.color(), YELLOW);
    assert_eq!(t.root().children[b].fill.paint.color(), WHITE);
}

#[test]
fn t2c_recolors_fraction_line() {
    let t = Tex::new("a/b").t2c([("a/b", GREEN)]);
    assert!(
        t.root()
            .children
            .iter()
            .all(|c| c.fill.paint.color() == GREEN)
    );
}

#[test]
fn select_on_text_and_disjoint_selections_animate_together() {
    let mut sc = scene();
    let t = sc.add(Text::new("ab cd"));
    let a = t.select("ab");
    let c = t.select("cd");
    sc.play((a.anim().shift(UP), c.anim().shift(DOWN)));
    let item = sc.get(t);
    let y = |p: &str| item.root().children[item.pieces_for(p)[0]].center().y;
    assert!(y("a") > 0.5 && y("c") < -0.5);
}

#[test]
fn t2c_survives_later_builder_calls() {
    let f = Tex::new("e^(i pi) + 1 = 0")
        .t2c([("pi", BLUE), ("e", YELLOW)])
        .font_size(48.0)
        .color(WHITE);
    let fill = |p: &str| f.root().children[f.pieces_for(p)[0]].fill.paint.color();
    assert_eq!(fill("pi"), BLUE);
    assert_eq!(fill("e"), YELLOW);
    assert_eq!(fill("1"), WHITE);
}

#[test]
fn t2c_then_font_size_keeps_color_and_size() {
    let small = Tex::new("x").t2c([("x", BLUE)]);
    let big = Tex::new("x").t2c([("x", BLUE)]).font_size(96.0);
    assert_eq!(big.root().children[0].fill.paint.color(), BLUE);
    let ratio = big.root().height() / small.root().height();
    assert!((ratio - 2.0).abs() < 0.05, "ratio {ratio}");
}

#[test]
fn t2c_defers_compile_errors() {
    let r = Text::new("#foo").t2c([("x", RED)]).try_build();
    assert!(matches!(r, Err(fernim_text::TextError::Compile { .. })));
}

#[test]
fn t2c_after_build_keeps_root_edits() {
    let mut t = Tex::new("a + b").try_build().unwrap();
    t.root_mut().children[0].fill.opacity = 0.5;
    let t = t.t2c([("b", RED)]);
    assert_eq!(t.root().children[0].fill.opacity, 0.5);
    assert_eq!(
        t.root().children[t.pieces_for("b")[0]].fill.paint.color(),
        RED
    );
}

#[test]
fn t2c_on_a_built_item_with_changed_children_panics_clearly() {
    let removed = panic_message(|| {
        let mut t = Tex::new("a + b").try_build().unwrap();
        t.root_mut().children.pop();
        let _ = t.t2c([("b", RED)]);
    });
    assert!(removed.contains("2 children but 3 pieces"), "{removed}");
    let replaced = panic_message(|| {
        let mut t = Tex::new("a + b").try_build().unwrap();
        t.root_mut().children = vec![Square::new(1.0).into()];
        // `a` is piece 0, which still exists: recoloring it would be wrong too.
        let _ = t.t2c([("a", RED)]);
    });
    assert!(replaced.contains("1 children but 3 pieces"), "{replaced}");
}

#[test]
fn t2c_survives_explicit_builds() {
    let cached = Tex::new("a + b").t2c([("b", RED)]).try_build().unwrap();
    let uncached = Tex::new("a + b")
        .t2c([("b", RED)])
        .try_build_uncached()
        .unwrap();
    for t in [cached, uncached] {
        let fill = |p: &str| t.root().children[t.pieces_for(p)[0]].fill.paint.color();
        assert_eq!(fill("b"), RED);
        assert_eq!(fill("a"), WHITE);
    }
}

#[test]
fn t2c_recolors_transparent_piece() {
    let t = Tex::new("x").color(TRANSPARENT).t2c([("x", BLUE)]);
    assert_eq!(t.root().children[0].fill.paint.color(), BLUE);
}

#[test]
fn t2c_recolors_stroke() {
    let t = Text::new("#text(stroke: 1pt + red)[x]").t2c([("x", BLUE)]);
    let p = &t.root().children[t.pieces_for("x")[0]];
    assert!(p.stroke.width > 0.0);
    assert_eq!(p.stroke.paint.color(), BLUE);
}

#[test]
fn t2c_wins_over_color() {
    let t = Tex::new("a + b").color(RED).t2c([("a", BLUE)]);
    assert_eq!(
        t.root().children[t.pieces_for("a")[0]].fill.paint.color(),
        BLUE
    );
    assert_eq!(
        t.root().children[t.pieces_for("b")[0]].fill.paint.color(),
        RED
    );
}

#[test]
fn recoloring_does_not_leak_through_the_cache() {
    let mut sc = scene();
    let f = sc.add(Tex::new("q+w"));
    let q = f.select("q");
    sc.play(q.anim().color(RED));
    let _ = Tex::new("q+w").t2c([("q", GREEN)]).root();
    let fresh = Tex::new("q+w");
    assert!(
        fresh
            .root()
            .children
            .iter()
            .all(|c| c.fill.paint.color() == WHITE)
    );
}

#[test]
fn select_after_a_shift_animation() {
    let mut sc = scene();
    let t = sc.add(Text::new("ab cd"));
    sc.play(t.anim().shift(UP));
    let c = t.select("cd");
    sc.play(c.anim().color(RED));
    let item = sc.get(t);
    assert_eq!(
        item.root().children[item.pieces_for("c")[0]]
            .fill
            .paint
            .color(),
        RED
    );
    assert_eq!(
        item.root().children[item.pieces_for("a")[0]]
            .fill
            .paint
            .color(),
        WHITE
    );
}

#[test]
fn hidden_formula_written_in_parts() {
    let seen = |v: &VItem| v.fill.opacity > 0.0 || v.stroke.paint.color().3 * v.stroke.width > 0.0;
    let drawn = |t: &Tex, i: usize| {
        let p = &t.root().children[i];
        !p.points.is_empty() && seen(p)
    };

    // Writing one part of a hidden formula shows the rest at once.
    let mut sc = scene();
    let f = sc.add_hidden(Tex::new("a = b"));
    let a = f.select("a");
    sc.play(Write::new(a));
    let tl = sc.finish();
    assert!(drawn(&tl.eval_item(f, 0.0).unwrap(), 2));

    // Unless the rest is removed first.
    let mut sc = scene();
    let f = sc.add_hidden(Tex::new("a = b"));
    let (a, rest) = (f.select("a"), f.select("= b"));
    sc.remove(&rest);
    sc.play(Write::new(a));
    sc.play(Write::new(rest));
    let whole = sc.get(f).root().clone();
    let tl = sc.finish();
    let shown = |t: f32| [0, 1, 2].map(|i| drawn(&tl.eval_item(f, t).unwrap(), i));
    assert_eq!(shown(0.0), [false, false, false]);
    assert_eq!(shown(0.9), [true, false, false]);
    assert_eq!(shown(1.0), [true, false, false]);
    assert_eq!(shown(1.9), [true, true, true]);
    assert_eq!(tl.eval_item(f, 2.0).unwrap().root(), &whole);
}

#[test]
fn after_a_transform_a_selection_goes_by_the_old_text() {
    let mut sc = scene();
    let f = sc.add(Tex::new("a + b"));
    let swapped = sc.add_hidden(Tex::new("b + a"));
    let before = sc.resolve(f.select("a"));
    sc.play(Transform::new(f, swapped));
    // Same positions, looked up before or after: they now draw the `b`.
    assert_eq!(sc.resolve(f.select("a")), before);
    let b = sc.get(swapped).root().children[0].center();
    assert!((sc.get(before).center() - b).length() < 1e-3);
}

#[test]
fn a_selection_fails_after_the_number_of_pieces_changes() {
    let mut sc = scene();
    let f = sc.add(Tex::new("a + b"));
    let longer = sc.add_hidden(Tex::new("a + b = c"));
    sc.play(Transform::new(f, longer));
    assert!(sc.try_resolve(f.select("b")).is_none());
}

#[test]
fn a_selection_follows_a_new_source() {
    let mut sc = scene();
    let f = sc.add(Tex::new("a + x"));
    let x = f.select("x");
    sc.set(f, |t| *t = Tex::new("x + a"));
    sc.play(x.anim().color(RED));
    let children = &sc.get(f).root().children;
    let fills: Vec<Color> = children.iter().map(|c| c.fill.paint.color()).collect();
    assert_eq!(fills, [RED, WHITE, WHITE]);
}

#[test]
fn pieces_shown_only_by_an_updater_do_not_resolve() {
    let mut sc = scene();
    let f = sc.add(Tex::new("a"));
    sc.always_redraw(f, |_| Tex::new("a + b"));
    assert!(sc.try_resolve(f.select("b")).is_none());
}

#[test]
fn a_rectangle_and_a_brace_go_around_what_is_selected() {
    let mut sc = Scene::new(SceneConfig::default());
    let f = sc.add(Tex("a + b = c"));
    let b = sc.resolve(f.select("b"));
    let (lo, hi) = sc.get(b).bounding_box().unwrap();
    let frame = sc.add(SurroundingRectangle(f.select("b")));
    let brace = sc.add(Brace((f.select("a"), f.select("b")), DOWN));
    let label = sc.add(brace.label(Tex("n")));

    let (from, to) = sc.get(frame).bounding_box().unwrap();
    // the box of a letter counts the points that control it, which are a little farther
    assert!((from - lo + UR * 0.1).length() < 0.02, "{from} {lo}");
    assert!((to - hi - UR * 0.1).length() < 0.02, "{to} {hi}");
    let first = sc.resolve(f.select("a"));
    let width = hi.x - sc.get(first).left().x;
    assert!((sc.get(brace).root().width() - width).abs() < 0.02);
    assert_eq!(sc.get(label).source(), "n");
    assert!(sc.get(label).root().top().y < sc.get(brace).tip().y);
}
