//! The algorithms against what they have to end in, and how their steps are drawn.

use fernim_algorithms::*;
use fernim_core::prelude::*;

fn numbers(n: usize, seed: u64) -> Vec<f32> {
    // with some that are the same
    let mut random = Random(seed);
    (0..n)
        .map(|_| random.integer(1..=(n as i64).max(1)) as f32)
        .collect()
}

/// What some steps do to some numbers, without the algorithm.
fn after(steps: &[Step], numbers: &[f32]) -> Vec<f32> {
    let mut all = numbers.to_vec();
    for step in steps {
        match *step {
            Step::Compare(a, b) => assert!(a < b && b < all.len()),
            Step::Swap(a, b) => all.swap(a, b),
            Step::Move(from, to) => {
                let x = all.remove(from);
                all.insert(to, x);
            }
        }
    }
    all
}

#[test]
fn all_of_them_sort() {
    for how in Sorting::ALL {
        for n in [1, 2, 3, 7, 32, 101] {
            for seed in 0..5 {
                let start = numbers(n, seed);
                let mut sorted = start.clone();
                sorted.sort_by(f32::total_cmp);
                assert_eq!(
                    after(&how.steps(&start), &start),
                    sorted,
                    "{how:?} {n} {seed}"
                );
                // what is in order stays as it is
                let again = how.steps(&sorted);
                assert_eq!(after(&again, &sorted), sorted, "{how:?}");
            }
        }
        assert!(how.steps(&[]).is_empty());
    }
}

/// The number of comparisons is that of each algorithm.
#[test]
fn how_much_they_look() {
    let start = numbers(256, 3);
    let looks = |how: Sorting, numbers: &[f32]| {
        let steps = how.steps(numbers);
        steps
            .iter()
            .filter(|s| matches!(s, Step::Compare(..)))
            .count()
    };
    assert_eq!(looks(Sorting::Selection, &start), 256 * 255 / 2);
    for how in [Sorting::Merge, Sorting::Quick, Sorting::Heap] {
        assert!((1500..4500).contains(&looks(how, &start)), "{how:?}");
    }
    let mut sorted = start.clone();
    sorted.sort_by(f32::total_cmp);
    assert_eq!(looks(Sorting::Bubble, &sorted), 255);
    assert_eq!(looks(Sorting::Insertion, &sorted), 255);
    assert!(
        looks(
            Sorting::Quick,
            &(0..256).map(|x| x as f32).collect::<Vec<_>>()
        ) < 4500
    );
}

#[test]
fn the_bars_go_to_their_places() {
    let start = [3.0, 1.0, 4.0, 1.5, 5.0, 2.0];
    for how in Sorting::ALL {
        let mut sc = Scene::new(SceneConfig::default());
        let bars = sc.add(Bars(start).size(6.0, 5.0).shift(UP));
        sc.play(Sort(bars, how).duration(2.0));
        let end = sc.get(bars).clone();
        assert!(end.is_sorted());
        for place in 0..6 {
            let child = end.bar_at(place).unwrap();
            let bar = &end.root().children[child];
            assert!(
                (bar.center().x - (place as f32 - 2.5)).abs() < 1e-3,
                "{how:?}"
            );
            assert!((bar.height() - start[child]).abs() < 1e-3);
            assert!((bar.bottom().y - (1.0 - 2.5)).abs() < 1e-3);
            assert_eq!(bar.fill.paint.color(), GREEN);
        }
        assert_eq!(end.bar_at(6), None);
        // in the middle all of them are inside. When the first and the last one meet, the other
        // four take 3.84
        let tl = sc.finish();
        for i in 0..40 {
            let now = tl.eval_item(bars, i as f32 * 0.05).unwrap();
            let width = now.root().width();
            assert!((3.83..=5.85).contains(&width), "{how:?} {width}");
        }
    }
}

#[test]
fn turned_bars_and_the_time_of_each_step() {
    let mut sc = Scene::new(SceneConfig::default());
    let bars = sc.add(Bars([2.0, 1.0]).size(2.0, 2.0));
    sc.set(bars, |b| {
        b.rotate(PI / 2.0);
    });
    sc.play(Sort(bars, Sorting::Bubble).each(0.46));
    // two steps, which are the 0.92 of the whole
    assert!((sc.time() - 1.0).abs() < 1e-4, "{}", sc.time());
    let bars = sc.get(bars);
    assert!(bars.root().children[1].center().y < bars.root().children[0].center().y);
}

#[test]
#[should_panic(expected = "the numbers of some bars are finite and not negative")]
fn bars_go_up() {
    let _ = Bars([1.0, -2.0]);
}

/// 0 - 1 - 2
/// |   |
/// 3 - 4 - 5     6
const EDGES: [(usize, usize); 6] = [(0, 1), (1, 2), (0, 3), (1, 4), (3, 4), (4, 5)];

#[test]
fn walks() {
    let graph = Edges::new(7, EDGES);
    let walk = graph.breadth_first(0);
    assert_eq!(walk.order, [0, 1, 3, 2, 4, 5]);
    assert_eq!(walk.way_to(5), [0, 1, 4, 5]);
    assert_eq!(walk.cost[5], 3.0);
    assert!(walk.cost[6].is_infinite() && walk.way_to(6).is_empty());
    assert_eq!(walk.edges(), [(0, 1), (0, 3), (1, 2), (1, 4), (4, 5)]);
    let deep = graph.depth_first(0);
    assert_eq!(deep.order, [0, 1, 2, 4, 3, 5]);
    assert_eq!(deep.way_to(3), [0, 1, 4, 3]);
    assert_eq!(graph.clone().directed().breadth_first(4).order, [4, 5]);
}

#[test]
fn what_edges_cost() {
    let costs = [7.0, 1.0, 1.0, 1.0, 2.0, 5.0];
    let edges = EDGES.iter().zip(costs).map(|(&(a, b), cost)| (a, b, cost));
    let graph = Edges::weighted(6, edges);
    let walk = graph.shortest(0);
    assert_eq!(walk.order, [0, 3, 4, 1, 2, 5]);
    assert_eq!(walk.cost, [0.0, 4.0, 5.0, 1.0, 3.0, 8.0]);
    assert_eq!(walk.way_to(2), [0, 3, 4, 1, 2]);
    let tree = graph.smallest_tree(0);
    assert_eq!(tree.cost.iter().sum::<f64>(), 10.0);
    assert_eq!(tree.edges().len(), 5);
}

/// Against all the ways, for some graphs at random.
#[test]
fn the_shortest_is_the_shortest() {
    for seed in 0..20 {
        let mut random = Random(seed);
        let n = 9;
        let edges: Vec<_> = (0..n)
            .flat_map(|a| (0..a).map(move |b| (a, b)))
            .filter(|_| random.chance(0.45))
            .collect();
        let edges: Vec<_> = edges
            .into_iter()
            .map(|(a, b)| (a, b, f64::from(random.uniform(0.1..=3.0))))
            .collect();
        let mut best = vec![vec![f64::INFINITY; n]; n];
        for (i, row) in best.iter_mut().enumerate() {
            row[i] = 0.0;
        }
        for &(a, b, cost) in &edges {
            best[a][b] = cost;
            best[b][a] = cost;
        }
        for k in 0..n {
            for i in 0..n {
                for j in 0..n {
                    best[i][j] = best[i][j].min(best[i][k] + best[k][j]);
                }
            }
        }
        let walk = Edges::weighted(n, edges).shortest(0);
        for (a, b) in walk.cost.iter().zip(&best[0]) {
            assert!(a == b || (a - b).abs() < 1e-9, "{a} {b}");
        }
    }
}

#[test]
#[should_panic(expected = "there is no edge from 0 to 3 in a graph with 3 vertices")]
fn an_edge_of_another_graph() {
    let _ = Edges::new(3, [(0, 3)]);
}

#[test]
fn a_maze_has_one_way() {
    for (columns, rows) in [(1, 1), (1, 8), (8, 1), (2, 2), (20, 12)] {
        let maze = Maze(columns, rows, 4);
        let steps = maze.steps_from((0, 0));
        assert!(
            steps.iter().all(|s| *s < columns * rows),
            "{columns} by {rows}"
        );
        let end = (columns - 1, rows - 1);
        let way = maze.way((0, 0), end);
        assert_eq!(way.len(), steps[columns * rows - 1] + 1);
        for pair in way.windows(2) {
            let ((a, b), (c, d)) = (pair[0], pair[1]);
            assert_eq!(a.abs_diff(c) + b.abs_diff(d), 1);
        }
        assert!(maze.root().width() <= 12.001 && maze.root().height() <= 7.001);
        // a tree: one wall less than cells is open
        let walls = &maze.root().children[1].points;
        let side = (maze.center_of(end) - maze.center_of((0, 0))).length()
            / ((columns - 1).pow(2) as f32 + (rows - 1).pow(2) as f32).sqrt();
        if columns * rows > 1 {
            let long: f32 = walls.chunks(4).map(|w| w[0].distance(w[3])).sum();
            let all = (columns + 1) * rows + (rows + 1) * columns;
            let open = columns * rows - 1;
            assert!(
                (long / side - (all - open) as f32).abs() < 0.01,
                "{}",
                long / side
            );
        }
    }
    assert_eq!(
        Maze(9, 9, 1).way((0, 0), (8, 8)),
        Maze(9, 9, 1).way((0, 0), (8, 8))
    );
    assert_ne!(
        Maze(9, 9, 1).way((0, 0), (8, 8)),
        Maze(9, 9, 2).way((0, 0), (8, 8))
    );
}

#[test]
fn water_in_a_maze() {
    let mut sc = Scene::new(SceneConfig::default());
    let maze = sc.add(Maze(8, 5, 2));
    sc.set(maze, |m| {
        m.scale(0.5).shift(UP + LEFT);
    });
    sc.play(Flood(maze).between((7, 0), (0, 4)).duration(2.0));
    let end = sc.get(maze).clone();
    let [floor, _, way] = &end.root().children[..] else {
        panic!()
    };
    let cells = end.way((7, 0), (0, 4));
    assert!(way.points[0].distance(end.center_of((7, 0))) < 1e-4);
    assert!(way.points.last().unwrap().distance(end.center_of((0, 4))) < 1e-4);
    assert_eq!(way.points.len(), 4 * (cells.len() - 1));
    let far = end.steps_from((7, 0));
    let wet = far.iter().filter(|s| **s < cells.len()).count();
    assert_eq!(floor.children.len(), wet);
    assert!(
        (floor.children[0].width() - end.center_of((1, 0)).distance(end.center_of((0, 0)))).abs()
            < 0.02
    );
    // another one starts again
    sc.play(Flood(maze).duration(1.0));
    let again = sc.get(maze);
    assert!(again.root().children[2].points[0].distance(again.center_of((0, 0))) < 1e-4);
}

#[test]
#[should_panic(expected = "there is no cell (3, 0) in a maze of 3 by 2")]
fn a_cell_out_of_the_maze() {
    let _ = Maze(3, 2, 0).steps_from((3, 0));
}
