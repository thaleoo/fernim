//! Numbers that are sorted, a maze that is solved, the shortest way through a graph, a tree, a list,
//! a stack with a queue, and a search by halves.
//!
//! cargo run --release -p fernim --features algorithms --example algorithms -- sort -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- race -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- maze -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- graph -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- tree -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- list -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- piles -q preview
//! cargo run --release -p fernim --features algorithms --example algorithms -- halves -q preview

use fernim::algorithms::*;
use fernim::prelude::*;

/// The same numbers, one algorithm after another.
#[scene]
fn sort(sc: &mut Scene) {
    let mut numbers: Vec<f32> = (1..=60).map(|x| x as f32).collect();
    Random(8).shuffle(&mut numbers);
    let paint = Paint::gradient(DOWN * 3.0, UP * 2.0, [BLUE, TEAL]);
    for (name, how) in [
        ("Quicksort", Sorting::Quick),
        ("Merge sort", Sorting::Merge),
        ("Heapsort", Sorting::Heap),
    ] {
        let title = Text(name).to_edge(UP, 0.4).on(sc);
        let bars = Bars(numbers.clone())
            .paint(paint.clone())
            .shift(DOWN * 0.5)
            .on(sc);
        sc.play((FadeIn(title), FadeIn(bars).duration(0.6)));
        sc.play(Sort(bars, how).duration(6.0));
        sc.wait(0.4);
        sc.play((FadeOut(title), FadeOut(bars)));
    }
}

/// Four of them with the same time for each step, so that the fast ones end before.
#[scene]
fn race(sc: &mut Scene) {
    let mut numbers: Vec<f32> = (1..=24).map(|x| x as f32).collect();
    Random(5).shuffle(&mut numbers);
    let all = [
        ("Bubble", Sorting::Bubble, UL),
        ("Insertion", Sorting::Insertion, UR),
        ("Shell", Sorting::Shell, DL),
        ("Quick", Sorting::Quick, DR),
    ];
    let all = all.map(|(name, how, corner)| {
        let at = Vec3::new(corner.x.signum() * 3.4, corner.y.signum() * 1.8 - 0.35, 0.0);
        let bars = Bars(numbers.clone()).size(6.0, 2.4).shift(at).on(sc);
        let title = Text(name).font_size(30.0).next_to(bars, UP, 0.15).on(sc);
        (title, bars, how)
    });
    sc.play(all.map(|(title, bars, _)| (FadeIn(title), FadeIn(bars))));
    sc.play(all.map(|(_, bars, how)| Sort(bars, how).each(0.03)));
    sc.wait(1.0);
}

/// A search in breadth goes everywhere until it finds the other corner.
#[scene]
fn maze(sc: &mut Scene) {
    let maze = Maze(38, 22, 7).walls(WHITE, 3.0).on(sc);
    sc.play(Create(maze).duration(2.0));
    sc.play(Flood(maze).duration(8.0));
    sc.wait(1.0);
}

/// Dijkstra: each vertex with what it costs to reach it, and then the way to the last one.
#[scene]
fn graph(sc: &mut Scene) {
    let edges = [
        (0, 1, 4.0),
        (0, 2, 2.0),
        (1, 2, 1.0),
        (1, 3, 5.0),
        (2, 4, 10.0),
        (3, 4, 2.0),
        (3, 5, 6.0),
        (4, 5, 3.0),
    ];
    let places = [
        (-5.0, 0.0),
        (-2.0, 2.0),
        (-2.0, -2.0),
        (2.0, 2.0),
        (2.0, -2.0),
        (5.0, 0.0),
    ];
    let net = Network(6, edges.map(|(a, b, _)| (a, b)));
    let net = net
        .layout(Layout::at(places))
        .radius(0.42)
        .fill(WHITE, 0.0)
        .on(sc);
    let costs = edges.map(|(a, b, cost)| {
        let [p, q] = [a, b].map(|i: usize| Vec3::new(places[i].0, places[i].1, 0.0));
        let side = (q - p).normalize().cross(OUT) * -0.35;
        Text(format!("{cost}"))
            .font_size(30.0)
            .color(GRAY)
            .move_to((p + q) / 2.0 + side)
            .on(sc)
    });
    sc.play((Create(net), LaggedStart(costs.map(FadeIn), 0.1)));

    let walk = Edges::weighted(6, edges).shortest(0);
    for vertex in &walk.order {
        let at = Vec3::new(places[*vertex].0, places[*vertex].1, 0.0);
        let cost = Text(format!("{}", walk.cost[*vertex]))
            .font_size(34.0)
            .move_to(at)
            .on(sc);
        let edge = walk.before[*vertex].map(|before| net.edge_between(before, *vertex));
        let edge = edge.map(|edge| edge.anim().stroke_color(TEAL).stroke_width(7.0));
        let edge = Vec::from_iter(edge); // the first vertex has none
        let ring = net.vertex(*vertex).anim().stroke_color(TEAL);
        sc.play((edge, ring, FadeIn(cost)));
    }
    let way = walk.way_to(5);
    let path = way.windows(2).map(|pair| {
        net.edge_between(pair[0], pair[1])
            .anim()
            .stroke_color(YELLOW)
            .stroke_width(10.0)
    });
    sc.play(Succession(path.collect::<Vec<_>>()).duration(2.0));
    sc.wait(1.0);
}

/// What is less goes to the left and the rest to the right. A tree that turns stays short.
#[scene]
fn tree(sc: &mut Scene) {
    let title = Text("A search tree").to_edge(UP, 0.4).on(sc);
    let tree = BinaryTree([50, 25, 75, 10, 40, 60, 90]).on(sc);
    sc.play((FadeIn(title), Create(tree).duration(1.5)));
    sc.play(tree.insert(33));
    sc.play(tree.find(60));
    sc.play(tree.remove(25));
    sc.play(tree.visit(Order::In).each(0.35));
    sc.play((FadeOut(title), FadeOut(tree)));

    let title = Text("One that keeps its balance").to_edge(UP, 0.4).on(sc);
    let tree = BinaryTree([1]).balanced().paint(TEAL);
    let tree = tree.shift(UP * 1.3).on(sc);
    sc.play((FadeIn(title), FadeIn(tree)));
    for number in 2..=7 {
        sc.play(tree.insert(number).each(0.4));
    }
    sc.wait(1.0);
}

/// A linked list: what is put in or taken away only changes the arrows next to it.
#[scene]
fn list(sc: &mut Scene) {
    let title = Text("A linked list").to_edge(UP, 0.8).on(sc);
    let list = LinkedList(["ant", "cat", "dog"]).on(sc);
    sc.play((FadeIn(title), Create(list).duration(1.5)));
    sc.play(list.insert(1, "bee"));
    sc.play(list.insert(4, "eel"));
    sc.play(list.remove(2));
    sc.play(list.find("dog"));
    sc.wait(0.6);
}

/// The same letters go through a stack and through a queue.
#[scene]
fn piles(sc: &mut Scene) {
    let none: [&str; 0] = [];
    let stack = Stack(none).room(4).shift(LEFT * 3.8 + DOWN).on(sc);
    let queue = Queue(none).room(4).paint(TEAL);
    let queue = queue.shift(RIGHT * 2.6 + DOWN).on(sc);
    let titles = [("Last in, first out", -3.8), ("First in, first out", 2.6)];
    let titles = titles.map(|(words, x)| {
        let title = Text(words).font_size(36.0);
        title.move_to(Vec3::new(x, 3.2, 0.0)).on(sc)
    });
    sc.play((titles.map(FadeIn), Create(stack), Create(queue)));
    for letter in ["A", "B", "C", "D"] {
        sc.play((stack.push(letter).each(0.4), queue.push(letter).each(0.4)));
    }
    for _ in 0..3 {
        sc.play((stack.pop(), queue.pop()));
    }
    sc.wait(0.6);
}

/// Four looks are enough for fifteen numbers.
#[scene]
fn halves(sc: &mut Scene) {
    let primes = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47];
    let array = Array(primes).cell_size(0.85, 0.85).on(sc);
    let title = Text("Where is 23?").to_edge(UP, 1.0).on(sc);
    sc.play((Write(title), FadeIn(array)));
    sc.play(array.search(23).each(0.8));
    let next = Text("Is 40 a prime?").to_edge(UP, 1.0).on(sc);
    sc.play(FadeTransform(title, next));
    sc.play(array.search(40).each(0.8));
    sc.wait(0.6);
}

fn main() {
    fernim::run();
}
