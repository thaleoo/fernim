//! A mistake is told at the line of the scene where it is, and not at one of the library.
#![cfg(all(feature = "plugins", feature = "text"))]

use fernim::prelude::*;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// Something of another scene.
fn other() -> Handle<VItem> {
    scene().add(Circle(1.0))
}

/// A number of another scene.
fn far() -> Handle<ValueTracker> {
    scene().add(ValueTracker(1.0))
}

/// Something that is being simulated, and its scene.
fn falling() -> (Scene, Handle<VItem>) {
    let mut sc = scene();
    let h = sc.add(vgroup![Circle(1.0), Square(1.0)]);
    sc.simulate(h, |_, _, _| {});
    (sc, h)
}

/// Something that is wrong, with its name.
type Mistake = (&'static str, Box<dyn FnOnce()>);

/// Checks that each of them panics in this file.
fn check(all: Vec<Mistake>) {
    let mut wrong = Vec::new();
    for (name, f) in all {
        PLACE.take();
        let is_ok = catch_unwind(AssertUnwindSafe(f)).is_ok();
        let place = PLACE.take();
        if is_ok {
            wrong.push(format!("{name}: it does not panic"));
        } else if !place.ends_with("callers.rs") {
            wrong.push(format!("{name}: told at {place}"));
        }
    }
    let _ = std::panic::take_hook(); // as it was, to say this
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

macro_rules! all {
    ($($name:literal: $f:expr;)*) => {
        vec![$(($name, Box::new(|| _ = $f) as Box<dyn FnOnce()>)),*]
    };
}

#[test]
fn mistakes_are_told_where_they_are() {
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| l.file().to_owned());
        PLACE.set(place.unwrap_or_default());
    }));
    check(all! {
        "Scene::new": Scene::new(SceneConfig { fps: 0, ..SceneConfig::default() });
        "wait": scene().wait(-1.0);
        "substeps": scene().substeps(0);
        "get": { let h = other(); scene().get(h); };
        "value": { let h = far(); scene().value(h) };
        "name": { let h = other(); scene().name(h, "a") };
        "attach": { let mut sc = scene(); let a = sc.add(Axes()); let h = other(); sc.attach(h, a) };
        "pin": { let mut sc = scene(); let a = sc.add(Axes()); let h = other(); sc.pin(h, a.at(1.0, 1.0)) };
        "detach": { let h = other(); scene().detach(h) };
        "zoom": { let c = scene().camera(); c.anim().zoom(0.0) };
        "fov": { let c = scene().camera(); c.anim().fov(-1.0) };
        "frame": { let c = scene().camera(); c.anim().frame(other(), f32::NAN) };
        "LinkedList::insert": fernim::algorithms::LinkedList([1, 2]).insert(9, 3);
        "LinkedList::remove": fernim::algorithms::LinkedList([1, 2]).remove(9);
        "stop_simulation": { let mut sc = scene(); let h = sc.add(Circle(1.0)); let s = sc.simulate(h, |_, _, _| {}); sc.stop_simulation(s); sc.stop_simulation(s) };
        "set while it is simulated": { let (mut sc, h) = falling(); sc.set(h, |c| _ = c.root_mut()) };
        "set of a part while it is simulated": { let (mut sc, h) = falling(); sc.set(h.part(&[0]), |c| _ = c.root_mut()) };
        "add while it is simulated": { let (mut sc, h) = falling(); sc.show(h) };
        "remove while it is simulated": { let (mut sc, h) = falling(); sc.remove(h) };
        "LaggedStart": LaggedStart([FadeIn(other())], -1.0);
        "ArcBetweenPoints": ArcBetweenPoints(LEFT, RIGHT, 7.0);
        "Polyline": Polyline([LEFT]);
        "Polygon": Polygon([LEFT, RIGHT]);
        "RegularPolygon": RegularPolygon(2, 1.0);
        "Annulus": Annulus(2.0, 1.0);
        "AnnulusSector": AnnulusSector(2.0, 1.0, 0.0, 1.0);
        "dash_length": DashedLine(LEFT, RIGHT).dash_length(0.0);
        "dash_ratio": DashedLine(LEFT, RIGHT).dash_ratio(2.0);
        "Tex": Tex("a^").root().width();
        "Succession": Succession((Wait(-1.0), Wait(1.0)));
        "wait of a play": scene().play(Wait(-1.0));
        "backdrop": Circle(1.0).backdrop("#12", 8.0);
        "t2c": { let mut t = Text("ab"); t.root_mut().children.pop(); t.t2c([("a", RED)]) };
        "baselines": Text("#let").baselines();
        "cap_height": Text("a").font("No Such Family").cap_height();
    });
}

/// An animation cannot tell who plays it, so the message says it.
#[test]
fn a_play_says_its_line() {
    let said = |f: Box<dyn FnOnce()>| {
        let e = catch_unwind(AssertUnwindSafe(f)).expect_err("it does not panic");
        let said = e.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(said.contains("callers.rs:"), "{said}");
    };
    said(Box::new(|| {
        let (mut sc, h) = falling();
        sc.play(h.anim().shift(UP));
    }));
    said(Box::new(|| {
        let (mut sc, h) = falling();
        sc.play(FadeOut(h));
    }));
    said(Box::new(|| {
        let mut sc = scene();
        let h = sc.add(Circle(1.0));
        sc.play((h.anim().shift(UP), FadeOut(h)));
    }));
}
