//! `AddTextLetterByLetter` and `TransformMatchingStrings`. No GPU involved.

use fernim_core::item::{Kind, align_vitems};
use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::Timeline;
use fernim_text::{
    AddTextLetterByLetter, AxesTextExt, DecimalAnimExt, DecimalNumber, HasPieces, MatchPlan,
    RemoveTextLetterByLetter, Tex, Text, TextHandleExt, TransformMatchingStrings,
};
use std::ops::Range;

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

/// Which children of the root can be seen.
fn visible(item: &impl Visual) -> Vec<bool> {
    item.root()
        .children
        .iter()
        .map(|c| c.has_fill() || c.has_stroke())
        .collect()
}

fn centers(item: &impl Visual) -> Vec<Vec3> {
    item.root().children.iter().map(VItem::center).collect()
}

// ---- AddTextLetterByLetter ----

#[test]
fn letter_by_letter_reveals_one_per_step() {
    let mut sc = scene();
    let t = sc.add_hidden(Text::new("abcd"));
    sc.play(AddTextLetterByLetter::new(t).time_per_char(0.1));
    assert!((sc.time() - 0.4).abs() < 1e-6);
    let tl = sc.finish();
    let item = tl.eval_item(t, 0.25).unwrap();
    let alphas: Vec<f32> = item
        .root()
        .children
        .iter()
        .map(|c| c.fill.paint.color().3 * c.fill.opacity)
        .collect();
    assert_eq!(alphas, [1.0, 1.0, 1.0, 0.0]);
    // The first piece is there from the very start.
    assert_eq!(
        visible(&tl.eval_item(t, 0.0).unwrap()),
        [true, false, false, false]
    );
}

#[test]
fn letter_by_letter_default_time() {
    let mut sc = scene();
    let t = sc.add_hidden(Text::new("abcde"));
    sc.play(AddTextLetterByLetter::new(t));
    assert!((sc.time() - 0.3).abs() < 1e-6, "{}", sc.time());
}

#[test]
fn letter_by_letter_is_exact_on_frame_times() {
    // 0.1 s is 6 frames at 60 fps and 0.05 s is 3. Late starts matter: at
    // 3600 s an f32 only resolves a quarter of a millisecond.
    for (step, frames) in [(0.1, 6), (0.05, 3)] {
        for start in [0.0, 0.1, 7.3, 100.1, 1000.3, 3600.0] {
            let mut sc = scene();
            let t = sc.add_hidden(Text::new("abcdeabcdeabcdeabcde"));
            assert_eq!(sc.get(t).piece_count(), 20);
            sc.wait(start);
            sc.play(AddTextLetterByLetter::new(t).time_per_char(step));
            sc.wait(1.0);
            let tl = sc.finish();
            let k0 = (start * 60.0).round() as usize;
            let shown = |k: usize| {
                let item = tl.eval_item(t, tl.frame_time(k)).unwrap();
                visible(&item).iter().filter(|v| **v).count()
            };
            for i in 0..20 {
                let k = k0 + frames * i;
                assert_eq!(shown(k), i + 1, "piece {i}, step {step}, start {start}");
                if i > 0 {
                    assert_eq!(shown(k - 1), i, "before piece {i}, {step}, {start}");
                }
            }
        }
    }
}

/// The letters keep to the frames when a group makes them faster or slower.
#[test]
fn letter_by_letter_in_a_stretched_group() {
    for (step, frames) in [(1.0, 3), (0.001, 6), (0.05, 6)] {
        for start in [0.0, 7.3, 1000.3, 3600.0] {
            let mut sc = scene();
            let t = sc.add_hidden(Text::new("abcdeabcdeabcdeabcde"));
            sc.wait(start);
            let typing = AddTextLetterByLetter::new(t).time_per_char(step);
            sc.play((typing, Wait(0.0)).duration(20.0 * frames as f32 / 60.0));
            let tl = sc.finish();
            let k0 = (start * 60.0).round() as usize;
            let shown = |k: usize| {
                let item = tl.eval_item(t, tl.frame_time(k)).unwrap();
                visible(&item).iter().filter(|v| **v).count()
            };
            for i in 0..20 {
                let k = k0 + frames * i;
                assert_eq!(shown(k), i + 1, "piece {i}, step {step}, start {start}");
                if i > 0 {
                    assert_eq!(shown(k - 1), i, "before piece {i}, {step}, {start}");
                }
            }
        }
    }
}

#[test]
fn letter_by_letter_ends_in_the_original_state() {
    let mut sc = scene();
    let src = "#text(stroke: 1pt + red)[ab] cd";
    let t = sc.add(Text::new(src).t2c([("c", BLUE)]));
    sc.play(t.anim().shift(UP));
    let before = sc.get(t).root().clone();
    sc.play(AddTextLetterByLetter::new(t));
    assert_eq!(*sc.get(t).root(), before);
    let end = sc.time();
    let tl = sc.finish();
    assert_eq!(*tl.eval_item(t, end).unwrap().root(), before);
    // The stroke of a hidden piece is hidden too.
    let start = tl.eval_item(t, 1.0).unwrap();
    assert_eq!(visible(&start), [true, false, false, false]);
}

#[test]
fn letter_by_letter_without_pieces() {
    let mut sc = scene();
    let t = sc.add_hidden(Text::new(""));
    sc.play(AddTextLetterByLetter::new(t));
    assert_eq!(sc.time(), 0.0);
    sc.wait(1.0);
    assert!(sc.finish().eval_item(t, 0.5).is_some());
}

#[test]
fn letter_by_letter_in_a_succession() {
    let mut sc = scene();
    let a = sc.add_hidden(Text::new("abc"));
    let b = sc.add_hidden(Text::new("de"));
    sc.play(Succession::new(vec![
        AddTextLetterByLetter::new(a).time_per_char(0.1).boxed(),
        AddTextLetterByLetter::new(b).time_per_char(0.1).boxed(),
    ]));
    assert!((sc.time() - 0.5).abs() < 1e-6);
    let tl = sc.finish();
    assert!(tl.eval_item(b, 0.25).is_none());
    assert_eq!(visible(&tl.eval_item(b, 0.35).unwrap()), [true, false]);
}

#[test]
fn letter_by_letter_rejects_bad_times() {
    for bad in [0.0, -0.1, f32::NAN, f32::INFINITY] {
        let msg = panic_message(move || {
            let mut sc = scene();
            let t = sc.add_hidden(Text::new("a"));
            let _ = AddTextLetterByLetter::new(t).time_per_char(bad);
        });
        assert!(msg.contains("time_per_char"), "{msg}");
    }
}

#[test]
fn letter_by_letter_rejects_a_changed_piece_count() {
    let msg = panic_message(|| {
        let mut sc = scene();
        let t = sc.add(Text::new("ab"));
        let long = sc.add_hidden(Text::new("abcde"));
        sc.play(Succession::new(vec![
            Transform::new(t, long).boxed(),
            AddTextLetterByLetter::new(t).boxed(),
        ]));
    });
    assert!(msg.contains("5 pieces") && msg.contains("had 2"), "{msg}");
}

#[test]
fn letter_by_letter_needs_prepare() {
    /// A wrapper that forgets to forward `prepare`.
    struct Wrapper(AddTextLetterByLetter<Text>);
    impl Animation for Wrapper {
        fn duration(&self) -> f32 {
            1.0
        }
        fn record(self: Box<Self>, rec: &mut Recorder) {
            Box::new(self.0).record(rec);
        }
    }
    let msg = panic_message(|| {
        let mut sc = scene();
        let t = sc.add(Text::new("ab"));
        sc.play(Wrapper(AddTextLetterByLetter::new(t)));
    });
    assert!(msg.contains("prepare"), "{msg}");
}

#[test]
fn removing_goes_from_the_last_one() {
    let mut sc = scene();
    let t = sc.add(Text::new("abcd"));
    let before = sc.get(t).root().clone();
    sc.play(RemoveTextLetterByLetter::new(t).time_per_char(0.1));
    assert!((sc.time() - 0.4).abs() < 1e-6);
    assert_eq!(sc.get(t).root(), &before);
    sc.wait(1.0);
    let tl = sc.finish();
    for (at, seen) in [(0.05, 4), (0.15, 3), (0.25, 2), (0.35, 1)] {
        let v = visible(&tl.eval_item(t, at).unwrap());
        assert_eq!(v, [0, 1, 2, 3].map(|i| i < seen), "{at}");
    }
    assert!(tl.eval_item(t, 0.5).is_none());
}

/// The box of the cursor that is drawn at `t`.
fn cursor_at<T: HasPieces>(tl: &Timeline, h: Handle<T>, t: f32) -> Option<(Vec3, Vec3)> {
    let item = tl.eval_item(h, t)?;
    let mut all = item.root().children.iter().flat_map(|c| &c.children);
    let cursor = all.next().map(|c| c.bounding_box().unwrap());
    assert!(all.next().is_none(), "two cursors at {t}");
    cursor
}

#[test]
fn the_cursor_goes_after_what_is_typed() {
    let mut sc = scene();
    let t = Text::new("one two \\ three").on(&mut sc);
    let boxes: Vec<_> = (sc.get(t).root().children.iter())
        .map(|c| c.bounding_box().unwrap())
        .collect();
    let lines = sc.get(t).baselines();
    sc.play(AddTextLetterByLetter::new(t).time_per_char(0.1).cursor());
    sc.wait(0.5);
    sc.play(RemoveTextLetterByLetter::new(t).time_per_char(0.1).cursor());
    assert!(sc.get(t).root().children[0].children.is_empty());
    let tl = sc.finish();
    let n = boxes.len();
    assert_eq!(n, 11);
    for (i, letter) in boxes.iter().enumerate() {
        let line = lines[usize::from(i >= 6)].y;
        let typing = 0.05 + 0.1 * i as f32;
        let removing = 0.1 * n as f32 + 0.5 + 0.05 + 0.1 * (n - 1 - i) as f32;
        for at in [typing, removing] {
            let (low, high) = cursor_at(&tl, t, at).unwrap();
            let gap = low.x - letter.1.x;
            assert!(gap > 0.0 && gap < 0.1, "{i}: {gap}");
            assert!(low.y < line && high.y > letter.1.y - 1e-3, "{i}");
            assert!(high.y - low.y < lines[0].y - lines[1].y, "{i}");
        }
    }
    assert!(cursor_at(&tl, t, 0.1 * n as f32 + 0.2).is_none());
}

#[test]
fn the_cursor_blinks() {
    let mut sc = scene();
    let t = Text::new("ab").on(&mut sc);
    sc.play(AddTextLetterByLetter::new(t).time_per_char(0.5).blinks(2));
    assert_eq!(sc.time(), 3.0);
    sc.play(
        RemoveTextLetterByLetter::new(t)
            .time_per_char(0.5)
            .blinks(1),
    );
    assert_eq!(sc.time(), 5.0);
    let tl = sc.finish();
    let on = |at: f32| cursor_at(&tl, t, at).is_some();
    // typed for 1 s, and removed from 4 s on
    assert!([0.1, 0.9, 4.1, 4.6].map(on) == [true; 4]);
    assert!([1.1, 2.1, 3.1].map(on) == [false; 3]);
    assert!([1.6, 2.6, 3.6].map(on) == [true; 3]);
    let letters = |at: f32| visible(&tl.eval_item(t, at).unwrap());
    assert_eq!((letters(1.1), letters(3.9)), (vec![true; 2], vec![true; 2]));
    assert_eq!(letters(4.6), [true, false]);
}

/// Turned, scaled and with another color, so is the cursor.
#[test]
fn the_cursor_is_like_the_letters() {
    let first_cursor = |text: Text| {
        let mut sc = scene();
        let t = text.on(&mut sc);
        sc.play(AddTextLetterByLetter::new(t).cursor());
        let tl = sc.finish();
        let (low, high) = cursor_at(&tl, t, 0.01).unwrap();
        let item = tl.eval_item(t, 0.01).unwrap();
        (high - low, item.root().children[0].children[0].clone())
    };
    let mut text = Text::new("ab");
    let (small, _) = first_cursor(text.clone());
    let root = text.root_mut();
    root.fill(RED, 0.5);
    root.scale_about(2.0, ORIGIN);
    root.rotate_about(PI / 2.0, ORIGIN);
    let (size, cursor) = first_cursor(text);
    let turned = Vec3::new(small.y, small.x, 0.0) * 2.0;
    assert!((size - turned).length() < 1e-3, "{size}, not {turned}");
    assert_eq!(cursor.fill.paint.color(), RED);
    assert_eq!(cursor.fill.opacity, 0.5);
}

/// What has nothing to type, a formula, and a text that is another thing since a `Transform`.
#[test]
fn a_cursor_for_anything() {
    let mut sc = scene();
    let empty = Text::new("").on(&mut sc);
    sc.play(AddTextLetterByLetter::new(empty).blinks(1));
    let formula = Tex::new("x^2/3").on(&mut sc);
    sc.play(AddTextLetterByLetter::new(formula).cursor());
    sc.play(RemoveTextLetterByLetter::new(formula).cursor());
    let t = sc.add(Text::new("ab"));
    sc.play(Transform::new(t, Text::new("cd").shift(UP * 2.0)));
    let from = sc.time();
    sc.play(AddTextLetterByLetter::new(t).cursor());
    let (low, high) = cursor_at(&sc.finish(), t, from + 0.01).unwrap();
    assert!(low.y > 1.5 && high.y < 2.5);
}

/// Both animations take a `Target`, looked up once, when the `play` begins.
#[test]
fn text_animations_take_targets() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A target for `h` that counts its lookups and checks that each one runs
    /// while `a` is still at the origin.
    fn spy(h: Handle<Text>, a: Handle<Text>) -> (Target<Text>, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let target = Target::new(move |sc| {
            c.fetch_add(1, Ordering::Relaxed);
            let y = sc.get(a).root().center().y;
            assert!(y.abs() < 0.5, "looked up after the Transform, at y = {y}");
            Ok(h)
        });
        (target, calls)
    }

    let mut sc = scene();
    let a = sc.add(Text::new("ab"));
    let b = sc.add_hidden(Text::new("bac"));
    // Same number of pieces as `a`, but two units higher.
    let raised = sc.add_hidden(Text::new("ba"));
    sc.set(raised, |t| {
        t.root_mut().shift(UP * 2.0);
    });

    let (lazy, calls) = spy(a, a);
    sc.play(Succession::new(vec![
        Transform::new(a, raised).boxed(),
        AddTextLetterByLetter::new(&lazy).time_per_char(0.5).boxed(),
    ]));
    assert_eq!(sc.time(), 2.0);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    sc.set(a, |t| {
        t.root_mut().shift(DOWN * 2.0);
    });
    let (lazy_a, calls_a) = spy(a, a);
    let (lazy_b, calls_b) = spy(b, a);
    sc.play(Succession::new(vec![
        Transform::new(a, raised).boxed(),
        TransformMatchingStrings::new(&lazy_a, &lazy_b).boxed(),
    ]));
    assert_eq!(calls_a.load(Ordering::Relaxed), 1);
    assert_eq!(calls_b.load(Ordering::Relaxed), 1);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(a, 4.5).is_none());
    assert!(tl.eval_item(b, 4.5).is_some());
}

// ---- TransformMatchingStrings: linked items ----

#[test]
fn matching_ends_where_a_linked_formula_is_seen() {
    for linked in [[false, true], [true, false], [true, true]] {
        let mut sc = scene();
        let axes = [sc.add(Axes::new()), sc.add(Axes::new())];
        let a = sc.add(Tex::new("a + b"));
        let b = sc.add_hidden(Tex::new("b + a"));
        if linked[0] {
            sc.attach(a, axes[0]);
        }
        if linked[1] {
            sc.pin(b, axes[1].at(2.0, 1.0));
        }
        sc.play(Succession::new(vec![
            (
                axes[0].anim().scale(0.5).shift(UP),
                axes[1].anim().x_range(0.0..=5.0, 1.0),
            )
                .boxed(),
            TransformMatchingStrings::new(a, b).boxed(),
        ]));
        sc.wait(0.5);
        let tl = sc.finish();
        let (last, seen) = (
            tl.eval_item(a, 1.99999).unwrap(),
            tl.eval_item(b, 2.0).unwrap(),
        );
        let mut seen = centers(&seen);
        // `a` keeps its own order
        seen.reverse();
        assert_eq!(centers(&last).len(), seen.len());
        for (p, q) in centers(&last).iter().zip(&seen) {
            assert!((*p - *q).length() < 1e-3, "{p} is not {q}");
        }
    }
}

#[test]
fn matching_ends_before_the_axes_stop() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let a = sc.add(Tex::new("a + b").attach(axes));
    let b = sc.add_hidden(Tex::new("b + a").pin(axes.at(2.0, 1.0)));
    sc.play((
        axes.anim().x_range(0.0..=5.0, 1.0).duration(2.0),
        TransformMatchingStrings::new(a, b),
    ));
    let tl = sc.finish();
    let last = centers(&tl.eval_item(a, 0.99999).unwrap());
    let mut seen = centers(&tl.eval_item(b, 1.0).unwrap());
    seen.reverse(); // `a` keeps its own order
    assert_eq!(last.len(), seen.len());
    for (p, q) in last.iter().zip(&seen) {
        assert!((*p - *q).length() < 1e-3, "{p} is not {q}");
    }
}

/// The formula arrives before the axes stop, also in a group that makes both twice as fast.
#[test]
fn matching_in_a_stretched_group() {
    let play = |by: f32, total: Option<f32>| {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let a = sc.add(Tex::new("a + b"));
        let b = sc.add_hidden(Tex::new("b + a + c").attach(axes));
        sc.wait(0.5);
        let wider = axes.anim().x_range(0.0..=5.0, 1.0).shift(UP);
        let steps = Succession::new((
            Wait(0.5 * by),
            TransformMatchingStrings::new(a, b).duration(by),
        ));
        let group = (wider.duration(2.0 * by), steps);
        match total {
            Some(total) => sc.play(group.duration(total)),
            None => sc.play(group),
        }
        assert_eq!(sc.time(), 2.5);
        (sc.finish(), a, b)
    };
    let (plain, a, b) = play(1.0, None);
    let (stretched, a2, b2) = play(2.0, Some(2.0));
    for t in [0.5, 0.9, 1.0, 1.25, 1.7, 1.99999] {
        let [got, want] = [(&stretched, a2), (&plain, a)].map(|(tl, h)| tl.eval_item(h, t));
        let (got, want) = (got.unwrap(), want.unwrap());
        assert_same_drawing(got.root(), want.root(), &format!("`a` at {t} s"));
    }
    for t in [2.0, 2.2, 2.5] {
        let [got, want] = [(&stretched, b2), (&plain, b)].map(|(tl, h)| tl.eval_item(h, t));
        let (got, want) = (got.unwrap(), want.unwrap());
        assert_same_drawing(got.root(), want.root(), &format!("`b` at {t} s"));
        assert!(stretched.eval_item(a2, t).is_none());
    }
}

// ---- TransformMatchingStrings: which pieces are paired ----

/// The plan written with source text: `(text in a, text in b)` for every
/// match, then the unmatched pieces of each side. A piece without a range
/// is written `?`.
type Named = (Vec<(String, String)>, Vec<String>, Vec<String>);

macro_rules! named_plan {
    ($a:expr, $b:expr, $map:expr) => {{
        let mut sc = scene();
        let (ia, ib) = ($a, $b);
        let a = sc.add(ia.clone());
        let b = sc.add_hidden(ib.clone());
        let plan = TransformMatchingStrings::new(a, b).map($map).plan(&mut sc);
        let name_a = |i: usize| match ia.piece_range(i) {
            Some(r) => ia.source()[r].to_string(),
            None => "?".to_string(),
        };
        let name_b = |i: usize| match ib.piece_range(i) {
            Some(r) => ib.source()[r].to_string(),
            None => "?".to_string(),
        };
        // Every piece shows up exactly once.
        let mut seen: Vec<usize> = plan.matched.iter().flat_map(|m| m.0.clone()).collect();
        seen.extend(&plan.unmatched_a);
        seen.sort_unstable();
        assert_eq!(seen, (0..ia.piece_count()).collect::<Vec<_>>());
        let mut seen: Vec<usize> = plan.matched.iter().flat_map(|m| m.1.clone()).collect();
        seen.extend(&plan.unmatched_b);
        seen.sort_unstable();
        assert_eq!(seen, (0..ib.piece_count()).collect::<Vec<_>>());
        let join = |v: Vec<String>| v.join(" ");
        let named: Named = (
            plan.matched
                .iter()
                .map(|(x, y)| {
                    (
                        join(x.iter().map(|&i| name_a(i)).collect()),
                        join(y.iter().map(|&i| name_b(i)).collect()),
                    )
                })
                .collect(),
            plan.unmatched_a.iter().map(|&i| name_a(i)).collect(),
            plan.unmatched_b.iter().map(|&i| name_b(i)).collect(),
        );
        (named, plan)
    }};
}

/// Two sources and a list of pairs of patterns.
type Case = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const NO_MAP: [(&str, &str); 0] = [];

fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
    p.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn tms_all_pieces_matched_for_reordered_equation() {
    let (named, plan) = named_plan!(
        Tex::new("a^2 + b^2 = c^2"),
        Tex::new("c^2 = a^2 + b^2"),
        NO_MAP
    );
    assert_eq!(
        named.0,
        pairs(&[("a 2 + b 2", "a 2 + b 2"), ("c 2", "c 2"), ("=", "=")])
    );
    assert!(plan.unmatched_a.is_empty() && plan.unmatched_b.is_empty());
}

#[test]
fn tms_whitespace_is_ignored() {
    let (named, _) = named_plan!(Tex::new("a+b"), Tex::new("a  +  b"), NO_MAP);
    assert_eq!(named.0, pairs(&[("a + b", "a + b")]));
}

#[test]
fn tms_explicit_map_wins() {
    let (named, _) = named_plan!(Tex::new("a + b"), Tex::new("a + c"), [("a", "c")]);
    assert_eq!(named.0, pairs(&[("a", "c"), ("+", "+")]));
    assert_eq!(named.1, ["b"]);
    assert_eq!(named.2, ["a"]);
}

#[test]
fn tms_map_pairs_occurrences_in_order() {
    // Two `x` against one `y`: the second `x` is left to the automatic step.
    let (named, plan) = named_plan!(Tex::new("x + x"), Tex::new("y + x"), [("x", "y")]);
    assert_eq!(plan.matched[0], (vec![0], vec![0]));
    assert_eq!(named.0, pairs(&[("x", "y"), ("+ x", "+ x")]));

    // A piece taken by an earlier pair is skipped by the later ones.
    let map = [("a^2", "c"), ("a", "d")];
    let (_, plan) = named_plan!(Tex::new("a^2 + a"), Tex::new("c + d"), map);
    assert_eq!(plan.matched[0], (vec![0, 1], vec![0]));
    assert_eq!(plan.matched[1], (vec![3], vec![2]));
}

#[test]
fn tms_different_piece_counts() {
    let (named, _) = named_plan!(Tex::new("a + x"), Tex::new("b c + x"), [("a", "b c")]);
    assert_eq!(named.0, pairs(&[("a", "b c"), ("+ x", "+ x")]));

    // One entry for the group, one per matched pair.
    let mut sc = scene();
    let a = sc.add(Tex::new("a + x"));
    let b = sc.add_hidden(Tex::new("b c + x"));
    let goal = centers(sc.get(b));
    sc.play(
        TransformMatchingStrings::new(a, b)
            .map([("a", "b c")])
            .rate(linear),
    );
    let tl = sc.finish();
    let near_end = tl.eval_item(a, 0.9999).unwrap();
    let kids = &near_end.root().children;
    assert_eq!(kids.len(), 3);
    assert_eq!(kids[0].children.len(), 2);
    for (kid, want) in kids[0].children.iter().zip(&goal) {
        assert!((kid.center() - *want).length() < 1e-2);
        assert!(kid.fill.opacity > 0.99);
    }
}

#[test]
fn tms_inner_i_of_pi_is_not_matched() {
    let (named, _) = named_plan!(Tex::new("e^(i pi)"), Tex::new("i x"), NO_MAP);
    assert_eq!(named.0, pairs(&[("i", "i")]));
    assert_eq!(named.1, ["e", "pi"]);
    assert_eq!(named.2, ["x"]);

    // Same thing when the `pi` comes first and its `i` is the earliest one.
    let (named, _) = named_plan!(Tex::new("pi + i"), Tex::new("x i"), NO_MAP);
    assert_eq!(named.0, pairs(&[("i", "i")]));
    // And on the other side.
    let (named, _) = named_plan!(Tex::new("x i"), Tex::new("pi + i"), NO_MAP);
    assert_eq!(named.0, pairs(&[("i", "i")]));
}

#[test]
fn tms_utf8() {
    let (named, _) = named_plan!(Text::new("crème brûlée"), Text::new("brûlée crème"), NO_MAP);
    assert_eq!(
        named.0,
        pairs(&[("b r û l é e", "b r û l é e"), ("c r è m e", "c r è m e")])
    );
    let (named, _) = named_plan!(Tex::new("α + ñ"), Tex::new("ñ + α"), NO_MAP);
    assert!(named.1.is_empty() && named.2.is_empty(), "{named:?}");
}

#[test]
fn tms_tex_with_fraction() {
    let (named, _) = named_plan!(Tex::new("a/b = c"), Tex::new("c = a/b"), NO_MAP);
    assert_eq!(
        named.0,
        pairs(&[("a a/b b", "a a/b b"), ("=", "="), ("c", "c")])
    );
}

#[test]
fn tms_ties_go_to_the_earliest() {
    let (_, plan) = named_plan!(Tex::new("x + x"), Tex::new("x"), NO_MAP);
    assert_eq!(plan.matched, [(vec![0], vec![0])]);
    let (_, plan) = named_plan!(Tex::new("x"), Tex::new("x + x"), NO_MAP);
    assert_eq!(plan.matched, [(vec![0], vec![0])]);
}

#[test]
fn tms_match_does_not_cross_consumed_text() {
    // With `b` taken, `a` and `c` are not adjacent in the first source.
    let (named, _) = named_plan!(Tex::new("a b c"), Tex::new("a c x"), [("b", "x")]);
    assert_eq!(named.0, pairs(&[("b", "x"), ("a", "a"), ("c", "c")]));

    // The `a` of `a b` is taken on one side, so `a b` is no longer a candidate
    // and the lone `b` goes to the earliest `b`, not to the one after an `a`.
    let (_, plan) = named_plan!(Tex::new("b + a b"), Tex::new("a b"), [("+", "a")]);
    assert_eq!(plan.matched, [(vec![1], vec![0]), (vec![0], vec![1])]);
    let (_, plan) = named_plan!(Tex::new("a b"), Tex::new("b + a b"), [("a", "+")]);
    assert_eq!(plan.matched, [(vec![0], vec![1]), (vec![1], vec![0])]);
}

#[test]
fn tms_pieces_without_range_fade() {
    let (named, _) = named_plan!(Tex::new("abs(x)"), Tex::new("abs(x)"), NO_MAP);
    assert_eq!(named.0, pairs(&[("x", "x")]));
    assert_eq!(named.1, ["?", "?"]);
    assert_eq!(named.2, ["?", "?"]);
}

#[test]
fn tms_only_pairs_text_with_the_same_pieces() {
    let cases: [Case; 10] = [
        ("i pi", "i p", &[("i", "i")]),
        ("e^(i x)", "f(i x)", &[("i x", "i x")]),
        ("(a + b)/c", "(a + b) c", &[("a + b", "a + b"), ("c", "c")]),
        ("t(x)", "sqrt(x)", &[("x", "x")]),
        (
            "y = a + b",
            "y = a + binom(n, k)",
            &[("y = a +", "y = a +")],
        ),
        ("x = v", "x = vec(1, 2)", &[("x =", "x =")]),
        ("e^(i n)", "x in RR", &[]),
        ("2 x i", "2 xi", &[("2", "2")]),
        ("x a", "x abs(y)", &[("x", "x")]),
        ("a/b + c", "b + c", &[("b + c", "b + c")]),
    ];
    for (a, b, want) in cases {
        let (named, plan) = named_plan!(Tex::new(a), Tex::new(b), NO_MAP);
        assert_eq!(named.0, pairs(want), "{a} -> {b}");
        assert!(plan.matched.iter().all(|(x, y)| x.len() == y.len()));
        // The rule is symmetric.
        let back: Vec<(&str, &str)> = want.iter().map(|&(x, y)| (y, x)).collect();
        let (named, _) = named_plan!(Tex::new(b), Tex::new(a), NO_MAP);
        assert_eq!(named.0, pairs(&back), "{b} -> {a}");
    }
}

// ---- TransformMatchingStrings: fraction lines and roots ----

/// The pieces of `b` that the pieces of `a` with exactly the range of `of_a` go to.
fn partners(plan: &MatchPlan, a: &Tex, of_a: Range<usize>) -> Vec<Option<usize>> {
    let to = |i: usize| {
        let (ia, ib) = plan.matched.iter().find(|(ia, _)| ia.contains(&i))?;
        ib.get(ia.iter().position(|x| *x == i)?).copied()
    };
    pieces_of(a, of_a).into_iter().map(to).collect()
}

/// The pieces with exactly this range.
fn pieces_of(t: &Tex, range: Range<usize>) -> Vec<usize> {
    let all = 0..t.piece_count();
    all.filter(|&i| t.piece_range(i) == Some(range.clone()))
        .collect()
}

fn plan_of(a: &Tex, b: &Tex) -> MatchPlan {
    let mut sc = scene();
    let (a, b) = (sc.add(a.clone()), sc.add_hidden(b.clone()));
    TransformMatchingStrings::new(a, b).plan(&mut sc)
}

/// Whether what `a` draws for its expression `of_a` goes to what `b` draws for `of_b`,
/// in order.
fn goes_to(a: &str, of_a: Range<usize>, b: &str, of_b: Range<usize>) -> bool {
    let (a, b) = (Tex::new(a), Tex::new(b));
    let want: Vec<_> = pieces_of(&b, of_b).into_iter().map(Some).collect();
    assert!(!want.is_empty());
    partners(&plan_of(&a, &b), &a, of_a) == want
}

#[test]
fn fraction_line_travels() {
    let (a, b) = ("a/b + 1", "2 + a/c");
    let (named, _) = named_plan!(Tex::new(a), Tex::new(b), NO_MAP);
    assert_eq!(named.0, pairs(&[("a", "a"), ("+", "+"), ("a/b", "a/c")]));
    assert_eq!(
        (named.1, named.2),
        (vec!["b".into(), "1".into()], vec!["2".into(), "c".into()])
    );
    // It keeps its opacity on the way, between the two places.
    let (a, b) = (Tex::new(a), Tex::new(b));
    let mid = &morph_at(a.clone(), b.clone(), &[], &[0.5])[0];
    let line = pieces_of(&a, 0..3)[0];
    let (from, to) = (centers(&a)[line], centers(&b)[pieces_of(&b, 4..7)[0]]);
    assert!((mid.children[line].center() - (from + to) * 0.5).length() < 1e-4);
    assert_eq!(mid.children[line].fill.opacity, 1.0);
}

#[test]
fn root_travels() {
    let (a, b) = ("sqrt(x) + 1", "2 sqrt(x + y)");
    let (named, _) = named_plan!(Tex::new(a), Tex::new(b), NO_MAP);
    let root = "sqrt(x) sqrt(x)";
    assert_eq!(named.0[2], (root.into(), "sqrt(x + y) sqrt(x + y)".into()));
    assert_eq!(named.0.len(), 3);
    assert_eq!(
        (named.1, named.2),
        (vec!["1".into()], vec!["2".into(), "y".into()])
    );
    // The sign goes to the sign and the line to the line.
    assert!(goes_to(a, 0..7, b, 2..13));
}

#[test]
fn root_does_not_pair_with_a_fraction() {
    let (named, _) = named_plan!(Tex::new("sqrt(x)"), Tex::new("x/2"), NO_MAP);
    assert_eq!(named.0, pairs(&[("x", "x")]));
    assert_eq!((named.1.len(), named.2.len()), (2, 2));
}

#[test]
fn nested_fractions_pair_with_their_own() {
    let (a, b) = ("(a/b)/c", "d + (a/b)/c + 1/a");
    assert!(goes_to(a, 0..7, b, 4..11));
    assert!(goes_to(a, 1..4, b, 5..8));
    // The same, with only a part of each one in common.
    let (a, b) = ("(a/b)/c", "1/d + (a/d)/c");
    assert!(goes_to(a, 0..7, b, 6..13));
    assert!(goes_to(a, 1..4, b, 7..10));
    let (a, b) = ("(a/x + b)/y", "1/b + (a/z + b)/w");
    assert!(goes_to(a, 0..11, b, 6..17));
    assert!(goes_to(a, 1..4, b, 7..10));
    // The one that shares more goes first, even if another is before it.
    assert!(goes_to("(a + b)/c", 0..9, "c/2 + (a + b)/d", 6..15));
    // Only the `a` is in both: the outer one goes with the outer one, however it is
    // written.
    for (a, inner_a) in [("(a/x)/y", 1..4), ("a/x/y", 0..3)] {
        for (b, inner_b) in [("(a/z)/w", 1..4), ("a/z/w", 0..3)] {
            assert!(goes_to(a, 0..a.len(), b, 0..b.len()), "{a} -> {b}");
            assert!(goes_to(a, inner_a.clone(), b, inner_b), "{a} -> {b}");
        }
    }
    // A root inside of another.
    let (a, b) = ("sqrt(1 + sqrt(x))", "2 + sqrt(3 + sqrt(x + y))");
    assert!(goes_to(a, 0..17, b, 4..25));
    assert!(goes_to(a, 9..16, b, 13..24));
}

#[test]
fn nothing_inside_in_common_fades() {
    let (named, _) = named_plan!(Tex::new("a/b + 1"), Tex::new("c/d + 1"), NO_MAP);
    assert_eq!(named.0, pairs(&[("+ 1", "+ 1")]));
    // The `a` goes to the one out of the fraction.
    let (named, _) = named_plan!(Tex::new("a/b"), Tex::new("a + c/d"), NO_MAP);
    assert_eq!(named.0, pairs(&[("a", "a")]));
}

#[test]
fn pairs_of_the_map_take_their_expressions_along() {
    // `b` goes to three pieces, that are inside too.
    let map = [("b", "x + y")];
    let (named, _) = named_plan!(Tex::new("1/b"), Tex::new("2/(x + y)"), map);
    assert_eq!(named.0, pairs(&[("b", "x + y"), ("1/b", "2/(x + y)")]));
    // What the map has taken is not free.
    let map = [("a/b", "c")];
    let (named, _) = named_plan!(Tex::new("a/b + a"), Tex::new("c + a/d"), map);
    assert_eq!(named.0[0], ("a a/b b".into(), "c".into()));
    assert_eq!(named.2, ["a/d", "d"]);
}

#[test]
fn a_background_is_not_drawn_over_text_that_was_before_it() {
    // `a` draws its background after the `b`, that ends on it.
    let (a, b) = (
        Text::new("b #box(fill: red)[a]"),
        Text::new("#box(fill: red)[b a]"),
    );
    let m = &morph_at(a, b.clone(), &[], &[0.9999])[0];
    let width = |s: &(Vec3, Vec3, Color, f32)| s.1.x - s.0.x;
    let shapes = drawn(m);
    assert_eq!(shapes.len(), 3);
    assert!((width(&shapes[0]) - width(&drawn(b.root())[0])).abs() < 0.02);
    // With nothing in the way it travels.
    let (named, _) = named_plan!(
        Text::new("#box(fill: red)[a] b"),
        Text::new("#box(fill: red)[a b]"),
        NO_MAP
    );
    assert!(named.1.is_empty() && named.2.is_empty(), "{named:?}");
}

#[test]
fn nothing_is_drawn_under_a_background_that_was_after_it() {
    // The box is after the sign in `a` and behind it in `b`.
    let a = Tex::new("sqrt(#box(fill: red)[$p q$])");
    let b = Tex::new("#box(fill: red)[$sqrt(p) q$]");
    let plan = plan_of(&a, &b);
    assert_eq!(
        (plan.unmatched_a, plan.unmatched_b),
        (vec![0, 1], vec![1, 2])
    );
    let m = &morph_at(a, b.clone(), &[], &[0.9999])[0];
    let red = drawn(b.root())[0].2;
    let shapes = drawn(m);
    let at = shapes.iter().position(|s| (s.2.1 - red.1).abs() < 0.01);
    assert_eq!((at, shapes.len()), (Some(0), 5));
}

#[test]
fn the_plan_does_not_depend_on_where_the_formula_is() {
    let same = |a: &Tex, b: &Tex, what: &str| {
        let upright = plan_of(a, b);
        let mut turned = b.clone();
        turned.root_mut().rotate_about(0.5, ORIGIN);
        assert_eq!(plan_of(a, &turned), upright, "{what}");
        let mut turned = a.clone();
        turned.root_mut().rotate_about(0.5, ORIGIN);
        assert_eq!(plan_of(&turned, b), upright, "{what}");
        upright
    };
    for (a, b) in [
        ("a/b", "(a + y)/b"),
        ("a^2/b", "(a^2 + 1)/b"),
        ("a/b + 1", "1 + (a + c)/b"),
    ] {
        let what = format!("{a} -> {b}");
        let plan = same(&Tex::new(a), &Tex::new(b), &what);
        assert!(plan.unmatched_a.is_empty(), "{what}: the line fades");
    }
    // The background fades in both.
    let a = Tex::new("b #box(fill: red)[$a$]");
    let plan = same(&a, &Tex::new("#box(fill: red)[$b a$]"), "box");
    assert_eq!((plan.unmatched_a, plan.unmatched_b), (vec![1], vec![0]));
}

#[test]
fn a_line_over_a_symbol_is_not_a_background() {
    // `cancel` draws its line across the `x`, that comes before it in `a`.
    let (a, b) = (Tex::new("x + cancel(y)"), Tex::new("cancel(x + y)"));
    let plan = plan_of(&a, &b);
    assert!(
        plan.unmatched_a.is_empty() && plan.unmatched_b.is_empty(),
        "{plan:?}"
    );
}

// ---- TransformMatchingStrings: what it records ----

/// What a tree draws, in drawing order: for each visible leaf, the box of its
/// outline, its fill color and its opacity. The outline is sampled, because
/// aligning a shape adds curves and so moves its control points.
fn drawn(v: &VItem) -> Vec<(Vec3, Vec3, Color, f32)> {
    let leaves = v.family().into_iter();
    leaves
        .filter(|l| l.has_fill() && l.fill.opacity > 0.01)
        .map(|l| {
            let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            for c in l.points.chunks_exact(4) {
                for k in 0..=16 {
                    let t = k as f32 / 16.0;
                    let u = 1.0 - t;
                    let p = c[0] * (u * u * u)
                        + c[1] * (3.0 * u * u * t)
                        + c[2] * (3.0 * u * t * t)
                        + c[3] * (t * t * t);
                    (lo, hi) = (lo.min(p), hi.max(p));
                }
            }
            (lo, hi, l.fill.paint.color(), l.fill.opacity)
        })
        .collect()
}

fn assert_same_drawing(got: &VItem, want: &VItem, what: &str) {
    let (got, want) = (drawn(got), drawn(want));
    assert_eq!(got.len(), want.len(), "{what}: number of shapes");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        let far = (g.0 - w.0).length().max((g.1 - w.1).length());
        assert!(far < 0.02, "{what}: shape {i} is {far} away");
        let color = [
            g.2.0 - w.2.0,
            g.2.1 - w.2.1,
            g.2.2 - w.2.2,
            g.2.3 - w.2.3,
            g.3 - w.3,
        ];
        assert!(color.iter().all(|d| d.abs() < 1e-2), "{what}: color {i}");
    }
}

/// Records `a` -> `b` linearly over 1 s and returns the morph at each time.
fn morph_at<T: HasPieces>(a: T, b: T, map: &[(&str, &str)], times: &[f32]) -> Vec<VItem> {
    let mut sc = scene();
    let (a, b) = (sc.add(a), sc.add_hidden(b));
    let tms = TransformMatchingStrings::new(a, b).map(map.iter().copied());
    sc.play(tms.rate(linear));
    let tl = sc.finish();
    times
        .iter()
        .map(|&t| tl.eval_item(a, t).unwrap().root().clone())
        .collect()
}

#[test]
fn tms_whole_morph_goes_from_a_to_b() {
    let t2c = [("a", RED), ("b", BLUE), ("x", YELLOW)];
    let cases: [Case; 5] = [
        ("a + b", "a + c", &[]),
        ("a/b + c", "b + c", &[]),
        ("a b + c", "x + c", &[("a b", "x")]),
        ("x + c", "a b + c", &[("x", "a b")]),
        ("e^(i pi)", "abs(x)", &[]),
    ];
    for (a, b, map) in cases {
        let tex = |s: &str| Tex::new(s).t2c(t2c);
        let m = morph_at(tex(a), tex(b), map, &[0.0, 0.9999]);
        assert_same_drawing(&m[0], tex(a).root(), &format!("start of {a} -> {b}"));
        assert_same_drawing(&m[1], tex(b).root(), &format!("end of {a} -> {b}"));
    }
    // Nothing overlaps in these, so the drawing order is free: matched pieces
    // keep the order of `a`, and new ones come last.
    let sorted = |v: &VItem| {
        let mut v = v.clone();
        // Left to right; the height tells the bar of a root from what is under it.
        let key = |p: &VItem| p.center().x + 0.3 * p.center().y;
        v.children.sort_by(|p, q| key(p).total_cmp(&key(q)));
        v
    };
    for (a, b) in [
        ("a^2 + b^2 = c^2", "c^2 = a^2 + b^2"),
        ("a + b", "x + a + b"),
        ("x + 1", "sqrt(x) + 1"),
    ] {
        let m = morph_at(Tex::new(a), Tex::new(b), &[], &[0.0, 0.9999]);
        assert_same_drawing(&m[0], Tex::new(a).root(), &format!("start of {a} -> {b}"));
        let (got, want) = (sorted(&m[1]), sorted(Tex::new(b).root()));
        assert_same_drawing(&got, &want, &format!("end of {a} -> {b}, sorted"));
    }
}

#[test]
fn tms_background_of_b_stays_behind() {
    let b = Text::new("#highlight[halo]");
    // The highlight is the first thing `b` draws.
    let widths: Vec<f32> = b.root().children.iter().map(VItem::width).collect();
    assert_eq!(widths.len(), 5);
    assert!(widths[1..].iter().all(|w| *w < widths[0]), "{widths:?}");
    let m = morph_at(Text::new("halo"), b.clone(), &[], &[0.5, 0.9999]);
    assert_same_drawing(&m[1], b.root(), "highlight");
    assert_eq!(drawn(&m[0]).len(), 5);
    // One child per piece of `a`, with the highlight inside the first.
    assert_eq!(m[0].children.len(), 4);
}

#[test]
fn tms_background_goes_behind_reordered_text() {
    // `b` comes first in the target, but `a` is drawn first in the morph: the
    // highlight has to be behind both.
    let b = Text::new("#highlight[b a]");
    let m = &morph_at(Text::new("a b"), b.clone(), &[], &[0.9999])[0];
    let width = |s: &(Vec3, Vec3, Color, f32)| s.1.x - s.0.x;
    let shapes = drawn(m);
    assert_eq!(shapes.len(), 3);
    assert!((width(&shapes[0]) - width(&drawn(b.root())[0])).abs() < 0.02);
    assert!(shapes[1..].iter().all(|s| width(s) < width(&shapes[0])));
}

#[test]
fn tms_background_behind_a_background_follows_it() {
    // `x` and `y` become squares: `y` is behind `a`, and `x` is behind `y`
    // without reaching `a`.
    let mut b = Text::new("xya").try_build().unwrap();
    let kids = &mut b.root_mut().children;
    let at = kids[2].center();
    for (i, (color, left)) in [(RED, 1.0), (BLUE, 0.0)].into_iter().enumerate() {
        let mut square = VItem::from(Square::new(1.2));
        square.root_mut().fill(color, 1.0).move_to(at + LEFT * left);
        square.stroke.width = 0.0;
        kids[i] = square;
    }
    let m = &morph_at(Text::new("a"), b.clone(), &[], &[0.9999])[0];
    assert_same_drawing(m, b.root(), "x, y, a");
}

/// Whether anything inside `v` can be seen.
fn seen(v: &VItem) -> bool {
    v.family().iter().any(|l| l.has_fill())
}

#[test]
fn tms_keeps_hidden_parts_of_a_hidden() {
    for hide_c in [false, true] {
        let mut sc = scene();
        let a = sc.add(Tex::new("a b + c"));
        let b = sc.add_hidden(Tex::new("x + c"));
        let plus = a.select("+");
        sc.play(FadeOut::new(plus));
        if hide_c {
            let c = a.select("c");
            sc.play(FadeOut::new(c));
        }
        let t0 = sc.time();
        sc.play(TransformMatchingStrings::new(a, b).map([("a b", "x")]));
        let mid = sc.finish().eval_item(a, t0 + 0.5).unwrap();
        // `a b` -> `x` as a group, nothing in the slot of `b`, `+` and `c`.
        let got: Vec<bool> = mid.root().children.iter().map(seen).collect();
        assert_eq!(got, [true, false, false, !hide_c]);
    }
}

#[test]
fn tms_updater_on_a_part_stays_on_its_piece() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a b + c"));
    let b = sc.add_hidden(Tex::new("x + c"));
    let plus = a.select("+");
    sc.always(plus, |v, _| {
        for piece in &mut v.children {
            piece.fill.paint = RED.into();
        }
    });
    sc.play(TransformMatchingStrings::new(a, b).map([("a b", "x")]));
    let mid = sc.finish().eval_item(a, 0.5).unwrap();
    let kids = &mid.root().children;
    assert_eq!(kids.len(), 4);
    assert_eq!(kids[2].fill.paint.color(), RED);
    assert_eq!(kids[3].fill.paint.color(), WHITE);
}

#[test]
fn tms_new_piece_beside_a_part_leaves_its_updater_alone() {
    let mut sc = scene();
    let a = sc.add(Tex::new("x + 1"));
    let b = sc.add_hidden(Tex::new("2 x + 1"));
    let x = a.select("x");
    sc.always(x, |v, _| {
        for piece in &mut v.children {
            piece.fill.paint = RED.into();
        }
    });
    sc.play(TransformMatchingStrings::new(a, b));
    let mid = sc.finish().eval_item(a, 0.5).unwrap();
    let colors: Vec<Color> = drawn(mid.root()).iter().map(|s| s.2).collect();
    // `x`, `+` and `1`, then the new `2`, which is in nobody's way.
    let white = WHITE;
    assert_eq!(colors, [RED, white, white, white]);
}

#[test]
fn tms_new_piece_beside_a_hidden_part_is_seen() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a + x"));
    let b = sc.add_hidden(Tex::new("a + 2 x"));
    let x = a.select("x");
    sc.play(FadeOut::new(x));
    let t0 = sc.time();
    sc.play(TransformMatchingStrings::new(a, b));
    let mid = sc.finish().eval_item(a, t0 + 0.5).unwrap();
    let got: Vec<bool> = mid.root().children.iter().map(seen).collect();
    assert_eq!(got, [true, true, false, true]);
}

#[test]
fn tms_fades_in_place_next_to_an_empty_item() {
    let up = |src: &str| {
        let mut t = Text::new(src).try_build().unwrap();
        t.root_mut().shift(UP * 2.0);
        t
    };
    for (a, b) in [("halo", ""), ("", "halo")] {
        let mid = &morph_at(up(a), up(b), &[], &[0.5])[0];
        assert_eq!(mid.children.len(), 4);
        for (got, want) in mid.children.iter().zip(&up("halo").root().children) {
            assert!((got.center() - want.center()).length() < 1e-3);
            assert!((got.fill.opacity - 0.5).abs() < 1e-3);
        }
    }
}

#[test]
fn tms_unmatched_fade() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a + b"));
    let b = sc.add_hidden(Tex::new("a + c").font_size(96.0));
    sc.play(b.anim().shift(UP * 2.0));
    sc.remove(b);
    let tms = TransformMatchingStrings::new(a, b);
    let plan = tms.plan(&mut sc);
    assert_eq!((plan.unmatched_a, plan.unmatched_b), (vec![2], vec![2]));
    let (ca, cb) = (sc.get(a).root().center(), sc.get(b).root().center());
    let (from_b, to_c) = (centers(sc.get(a))[2], centers(sc.get(b))[2]);
    let t0 = sc.time();
    sc.play(tms.rate(linear));
    let tl = sc.finish();
    // Children of the morph: `a`, `+`, `b` (going out), then `c` (coming in).
    let state = |x: f32| {
        let item = tl.eval_item(a, t0 + x).unwrap();
        let kids = &item.root().children;
        assert_eq!(kids.len(), 4);
        [2, 3].map(|i| (kids[i].center(), kids[i].fill.opacity))
    };
    let close = |x: Vec3, y: Vec3| assert!((x - y).length() < 1e-2, "{x} {y}");
    let [(b0, ob0), (c0, oc0)] = state(0.0);
    close(b0, from_b);
    close(c0, ca);
    assert_eq!((ob0, oc0), (1.0, 0.0));
    let [(b1, ob1), (c1, oc1)] = state(0.5);
    close(b1, from_b.lerp(cb, 0.5));
    close(c1, ca.lerp(to_c, 0.5));
    assert!((ob1 - 0.5).abs() < 1e-3 && (oc1 - 0.5).abs() < 1e-3);
    let [(b2, ob2), (c2, oc2)] = state(0.9999);
    close(b2, cb);
    close(c2, to_c);
    assert!(ob2 < 1e-3 && oc2 > 0.999);
}

#[test]
fn tms_end_state() {
    let target = || Tex::new("c^2 = a^2 + b^2").t2c([("a", RED)]);
    let mut sc = scene();
    let a = sc.add(Tex::new("a^2 + b^2 = c^2"));
    let b = sc.add_hidden(target());
    let (orig, goal) = (sc.get(a).root().clone(), sc.get(b).root().clone());
    sc.play(TransformMatchingStrings::new(a, b));
    assert_eq!(sc.time(), 1.0);
    // `a` is restored under the hood, so it can be shown again.
    assert_eq!(*sc.get(a).root(), orig);
    assert_eq!(*sc.get(b).root(), goal);
    sc.wait(1.0);
    sc.show(a);
    sc.wait(1.0);
    let tl = sc.finish();

    let mut only_b = scene();
    only_b.add(target());
    only_b.wait(2.0);
    let only_b = only_b.finish();
    for t in [1.0, 1.5] {
        assert!(tl.eval_item(a, t).is_none());
        assert!(tl.eval_item(b, t).is_some());
        assert_eq!(
            tl.frame_at(t).unwrap().items,
            only_b.frame_at(t).unwrap().items
        );
    }
    assert!(tl.eval_item(b, 0.5).is_none(), "b shows up only at the end");
    assert_eq!(*tl.eval_item(a, 2.5).unwrap().root(), orig);
}

#[test]
fn tms_mid_frame_is_between() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a^2 + b^2 = c^2"));
    let b = sc.add_hidden(Tex::new("c^2 = a^2 + b^2"));
    let tms = TransformMatchingStrings::new(a, b).duration(2.0);
    let plan = tms.plan(&mut sc);
    let (from, to) = (centers(sc.get(a)), centers(sc.get(b)));
    sc.play(tms);
    assert_eq!(sc.time(), 2.0);
    let mid = sc.finish().eval_item(a, 1.0).unwrap();
    let kids = &mid.root().children;
    assert_eq!(kids.len(), from.len());
    for (ia, ib) in &plan.matched {
        for (&i, &j) in ia.iter().zip(ib) {
            // The morph keeps the drawing order of `a`.
            let x = kids[i].center().x;
            let (lo, hi) = (from[i].x.min(to[j].x), from[i].x.max(to[j].x));
            assert!(lo + 1e-3 < x && x < hi - 1e-3, "{lo} < {x} < {hi}");
            assert_eq!(kids[i].fill.opacity, 1.0);
        }
    }
}

#[test]
fn tms_rate_is_used() {
    let mut sc = scene();
    let a = sc.add(Tex::new("x"));
    let b = sc.add_hidden(Tex::new("x"));
    sc.set(b, |t| {
        t.root_mut().shift(RIGHT * 4.0);
    });
    sc.play(TransformMatchingStrings::new(a, b).rate(|t: f32| t * t));
    let mid = sc.finish().eval_item(a, 0.5).unwrap();
    assert!((mid.root().center().x - 1.0).abs() < 1e-3);
}

#[test]
fn tms_inside_group_and_succession() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a + b"));
    let b = sc.add_hidden(Tex::new("b + a"));
    let c = sc.add_hidden(Tex::new("a = b"));
    let sq = sc.add(Square::new(1.0));
    let goal = sc.get(c).root().clone();
    sc.play(vec![
        Succession::new(vec![
            TransformMatchingStrings::new(a, b).boxed(),
            TransformMatchingStrings::new(b, c).duration(0.5).boxed(),
        ])
        .boxed(),
        sq.anim().shift(UP).boxed(),
    ]);
    assert_eq!(sc.time(), 1.5);
    sc.wait(1.0);
    let tl = sc.finish();
    let shown = |t: f32| [a, b, c].map(|h| tl.eval_item(h, t).is_some());
    assert_eq!(shown(0.5), [true, false, false]);
    assert_eq!(shown(1.25), [false, true, false]);
    assert_eq!(shown(2.0), [false, false, true]);
    assert_eq!(*tl.eval_item(c, 2.0).unwrap().root(), goal);
}

#[test]
fn tms_starts_from_the_current_state() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a + b"));
    let b = sc.add_hidden(Text::new("b a"));
    sc.play(a.anim().shift(UP * 2.0));
    let sel = a.select("a");
    sc.play(sel.anim().color(RED).shift(LEFT));
    let from = centers(sc.get(a));
    sc.play(TransformMatchingStrings::new(a, b));
    assert_eq!(centers(sc.get(a)), from);
    let tl = sc.finish();
    let start = tl.eval_item(a, 2.0).unwrap();
    let mid = tl.eval_item(a, 2.5).unwrap();
    for (got, want) in centers(&start).iter().zip(&from) {
        assert!((*got - *want).length() < 1e-4);
    }
    assert_eq!(start.root().children[0].fill.paint.color(), RED);
    // Halfway from red to the white of the target.
    let half = mid.root().children[0].fill.paint.color();
    assert!((half.1 - (RED.1 + 1.0) / 2.0).abs() < 1e-3, "{half:?}");
}

#[test]
fn tms_changed_children_panic_clearly() {
    for break_a in [true, false] {
        let msg = panic_message(move || {
            let mut sc = scene();
            let a = sc.add(Tex::new("a + b"));
            let b = sc.add_hidden(Tex::new("b + a"));
            sc.set(if break_a { a } else { b }, |t| {
                t.root_mut().children.pop();
            });
            sc.play(TransformMatchingStrings::new(a, b));
        });
        assert!(msg.contains("2 children but 3 pieces"), "{msg}");
    }
}

#[test]
fn tms_map_without_match_panics_like_select() {
    for (map, pattern, source) in [
        (("zz", "a"), "\"zz\"", "\"a + b\""),
        (("a", "^("), "\"^(\"", "\"a^(c)\""),
    ] {
        let msg = panic_message(move || {
            let mut sc = scene();
            let a = sc.add(Tex::new("a + b"));
            let b = sc.add_hidden(Tex::new("a^(c)"));
            sc.play(TransformMatchingStrings::new(a, b).map([map]));
        });
        let want = format!("fernim: no piece matches {pattern} in source {source}");
        assert_eq!(msg, want);
    }
}

// ---- TransformMatchingStrings: where the pieces go ----

#[test]
fn mapped_exponent_goes_to_its_pair() {
    let (a, b) = (Tex::new("c^2"), Tex::new("x + c"));
    let c = centers(&b)[2];
    let two = centers(&a)[1];
    let m = morph_at(a, b, &[("c^2", "c")], &[0.5, 0.9999]);
    let exponent = |v: &VItem| v.children[0].children[1].clone();
    assert!((exponent(&m[0]).center() - (two + c) * 0.5).length() < 1e-3);
    assert!((exponent(&m[1]).center() - c).length() < 1e-3);
    assert!(exponent(&m[1]).fill.opacity < 1e-3);
}

/// The middle of a linear morph of `a` into `b` along an arc.
fn half_way_in_an_arc(a: &Tex, b: &Tex, angle: f32) -> VItem {
    let mut sc = scene();
    let (a, b) = (sc.add(a.clone()), sc.add_hidden(b.clone()));
    let tms = TransformMatchingStrings::new(a, b);
    sc.play(tms.path_arc(angle).rate(linear));
    sc.finish().eval_item(a, 0.5).unwrap().root().clone()
}

/// Where what goes from `p` to `q` is halfway, along an arc of `angle`.
fn half_arc(p: Vec3, q: Vec3, angle: f32) -> Vec3 {
    let way = q - p;
    // the height of an arc over its chord
    let side = Vec3::new(way.y, -way.x, 0.0) * (0.5 * (angle / 4.0).tan());
    (p + q) * 0.5 + side
}

#[test]
fn matching_in_an_arc() {
    let (a, b) = (Tex::new("a^2 + b^2 = c^2"), Tex::new("c^2 = a^2 + b^2"));
    let plan = plan_of(&a, &b);
    let ends: Vec<(usize, usize)> = plan
        .matched
        .iter()
        .flat_map(|(x, y)| x.iter().copied().zip(y.iter().copied()))
        .collect();
    let (from, to) = (centers(&a), centers(&b));
    let crossed = |mid: &VItem| {
        let boxes = drawn(mid);
        assert_eq!(boxes.len(), 8);
        let (mut crossing, mut over) = (0, 0);
        for &(i, j) in &ends {
            for &(k, l) in &ends {
                if from[i].x < from[k].x && to[j].x > to[l].x {
                    crossing += 1;
                    let (p, q) = (&boxes[i], &boxes[k]);
                    let meet = p.0.x < q.1.x && q.0.x < p.1.x && p.0.y < q.1.y && q.0.y < p.1.y;
                    over += usize::from(meet);
                }
            }
        }
        assert!(crossing > 10, "{crossing}");
        over
    };
    let mid = half_way_in_an_arc(&a, &b, PI / 2.0);
    for &(i, j) in &ends {
        let want = half_arc(from[i], to[j], PI / 2.0);
        assert!((mid.children[i].center() - want).length() < 1e-3);
    }
    assert_eq!(crossed(&mid), 0);
    // With a larger angle they do not touch at any moment.
    let mut sc = scene();
    let (from_a, to_b) = (sc.add(a.clone()), sc.add_hidden(b.clone()));
    let tms = TransformMatchingStrings::new(from_a, to_b);
    sc.play(tms.path_arc(0.75 * PI).rate(linear));
    let tl = sc.finish();
    for k in 1..40 {
        let now = tl.eval_item(from_a, k as f32 / 40.0).unwrap();
        assert_eq!(crossed(now.root()), 0, "at {k}/40");
    }
    // In a straight line they do go through each other.
    assert!(crossed(&half_way_in_an_arc(&a, &b, 0.0)) > 0);
}

#[test]
fn fading_pieces_follow_the_arc() {
    let (a, b) = (Tex::new("a + b"), Tex::new("a + c + c"));
    let (from, to) = (centers(&a), centers(&b));
    let mid = half_way_in_an_arc(&a, &b, PI / 2.0);
    let halves: Vec<(Vec3, f32)> = mid
        .children
        .iter()
        .map(|v| (v.center(), v.fill.opacity))
        .collect();
    // `a`, `+`, `b` going out and `c + c` coming in
    assert_eq!(halves.len(), 6);
    let gone = half_arc(from[2], b.root().center(), PI / 2.0);
    let come = half_arc(a.root().center(), to[4], PI / 2.0);
    for ((at, opacity), want) in [(halves[2], gone), (halves[5], come)] {
        assert!((at - want).length() < 1e-3, "{at} is not {want}");
        assert!((opacity - 0.5).abs() < 1e-3);
    }
}

#[test]
fn a_formula_that_faces_the_camera_does_it_from_the_arc() {
    let mut sc = scene();
    let facing = |src: &str, at: Vec3| {
        let mut t = Tex::new(src);
        t.root_mut().move_to(at);
        t.facing()
    };
    let a = sc.add(facing("a + b", LEFT * 2.0));
    let b = sc.add_hidden(facing("b + a", RIGHT * 2.0));
    let tms = TransformMatchingStrings::new(a, b).rate(linear);
    sc.play(tms.path_arc(PI / 2.0));
    let half = sc.finish().eval_item(a, 0.5).unwrap();
    let pivot = half.root().pivot.unwrap();
    let want = half_arc(LEFT * 2.0, RIGHT * 2.0, PI / 2.0);
    assert!((pivot - want).length() < 1e-4, "{pivot} is not {want}");
}

#[test]
fn an_impossible_arc_panics_when_it_is_set() {
    let msg = panic_message(|| {
        let mut sc = scene();
        let (a, b) = (sc.add(Tex::new("a")), sc.add_hidden(Tex::new("b")));
        // it is never played
        let _ = TransformMatchingStrings::new(a, b).path_arc(TAU);
    });
    assert!(msg.starts_with("fernim: the angle of an arc"), "{msg}");
}

#[test]
fn t2c_then_tms_then_select() {
    let mut sc = scene();
    let a = sc.add(Tex::new("a + b = c").t2c([("a", RED)]));
    let b = sc.add_hidden(Tex::new("c = b + a").t2c([("a", RED), ("b", BLUE)]));
    sc.play(TransformMatchingStrings::new(a, b));
    let c = b.select("c");
    sc.play(c.anim().color(YELLOW));
    let tl = sc.finish();

    let colors = |t: f32| -> Vec<Color> {
        let item = tl.eval_item(b, t).unwrap();
        item.root()
            .children
            .iter()
            .map(|p| p.fill.paint.color())
            .collect()
    };
    let white = WHITE;
    assert_eq!(colors(1.0), [white, white, BLUE, white, RED]);
    assert_eq!(colors(2.0), [YELLOW, white, BLUE, white, RED]);
    assert!(tl.eval_item(a, 2.0).is_none());
}

#[test]
fn letters_not_typed_yet_have_no_backdrop() {
    let mut text = Text::new("ab").try_build().unwrap();
    text.root_mut().backdrop(BLACK, 9.0);
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add_hidden(text);
    sc.play(AddTextLetterByLetter::new(h));
    let tl = sc.finish();
    let v = tl.eval_item(h, 0.0).unwrap();
    let alpha = |i: usize| {
        v.root().children[i]
            .backdrop
            .as_ref()
            .unwrap()
            .paint
            .color()
            .3
    };
    assert_eq!((alpha(0), alpha(1)), (1.0, 0.0));
}

// ---- between a text and a surface ----

/// Records the first half of a `Transform`, and leaves the item there.
struct HalfWay<T: Visual>(Handle<T>, VItem);

impl<T: Visual> Animation for HalfWay<T> {
    fn duration(&self) -> f32 {
        1.0
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let start = rec.state(self.0).clone();
        let (from, to) = align_vitems(start.root(), &self.1);
        rec.animate(self.0, 0.0, 1.0, Rate::new(linear), move |a: f32| {
            let mut o = start.clone();
            *o.root_mut() = from.interpolate(&to, a / 2.0);
            o
        });
    }
}

fn ball() -> VItem {
    Sphere::new(1.0).resolution(8, 4).build()
}

/// The fill of each piece.
fn colors(item: &impl Visual) -> Vec<Color> {
    let pieces = item.root().own_children().iter();
    pieces.map(|c| c.fill.paint.color()).collect()
}

#[test]
fn anything_turns_into_a_sphere() {
    fn check<T: Visual>(item: T) {
        let mut sc = scene();
        let start = item.root().clone();
        let a = sc.add(item);
        let b = sc.add_hidden(ball());
        sc.play(Transform::new(a, b).rate(linear));
        assert_eq!(sc.get(a).root().points.len(), 9 * 5);
        // and back
        let c = sc.add_hidden(start.clone());
        sc.play(Transform::new(a, c).rate(linear));
        assert_eq!(sc.get(a).root(), &start);
        let tl = sc.finish();
        for t in [0.0, 0.01, 0.5, 0.99, 1.0, 1.01, 1.5, 1.99, 2.0] {
            let now = tl.eval_item(a, t).unwrap();
            let own = now.root().own_children().len();
            assert_eq!(own, start.children.len(), "at {t}");
            tl.frame_at(t).unwrap();
        }
        let half = tl.eval_item(a, 0.5).unwrap();
        let is_mesh = |v: &&VItem| matches!(v.kind, Kind::Mesh(_));
        assert_eq!(half.root().children.iter().filter(is_mesh).count(), 1);
        let first = &half.root().own_children()[0];
        let faded = first.fill.opacity.max(first.stroke.paint.color().3);
        assert!((0.0..=0.5).contains(&faded), "{faded}");
    }
    check(Text::new("a b c"));
    check(Tex::new("a^2 + b"));
    check(DecimalNumber::new(12.5));
    check(Axes::new().x_range(-2.0..=2.0, 1.0).grid().numbers());
}

#[test]
fn pieces_are_found_while_a_text_turns_into_a_sphere() {
    let mut sc = scene();
    let a = sc.add(Text::new("abc"));
    let b = sc.add_hidden(ball());
    let part = a.select("b");
    sc.always(part, |v, _| {
        for piece in &mut v.children {
            piece.fill.paint = RED.into();
        }
    });
    sc.play(Transform::new(a, b).rate(linear));
    let tl = sc.finish();
    let white = WHITE;
    let half = tl.eval_item(a, 0.5).unwrap();
    assert_eq!(half.root().children.len(), 5);
    assert_eq!(colors(&half), [white, RED, white]);
    let half = half.t2c([("c", YELLOW)]);
    assert_eq!(colors(&half), [white, RED, YELLOW]);
    assert!(matches!(half.root().children[1].kind, Kind::Mesh(_)));
}

/// A text left in the middle of it still knows its pieces, and what it has of the
/// sphere fades out with them.
#[test]
fn a_text_left_half_way_can_go_on() {
    let mut sc = scene();
    let a = sc.add(Text::new("abc"));
    sc.play(HalfWay(a, ball()));
    let part = a.select("b");
    sc.play(part.anim().color(RED).rate(linear));
    let left = sc.get(a).clone();
    let white = WHITE;
    assert_eq!(colors(&left), [white, RED, white]);

    let b = sc.add_hidden(Text::new("cb"));
    sc.play(TransformMatchingStrings::new(a, b).rate(linear));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(a, 2.0).unwrap().root(), left.root());
    let mesh_at = |t: f32| {
        let now = tl.eval_item(a, t).unwrap();
        let v = &now.root().children[1];
        assert!(matches!(v.kind, Kind::Mesh(_)));
        // the pieces are still where they were: this one is not white yet
        assert!(colors(&now)[1].1 < 1.0);
        v.fill.opacity
    };
    assert_eq!(mesh_at(2.0), 0.5);
    assert!((mesh_at(2.5) - 0.25).abs() < 1e-3);
    assert!(mesh_at(2.99) < 0.01);
}

#[test]
fn a_number_counts_after_being_a_sphere() {
    let mut sc = scene();
    let n = sc.add(DecimalNumber::new(3.0).decimals(0));
    let b = sc.add_hidden(ball());
    sc.play(Transform::new(n, b));
    sc.play(n.anim().value(42.0));
    let tl = sc.finish();
    let end = tl.eval_item(n, 2.0).unwrap();
    assert_eq!((end.text().as_str(), end.root().children.len()), ("42", 2));
    assert_eq!(
        (&end.root().kind, end.root().points.len()),
        (&Kind::Curves, 0)
    );
}

// ---- items by value ----

#[test]
fn texts_can_be_animated_by_value() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.play((
        Write::new(Text::new("Halo")),
        FadeIn::new(DecimalNumber::new(1.5)),
        AddTextLetterByLetter::new(Text::new("abc")),
        FadeIn::new(Tex::new("P").facing().pin(axes.at(1.0, 2.0))),
    ));
    let before = sc.time();
    let a = Tex::new("a + b").into_target();
    sc.play(Write::new(&a));
    sc.play(TransformMatchingStrings::new(&a, Tex::new("b + a")));
    sc.wait(1.0);
    let a = sc.resolve(a);
    let tl = sc.finish();
    assert!(tl.eval_item(a, before + 0.5).is_some());
    assert!(tl.eval_item(a, before + 2.5).is_none());
    // the four of the first `play`, and the second formula, stay
    let visible = |t: f32| {
        let items = tl.frame_at(t).unwrap().items;
        items.iter().filter(|v| !v.points.is_empty()).count()
    };
    assert_eq!(visible(tl.duration()), visible(before) + 3);
}

#[test]
fn arranging_keeps_the_type() {
    let title: Text = Text::new("a b").to_edge(UP, 0.4);
    let mut wanted = Text::new("a b");
    wanted.root_mut().to_edge(UP, 0.4);
    assert_eq!(title.root(), wanted.root());

    let mut sc = scene();
    let title = sc.add(title.fixed());
    assert_eq!(sc.get(title).root().placement, Some(Placement::Screen));
    let b = sc.resolve(title.select("b"));
    assert_eq!(sc.get(b).children.len(), 1);
}

/// The first formula goes back, hidden, to where it was. Its trace does not.
#[test]
fn trace_of_a_formula_that_is_replaced() {
    let mut sc = Scene::new(SceneConfig::default());
    let a = sc.add(Tex::new("a + b"));
    let b = sc.add_hidden(Tex::new("b + a").shift(RIGHT * 4.0));
    let trail = sc.add(a.trace());
    sc.play(TransformMatchingStrings::new(a, b));
    sc.wait(1.0);
    let tl = sc.finish();
    let end = |t| *tl.eval_item(trail, t).unwrap().points.last().unwrap();
    assert!(end(1.0).x > 3.9, "{}", end(1.0));
    assert_eq!(end(1.5), end(1.0));
}
