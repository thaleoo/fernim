//! `#[derive(Visual)]`: an item of one's own is what is in one of its fields.

use fernim::prelude::*;

/// Its field is `root`, and it has others.
#[derive(Clone, Visual)]
struct Gear {
    root: VItem,
    teeth: usize,
}

/// The only field.
#[derive(Clone, Visual)]
struct Mark(VItem);

/// The field that says so, which has a type of its own.
#[derive(Clone, Visual)]
struct Curve<T: Clone + Send + Sync + 'static> {
    of: T,
    #[visual(root)]
    line: Mark,
}

/// As in a crate that has `fernim-core`, by another name.
mod from_the_core {
    use fernim::core as engine;

    #[derive(Clone, fernim::Visual)]
    #[visual(crate = engine)]
    pub struct Ring {
        pub root: engine::item::VItem,
    }
}

fn gear(teeth: usize) -> Gear {
    let root = vgroup![Circle(1.0), Square(1.0)];
    Gear { root, teeth }
}

#[test]
fn it_is_an_item_as_any_other() {
    let mut sc = Scene::new(SceneConfig::default());
    let gear = gear(8).shift(LEFT).color(RED).on(&mut sc);
    sc.play(Create(gear));
    sc.play(gear.anim().shift(UP).scale(2.0));
    sc.play(gear.part(&[1]).anim().color(BLUE));
    let now = sc.get(gear);
    assert!((now.center_of() - LEFT - UP).length() < 1e-4);
    assert_eq!(now.root.children[1].stroke.paint, BLUE.into());
    assert_eq!(now.teeth, 8);
    let end = sc.time();
    assert_eq!(sc.finish().frame_at(end).unwrap().items.len(), 3);
}

impl Gear {
    fn center_of(&self) -> Vec3 {
        self.root().center()
    }
}

#[test]
fn any_field_and_any_crate_will_do() {
    let mut sc = Scene::new(SceneConfig::default());
    let mark = sc.add(Mark(Dot(UP).into()));
    let curve = sc.add(Curve {
        of: "a line",
        line: Mark(Line(ORIGIN, RIGHT).into()),
    });
    let ring = sc.add(from_the_core::Ring {
        root: Circle(1.0).into(),
    });
    sc.play((
        mark.anim().shift(DOWN),
        curve.anim().shift(UP),
        ring.anim().scale(0.5),
    ));
    assert!(sc.get(mark).root().center().length() < 1e-5);
    assert_eq!(sc.get(curve).root().points[0], UP);
    assert_eq!(sc.get(curve).of, "a line");
    assert!((sc.get(ring).root().width() - 1.0).abs() < 1e-4);
}

/// Where an edge is depends on the video, and an item is told when it enters in the scene.
#[test]
fn it_goes_to_the_edge_of_any_video() {
    let config = SceneConfig {
        width: 1080,
        height: 1920,
        ..SceneConfig::default()
    };
    let mut sc = Scene::new(config);
    let gear = sc.add(gear(8).to_edge(RIGHT, 0.5));
    let edge = sc.frame().right().x - 0.5;
    assert!((sc.get(gear).root().right().x - edge).abs() < 1e-4);
}

#[cfg(feature = "text")]
#[test]
fn what_is_drawn_may_be_a_text() {
    #[derive(Clone, Visual)]
    struct Label {
        #[visual(root)]
        text: Tex,
        of: u32,
    }
    let mut sc = Scene::new(SceneConfig::default());
    let label = Label {
        text: Tex("x + 1"),
        of: 3,
    };
    let label = label.shift(UP).on(&mut sc);
    sc.play(Write(label));
    let now = sc.get(label);
    assert_eq!((now.text.source(), now.of), ("x + 1", 3));
    assert!((now.root().center() - UP).length() < 1e-3);
}
