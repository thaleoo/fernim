//! `FrameEffect`: which items are drawn apart, and the parameters of its shader.

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::timeline::{Frame, Timeline};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn square(x: f32) -> VItem {
    Square(1.0).shift(RIGHT * x)
}

/// Where the items of a frame are, from the first one drawn. An effect is what it has.
#[derive(Debug, PartialEq)]
enum Seen {
    At(f32),
    Effect(f32, Vec<Seen>),
}
use Seen::{At, Effect};

fn seen(frame: &Frame) -> Vec<Seen> {
    let one = |v: &VItem| match &v.kind {
        Kind::Offscreen(offscreen) => Effect(v.fill.opacity, seen(&offscreen.frame)),
        _ => At(v.center().x),
    };
    // the root of a group has nothing to draw
    let is_seen = |v: &&VItem| !v.points.is_empty() || matches!(v.kind, Kind::Offscreen(_));
    frame.items.iter().filter(is_seen).map(one).collect()
}

/// The numbers of the first effect of the scene at `t`: its time, and its parameters.
#[track_caller]
fn numbers(timeline: &Timeline, t: f32) -> (f32, Vec<Param>) {
    let frame = timeline.frame_at(t).unwrap();
    let found = frame.items.iter().find_map(|v| match &v.kind {
        Kind::Offscreen(offscreen) => {
            let params = offscreen.shader.params().iter().map(|(_, value)| *value);
            Some((offscreen.time, params.collect()))
        }
        _ => None,
    });
    found.expect("there is an effect")
}

#[test]
fn it_takes_its_items_and_leaves_the_rest() {
    let mut sc = scene();
    let [one, two, _three] = [1.0, 2.0, 3.0].map(|x| sc.add(square(x)));
    sc.wait(1.0);
    let effect = sc.add(FrameEffect((two, one), Shader::glitch()));
    sc.wait(1.0);
    sc.play(one.anim().move_to(RIGHT * 5.0).rate(linear));
    sc.remove(effect);
    sc.wait(1.0);
    let tl = sc.finish();
    let at = |t: f32| seen(&tl.frame_at(t).unwrap());
    assert_eq!(at(0.5), [At(1.0), At(2.0), At(3.0)]);
    // they stay in the order of the scene, and are where they were
    assert_eq!(at(1.5), [At(3.0), Effect(1.0, vec![At(1.0), At(2.0)])]);
    // and they move in it
    assert_eq!(at(2.5), [At(3.0), Effect(1.0, vec![At(3.0), At(2.0)])]);
    assert_eq!(at(3.5), [At(5.0), At(2.0), At(3.0)]);
}

#[test]
fn it_takes_groups_and_lists() {
    let mut sc = scene();
    let group = sc.add(VItem::group(vec![square(1.0), square(2.0)]));
    let more = [3.0, 4.0].map(|x| sc.add(square(x)));
    sc.add(FrameEffect(more, Shader::swirl()));
    sc.add(FrameEffect(vec![group], Shader::swirl()));
    sc.wait(1.0);
    let items = seen(&sc.finish().frame_at(0.5).unwrap());
    let effects = [[3.0, 4.0], [1.0, 2.0]];
    assert_eq!(items, effects.map(|xs| Effect(1.0, xs.map(At).into())));
}

#[test]
fn a_fade_is_how_much_of_it_there_is() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let effect = FrameEffect(one, Shader::pixelate());
    let effect = effect.on(&mut sc);
    sc.play(FadeIn(effect).rate(linear));
    sc.play(effect.anim().opacity(0.2).rate(linear));
    sc.play(FadeOut(effect).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    // without any of it, the items are where they were
    assert_eq!(
        seen(&tl.frame_at(0.0).unwrap()),
        [At(1.0), Effect(0.0, vec![])]
    );
    for (t, amount) in [(0.25, 0.25), (1.0, 1.0), (1.5, 0.6), (2.5, 0.1)] {
        let items = seen(&tl.frame_at(t).unwrap());
        let [Effect(found, inside)] = &items[..] else {
            panic!("{items:?} at {t}");
        };
        assert!((found - amount).abs() < 1e-5, "{found} at {t}");
        assert_eq!(inside[..], [At(1.0)]);
    }
    assert_eq!(seen(&tl.frame_at(3.5).unwrap()), [At(1.0)]);
}

#[test]
fn one_can_take_another_or_the_whole_scene() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let inner = sc.add(FrameEffect(one, Shader::glitch()));
    let _outer = sc.add(FrameEffect(inner, Shader::ripple()));
    sc.wait(1.0);
    let whole = sc.add(FrameEffect::scene(Shader::glow()));
    sc.add(square(2.0)); // after it
    sc.wait(1.0);
    sc.play(FadeOut(whole));
    let tl = sc.finish();
    let nested = || Effect(1.0, vec![Effect(1.0, vec![At(1.0)])]);
    assert_eq!(seen(&tl.frame_at(0.5).unwrap()), [nested()]);
    let all = Effect(1.0, vec![nested(), At(2.0)]);
    assert_eq!(seen(&tl.frame_at(1.5).unwrap()), [all]);
}

#[test]
fn two_of_the_whole_scene_go_one_after_the_other() {
    let mut sc = scene();
    sc.add(square(1.0));
    let first = sc.add(FrameEffect::scene(Shader::glow()));
    let second = sc.add(FrameEffect::scene(Shader::swirl()));
    sc.wait(1.0);
    // with half of it, the other one is still there
    sc.play((first.anim().opacity(0.5), second.anim().opacity(0.0)));
    sc.wait(1.0);
    let tl = sc.finish();
    let both = Effect(1.0, vec![Effect(1.0, vec![At(1.0)])]);
    assert_eq!(seen(&tl.frame_at(0.5).unwrap()), [both]);
    let one = Effect(0.5, vec![At(1.0), Effect(0.0, vec![])]);
    assert_eq!(seen(&tl.frame_at(2.5).unwrap()), [one]);
}

#[test]
fn one_can_take_that_of_the_whole_scene() {
    let mut sc = scene();
    let [_one, two] = [1.0, 2.0].map(|x| sc.add(square(x)));
    let whole = sc.add(FrameEffect::scene(Shader::glow()));
    sc.add(FrameEffect((two, whole), Shader::swirl()));
    sc.wait(1.0);
    let inside = vec![At(2.0), Effect(1.0, vec![At(1.0)])];
    let items = seen(&sc.finish().frame_at(0.5).unwrap());
    assert_eq!(items, [Effect(1.0, inside)]);
}

#[test]
fn it_goes_in_its_layer() {
    let mut sc = scene();
    let [one, _two] = [1.0, 2.0].map(|x| sc.add(square(x)));
    let mut above = square(3.0);
    above.z_index = 1;
    sc.add(above);
    let effect = sc.add(FrameEffect(one, Shader::glitch()));
    sc.wait(1.0);
    sc.set(effect, |e| e.root_mut().z_index = 2);
    sc.wait(1.0);
    let tl = sc.finish();
    let taken = || Effect(1.0, vec![At(1.0)]);
    let at = |t: f32| seen(&tl.frame_at(t).unwrap());
    assert_eq!(at(0.5), [At(2.0), taken(), At(3.0)]);
    assert_eq!(at(1.5), [At(2.0), At(3.0), taken()]);
}

#[test]
fn its_parameters_are_animated() {
    let shader = Shader::new("fn effect(uv: vec2<f32>) -> vec4<f32> { return image(uv); }")
        .param("far", 1.0)
        .param("center", (0.0, 2.0))
        .param("tint", RED);
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let effect = FrameEffect(one, shader).on(&mut sc);
    let change = effect.anim().param("far", 3.0);
    let change = change.param("center", (4.0, 0.0));
    sc.play(change.param("tint", BLUE).rate(linear));
    sc.set(effect, |e| e.set_param("far", 7.0));
    sc.wait(1.0);
    let tl = sc.finish();
    let (time, params) = numbers(&tl, 0.5);
    // the code does not read the time, so it does not go on
    assert_eq!(time, 0.0);
    let expected = [2.0.into(), (2.0, 1.0).into(), RED.lerp(BLUE, 0.5).into()];
    assert_eq!(params, expected);
    let (_, params) = numbers(&tl, 1.5);
    assert_eq!(params, [7.0.into(), (4.0, 0.0).into(), BLUE.into()]);
}

#[test]
fn the_time_starts_with_it() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    sc.wait(2.0);
    sc.add(FrameEffect(one, Shader::ripple()));
    sc.wait(3.0);
    let tl = sc.finish();
    for t in [2.0, 2.5, 4.0] {
        assert!((numbers(&tl, t).0 - (t - 2.0)).abs() < 1e-4, "{t}");
    }
}

#[test]
fn shaders_keep_what_they_are_given() {
    let shader = Shader::new("code").param("a", 1.0).param("b", (1.0, 2.0));
    let shader = shader.param("a", 5.0);
    assert_eq!(&**shader.source(), "code");
    let names: Vec<_> = shader.params().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(shader.get("a"), Some(5.0.into()));
    assert_eq!(shader.get("c"), None);
    // between two with another code there is nothing
    let other = Shader::new("more").param("a", 9.0);
    assert_eq!(shader.interpolate(&other, 0.7), shader);
    assert_eq!(shader.interpolate(&other, 1.0), other);
}

#[test]
#[should_panic(expected = "the effect has no parameter \"speed\", only: strength, bands")]
fn a_parameter_that_is_not_there() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let effect = sc.add(FrameEffect(one, Shader::glitch()));
    sc.play(effect.anim().param("speed", 2.0));
}

#[test]
#[should_panic(expected = "the parameter \"strength\" is Number(0.02), and cannot be Point")]
fn a_parameter_of_another_type() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let effect = sc.add(FrameEffect(one, Shader::glitch()));
    sc.set(effect, |e| e.set_param("strength", (1.0, 2.0)));
}

#[test]
#[should_panic(expected = "named with letters, digits and `_`, got \"two words\"")]
fn a_parameter_with_a_bad_name() {
    let _ = Shader::new("").param("two words", 1.0);
}

#[test]
#[should_panic(expected = "is a part; an effect takes whole items")]
fn a_part_is_not_an_item() {
    let mut sc = scene();
    let group = sc.add(VItem::group(vec![square(1.0), square(2.0)]));
    let part = sc.resolve(group.part(&[0]));
    sc.add(FrameEffect(part, Shader::glitch()));
}
