//! Shapes made of others, curves given by an equation, stars, curved arrows and regular solids.
//!
//! cargo run -p fernim --example combine -- --list
//! cargo run -p fernim --example combine -- venn -q preview

use fernim::prelude::*;

/// What two circles have together, in common, and one without the other.
#[scene]
fn venn(sc: &mut Scene) {
    let a = Circle(1.8).stroke(BLUE, 5.0).shift(LEFT * 1.1 + DOWN * 0.4);
    let b = Circle(1.8).stroke(RED, 5.0).shift(RIGHT * 1.1 + DOWN * 0.4);
    let names = [("A", LEFT), ("B", RIGHT)];
    let names = names.map(|(name, side)| Tex(name).font_size(60.0).shift(side * 3.4 + UP * 0.8));
    let circles = [a.clone(), b.clone()].map(|c| c.on(sc));
    sc.play((Create(circles), FadeIn(names)));

    let parts = [
        ("A union B", Union(a.clone(), b.clone())),
        ("A inter B", Intersection(a.clone(), b.clone())),
        ("A without B", Difference(a.clone(), b.clone())),
        ("A triangle.stroked.t B", Exclusion(a, b)),
    ];
    let parts = parts.map(|(name, part)| {
        let name = Tex(name).font_size(60.0).color(YELLOW).to_edge(UP, 0.6);
        (part.fill(YELLOW, 0.6).stroke(YELLOW, 5.0), name)
    });
    for (part, name) in parts {
        let (part, name) = (part.on(sc), name.on(sc));
        sc.play((FadeIn(part), Write(name)));
        sc.wait(0.5);
        sc.play(FadeOut((part, name)).duration(0.5));
    }
}

/// What the moon leaves of the sun while it goes by.
#[scene]
fn eclipse(sc: &mut Scene) {
    let sun = Circle(1.6).on(sc);
    let moon = Circle(1.55)
        .stroke(GRAY, 2.0)
        .shift(RIGHT * 5.0 + UP)
        .on(sc);
    let left = Redraw(move |cx| {
        let seen = Difference(cx.get(sun).clone(), cx.get(moon).clone());
        seen.fill(YELLOW, 1.0).stroke(ORANGE, 3.0)
    });
    let left = left.on(sc);
    sc.play((FadeIn(left), FadeIn(moon)));
    let to = LEFT * 5.0 + DOWN;
    sc.play(moon.anim().move_to(to).duration(5.0).rate(linear));
    // a star is cut out of it, and then the letters of a word
    let star = Star(5, 1.2).build();
    let holed = Difference(Circle(1.6), star)
        .fill(YELLOW, 1.0)
        .stroke(ORANGE, 3.0);
    let word = Text("SUN").font_size(90.0);
    let named = Difference(Circle(1.6), word)
        .fill(YELLOW, 1.0)
        .stroke(ORANGE, 3.0);
    let holed = holed.on(sc);
    sc.play((FadeOut((left, moon)), FadeIn(holed)));
    sc.play(Transform(holed, named));
    sc.wait(0.5);
}

/// The points whose distances to two others have the same product, which is larger and larger.
#[scene]
fn ovals(sc: &mut Scene) {
    let formula = Tex("d_1 dot d_2 = c^2").to_edge(UP, 0.5).on(sc);
    let (left, right) = (LEFT * 2.0, RIGHT * 2.0);
    let c = sc.add(ValueTracker(1.2));
    let oval = Redraw(move |cx| {
        let c = cx.value(c);
        let f = move |x, y| {
            let p = Vec3::new(x, y, 0.0);
            p.distance(left) * p.distance(right) - c * c
        };
        ImplicitFunction(f).stroke(YELLOW, 5.0).fill(YELLOW, 0.2)
    });
    let oval = oval.on(sc);
    sc.play((Write(formula), FadeIn([Dot(left), Dot(right)])));
    sc.play(FadeIn(oval));
    sc.play(c.anim().value(2.9).duration(5.0));
    sc.wait(0.5);
}

/// A curve on some axes, whose ranges change: it goes up to the edges in all of them.
#[scene]
fn elliptic(sc: &mut Scene) {
    let axes = Axes().x_range(-3.0..=3.0, 1.0).y_range(-3.0..=3.0, 1.0);
    let axes = axes.size(9.0, 6.0).numbers().on(sc);
    let curve = axes.plot_implicit(|x, y| y * y - x * x * x + 2.0 * x - 0.5);
    let curve = curve.stroke(BLUE, 5.0).on(sc);
    let formula = Tex("y^2 = x^3 - 2x + 0.5").color(BLUE).to_edge(UL, 0.5);
    sc.play(Create(axes));
    sc.play((Create(curve), Write(formula)).duration(2.0));
    let wide = axes
        .anim()
        .x_range(-6.0..=6.0, 2.0)
        .y_range(-12.0..=12.0, 4.0);
    sc.play(wide.duration(2.0));
    let near = axes
        .anim()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(-1.5..=1.5, 1.0);
    sc.play(near.duration(2.0));
    sc.wait(0.5);
}

/// The states of water, with what goes from each one to the others.
#[scene]
fn states(sc: &mut Scene) {
    let places = [LEFT * 4.5 + DOWN, UP * 2.0, RIGHT * 4.5 + DOWN];
    let looks = [("ice", BLUE_B), ("water", BLUE), ("steam", GRAY)];
    let all = [0, 1, 2].map(|i| {
        let (name, color) = looks[i];
        let disk = Circle(0.9).stroke(color, 4.0).fill(color, 0.25);
        vgroup![disk, Text(name).font_size(36.0)]
            .shift(places[i])
            .on(sc)
    });
    sc.play(LaggedStart(all.map(GrowFromCenter), 0.3));

    // from the edge of a circle to that of the other one, a bit to a side
    let arrow = |from: usize, to: usize, color| {
        let way = (places[to] - places[from]).normalize();
        let side = Vec3::new(-way.y, way.x, 0.0) * 0.35;
        let (start, end) = (
            places[from] + way * 1.05 - side,
            places[to] - way * 1.05 - side,
        );
        CurvedArrow(start, end, 0.7).color(color)
    };
    let heat = [(0, 1), (1, 2)].map(|(a, b)| arrow(a, b, RED).on(sc));
    let cold = [(2, 1), (1, 0)].map(|(a, b)| arrow(a, b, TEAL).on(sc));
    sc.play(LaggedStart(heat.map(Create), 0.5));
    sc.play(LaggedStart(cold.map(Create), 0.5));
    let straight = DoubleArrow(places[0] + RIGHT * 1.05, places[2] + LEFT * 1.05);
    let straight = straight.color(YELLOW).on(sc);
    sc.play(Create(straight));
    let stars = [3, 4, 5, 6, 8, 12].map(|n| Star(n, 0.45).stroke(YELLOW, 3.0).fill(YELLOW, 0.4));
    let stars = Group(stars.map(|s| s.build())).arrange(RIGHT, 0.5);
    let stars = stars.to_edge(DOWN, 0.5).on(sc);
    sc.play(LaggedStartMap(GrowFromCenter, stars, 0.15));
    sc.wait(0.5);
}

/// The regular solids, with their edges.
#[scene]
fn regular(sc: &mut Scene) {
    let solids = [
        (Tetrahedron(2.4), RED),
        (Octahedron(1.9), YELLOW),
        (Dodecahedron(0.95), GREEN),
        (Icosahedron(1.35), BLUE),
    ];
    let mut all = Vec::new();
    for (i, (solid, color)) in solids.into_iter().enumerate() {
        let edges = solid.edges().into_iter().map(|(a, b)| {
            let edge = Line3D(a, b).radius(0.02).color(WHITE);
            edge.build()
        });
        let edges = Group(edges.collect::<Vec<_>>());
        let solid = vgroup![solid.fill(color, 1.0).shine(0.3), edges];
        all.push(solid.shift(RIGHT * (3.4 * i as f32 - 5.1)).on(sc));
    }
    let all: [_; 4] = all.try_into().expect("there are four");
    sc.play(LaggedStart(all.map(GrowFromCenter), 0.3));
    let axis = (UP + RIGHT * 0.4).normalize();
    let turns = all.map(|solid| {
        let center = sc.get(solid).center();
        solid.anim().rotate_axis(TAU, axis, center)
    });
    sc.play(turns.duration(6.0).rate(linear));
}

fn main() {
    fernim::run();
}
