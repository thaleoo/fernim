//! Blocks of code that are typed, pointed at and edited, with what they do next to them.
//!
//! cargo run --release -p fernim --example code -- tutorial -q preview
//! cargo run --release -p fernim --example code -- sorting -q preview

use fernim::prelude::*;

/// A first scene of fernim, line by line. Each one is run as soon as it is written.
#[scene]
fn tutorial(sc: &mut Scene) {
    let source = "
        #[scene]
        fn hello(sc: &mut Scene) {
            let shape = Circle(1.2).on(sc);
            sc.play(Create(shape));
        }
    ";
    let code = Code(source).font_size(20.0).line_numbers().room(48, 8);
    let code = sc.add_hidden(code.shift(LEFT * 2.6));
    let there = RIGHT * 4.4;

    sc.play(code.type_in());
    let shape = sc.add_hidden(Circle(1.2).shift(there));
    sc.play(code.focus(3..=4));
    sc.play(Create(shape));

    let new = "    sc.play(shape.anim().fill(BLUE, 0.6));";
    sc.play(code.edit().insert_after(4, new));
    sc.play(code.focus(5));
    sc.play(shape.anim().fill(BLUE, 0.6));

    let new = "    sc.play(Transform(shape, Square(2.2)));";
    sc.play(code.edit().insert_after(5, new));
    sc.play(code.focus(6));
    sc.play(Transform(shape, Square(2.2).fill(BLUE, 0.6).shift(there)));

    // another color, in the line that already was there
    sc.play(code.focus(5));
    let new = "    sc.play(shape.anim().fill(YELLOW, 0.9));";
    sc.play(code.edit().replace(5, new));
    sc.play(shape.anim().fill(YELLOW, 0.9));
    sc.play(code.unfocus());
    sc.wait(1.0);
}

/// Bubble sort, with the line that runs.
#[scene]
fn sorting(sc: &mut Scene) {
    let source = "
        fn sort(v: &mut [i32]) {
            for end in (1..v.len()).rev() {
                for i in 0..end {
                    if v[i] > v[i + 1] {
                        v.swap(i, i + 1);
                    }
                }
            }
        }
    ";
    let code = Code(source).font_size(22.0).line_numbers();
    let code = sc.add_hidden(code.shift(LEFT * 3.0));
    sc.play(code.type_in().duration(2.5));

    let values = [5, 2, 6, 3, 1, 4];
    let place = |i: usize| RIGHT * (1.6 + 0.92 * i as f32) + DOWN * 2.0;
    let mut bars: Vec<(i32, Handle<VItem>)> = Vec::new();
    for (i, v) in values.into_iter().enumerate() {
        let height = 0.65 * v as f32;
        let bar = Rectangle(0.7, height).stroke(BLUE, 3.0).fill(BLUE, 0.5);
        let bar = sc.add_hidden(bar.shift(place(i) + UP * height / 2.0));
        sc.play(FadeIn(bar).duration(0.15));
        bars.push((v, bar));
    }

    for end in (1..bars.len()).rev() {
        sc.play(code.focus(2).duration(0.2));
        for i in 0..end {
            let ((a, left), (b, right)) = (bars[i], bars[i + 1]);
            let look = |color| {
                let one = |bar: Handle<VItem>| bar.anim().color(color).duration(0.2);
                (one(left), one(right))
            };
            sc.play((code.focus(4).duration(0.2), look(YELLOW)));
            if a > b {
                let step = place(1) - place(0);
                let swap = (left.anim().shift(step), right.anim().shift(-step));
                sc.play((code.focus(5).duration(0.2), swap.duration(0.4)));
                bars.swap(i, i + 1);
            }
            sc.play((code.focus(3).duration(0.2), look(BLUE)));
        }
        sc.play(bars[end].1.anim().color(GREEN).duration(0.2));
    }
    sc.play((code.unfocus(), bars[0].1.anim().color(GREEN).duration(0.2)));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
