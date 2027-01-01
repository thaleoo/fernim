//! Items seen through a shader.

mod common;

use common::{at, bytes, off, render, scene};
use fernim_core::prelude::*;
use fernim_render::{GpuContext, Image, RenderError, RenderOptions, Renderer};

/// How far a channel can be: the colors go to linear light and back.
const NEAR: u8 = 2;

/// A shader with only this in its function.
fn code(body: &str) -> Shader {
    Shader::new(format!(
        "fn effect(uv: vec2<f32>) -> vec4<f32> {{\n{body}\n}}"
    ))
}

/// Without an outline, `side` units long.
fn plain(side: f32, color: Color, opacity: f32) -> VItem {
    Square(side).fill(color, opacity).stroke(color, 0.0).build()
}

fn same(a: &Image, b: &Image, near: u8, what: &str) {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let worst = a.rgba.iter().zip(&b.rgba).map(|(a, b)| a.abs_diff(*b));
    let worst = worst.max().unwrap();
    assert!(worst <= near, "{what}: {worst}");
}

/// Some items over each other, half transparent and with thin lines.
fn several(sc: &mut Scene) -> [Handle<VItem>; 3] {
    let sun = Circle(1.4).fill(YELLOW, 0.4).stroke(RED, 3.0);
    let box_ = Square(2.0).fill(BLUE, 0.7).stroke(WHITE, 1.0);
    let line = Line(LEFT * 5.0 + DOWN, RIGHT * 5.0 + UP).stroke(GREEN, 2.0);
    [
        sc.add(sun.shift(LEFT)),
        sc.add(box_.build().rotate(0.3)),
        sc.add(line.build()),
    ]
}

fn image_of(gpu: &GpuContext, f: impl FnOnce(&mut Scene)) -> Image {
    let tl = scene(|sc| {
        f(sc);
        sc.wait(1.0);
    });
    render(gpu, &tl, 0.5)
}

#[test]
fn one_that_changes_nothing_changes_nothing() {
    let Some(gpu) = common::gpu() else { return };
    let alone = image_of(gpu, |sc| {
        several(sc);
    });
    let seen = image_of(gpu, |sc| {
        let items = several(sc);
        sc.add(FrameEffect(items, code("return image(uv);")));
    });
    same(&alone, &seen, NEAR, "some items");
    let seen = image_of(gpu, |sc| {
        several(sc);
        sc.add(FrameEffect::scene(code("return image(uv);")));
    });
    same(&alone, &seen, NEAR, "the scene");
}

#[test]
fn the_code_gets_the_place_and_the_parameters() {
    let Some(gpu) = common::gpu() else { return };
    // each type in the uniform, in an order that leaves holes
    let shader = code(
        "if uv.x < 0.25 { return vec4<f32>(params.a, 0.0, 0.0, 1.0); }
         if uv.x < 0.5 { return vec4<f32>(params.b, 0.0, 1.0); }
         if uv.x < 0.75 { return params.c; }
         if uv.y < 0.5 { return vec4<f32>(0.0, 0.0, params.d, 1.0); }
         return image(uv);",
    )
    .param("a", 0.4)
    .param("b", (0.6, 0.2))
    .param("c", ORANGE)
    .param("d", 0.8);
    let img = image_of(gpu, |sc| {
        let one = sc.add(plain(20.0, GREEN, 1.0));
        sc.add(FrameEffect(one, shader));
    });
    for (column, row, color) in [
        (40, 90, Color(0.4, 0.0, 0.0, 1.0)),
        (120, 90, Color(0.6, 0.2, 0.0, 1.0)),
        (200, 90, ORANGE),
        // the lower half has the smaller `uv.y`
        (280, 170, Color(0.0, 0.0, 0.8, 1.0)),
        (280, 10, GREEN),
    ] {
        let found = at(&img, column, row);
        assert!(off(found, bytes(color)) <= NEAR, "{found:?} at {column}");
    }
}

#[test]
fn places_go_to_units_and_back() {
    let Some(gpu) = common::gpu() else { return };
    // what is 2 to the left and 1 below is moved to the middle
    let shader = code("return image(place(units(uv) + vec2<f32>(-2.0, -1.0)));");
    let img = image_of(gpu, |sc| {
        let one = sc.add(plain(1.0, RED, 1.0).shift(LEFT * 2.0 + DOWN));
        sc.add(FrameEffect(one, shader));
    });
    let expected = image_of(gpu, |sc| {
        sc.add(plain(1.0, RED, 1.0));
    });
    let red = |img: &Image| {
        let pixels = img.rgba.chunks_exact(4);
        pixels
            .filter(|p| off([p[0], p[1], p[2]], bytes(RED)) < 9)
            .count() as i32
    };
    assert!(off(at(&img, 160, 90), bytes(RED)) <= NEAR);
    assert!((red(&img) - red(&expected)).abs() <= 50, "{}", red(&img));
}

#[test]
fn half_of_it_is_halfway() {
    let Some(gpu) = common::gpu() else { return };
    let img = |amount: f32| {
        image_of(gpu, |sc| {
            let one = sc.add(plain(20.0, Color(1.0, 0.0, 0.0, 1.0), 1.0));
            let blue = FrameEffect(one, code("return vec4<f32>(0.0, 0.0, 1.0, 1.0);"));
            let blue = sc.add(blue);
            sc.set(blue, |e| {
                e.root_mut().fill.opacity = amount;
            });
        })
    };
    assert_eq!(at(&img(0.0), 160, 90), [255, 0, 0]);
    // half the light of each one
    let half = at(&img(0.5), 160, 90);
    assert!(off(half, [188, 0, 188]) <= NEAR, "{half:?}");
    assert_eq!(at(&img(1.0), 160, 90), [0, 0, 255]);
}

#[test]
fn a_soft_image_is_a_mean() {
    let Some(gpu) = common::gpu() else { return };
    // a side of the whole image: half of it is white, so half of the light is
    let img = image_of(gpu, |sc| {
        let one = sc.add(plain(40.0, WHITE, 1.0).shift(LEFT * 20.0));
        let shader = code("return vec4<f32>(vec3<f32>(soft_image(uv, 8.0).a), 1.0);");
        sc.add(FrameEffect(one, shader));
    });
    let middle = at(&img, 160, 90)[0];
    assert!((100..=155).contains(&middle), "{middle}");
    assert!(at(&img, 5, 90)[0] > 180 && at(&img, 315, 90)[0] < 75);
}

#[test]
fn all_that_are_ready_can_be_drawn() {
    let Some(gpu) = common::gpu() else { return };
    let alone = image_of(gpu, |sc| {
        several(sc);
    });
    for (name, shader) in [
        ("glitch", Shader::glitch()),
        ("pixelate", Shader::pixelate()),
        ("ripple", Shader::ripple()),
        ("swirl", Shader::swirl()),
        ("glow", Shader::glow()),
    ] {
        let img = image_of(gpu, |sc| {
            let items = several(sc);
            sc.add(FrameEffect(items, shader));
        });
        let pairs = alone.rgba.iter().zip(&img.rgba);
        let changed = pairs.filter(|(a, b)| a.abs_diff(**b) > 8).count();
        assert!(changed > 1000, "{name}: {changed}");
    }
}

#[test]
fn one_in_another_and_two_beside() {
    let Some(gpu) = common::gpu() else { return };
    let swap = || code("let c = image(uv);\nreturn vec4<f32>(c.b, c.r, c.g, c.a);");
    let img = image_of(gpu, |sc| {
        let [one, two] = [LEFT, RIGHT].map(|p| {
            let item = plain(2.0, Color(1.0, 0.0, 0.0, 1.0), 1.0);
            sc.add(item.shift(p * 3.0))
        });
        let inner = sc.add(FrameEffect(one, swap()));
        sc.add(FrameEffect(inner, swap()));
        sc.add(FrameEffect(two, swap()));
    });
    assert_eq!(at(&img, 160 - 67, 90), [0, 0, 255]);
    assert_eq!(at(&img, 160 + 67, 90), [0, 255, 0]);
}

/// What rendering a scene with this shader says is wrong.
fn error_of(gpu: &GpuContext, shader: Shader) -> String {
    let tl = scene(|sc| {
        let one = sc.add(Square(1.0));
        sc.add(FrameEffect(one, shader));
        sc.wait(1.0);
    });
    let mut renderer = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
    let frame = tl.frame_at(0.5).unwrap();
    let error = renderer.render(&frame).unwrap_err();
    let RenderError::Shader(message) = &error else {
        panic!("{error:?}");
    };
    assert!(error.to_string().contains("shader of an effect"));
    // it can still draw what is right
    let good = scene(|sc| {
        sc.add(plain(20.0, GREEN, 1.0));
        sc.wait(1.0);
    });
    let img = renderer.render(&good.frame_at(0.5).unwrap()).unwrap();
    assert!(off(at(&img, 160, 90), bytes(GREEN)) <= NEAR);
    message.clone()
}

#[test]
fn a_wrong_shader_says_where() {
    let Some(gpu) = common::gpu() else { return };
    // the third line, as `code` puts one before
    let message = error_of(gpu, code("let a = 1.0;\nreturn imagee(uv);"));
    assert!(message.contains("imagee"), "{message}");
    assert!(message.contains(":3:"), "{message}");
    let message = error_of(gpu, code("return params.strength * image(uv);"));
    assert!(message.contains("params"), "{message}");
    // of another type
    let message = error_of(gpu, code("return uv;"));
    assert!(
        message.contains("vec2") || message.contains("effect"),
        "{message}"
    );
}

/// The red of a wall seen through `mask`, along the middle row.
fn row_through(gpu: &GpuContext, mask: impl Fn(Mask) -> Mask) -> Vec<u8> {
    let mut scene = Scene::new(SceneConfig {
        width: 320,
        height: 180,
        background: BLACK,
        ..SceneConfig::default()
    });
    let wall = scene.add(plain(30.0, Color(1.0, 0.0, 0.0, 1.0), 1.0));
    // from 1 to the left to 1 to the right: 45 pixels
    let hole = scene.add(plain(2.0, BLUE, 1.0));
    scene.add(mask(Mask(wall, hole)));
    scene.wait(1.0);
    let img = render(gpu, &scene.finish(), 0.5);
    (0..320).map(|column| at(&img, column, 90)[0]).collect()
}

#[test]
fn a_mask_shows_what_is_inside() {
    let Some(gpu) = common::gpu() else { return };
    let inside = |column: usize| (138..182).contains(&column);
    let is_edge = |column: usize| (135..=139).contains(&column) || (180..=184).contains(&column);
    let row = row_through(gpu, |mask| mask);
    for (column, red) in row.iter().enumerate().filter(|(i, _)| !is_edge(*i)) {
        let expected = if inside(column) { 255 } else { 0 };
        assert_eq!(*red, expected, "{column}");
    }
    let row = row_through(gpu, Mask::invert);
    for (column, red) in row.iter().enumerate().filter(|(i, _)| !is_edge(*i)) {
        let expected = if inside(column) { 0 } else { 255 };
        assert_eq!(*red, expected, "{column}");
    }
}

#[test]
fn a_feather_makes_the_edge_soft() {
    let Some(gpu) = common::gpu() else { return };
    let row = row_through(gpu, |mask| mask.feather(0.8));
    assert_eq!((row[160], row[100], row[220]), (255, 0, 0));
    // it only goes up to the middle, and there are many steps
    let up = &row[115..160];
    assert!(up.is_sorted(), "{up:?}");
    let soft = up.iter().filter(|red| (10..245).contains(*red)).count();
    // 0.8 units are 18 pixels
    assert!((12..=30).contains(&soft), "{soft}: {up:?}");
    // the edge is where it was: half of the light, which is 188
    assert!(row[137].abs_diff(188) < 25, "{}", row[137]);
}
