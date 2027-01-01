//! Images, read from pixels.

mod common;

use common::{at, bytes, check_golden, large, look, off, pixel, place, render, scene};
use fernim_core::prelude::*;
use fernim_render::{Image, linear_to_srgb, srgb_to_linear};
use fernim_text::Text;
use glam::{EulerRot, Quat};

const PX: f32 = 8.0 / 1080.0;

fn image(width: u32, height: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> ImageItem {
    let all = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let bytes = all.flat_map(|(x, y)| f(x, y)).collect();
    ImageItem::from_pixels(Pixels::from_rgba(width, height, bytes).unwrap())
}

/// A color that looks like nothing around it.
fn noise(x: u32, y: u32) -> [u8; 4] {
    let n = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761);
    [(n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8, 255]
}

fn plain(width: u32, height: u32, color: [u8; 4]) -> ImageItem {
    image(width, height, |_, _| color)
}

const COLORS: [Color; 5] = [RED, GREEN, BLUE, YELLOW, WHITE];

/// The color of a cell of [`board`].
fn cell(i: usize, j: usize) -> Color {
    COLORS[(i + 2 * j) % 5]
}

const CELLS: usize = 8;

/// Cells of 40 pixels of five colors.
fn board() -> ImageItem {
    let side = CELLS as u32 * 40;
    image(side, side, |x, y| {
        let [r, g, b] = bytes(cell(x as usize / 40, y as usize / 40));
        [r, g, b, 255]
    })
}

/// The point at `u` and `v` of an image, from its upper left corner.
fn inside(v: &VItem, x: f32, y: f32) -> Vec3 {
    let [a, b, c, d] = [0, 1, 2, 3].map(|i| v.points[i]);
    a.lerp(b, x).lerp(d.lerp(c, x), y)
}

/// Checks the middle of each cell of a board, and returns how many are seen.
#[track_caller]
fn check_board(img: &Image, cam: &Camera, v: &VItem, what: &str) -> usize {
    let mut seen = 0;
    for i in 0..CELLS {
        for j in 0..CELLS {
            for (dx, dy) in [(0.5, 0.5), (0.2, 0.2), (0.8, 0.2), (0.2, 0.8), (0.8, 0.8)] {
                let place = |i: usize, d: f32| (i as f32 + d) / CELLS as f32;
                let p = inside(v, place(i, dx), place(j, dy));
                // where a cell is some pixels wide
                let across = |p| cam.project(p).map(|p| p.truncate());
                let beside = [(0.1, 0.0), (0.0, 0.1)].map(|(x, y)| {
                    across(inside(v, place(i, dx + x), place(j, dy + y)))
                        .zip(across(p))
                        .map_or(0.0, |(a, b)| (a - b).length())
                });
                if beside[0].min(beside[1]) < 2.0 * PX {
                    continue;
                }
                let Some(color) = pixel(img, cam, p) else {
                    continue;
                };
                let want = bytes(cell(i, j));
                assert!(off(color, want) < 12, "{color:?} at {i}, {j}: {what}");
                seen += 1;
            }
        }
    }
    seen
}

const VIEWS: [(f32, f32, f32); 6] = [
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 50.0),
    (30.0, 60.0, 0.0),
    (-20.0, 65.0, 40.0),
    (200.0, 40.0, 60.0),
    (75.0, 130.0, 60.0),
];

#[test]
fn image_pixels_match_at_1080p() {
    let Some(gpu) = common::gpu() else { return };
    // it draws on the processor, and mixes some of the next smaller copy of the image
    if gpu.adapter_name().starts_with("llvmpipe") {
        println!("skipping: llvmpipe is not exact");
        return;
    }
    for (w, h, column, row) in [(200, 120, 0, 0), (201, 63, -700, 300), (1920, 1080, 0, 0)] {
        let tl = large(|sc| {
            let v = image(w, h, noise).build();
            // on whole pixels
            let middle = |side: u32| (side % 2) as f32 / 2.0;
            let at = Vec3::new(column as f32 + middle(w), -(row as f32) - middle(h), 0.0);
            sc.add(v.shift(at * PX));
        });
        let img = render(gpu, &tl, 0.0);
        let (left, top) = (
            (960 + column - w as i32 / 2) as usize,
            (540 + row - h as i32 / 2) as usize,
        );
        for y in 0..h {
            for x in 0..w {
                let got = at(&img, left + x as usize, top + y as usize);
                let [r, g, b, _] = noise(x, y);
                assert!(off(got, [r, g, b]) < 2, "{got:?} at {x}, {y} of {w}x{h}");
            }
        }
        if w < 1920 {
            // and nothing around it
            for x in 0..w as usize {
                for y in [top - 1, top + h as usize] {
                    assert_eq!(at(&img, left + x, y), bytes(BACKGROUND));
                }
            }
            for y in 0..h as usize {
                for x in [left - 1, left + w as usize] {
                    assert_eq!(at(&img, x, top + y), bytes(BACKGROUND));
                }
            }
        }
    }
}

#[test]
fn alpha_and_opacity_let_see_through() {
    let Some(gpu) = common::gpu() else { return };
    for (alpha, opacity) in [(255, 1.0), (100, 1.0), (255, 0.3), (180, 0.5), (0, 1.0)] {
        let tl = scene(|sc| {
            sc.add(Square::new(9.0).fill(BLUE, 1.0));
            sc.add(
                plain(40, 40, [250, 120, 10, alpha])
                    .width(3.0)
                    .opacity(opacity),
            );
        });
        let img = render(gpu, &tl, 0.0);
        let k = f32::from(alpha) / 255.0 * opacity;
        let decoded = |c: u8| srgb_to_linear(f32::from(c) / 255.0);
        let back = bytes(BLUE);
        let mix = [250, 120, 10].map(decoded);
        let want = [0, 1, 2].map(|c| {
            let light = mix[c] * k + decoded(back[c]) * (1.0 - k);
            (linear_to_srgb(light) * 255.0).round() as u8
        });
        let got = at(&img, 160, 90);
        assert!(
            off(got, want) <= 2,
            "{got:?} is not {want:?}: {alpha}, {opacity}"
        );
    }
}

#[test]
fn transparent_edges_have_no_dark_halo() {
    let Some(gpu) = common::gpu() else { return };
    // the color of what is transparent is that of the worst files
    for around in [[0, 0, 0, 0], [255, 0, 0, 0]] {
        for width in [0.6, 7.0] {
            let mut sc = Scene::new(SceneConfig {
                width: 960,
                height: 540,
                background: WHITE,
                ..SceneConfig::default()
            });
            let disc = image(101, 101, |x, y| {
                let away = (x as f32 - 50.0).hypot(y as f32 - 50.0);
                if away < 35.0 { [255; 4] } else { around }
            });
            let mut disc = disc.width(width).build();
            sc.add(disc.root_mut().rotate_about(0.3, ORIGIN).clone());
            let img = render(gpu, &sc.finish(), 0.0);
            let least = img.rgba.iter().min();
            assert!(least >= Some(&253), "{least:?} with {around:?}, {width}");
        }
    }
}

/// The smaller levels have the light of the image, and not that of some of its pixels.
#[test]
fn a_shrunk_image_does_not_shimmer() {
    let Some(gpu) = common::gpu() else { return };
    let checks = image(1000, 1000, |x, y| {
        let c = if (x + y) % 2 == 0 { 255 } else { 0 };
        [c, c, c, 255]
    });
    let want = (linear_to_srgb(0.5) * 255.0).round() as u8;
    for side in [500.0, 270.0, 101.0, 33.0] {
        let tl = large(|sc| {
            let h = sc.add(checks.clone().width(side * PX));
            sc.play(h.anim().shift(Vec3::new(1.0, 0.7, 0.0) * PX).rate(linear));
        });
        for step in 0..5 {
            let img = render(gpu, &tl, step as f32 / 4.0);
            let reach = (side / 2.0) as usize - 3;
            for y in (540 - reach..540 + reach).step_by(5) {
                for x in (960 - reach..960 + reach).step_by(5) {
                    let got = at(&img, x, y);
                    assert!(off(got, [want; 3]) <= 3, "{got:?} at {side}, {step}");
                }
            }
        }
    }
}

#[test]
fn an_image_tilts_with_perspective() {
    let Some(gpu) = common::gpu() else { return };
    for view in VIEWS {
        // the last one goes by the side of the camera
        for (side, at) in [
            (5.0, ORIGIN),
            (4.0, Vec3::new(1.0, 1.0, 1.0)),
            (40.0, IN * 2.0),
        ] {
            let mut v = board().width(side).build();
            v.root_mut().shift(at);
            let tl = large(|sc| {
                sc.add(v.clone());
                look(sc, view);
            });
            let cam = tl.frame_at(0.0).unwrap().camera;
            let img = render(gpu, &tl, 0.0);
            let seen = check_board(&img, &cam, &v, &format!("{view:?}, {side}"));
            assert!(
                seen > if side > 9.0 { 4 } else { 150 },
                "{seen}: {view:?}, {side}"
            );
        }
    }
}

/// Going to the screen, or to face the camera, starts with the same picture.
#[test]
fn an_image_changes_place_without_a_jump() {
    let Some(gpu) = common::gpu() else { return };
    let mut v = board().width(5.0).build();
    v.root_mut().rotate_axis(0.9, UP, ORIGIN);
    let flat = board().width(3.0);
    for to in [flat.clone().fixed(), flat.facing()] {
        // the pixels are others, so they go one over the other
        let tl = large(|sc| {
            let h = sc.add(v.clone());
            let mut to = to.clone();
            to.kind = v.kind.clone();
            let to = sc.add_hidden(to);
            look(sc, (-20.0, 40.0, 45.0));
            sc.wait(1.0);
            sc.play(Transform::new(h, to));
        });
        let cam = tl.frame_at(0.0).unwrap().camera;
        let (before, after) = (render(gpu, &tl, 0.5), render(gpu, &tl, 1.0));
        assert!(check_board(&before, &cam, &v, "before") > 200);
        assert!(check_board(&after, &cam, &v, "after") > 200);
    }
}

/// An image and some dots that have the depth of a surface are in front of it, from both
/// sides of it.
#[test]
fn what_lies_on_a_flat_surface_is_seen() {
    let Some(gpu) = common::gpu() else { return };
    let turns = [
        Quat::IDENTITY,
        Quat::from_euler(EulerRot::XYZ, 0.5, 0.4, 0.3),
    ];
    for turn in turns {
        for view in VIEWS {
            let put = |mut v: VItem, by: Vec3| {
                v.apply_fn(&|p| turn * (p + by));
                v
            };
            let image = put(board().width(3.0).build(), LEFT);
            let spots =
                (0..20).map(|i| Vec3::new(1.2 + (i % 4) as f32 * 0.3, i as f32 * 0.15 - 1.5, 0.0));
            let dots = put(
                Dots::new(spots).radius(9.0).fill(YELLOW, 1.0).build(),
                ORIGIN,
            );
            let tl = large(|sc| {
                let sheet = Surface::new(|u, v| Vec3::new(u, v, 0.0));
                let sheet = sheet
                    .u_range(-3.0..=3.0)
                    .v_range(-2.0..=2.0)
                    .resolution(17, 13);
                sc.add(put(sheet.fill(BLUE_E, 1.0).build(), ORIGIN));
                sc.add(image.clone());
                sc.add(dots.clone());
                look(sc, view);
            });
            let img = render(gpu, &tl, 0.0);
            let cam = tl.frame_at(0.0).unwrap().camera;
            let what = format!("{view:?}, {turn}");
            let seen = check_board(&img, &cam, &image, &what);
            assert!(seen > 60, "{seen}: {what}");
            let fov = view.2 * DEGREES;
            let far = if fov > 0.0 {
                4.0 / (fov / 2.0).tan()
            } else {
                1e4
            };
            let eye = cam.rotation() * OUT * far;
            for p in &dots.points {
                let here = cam.project(*p).unwrap().truncate();
                // they are two radii in front, so they are whole up to a slope of 2
                let facing = (eye - *p).normalize().dot(turn * OUT).abs();
                let slope = facing.acos().tan();
                let reach = (9.0 * (2.0 / slope).min(1.0) - 1.5).max(0.0);
                for step in 0..16 {
                    let along = Vec2::from_angle(step as f32 * PI / 8.0) * reach * PX;
                    let [column, row] = place(&img, here + along).unwrap();
                    let color = at(&img, column, row);
                    assert!(off(color, bytes(YELLOW)) < 3, "{color:?} at {p}: {what}");
                }
            }
        }
    }
}

#[test]
fn a_turned_image_has_the_edges_of_a_square() {
    let Some(gpu) = common::gpu() else { return };
    let show = |mut v: VItem| {
        v.root_mut().rotate_about(0.35, ORIGIN);
        let tl = scene(|sc| {
            sc.add(v);
        });
        render(gpu, &tl, 0.0)
    };
    let square = Square::new(4.0).fill(WHITE, 1.0).stroke(WHITE, 0.0).build();
    let (square, image) = (
        show(square),
        show(plain(30, 30, [255; 4]).width(4.0).build()),
    );
    let pairs = square.rgba.iter().zip(&image.rgba);
    let differ = pairs.filter(|(a, b)| a.abs_diff(**b) > 1).count();
    assert_eq!(differ, 0);
    let between = image
        .rgba
        .chunks_exact(4)
        .filter(|p| (60..240).contains(&p[0]));
    assert!(between.count() > 100);
}

#[test]
fn image_to_square_crossfades() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let image = sc.add(plain(20, 20, [255, 0, 0, 255]).width(2.0));
        let square = Square::new(6.0).fill(Color::rgb(0.0, 0.0, 1.0), 1.0);
        let square = sc.add_hidden(square.stroke(BLUE, 0.0));
        sc.play(Transform::new(image, square).rate(linear));
    });
    let colors = [0.0, 0.5, 1.0].map(|t| {
        let img = render(gpu, &tl, t);
        [at(&img, 160, 90), at(&img, 160, 90 + 45)]
    });
    assert_eq!(colors[0], [[255, 0, 0], bytes(BACKGROUND)]);
    assert_eq!(colors[2], [[0, 0, 255]; 2]);
    // both are there
    let [[r, _, b], [_, _, around]] = colors[1];
    assert!(r > 100 && b > 100, "{r}, {b}");
    assert!(around > bytes(BACKGROUND)[2] + 50);
}

#[test]
fn an_image_is_hidden_by_what_is_in_front() {
    let Some(gpu) = common::gpu() else { return };
    let red = [255, 0, 0, 255];
    let is_red = |c: [u8; 3]| c[0] > 200 && c[1] < 80;
    for (z, over) in [(-2.0, false), (0.0, false), (2.0, true)] {
        for opaque in [true, false] {
            let tl = scene(|sc| {
                let v = plain(4, 4, red).width(6.0).build();
                sc.add(v.shift(OUT * z));
                let ball = Sphere::new(1.0).fill(GREEN, if opaque { 1.0 } else { 0.99 });
                sc.add(ball);
            });
            let img = render(gpu, &tl, 0.0);
            assert_eq!(is_red(at(&img, 160, 90)), over, "{z}, {opaque}");
            assert!(is_red(at(&img, 160 + 45, 90)));
        }
    }
    // it does not hide by its depth: what is on it is seen, in order
    let tl = scene(|sc| {
        sc.add(plain(4, 4, red).width(6.0));
        sc.add(Square::new(2.0).fill(GREEN, 1.0));
        sc.add(plain(4, 4, red).width(1.0));
        sc.add(Sphere::new(0.1).build().shift(LEFT * 5.0).clone());
        look(sc, (20.0, 50.0, 30.0));
    });
    let (img, cam) = (render(gpu, &tl, 0.0), tl.frame_at(0.0).unwrap().camera);
    for (x, seen) in [(0.0, true), (0.8, false), (1.5, true)] {
        let color = pixel(&img, &cam, RIGHT * x).unwrap();
        assert_eq!(is_red(color), seen, "{x}");
    }
}

#[test]
fn an_image_that_makes_no_sense_draws_nothing() {
    let Some(gpu) = common::gpu() else { return };
    let good = || plain(4, 4, [255; 4]).width(2.0).build();
    let mut bad: Vec<VItem> = (0..6).map(|_| good()).collect();
    bad[0].points[2].x = f32::NAN;
    bad[1].points.pop();
    bad[2].points.push(ORIGIN);
    bad[3].fill.opacity = f32::NAN;
    bad[4].apply_fn(&|p| p * f32::INFINITY);
    bad[5].apply_fn(&|_| ORIGIN);
    let tl = scene(|sc| {
        for v in &bad {
            sc.add(v.clone());
        }
        let v = good();
        sc.add(v.shift(RIGHT * 4.0));
        look(sc, (0.0, 0.0, 40.0));
    });
    let img = render(gpu, &tl, 0.0);
    assert_eq!(at(&img, 160, 90), bytes(BACKGROUND));
    assert_eq!(at(&img, 160 + 90, 90), [255; 3]);
}

/// Some hills under a sun, with their light and a transparent corner.
fn picture() -> ImageItem {
    image(240, 160, |x, y| {
        let (x, y) = (x as f32 / 240.0, y as f32 / 160.0);
        let hill = |from: f32, wave: f32| y > from + 0.1 * (x * wave).sin();
        let color = if hill(0.75, 9.0) {
            GREEN_D
        } else if hill(0.55, 6.0) {
            GREEN
        } else if (1.5 * (x - 0.7)).hypot(y - 0.25) < 0.15 {
            YELLOW
        } else {
            BLUE_E.lerp(BLUE_A, y * 1.6)
        };
        let [r, g, b] = bytes(color);
        // rounded at one corner
        let alpha = if x < 0.2 && y < 0.3 && (1.5 * (x - 0.2)).hypot(y - 0.3) > 0.3 {
            0
        } else {
            255
        };
        [r, g, b, alpha]
    })
}

#[test]
fn golden_image() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let axes = Axes::new()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(-3.0..=3.0, 1.0);
        sc.add(axes.grid());
        // on the floor, with a curve on it
        let floor = picture().width(6.0);
        sc.add(floor.clone());
        sc.add(Circle::new(1.2).stroke(WHITE, 5.0));
        // standing, half inside a ball
        let mut wall = floor.width(4.5).opacity(0.85).build();
        wall.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
        sc.add(wall.root_mut().shift(Vec3::new(0.0, 2.2, 1.6)).clone());
        let ball = Sphere::new(0.8).fill(RED, 1.0).build();
        sc.add(ball.shift(Vec3::new(1.6, 2.2, 0.8)));
        let mut small = picture().width(2.6).build();
        small.root_mut().rotate_about(0.2, ORIGIN);
        small.root_mut().shift(Vec3::new(4.9, 2.6, 0.0));
        sc.add(small.fixed());
        let mut title = Text::new("on the screen").font_size(40.0).into_item();
        title.root_mut().shift(Vec3::new(-4.6, 3.3, 0.0));
        sc.add(title.fixed());
        look(sc, (25.0, 62.0, 45.0));
    });
    check_golden("image", &render(gpu, &tl, 0.0));
}
