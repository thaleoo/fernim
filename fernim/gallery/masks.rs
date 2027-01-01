//! Items that are only seen where others are: letters that rise out of nothing, a spotlight,
//! two of them together, and a word full of dots.
//!
//! cargo run --release -p fernim --example masks -- -q preview

use fernim::prelude::*;

#[scene]
fn masks(sc: &mut Scene) {
    window(sc);
    two_at_once(sc);
    word(sc);
}

/// The letters rise from below a window that is not drawn, which turns into a spotlight.
fn window(sc: &mut Scene) {
    let text = Text("Only what is inside").font_size(110.0).on(sc);
    let drawn = sc.get(text).root();
    let (width, height) = (drawn.width(), drawn.height());
    let count = drawn.children.len();
    // From here on the letters are only seen where the window is.
    let window = Rectangle(width + 0.6, height + 0.4).on(sc);
    let mask = sc.add(Mask(text, window));

    // all of them start below it, and each one goes up a little after the one before
    let below = DOWN * (height + 0.6);
    sc.set(text, |v| {
        v.shift(below);
    });
    sc.show(text);
    let rise = (0..count).map(|i| text.part(&[i]).anim().shift(-below).rate(rush_from));
    let rise: Vec<_> = rise.collect();
    sc.play(LaggedStart(rise, 0.1));
    sc.wait(0.5);

    // The window is an item like any other: it can turn into a circle and move.
    let spot = Circle(1.0).shift(LEFT * width / 2.0);
    sc.play((
        Transform(window, spot),
        // how wide the edge is, which was sharp
        mask.anim().param("feather", 0.5),
    ));
    sc.play(window.anim().shift(RIGHT * width).duration(2.0));
    // now, all but what is inside
    sc.play(mask.anim().param("invert", 1.0));
    sc.play(window.anim().shift(LEFT * width).duration(2.0));
    sc.play(FadeOut(text));
    sc.remove((mask, window));
}

/// Two shapes in a mask are their union. A mask in another one is what they have in common.
fn two_at_once(sc: &mut Scene) {
    let titles = [("Union", -3.4), ("Intersection", 3.4)];
    let titles = titles.map(|(title, x)| Text(title).font_size(44.0).move_to((x, 3.2)).on(sc));
    let centers = [-3.4, 3.4].map(|x| Vec3::new(x, -0.4, 0.0));
    let pictures = centers.map(|center| stripes().shift(center).on(sc));
    // on each side, a circle to the left and another one to the right
    let spots = centers
        .map(|center| [LEFT, RIGHT].map(|side| Circle(1.3).shift(center + side * 1.7).on(sc)));

    sc.add(Mask(pictures[0], spots[0]));
    let first = sc.add(Mask(pictures[1], spots[1][0]));
    sc.add(Mask(first, spots[1][1]));

    // The circles are only masks now. To see their edges, others are drawn where they are.
    let edges = spots.as_flattened().iter().map(|spot| {
        let spot = *spot;
        let edge = move |cx: &mut UpdateCx| {
            let at = cx.get(spot).center();
            Circle(1.3).stroke(GRAY, 2.0).move_to(at)
        };
        Redraw(edge).on(sc)
    });
    let edges: Vec<_> = edges.collect();
    sc.play((FadeIn(titles), FadeIn(pictures), FadeIn(edges.clone())));
    let moves = spots.as_flattened().iter().zip([RIGHT, LEFT, RIGHT, LEFT]);
    let moves = moves.map(|(spot, side)| spot.anim().shift(side * 3.4).rate(there_and_back));
    let moves: Vec<_> = moves.collect();
    sc.play(moves.duration(5.0));
    sc.play((FadeOut(titles), FadeOut(pictures), FadeOut(edges)));
}

/// Tilted bands of all the colors.
fn stripes() -> VItem {
    let colors = [BLUE, TEAL, GREEN, YELLOW, ORANGE, RED];
    let bands = (0..24).map(|i| {
        let band = Rectangle(0.28, 7.0)
            .fill(colors[i % 6], 1.0)
            .stroke(BLACK, 0.0);
        band.build().shift(RIGHT * (i as f32 - 11.5) * 0.28)
    });
    Group(bands).rotate(-0.5)
}

/// A wall of dots that drifts, seen through a word, and then all but the word.
fn word(sc: &mut Scene) {
    // a grid where every other row is half a place to the right
    let places = (-50..=40).flat_map(|i| {
        (-23..=23).map(move |j| {
            let x = i as f32 + (j as f32 * 0.5).rem_euclid(1.0);
            (x * 0.21, j as f32 * 0.18)
        })
    });
    let colors = Paint::gradient(LEFT * 7.0, RIGHT * 7.0, [PURPLE, BLUE, TEAL]);
    let wall = Dots(places).radius(10.5).fill(colors, 1.0).on(sc);
    let word = Tex("bold(\"Fernim\")").font_size(290.0).on(sc);
    let mask = sc.add(Mask(wall, word));
    sc.play(FadeIn(wall));
    sc.play(wall.anim().shift(RIGHT * 1.08).rate(linear).duration(3.0));
    sc.play((
        wall.anim().shift(RIGHT * 1.08).rate(linear).duration(3.0),
        mask.anim().param("invert", 1.0).duration(1.5),
    ));
    sc.play(FadeOut(wall));
}

fn main() {
    fernim::run();
}
