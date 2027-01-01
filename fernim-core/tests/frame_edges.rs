//! `to_edge` goes to the edges of the video that there is, whatever its proportion.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

/// How wide the frame of a video of 16:9 is.
const FRAME_WIDTH: f32 = 8.0 * 16.0 / 9.0;

const SIZES: [(u32, u32); 4] = [(1920, 1080), (1080, 1920), (1000, 1000), (2560, 1080)];

/// A scene of each proportion, and half of the width of its frame.
fn scenes() -> impl Iterator<Item = (Scene, f32)> {
    SIZES.into_iter().map(|(width, height)| {
        let config = SceneConfig {
            width,
            height,
            ..Default::default()
        };
        (Scene::new(config), 4.0 * width as f32 / height as f32)
    })
}

#[track_caller]
fn near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

fn end(tl: &Timeline, h: Handle<VItem>) -> VItem {
    tl.eval_item(h, tl.duration()).unwrap()
}

#[test]
fn a_new_item_goes_to_every_edge() {
    for (mut sc, half) in scenes() {
        for direction in [LEFT, RIGHT, UP, DOWN, UL, UR, DL, DR] {
            let item = sc.add(Rectangle(1.0, 0.5).to_edge(direction, 0.25));
            let edge = Vec3::new(half - 0.25, 3.75, 0.0) * direction;
            near(sc.get(item).edge(direction), edge);
        }
    }
}

#[test]
fn a_video_of_16_9_moves_nothing() {
    for (width, height) in [(1920, 1080), (3840, 2160), (1280, 720)] {
        let mut sc = Scene::new(SceneConfig {
            width,
            height,
            ..Default::default()
        });
        assert_eq!(sc.frame().width(), FRAME_WIDTH);
        let item = Square(1.0).to_edge(LEFT, 0.3);
        let added = sc.add(item.clone());
        assert_eq!(*sc.get(added), item);
    }
}

#[test]
fn what_is_done_after_it_counts() {
    for (mut sc, half) in scenes() {
        let at_left = |v: VItem| v.to_edge(LEFT, 0.5);
        let square = || VItem::from(Square(1.0));
        let mut center = |v: VItem| {
            let h = sc.add(v);
            sc.get(h).center()
        };
        near(
            center(at_left(square()).shift(UR)),
            Vec3::new(2.0 - half, 1.0, 0.0),
        );
        near(center(at_left(square()).scale(3.0)), LEFT * (half - 1.0));
        near(center(at_left(square()).move_to(UP)), UP);
        near(
            center(at_left(square()).to_edge(RIGHT, 0.0)),
            RIGHT * (half - 0.5),
        );
        near(
            center(at_left(square()).to_edge(UP, 0.0)),
            Vec3::new(1.0 - half, 3.5, 0.0),
        );
    }
}

#[test]
fn others_go_with_it() {
    for (mut sc, half) in scenes() {
        let first = Square(1.0).to_edge(LEFT, 0.0);
        let second = Square(1.0).next_to(&first, RIGHT, 0.5);
        let mut under = VItem::from(Square(2.0));
        under
            .root_mut()
            .next_to(&second, DOWN, 0.5)
            .align_to(&first, LEFT);
        let last = Square(1.0).to_edge(RIGHT, 0.0);
        let ends = VItem::group(vec![first.clone(), last]);
        let line = VItem::group(vec![first.clone(), Square(1.0).into()]).arrange(RIGHT, 0.5);
        let [first, second, under, ends, line] = [first, second, under, ends, line].map(|v| {
            {
                let h = sc.add(v);
                sc.get(h)
            }
            .clone()
        });
        near(second.left(), first.right() + RIGHT * 0.5);
        near(under.edge(UL), Vec3::new(-half, -1.0, 0.0));
        assert!((ends.width() - 2.0 * half).abs() < 1e-4);
        assert!((line.width() - 2.5).abs() < 1e-4);
    }
}

#[test]
fn an_animation_takes_it_there() {
    for (mut sc, half) in scenes() {
        let edge = |v: &VItem| near(v.right(), RIGHT * (half - 0.5));
        let moved = sc.add(Square(1.0));
        let turned = sc.add(Square(1.0));
        let changed = sc.add(Square(1.0));
        sc.play((
            moved.anim().scale(2.0).to_edge(RIGHT, 0.5),
            turned.anim().to(|v| {
                v.to_edge(RIGHT, 0.5);
            }),
            Transform(changed, Circle(1.0).to_edge(RIGHT, 0.5)),
        ));
        let halfway = |tl: &Timeline, h: Handle<VItem>| tl.eval_item(h, 0.5).unwrap().center();
        let new = Create(Circle(0.5).to_edge(RIGHT, 0.5));
        sc.play(new);
        for h in [moved, turned, changed] {
            edge(sc.get(h));
        }
        let tl = sc.finish();
        // it is 1.5 wide then
        near(halfway(&tl, moved), RIGHT * (half - 1.25) / 2.0);
        near(halfway(&tl, turned), RIGHT * (half - 1.0) / 2.0);
        near(halfway(&tl, changed), RIGHT * (half - 1.5) / 2.0);
        for h in [moved, turned, changed] {
            edge(&end(&tl, h));
        }
    }
}

#[test]
fn a_change_in_place_takes_it_there() {
    for (mut sc, half) in scenes() {
        let set = sc.add(Square(1.0));
        sc.set(set, |v| {
            v.to_edge(LEFT, 0.5);
        });
        near(sc.get(set).left(), LEFT * (half - 0.5));
        let live = sc.add(Square(1.0));
        sc.always(live, |v, cx| {
            v.to_edge(LEFT, 0.5).shift(UP * cx.t());
        });
        let drawn = sc.add(Redraw(|_| Square(1.0).to_edge(LEFT, 0.5)));
        let part = sc.add(VItem::group(vec![Square(1.0).into(), Square(1.0).into()]));
        sc.set(part.part(&[1]), |v| {
            v.to_edge(LEFT, 0.5);
        });
        sc.wait(1.0);
        near(sc.get(part).children[0].center(), ORIGIN);
        near(sc.get(part).children[1].left(), LEFT * (half - 0.5));
        let tl = sc.finish();
        near(
            end(&tl, live).left(),
            Vec3::new(0.5 - half, tl.duration(), 0.0),
        );
        near(end(&tl, drawn).left(), LEFT * (half - 0.5));
    }
}

#[test]
fn an_item_with_a_type_of_its_own_goes_with_its_coordinates() {
    for (mut sc, half) in scenes() {
        let axes = Axes().x_range(0.0..=2.0, 1.0).y_range(0.0..=2.0, 1.0);
        let axes = sc.add(axes.to_edge(LEFT, 0.5));
        let left = sc.get(axes).root().left().x;
        assert!((left - (0.5 - half)).abs() < 1e-4);
        let origin = sc.get(axes).c2p(0.0, 0.0);
        let dot = sc.add(Dot(ORIGIN).pin(axes.at(0.0, 0.0)));
        near(sc.get(dot).center(), origin);
        assert!((origin.x - left).abs() < 0.5);
    }
}
