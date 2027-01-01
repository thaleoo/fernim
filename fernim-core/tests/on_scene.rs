//! `OnScene::on`: the variable of an item is its handle.

use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn drawn(sc: Scene, t: f32) -> usize {
    sc.finish().frame_at(t).unwrap().items.len()
}

#[test]
fn on_is_hidden_until_it_is_shown() {
    let build = |show: bool| {
        let mut sc = scene();
        let c = Circle(1.0).on(&mut sc);
        assert!((sc.get(c).width() - 2.0).abs() < 1e-4);
        sc.wait(1.0);
        if show {
            sc.show(c);
        }
        sc.wait(1.0);
        sc
    };
    assert_eq!(drawn(build(false), 1.5), 0);
    assert_eq!(drawn(build(true), 0.5), 0);
    assert_eq!(drawn(build(true), 1.5), 1);
}

#[test]
fn on_takes_whatever_can_be_added() {
    let mut sc = scene();
    let sc = &mut sc;
    let square: Handle<VItem> = Square(1.0).on(sc);
    let group: Handle<VItem> = vgroup![Square(1.0), Circle(1.0)].on(sc);
    let axes: Handle<Axes> = Axes().on(sc);
    let curve: Handle<Graph> = axes.plot(|x| x * x).on(sc);
    let dot: Handle<VItem> = Dot(ORIGIN).pin(axes.at(2.0, 1.0)).on(sc);
    let trace: Handle<VItem> = dot.trace().on(sc);
    let above: Handle<VItem> = Dot(ORIGIN).next_to(square, UP, 0.1).on(sc);

    assert_eq!(sc.get(group).children.len(), 2);
    assert!((sc.get(above).bottom() - UP * 0.6).length() < 1e-4);
    // the curve and the dot follow the axes
    let before = sc.get(curve).root().center();
    sc.play(axes.anim().shift(RIGHT));
    assert!((sc.get(dot).center() - sc.get(axes).c2p(2.0, 1.0)).length() < 1e-4);
    assert!((sc.get(curve).root().center() - before - RIGHT).length() < 1e-3);
    sc.show(trace);
}

#[test]
fn the_variable_is_used_again() {
    let mut sc = scene();
    let c = Circle(1.0).on(&mut sc);
    let label = Square(0.2).on(&mut sc);
    sc.always(label, move |v, cx| {
        v.move_to(cx.get(c).center());
    });
    sc.play((Create(c), FadeIn(label)));
    sc.play(c.anim().shift(RIGHT * 2.0));
    assert!((sc.get(c).center() - RIGHT * 2.0).length() < 1e-4);
    assert!((sc.get(label).center() - RIGHT * 2.0).length() < 1e-4);
    sc.play(FadeOut(c));
    sc.wait(1.0);

    let tl = sc.finish();
    assert_eq!(tl.frame_at(1.5).unwrap().items.len(), 2);
    assert_eq!(tl.frame_at(3.5).unwrap().items.len(), 1); // the label
}
