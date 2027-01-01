//! Blocks of code: `Code`.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_text::{Code, CodeBlock, CodeHandleExt, CodeTheme};

const SOURCE: &str = "
    fn main() {
        // sum
        let total = add(1, 2);

        println!(\"{total}\");
    }
";

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The letters of a line, each with its column.
fn letters(block: &CodeBlock, line: usize) -> Vec<(usize, &VItem)> {
    let line = &block.root().children[3].children[line - 1].children;
    let all = line.iter().enumerate();
    all.filter(|(_, v)| !v.points.is_empty()).collect()
}

fn color(v: &VItem) -> Color {
    v.fill.paint.color()
}

fn near(a: Color, b: Color) -> bool {
    let far = [a.0 - b.0, a.1 - b.1, a.2 - b.2];
    far.iter().all(|d| d.abs() < 0.01)
}

/// What is drawn of a block at an instant, with how opaque each letter is.
fn seen(tl: &Timeline, h: Handle<CodeBlock>, t: f32) -> VItem {
    tl.eval_item(h, t).unwrap().clone().into()
}

fn opacity(line: &VItem) -> f32 {
    let mut most = 0.0_f32;
    line.children
        .iter()
        .for_each(|v| most = most.max(v.fill.opacity * color(v).3));
    most
}

#[test]
fn each_letter_is_in_its_line_and_its_column() {
    let block = Code(SOURCE).into_item();
    // without the empty lines around it, nor what all of it is indented
    let lines: Vec<&str> = block.source().split('\n').collect();
    assert_eq!(lines.len(), 6);
    assert_eq!((lines[0], lines[1]), ("fn main() {", "    // sum"));
    for (i, line) in lines.iter().enumerate() {
        let want: Vec<usize> = (line.chars().enumerate())
            .filter(|(_, c)| !c.is_whitespace())
            .map(|(k, _)| k)
            .collect();
        let have: Vec<usize> = letters(&block, i + 1).iter().map(|l| l.0).collect();
        assert_eq!(have, want, "{line}");
    }
    // the lines are as far from each other, and so are the columns
    let low = |line: usize, column: usize| {
        let all = letters(&block, line);
        let (_, v) = all.iter().find(|l| l.0 == column).unwrap();
        (v.center().x, v.bottom().y)
    };
    let (n, m) = (low(1, 1), low(3, 9)); // both are an `n` or a `t` on the baseline
    let pitch = 30.0 / 80.0 * 1.45;
    assert!((n.1 - m.1 - 2.0 * pitch).abs() < 0.02, "{n:?} {m:?}");
}

#[test]
fn the_colors_are_those_of_the_theme() {
    let block = Code(SOURCE).into_item();
    let theme = CodeTheme::dark();
    let at = |line: usize, column: usize| {
        let all = letters(&block, line);
        color(all.iter().find(|l| l.0 == column).unwrap().1)
    };
    assert!(near(at(1, 0), theme.keyword), "fn");
    assert!(near(at(1, 3), theme.function), "main");
    assert!(near(at(2, 7), theme.comment), "sum");
    assert!(near(at(3, 4), theme.keyword), "let");
    assert!(near(at(3, 16), theme.function), "add");
    assert!(near(at(3, 20), theme.number), "1");
    assert!(near(at(5, 13), theme.string), "the quotes");
    let light = Code("x").theme(CodeTheme::light()).into_item();
    assert!(near(
        color(letters(&light, 1)[0].1),
        CodeTheme::light().text
    ));
    // and other languages
    let python = Code("def f(x):\n    return x")
        .language("python")
        .into_item();
    assert!(near(color(letters(&python, 2)[0].1), theme.keyword));
}

#[test]
fn it_points_at_some_lines() {
    let mut sc = scene();
    let code = sc.add(Code(SOURCE).line_numbers());
    sc.play(code.focus(3));
    sc.play(code.focus(5..=6));
    sc.play(code.unfocus());
    let tl = sc.finish();
    let lines = |t: f32| -> Vec<f32> {
        let seen = seen(&tl, code, t);
        [1, 3, 5, 6]
            .map(|i| opacity(&seen.children[3].children[i - 1]))
            .to_vec()
    };
    assert_eq!(lines(0.0), [1.0; 4]);
    let near = |a: Vec<f32>, b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(
        near(lines(0.5), [0.28, 1.0, 0.28, 0.28]),
        "{:?}",
        lines(0.5)
    );
    assert!(near(lines(1.0), [0.28, 0.28, 1.0, 1.0]), "{:?}", lines(1.0));
    assert_eq!(lines(1.5), [1.0; 4]);
    // the band is behind them
    let band = |t: f32| seen(&tl, code, t).children[1].clone();
    let line = |t: f32, i: usize| seen(&tl, code, t).children[3].children[i - 1].center().y;
    let (one, two) = (band(0.5), band(1.0));
    assert!((one.center().y - line(0.5, 3)).abs() < 0.1);
    assert!((two.height() / one.height() - 2.0).abs() < 1e-3);
    assert!(two.top().y > line(1.0, 5) && two.bottom().y < line(1.0, 6));
}

#[test]
fn it_is_typed() {
    let mut sc = scene();
    let code = sc.add_hidden(Code("ab\n    cd"));
    sc.play(code.type_in());
    // two letters and the end of each line
    assert!((sc.time() - 6.0 * 0.035).abs() < 1e-5);
    let tl = sc.finish();
    let shown = |t: f32| -> usize {
        let seen = seen(&tl, code, t);
        let lines = &seen.children[3].children;
        let all = lines.iter().flat_map(|l| &l.children);
        all.filter(|v| !v.points.is_empty() && v.fill.opacity > 0.0)
            .count()
    };
    assert_eq!([0.0, 0.04, 0.08, 0.15, 0.21].map(shown), [0, 1, 2, 3, 4]);
}

#[test]
fn what_stays_goes_to_its_place() {
    let mut sc = scene();
    let code = sc.add(Code("let a = 1;\nlet b = 2;").room(20, 4));
    sc.play(code.anim().scale(0.5).shift(LEFT * 3.0));
    let corner = |sc: &Scene| sc.get(code).root().children[0].points[0];
    let first = |sc: &Scene, line: usize| letters(sc.get(code), line)[0].1.center();
    let (before, b) = (corner(&sc), first(&sc, 2));
    sc.play(code.edit().insert_after(1, "let c = a + 1;\n"));
    assert_eq!(
        sc.get(code).source(),
        "let a = 1;\nlet c = a + 1;\n\nlet b = 2;"
    );
    // the panel had room for it
    assert!((corner(&sc) - before).length() < 1e-4);
    let step = b - first(&sc, 4);
    let pitch = 30.0 / 80.0 * 1.45 * 0.5;
    assert!((step - UP * 2.0 * pitch).length() < 1e-3, "{step}");
    sc.play(
        code.edit()
            .replace(2, "let c = 10 + a;")
            .remove(3)
            .to("let c = 10 + a;"),
    );
    assert_eq!(sc.get(code).source(), "let c = 10 + a;");
    sc.finish().frame_at(2.0).unwrap();
}

#[test]
fn an_edit_has_no_jumps() {
    let mut sc = scene();
    let code = sc.add(Code(SOURCE).line_numbers());
    sc.play(code.focus(3));
    let t = sc.time();
    sc.play(
        code.edit()
            .replace(3, "    let total = add(1, add(2, 3));")
            .insert_after(3, "    // more"),
    );
    let end = sc.time();
    sc.wait(0.5);
    // the band is still on the line that it was for
    assert_eq!(sc.get(code).source().split('\n').count(), 7);
    let tl = sc.finish();
    let frames: Vec<VItem> = (0..=72)
        .map(|i| seen(&tl, code, t + (end - t) * i as f32 / 72.0))
        .collect();
    let panel: Vec<f32> = frames.iter().map(|v| v.children[0].height()).collect();
    assert!(
        panel
            .windows(2)
            .all(|w| w[1] >= w[0] - 1e-5 && w[1] - w[0] < 0.05)
    );
    // how much light there is in all of it changes little by little
    let light = |v: &VItem| -> f32 {
        let lines = v.children[3].children.iter().flat_map(|l| &l.children);
        lines
            .filter(|v| !v.points.is_empty())
            .map(|v| v.fill.opacity)
            .sum()
    };
    let light: Vec<f32> = frames.iter().map(light).collect();
    let most = light.iter().copied().fold(0.0, f32::max);
    assert!(
        light.windows(2).all(|w| (w[1] - w[0]).abs() < 0.1 * most),
        "{light:?}"
    );
}

#[test]
fn its_parts() {
    let mut sc = scene();
    let code = sc.add(Code(SOURCE));
    sc.play(code.find("total").anim().color(RED));
    let block = sc.get(code);
    let red = |line: usize| {
        letters(block, line)
            .iter()
            .filter(|l| color(l.1) == RED)
            .count()
    };
    assert_eq!((red(3), red(5), red(1)), (5, 5, 0));
    sc.play(Indicate(code.line(3)));
    // what was painted is still so after an edit, in its new place
    sc.play(code.edit().replace(3, "    let mut total = add(1, 2);"));
    let block = sc.get(code);
    let red = |v: &&(usize, &VItem)| color(v.1) == RED;
    let red: Vec<usize> = letters(block, 3).iter().filter(red).map(|l| l.0).collect();
    assert_eq!(red, [12, 13, 14, 15, 16]);
    assert!(sc.try_resolve(code.find("nothing")).is_none());
    assert!(sc.try_resolve(code.line(7)).is_none());
}

#[test]
fn it_goes_back_and_turns_into_something_else() {
    let mut sc = scene();
    let code = sc.add(Code("a\nb").focused(1));
    sc.save(code);
    let before = sc.get(code).root().clone();
    sc.play(code.edit().to("c\nb\nd"));
    sc.play(Restore(code));
    assert_eq!(sc.get(code).source(), "a\nb");
    assert_eq!(sc.get(code).root(), &before);
    sc.play(Transform(code, Circle(1.0)));
    sc.finish().frame_at(3.0).unwrap();
}

#[test]
fn strange_ones() {
    for source in [
        "",
        "\n\n",
        "x",
        "// ñandú → λ\n\tlet s = \"\\\"\\n\";",
        "日本 = 1",
        "/* open",
    ] {
        let mut sc = scene();
        let code = sc.add(Code(source).line_numbers());
        sc.play(code.focus(1));
        sc.play(code.type_in());
        sc.play(code.edit().insert_after(0, "#[test]"));
        let v: VItem = sc.get(code).clone().into();
        let all = v
            .children
            .iter()
            .flat_map(|v| &v.children)
            .flat_map(|v| &v.children);
        assert!(
            all.flat_map(|v| &v.points).all(|p| p.is_finite()),
            "{source:?}"
        );
        sc.finish().frame_at(0.7).unwrap();
    }
}

#[test]
#[should_panic(expected = "there are no lines 7 to 7 in a code of 6")]
fn no_such_line() {
    let mut sc = scene();
    let code = sc.add(Code(SOURCE));
    sc.play(code.focus(7));
}
