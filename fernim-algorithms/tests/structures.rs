//! The structures against the collections of the standard library, and how they are drawn.

use fernim_algorithms::*;
use fernim_core::prelude::*;
use std::collections::VecDeque;

fn all(values: impl IntoIterator<Item: Into<Value>>) -> Vec<Value> {
    values.into_iter().map(Into::into).collect()
}

/// A part of an item, as it is now.
fn part(sc: &mut Scene, target: Target<VItem>) -> VItem {
    let h = sc.resolve(target);
    sc.get(h).clone()
}

/// How deep what is under a node is, if it is as a search tree has to be.
fn check(tree: &BinaryTree, balanced: bool) -> usize {
    let order = tree.order(Order::In);
    let values: Vec<_> = order.iter().map(|i| tree.value(*i).unwrap()).collect();
    assert!(values.is_sorted(), "{values:?}");
    let pre = tree.order(Order::Pre);
    // a tree is told by two of its orders
    fn deep(pre: &[usize], inside: &[usize], balanced: bool) -> usize {
        let Some(top) = pre.first() else { return 0 };
        let k = inside.iter().position(|i| i == top).unwrap();
        let left = deep(&pre[1..=k], &inside[..k], balanced);
        let right = deep(&pre[k + 1..], &inside[k + 1..], balanced);
        assert!(!balanced || left.abs_diff(right) < 2, "{left} and {right}");
        1 + left.max(right)
    }
    let levels = deep(&pre, &order, balanced);
    assert_eq!(levels, tree.levels());
    levels
}

#[test]
fn trees_have_what_is_put_in_them() {
    for balanced in [false, true] {
        for seed in 0..8 {
            let mut random = Random(seed);
            let mut tree = BinaryTree([0; 0]);
            if balanced {
                tree = tree.balanced();
            }
            let mut expected: Vec<i64> = Vec::new();
            for _ in 0..120 {
                let x = random.integer(0..=30);
                if random.integer(0..=2) > 0 {
                    let i = tree.insert(x);
                    assert_eq!(tree.value(i), Some(&x.into()));
                    expected.push(x);
                    expected.sort_unstable();
                } else {
                    let there = expected.iter().position(|y| *y == x);
                    let gone = tree.remove(x);
                    assert_eq!(gone.is_some(), there.is_some());
                    there.map(|k| expected.remove(k));
                }
                assert_eq!(tree.values(), all(expected.clone()));
                check(&tree, balanced);
                let found = tree.find(x);
                assert_eq!(found.is_some(), expected.contains(&x));
            }
        }
    }
    // in order they would make a line
    assert_eq!(check(&BinaryTree(1..=63), false), 63);
    assert_eq!(check(&BinaryTree(1..=63).balanced(), true), 6);
}

#[test]
fn the_orders_of_a_tree() {
    let tree = BinaryTree(["f", "b", "g", "a", "d", "i", "c", "e", "h"]);
    let read = |order| -> String {
        let letter = |i: usize| tree.value(i).unwrap().to_string();
        tree.order(order).into_iter().map(letter).collect()
    };
    assert_eq!(read(Order::Pre), "fbadcegih");
    assert_eq!(read(Order::In), "abcdefghi");
    assert_eq!(read(Order::Post), "acedbhigf");
    assert_eq!(read(Order::Level), "fbgadiceh");
    let way = tree.way_to("c");
    assert_eq!(way, [0, 1, 4, 6]);
    assert_eq!(tree.way_to("bb"), [0, 1, 4, 6]);
    assert!(BinaryTree([0; 0]).order(Order::Level).is_empty());
}

/// The nodes of a level never touch, and each one is on its side of the one over it.
#[test]
fn the_nodes_have_room() {
    let mut random = Random(4);
    for n in [1, 2, 9, 40] {
        let values: Vec<f32> = (0..n).map(|_| random.uniform(0.0..=1.0)).collect();
        let mut sc = Scene::new(SceneConfig::default());
        let tree = sc.add(BinaryTree(values));
        let nodes: Vec<Vec3> = (0..n)
            .map(|i| part(&mut sc, tree.node(i)).center())
            .collect();
        for i in 0..n {
            for j in 0..i {
                let far = nodes[i].distance(nodes[j]);
                assert!(far > 0.99, "{i} and {j} of {n}: {far}");
            }
        }
        // from the left to the right, what is under each one is in order
        let shown = sc.get(tree).clone();
        for i in 1..n {
            let way = shown.way_to(shown.value(i).unwrap().clone());
            let over = way[way.len() - 2];
            let is_less = shown.value(i) < shown.value(over);
            assert_eq!(nodes[i].x < nodes[over].x, is_less);
            assert!((nodes[over].y - nodes[i].y - 1.15).abs() < 1e-3);
            // the line goes from the edge of one to that of the other
            let line = part(&mut sc, tree.branch(i));
            let apart = nodes[i].distance(nodes[over]);
            let long = Vec2::new(line.width(), line.height()).length();
            assert!((long - (apart - 0.8)).abs() < 1e-2, "{long} of {apart}");
        }
    }
}

#[test]
fn piles_and_queues() {
    let mut sc = Scene::new(SceneConfig::default());
    let stack = sc.add(Stack([0; 0]).room(3));
    let queue = sc.add(Queue([0; 0]));
    let (mut pile, mut line) = (Vec::new(), VecDeque::new());
    let mut random = Random(2);
    for k in 0..40 {
        if random.integer(0..=2) > 0 {
            sc.play((stack.push(k), queue.push(k)));
            pile.push(k);
            line.push_back(k);
        } else {
            sc.play((stack.pop(), queue.pop()));
            pile.pop();
            line.pop_front();
        }
        assert_eq!(sc.get(stack).values(), all(pile.clone()));
        assert_eq!(sc.get(queue).values(), all(line.clone()));
    }
    assert_eq!(
        sc.get(stack).top(),
        pile.last().map(|k| (*k).into()).as_ref()
    );
    assert_eq!(
        sc.get(queue).front(),
        line.front().map(|k| (*k).into()).as_ref()
    );
    // the same without a scene
    let mut stack = Stack([1, 2]);
    stack.push(3);
    assert_eq!((stack.pop(), stack.len()), (Some(3.into()), 2));
    let mut queue = Queue([1, 2]);
    queue.push(3);
    assert_eq!((queue.pop(), queue.len()), (Some(1.into()), 2));
    assert_eq!(Stack([0; 0]).pop(), None);
    assert_eq!(Queue([0; 0]).pop(), None);
}

#[test]
fn the_cells_of_a_pile_do_not_touch() {
    let mut sc = Scene::new(SceneConfig::default());
    let stack = sc.add(Stack([1, 2]).room(4).shift(LEFT));
    let walls = sc.get(stack).root().children[2].clone();
    sc.play(stack.push(3));
    sc.play(stack.push(4));
    assert_eq!(sc.get(stack).root().children[2], walls);
    for i in 0..4 {
        let cell = part(&mut sc, stack.cell(i));
        let bottom = walls.bottom().y + 0.1 + 0.8 * i as f32;
        assert!((cell.bottom().y - bottom).abs() < 1e-3, "{i}");
        assert!((cell.center().x + 1.0).abs() < 1e-3);
        assert!(cell.top().y < walls.top().y);
    }
}

#[test]
fn lists() {
    let mut sc = Scene::new(SceneConfig::default());
    let list = sc.add(LinkedList(["b"]).shift(UP));
    sc.play(list.insert(0, "a"));
    sc.play(list.insert(2, "d"));
    sc.play(list.insert(2, "c"));
    assert_eq!(sc.get(list).values(), all(["a", "b", "c", "d"]));
    let row = |sc: &Scene| {
        let now = sc.get(list);
        for place in 0..now.len() {
            let cell = |place| now.cell_at(place).unwrap();
            let v = &now.root().children[1].children[cell(place)];
            let middle = 2.0 * (place as f32 - (now.len() - 1) as f32 / 2.0);
            assert!(v.center().abs_diff_eq(UP + RIGHT * middle, 1e-3));
            let link = &now.root().children[0].children[cell(place)];
            if place + 1 < now.len() {
                let next = &now.root().children[1].children[cell(place + 1)];
                assert!((link.right().x - next.left().x).abs() < 0.03);
                assert_eq!(v.children[2].fill.opacity, 1.0);
            } else {
                assert!(link.family().iter().all(|v| v.points.is_empty()));
                assert_eq!(v.children[2].fill.opacity, 0.0);
            }
        }
    };
    row(&sc);
    sc.play(list.remove(0));
    sc.play(list.remove(1));
    row(&sc);
    sc.play(list.remove(1));
    row(&sc);
    assert_eq!(sc.get(list).values(), all(["b"]));
    assert_eq!(sc.get(list).find("b"), Some(0));
    let before = sc.time();
    sc.play(list.find("z"));
    assert!((sc.time() - before - 1.2).abs() < 1e-3); // it looks at one, and stops
    let mut alone = LinkedList([1, 2, 3]);
    alone.insert(3, 4);
    assert_eq!(alone.remove(0), 1.into());
    assert_eq!(alone.values(), all([2, 3, 4]));
}

#[test]
#[should_panic(expected = "there is no place 4 to insert in a list of 1")]
fn a_place_that_a_list_has_not() {
    let mut sc = Scene::new(SceneConfig::default());
    let list = sc.add(LinkedList([1]));
    sc.play(list.insert(4, 2));
}

#[test]
fn searches_by_halves() {
    for n in 0..40_i32 {
        let array = Array((0..n).map(|x| 2 * x));
        for x in -1..=2 * n {
            let steps = array.search_steps(x);
            let most = (n + 1).max(1).ilog2() + u32::from(!((n + 1) as u32).is_power_of_two());
            assert!(steps.len() as u32 <= most, "{n} {x}");
            let last = steps.last().filter(|s| 2 * s.2 as i32 == x).map(|s| s.2);
            assert_eq!(last, array.find(x), "{n} {x}");
        }
    }
    let mut sc = Scene::new(SceneConfig::default());
    let array = sc.add(Array([1, 3, 5, 7]).shift(UP));
    let before = sc.get(array).root().clone();
    sc.play(array.search(5));
    assert_eq!(sc.get(array).root(), &before);
    sc.play(array.find(4));
    assert_eq!(sc.get(array).root(), &before);
}

#[test]
#[should_panic(expected = "needs the values in order")]
fn a_search_by_halves_without_order() {
    let _ = Array([3, 1, 2]).search_steps(1);
}

/// What is done to one that was moved, turned and made larger is as if it were done before.
#[test]
fn they_are_moved_as_any_other() {
    let turn = |v: &mut VItem| {
        v.scale_about(1.5, ORIGIN);
        v.rotate_about(PI / 2.0, ORIGIN).shift(UP + LEFT);
    };
    let mut sc = Scene::new(SceneConfig::default());
    let tree = sc.add(BinaryTree([4, 2, 6]));
    sc.set(tree, |t| turn(t.root_mut()));
    sc.play(tree.insert(5));
    sc.play(tree.remove(2));
    let mut other = BinaryTree([4, 2, 6]);
    other.insert(5);
    other.remove(2);
    turn(other.root_mut());
    let (a, b) = (sc.get(tree).root(), other.root());
    for (a, b) in a.family().iter().zip(b.family()) {
        assert_eq!(a.points.len(), b.points.len());
        for (p, q) in a.points.iter().zip(&b.points) {
            assert!(p.abs_diff_eq(*q, 1e-3), "{p} is not {q}");
        }
    }
}

/// The colors of the parts are kept, and those of the steps go away.
#[test]
fn the_colors() {
    let mut sc = Scene::new(SceneConfig::default());
    let tree = sc.add(BinaryTree([2, 1, 3]).paint(TEAL));
    sc.set(tree.node(1), |v| {
        v.children[0].root_mut().stroke_color(PINK);
    });
    let start = sc.time();
    sc.play(tree.find(1));
    sc.play(tree.insert(4));
    let root = sc.get(tree).root().clone();
    let color = |v: &VItem, i: usize| v.children[1].children[i].children[0].stroke.paint.color();
    assert_eq!(
        [0, 1, 2, 3].map(|i| color(&root, i)),
        [TEAL, PINK, TEAL, TEAL]
    );
    let tl = sc.finish();
    let at = |t: f32| tl.eval_item(tree, start + t).unwrap().root().clone();
    assert_eq!(color(&at(0.6), 0), YELLOW);
    assert_eq!(color(&at(1.2), 1), GREEN);
}

/// In a succession each one goes on from what the one before leaves.
#[test]
fn one_after_another() {
    let mut sc = Scene::new(SceneConfig::default());
    let tree = sc.add(BinaryTree([1]).balanced());
    let all_of_them = (2..=5).map(|x| tree.insert(x).each(0.2));
    sc.play(Succession(all_of_them.collect::<Vec<_>>()));
    sc.play(tree.remove(9).duration(0.5));
    assert_eq!(sc.get(tree).values(), all(1..=5));
    assert_eq!(sc.get(tree).levels(), 3);
    let nothing = sc.add(Stack([0; 0]));
    let before = sc.time();
    sc.play(nothing.pop());
    assert_eq!(sc.time(), before);
}
