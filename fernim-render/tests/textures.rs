//! Images on surfaces, read from pixels.

mod common;

use common::{at, bytes, look, off, pixel, render, scene};
use fernim_core::item::MeshTopology;
use fernim_core::prelude::*;
use fernim_render::{Image, srgb_to_linear};

/// An image in which the color says the place: red grows to the right and green down.
fn chart() -> ImageItem {
    let color = |x: usize, y: usize| [4 * x as u8, 8 * y as u8, 128, 255];
    let bytes = (0..32).flat_map(|y| (0..64).flat_map(move |x| color(x, y)));
    ImageItem::from_pixels(Pixels::from_rgba(64, 32, bytes.collect()).unwrap())
}

/// The color of the [`chart`] there.
fn charted(x: f32, y: f32) -> [u8; 3] {
    let along = |at: f32, size: f32| (at * size - 0.5).clamp(0.0, size - 1.0) * 256.0 / size;
    [along(x, 64.0) as u8, along(y, 32.0) as u8, 128]
}

/// An image of one color.
fn plain(color: Color) -> ImageItem {
    let bytes = color.to_array().map(|v| (v * 255.0).round() as u8);
    ImageItem::from_pixels(Pixels::from_rgba(1, 1, bytes.to_vec()).unwrap())
}

/// A sheet of 4 by 2 on the XY plane.
fn sheet() -> Surface {
    Surface(|u, v| Vec3::new(4.0 * u - 2.0, 2.0 * v - 1.0, 0.0)).resolution(16, 8)
}

/// With each color as it is.
fn as_it_is(sc: &mut Scene) {
    sc.add(AmbientLight(1.0));
    // so that none comes from the camera
    sc.add(DirectionalLight(OUT).intensity(0.0));
}

/// The frame at `t`, and its camera.
fn shot(t: f32, f: impl FnOnce(&mut Scene)) -> Option<(Image, Camera)> {
    let gpu = common::gpu()?;
    let tl = scene(f);
    Some((render(gpu, &tl, t), tl.frame_at(t).unwrap().camera))
}

/// How many bytes of `b` are off by 0, 1, 2... from those of `a`, and the pixels that are the most.
fn differences(a: &Image, b: &Image) -> String {
    let width = a.width as usize;
    let mut counts = [0; 256];
    let mut pixels = Vec::new();
    let both = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4));
    for (i, (a, b)) in both.enumerate() {
        let each = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
        each.clone().for_each(|d| counts[usize::from(d)] += 1);
        pixels.push((each.max(), i, a, b));
    }
    let most = counts.iter().rposition(|n| *n > 0).unwrap_or(0);
    let mut text = format!("off by 0, 1, 2...: {:?}", &counts[..=most]);
    pixels.sort_by_key(|(d, i, ..)| (std::cmp::Reverse(*d), *i));
    for (_, i, a, b) in pixels.iter().take(8) {
        let (x, y) = (i % width, i / width);
        text += &format!("\n  at ({x}, {y}): {a:?} and {b:?}");
    }
    text
}

#[track_caller]
fn near(a: Option<[u8; 3]>, b: [u8; 3], most: u8) {
    let a = a.expect("it is in the frame");
    assert!(off(a, b) <= most, "{a:?} is not {b:?}");
}

#[test]
fn a_sheet_has_it_as_an_image_item() {
    for view in [(0.0, 0.0, 0.0), (0.0, 0.0, 50.0), (-40.0, 50.0, 40.0)] {
        let of = |item: &dyn Fn() -> VItem| {
            shot(0.0, |sc| {
                as_it_is(sc);
                sc.add(item());
                look(sc, view);
            })
        };
        let Some((mesh, cam)) = of(&|| sheet().fill(chart(), 1.0).build()) else {
            return;
        };
        let (flat, _) = of(&|| chart().width(4.0).height(2.0).build()).unwrap();
        for (u, v) in [(0.1, 0.1), (0.9, 0.2), (0.5, 0.5), (0.2, 0.8), (0.75, 0.75)] {
            let p = Vec3::new(4.0 * u - 2.0, 1.0 - 2.0 * v, 0.0);
            near(pixel(&mesh, &cam, p), charted(u, v), 6);
            near(pixel(&mesh, &cam, p), pixel(&flat, &cam, p).unwrap(), 2);
        }
    }
}

/// Where a longitude and a latitude are on a ball of radius 2, in degrees.
fn on_ball(longitude: f32, latitude: f32) -> Vec3 {
    let (long, lat) = (longitude * DEGREES, latitude * DEGREES);
    Vec3::new(long.cos() * lat.cos(), long.sin() * lat.cos(), lat.sin()) * 2.0
}

#[test]
fn a_ball_is_a_globe() {
    for theta in [0.0_f32, 90.0, 200.0] {
        let Some((img, cam)) = shot(0.0, |sc| {
            as_it_is(sc);
            sc.add(Sphere(2.0).fill(chart(), 1.0));
            look(sc, (theta, 60.0, 0.0));
        }) else {
            return;
        };
        // what the camera looks at: with `theta` 0 it is on the side of -Y
        let front = theta - 90.0;
        for (long, lat) in [(-30.0, 10.0), (0.0, 40.0), (25.0, 0.0), (10.0, 75.0)] {
            let long = front + long;
            let place = ((long / 360.0).rem_euclid(1.0), 0.5 - lat / 180.0);
            near(
                pixel(&img, &cam, on_ball(long, lat)),
                charted(place.0, place.1),
                8,
            );
        }
    }
}

#[test]
fn it_goes_with_the_surface() {
    // between a ball and the sheet that it unrolls into, each point keeps its color
    let start = |u: f32, v: f32| {
        let (long, lat) = (TAU * u, PI * (v - 0.5));
        Vec3::new(long.cos() * lat.cos(), long.sin() * lat.cos(), lat.sin()) * 2.0
    };
    let end = |u: f32, v: f32| Vec3::new(6.0 * u - 3.0, 0.0, 3.0 * v - 1.5);
    for t in [0.3, 0.7, 1.0] {
        let Some((img, cam)) = shot(t, |sc| {
            as_it_is(sc);
            look(sc, (0.0, 90.0, 0.0));
            let ball = sc.add(Surface(start).resolution(64, 32).fill(chart(), 1.0));
            let map = Surface(end).resolution(64, 32).fill(chart(), 1.0);
            sc.play(Transform(ball, map).rate(linear));
        }) else {
            return;
        };
        // these are the nearest to the camera, which is at -Y
        for (u, v) in [(0.75, 0.5), (0.8, 0.25), (0.7, 0.75)] {
            let p = start(u, v).lerp(end(u, v), t);
            near(pixel(&img, &cam, p), charted(u, 1.0 - v), 8);
        }
    }
}

#[test]
fn it_turns_into_a_color_or_another_image() {
    let Some(gpu) = common::gpu() else { return };
    let colors = [RED, BLUE, GREEN];
    let half = |a: Color, b: Color| bytes(a.lerp(b, 0.5));
    let paints: [[Paint; 2]; 3] = [
        [plain(RED).into(), BLUE.into()],
        [RED.into(), plain(BLUE).into()],
        [plain(RED).into(), plain(BLUE).into()],
    ];
    for [from, to] in paints {
        let tl = scene(|sc| {
            as_it_is(sc);
            let item = sc.add(sheet().fill(from.clone(), 1.0));
            sc.play(item.anim().fill(to, 1.0).rate(linear));
        });
        let center = |t| at(&render(gpu, &tl, t), 160, 90);
        assert!(off(center(0.0), bytes(colors[0])) <= 1);
        assert!(off(center(0.5), half(RED, BLUE)) <= 1);
        assert!(off(center(1.0), bytes(colors[1])) <= 1);
    }
    // to a gradient, and to a color for each vertex
    let gradient = Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [BLACK, WHITE]);
    let each = Paint::per_point((0..17 * 9).map(|i| BLACK.lerp(WHITE, (i % 17) as f32 / 16.0)));
    for to in [gradient, each] {
        let tl = scene(|sc| {
            as_it_is(sc);
            let item = sc.add(sheet().fill(plain(BLACK), 1.0));
            sc.play(item.anim().fill(to.clone(), 1.0).rate(linear));
        });
        let img = render(gpu, &tl, 0.5);
        for x in [-1.5, 0.0, 1.0] {
            let gray = ((x + 2.0) / 4.0 * 0.5 * 255.0) as u8;
            let got = at(&img, (160.0 + x * 22.5) as usize, 90);
            assert!(off(got, [gray; 3]) <= 3, "{got:?} is not {gray}");
        }
    }
}

#[test]
fn what_is_transparent_in_it_is_a_hole() {
    // half of it is not there, and the rest is half there
    let holes = Pixels::from_rgba(2, 1, vec![255, 255, 255, 0, 255, 255, 255, 128]).unwrap();
    let holes = ImageItem::from_pixels(holes);
    let Some((img, cam)) = shot(0.0, |sc| {
        as_it_is(sc);
        sc.add(Square(6.0).fill(RED, 1.0).shift(IN));
        sc.add(sheet().fill(holes, 1.0));
    }) else {
        return;
    };
    near(pixel(&img, &cam, LEFT * 1.6), bytes(RED), 1);
    let half = |red: f32| {
        let v = srgb_to_linear(red) * (127.0 / 255.0) + 128.0 / 255.0;
        (fernim_render::linear_to_srgb(v) * 255.0).round() as u8
    };
    let want = [RED.0, RED.1, RED.2].map(half);
    near(pixel(&img, &cam, RIGHT * 1.6), want, 1);
}

#[test]
fn an_opaque_one_hides_what_it_should() {
    let Some((img, cam)) = shot(0.0, |sc| {
        as_it_is(sc);
        sc.add(Sphere(1.0).fill(plain(BLUE), 1.0));
        // it goes through the middle of the ball
        sc.add(Surface(|u, v| Vec3::new(u, v, 0.0) * 4.0 - UR * 2.0).fill(plain(RED), 1.0));
    }) else {
        return;
    };
    near(pixel(&img, &cam, OUT), bytes(BLUE), 1);
    near(pixel(&img, &cam, RIGHT * 1.5), bytes(RED), 1);
}

#[test]
fn solids_have_it_upright() {
    // the camera is on the side of -Y, and OUT is up
    let front = |solid: &dyn Fn() -> VItem| {
        shot(0.0, |sc| {
            as_it_is(sc);
            sc.add(solid());
            look(sc, (0.0, 90.0, 0.0));
        })
    };
    let Some((can, cam)) = front(&|| Cylinder(1.0, 2.0).fill(chart(), 1.0).build()) else {
        return;
    };
    let spot = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    for z in [-0.8, 0.0, 0.8] {
        // from its first row to the last one, without the caps
        near(
            pixel(&can, &cam, spot(0.02, z)),
            charted(0.753, 0.5 - z / 2.0),
            8,
        );
    }
    let (cube, cam) = front(&|| Cube(2.0).fill(chart(), 1.0).build()).unwrap();
    for (x, z) in [(-0.7, 0.5), (0.7, 0.5), (0.3, -0.8)] {
        let want = charted(0.5 + x / 2.0, 0.5 - z / 2.0);
        near(pixel(&cube, &cam, spot(x, z)), want, 6);
    }
    let (top, cam) = shot(0.0, |sc| {
        as_it_is(sc);
        sc.add(Cube(2.0).fill(chart(), 1.0));
    })
    .unwrap();
    for (x, y) in [(-0.7, 0.5), (0.3, -0.8)] {
        let want = charted(0.5 + x / 2.0, 0.5 - y / 2.0);
        near(pixel(&top, &cam, Vec3::new(x, y, 1.0)), want, 6);
    }
}

#[test]
fn the_light_is_on_it_as_on_a_color() {
    let of = |paint: Paint| {
        shot(0.0, |sc| {
            sc.add(PointLight(Vec3::new(1.0, -2.0, 3.0)));
            sc.add(Torus(1.5, 0.6).fill(paint, 1.0).shine(0.5));
            look(sc, (20.0, 50.0, 30.0));
        })
    };
    let Some((color, _)) = of(BLUE.into()) else {
        return;
    };
    let (image, _) = of(plain(BLUE).into()).unwrap();
    let pairs = color.rgba.iter().zip(&image.rgba);
    let off = |least: u8| {
        let pairs = pairs.clone();
        pairs.filter(|(a, b)| a.abs_diff(**b) >= least).count()
    };
    // A GPU may read a color from a texture with an error of half a step of a byte, and then
    // the light and the rounding of the frame come over it. One has 1602 of the 230400 bytes
    // off by 1 and a single one by 2. An error of a whole step gives hundreds of those.
    let is_near = off(2) <= color.rgba.len() / 10_000 && off(3) == 0;
    assert!(is_near, "{}", differences(&color, &image));
}

#[test]
fn light_goes_through_its_holes() {
    // the left half is a hole
    let holes = Pixels::from_rgba(2, 1, vec![0, 0, 0, 0, 0, 0, 0, 255]).unwrap();
    let holes = ImageItem::from_pixels(holes);
    let Some((img, cam)) = shot(0.0, |sc| {
        sc.add(AmbientLight(0.0));
        sc.add(DirectionalLight((OUT + UP * 2.0).normalize()).shadows());
        let floor = |u: f32, v: f32| Vec3::new(8.0 * u - 4.0, 6.0 * v - 3.0, 0.0);
        sc.add(Surface(floor).fill(WHITE, 1.0));
        // over the upper edge of the frame, so that only its shadow is seen
        let sheet = |u: f32, v: f32| Vec3::new(4.0 * u - 2.0, v + 3.5, 2.0);
        sc.add(Surface(sheet).fill(holes, 1.0).resolution(32, 8));
    }) else {
        return;
    };
    let shadow = Vec3::new(1.2, 0.0, 0.0);
    let lit = pixel(&img, &cam, shadow * -1.0).unwrap();
    assert!(lit[0] > 100, "{lit:?}");
    near(pixel(&img, &cam, shadow), [0; 3], 2);
}

#[test]
fn it_is_there_wherever_a_surface_is_drawn() {
    let same = Shader::new("fn effect(uv: vec2<f32>) -> vec4<f32> { return image(uv); }");
    let Some((img, cam)) = shot(0.0, |sc| {
        as_it_is(sc);
        let item = sc.add(sheet().fill(chart(), 1.0));
        sc.add(FrameEffect(item, same));
    }) else {
        return;
    };
    near(pixel(&img, &cam, LEFT), charted(0.25, 0.5), 6);
}

#[test]
fn without_places_it_is_its_mean_color() {
    let red_and_blue = Pixels::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    let image = ImageItem::from_pixels(red_and_blue);
    let triangle = MeshTopology::new(3, vec![[0, 1, 2]]).unwrap();
    let corners = vec![DL * 3.0, DR * 3.0, UP * 3.0];
    let with = |topology: MeshTopology| {
        let mut v = VItem::mesh(corners.clone(), topology);
        v.root_mut().fill(image.clone(), 1.0);
        shot(0.0, |sc| {
            as_it_is(sc);
            sc.add(v);
        })
    };
    let Some((img, cam)) = with(triangle.clone()) else {
        return;
    };
    near(pixel(&img, &cam, ORIGIN), [128, 0, 128], 1);
    let places = vec![(0.0, 1.0), (0.0, 1.0), (0.2, 0.0)];
    let (img, _) = with(triangle.with_image_places(places).unwrap()).unwrap();
    near(pixel(&img, &cam, ORIGIN), [255, 0, 0], 1);
    // a flat figure too
    let (img, _) = shot(0.0, |sc| {
        sc.add(Circle(1.0).fill(image, 1.0));
    })
    .unwrap();
    near(pixel(&img, &cam, ORIGIN), [128, 0, 128], 1);
}

#[test]
fn while_it_fades_only_its_near_side_is_seen() {
    // what is behind has another color, but the same in front
    let half = |far: [u8; 4]| {
        let bytes = [far, [0, 0, 255, 255], [0, 0, 255, 255], far].concat();
        let image = ImageItem::from_pixels(Pixels::from_rgba(4, 1, bytes).unwrap());
        shot(0.5, |sc| {
            as_it_is(sc);
            look(sc, (-90.0, 90.0, 0.0));
            let ball = sc.add_hidden(Sphere(2.0).fill(image, 1.0));
            sc.play(FadeIn(ball).rate(linear));
        })
    };
    let Some((red, cam)) = half([255, 0, 0, 255]) else {
        return;
    };
    let (green, _) = half([0, 255, 0, 255]).unwrap();
    let [red, green] = [red, green].map(|img| pixel(&img, &cam, ORIGIN).unwrap());
    assert_eq!(red, green);
    assert!(red[2] > 100, "{red:?}");
}
