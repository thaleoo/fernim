//! Texts that are typed and erased, copies that turn into something, and things that appear at
//! once or blink.
//!
//! cargo run -p fernim --example typing -- --list
//! cargo run -p fernim --example typing -- prompt -q preview

use fernim::prelude::*;

/// Someone types, thinks better of it and types something else.
#[scene]
fn prompt(sc: &mut Scene) {
    let line = |words: &str| {
        let text = Text(words).font("DejaVu Sans Mono").font_size(64.0);
        text.color(GREEN).to_edge(LEFT, 1.5)
    };
    let [first, last] = ["cargo build", "cargo run"].map(|words| line(words).on(sc));
    sc.play(AddTextLetterByLetter(first).blinks(1));
    sc.play(RemoveTextLetterByLetter(first).cursor());
    sc.play(AddTextLetterByLetter(last).blinks(3));
}

/// The letters of a product, copied to each one of its terms.
#[scene]
fn expand(sc: &mut Scene) {
    let formula = |source: &str| {
        let colors = [("a", BLUE), ("b", TEAL), ("c", YELLOW), ("d", RED)];
        Tex(source).font_size(80.0).t2c(colors)
    };
    let product = formula("(a + b) (c + d)").shift(UP * 1.5).on(sc);
    let sum = formula("a c + a d + b c + b d").shift(DOWN).on(sc);
    for i in 0..11 {
        sc.remove(sum.glyphs(i..i + 1)); // each letter waits for its turn
    }
    sc.play(Write(product));
    let terms = [("a", "c"), ("a", "d"), ("b", "c"), ("b", "d")];
    for (i, (x, y)) in terms.into_iter().enumerate() {
        if i > 0 {
            sc.play(FadeIn(sum.select_nth("+", i - 1)).duration(0.3));
        }
        // the first letter of a term changes every two terms, and the second one every time
        sc.play((
            TransformFromCopy(product.select(x), sum.select_nth(x, i % 2)).path_arc(0.8),
            TransformFromCopy(product.select(y), sum.select_nth(y, i / 2)).path_arc(-0.8),
        ));
    }
    sc.wait(1.0);
}

/// The numbers appear one by one, and the primes blink.
#[scene]
fn primes(sc: &mut Scene) {
    let numbers = (1..=50).map(|n| Text(n.to_string()).font_size(44.0));
    let table = Group(numbers).arrange_in_grid(10, 0.55).on(sc);
    let one_by_one = |number: Target<VItem>| Add(number).duration(0.05);
    sc.play(LaggedStartMap(one_by_one, table, 1.0));
    sc.wait(0.3);

    let primes = (2..=50).filter(|n| (2..*n).all(|d| n % d != 0));
    let primes: Vec<_> = primes.map(|n| table.part(&[n - 1])).collect();
    for prime in &primes {
        sc.set(prime, |number| {
            number.color(YELLOW);
        });
    }
    let blink = |prime: &Target<VItem>| Blink(prime).times(3).duration(1.5);
    sc.play(primes.iter().map(blink).collect::<Vec<_>>());
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
