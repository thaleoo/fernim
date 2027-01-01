//! Lights of the scene and their shadows, read from pixels.

mod common;

use common::{at, bytes, look, off, render, scene};
use fernim_core::prelude::*;
use fernim_render::Image;

/// The pixel where the point `p` of the scene is seen.
fn pixel(img: &Image, cam: &Camera, p: Vec3) -> [u8; 3] {
    let p = cam.project(p).expect("it is seen");
    let px = 8.0 / img.height as f32;
    let column = (img.width as f32 / 2.0 + p.x / px).floor();
    let row = (img.height as f32 / 2.0 - p.y / px).floor();
    at(img, column as usize, row as usize)
}

/// `c` with this much light of each color.
fn lit(c: Color, light: [f32; 3]) -> [u8; 3] {
    let mut out = bytes(c);
    for (c, light) in out.iter_mut().zip(light) {
        let v = fernim_render::srgb_to_linear(f32::from(*c) / 255.0) * light;
        *c = (fernim_render::linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0).round() as u8;
    }
    out
}

fn gray(c: Color, light: f32) -> [u8; 3] {
    lit(c, [light; 3])
}

#[track_caller]
fn near(a: [u8; 3], b: [u8; 3], most: u8) {
    assert!(off(a, b) <= most, "{a:?} is not {b:?}");
}

/// A mesh on the XY plane.
fn sheet(side: f32) -> VItem {
    let at = move |u: f32, v: f32| Vec3::new(u - 0.5, v - 0.5, 0.0) * side;
    Surface(at).resolution(8, 8).fill(WHITE, 1.0).build()
}

/// The first frame, and its camera.
fn shot(f: impl FnOnce(&mut Scene)) -> Option<(Image, Camera)> {
    let gpu = common::gpu()?;
    let tl = scene(f);
    Some((render(gpu, &tl, 0.0), tl.frame_at(0.0).unwrap().camera))
}

const VIEWS: [(f32, f32, f32); 4] = [
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 50.0),
    (30.0, 50.0, 0.0),
    (-110.0, 40.0, 40.0),
];

/// Nothing comes from everywhere, so that only the light that is added counts.
fn dark(sc: &mut Scene) {
    sc.add(AmbientLight(0.0));
}

#[test]
fn a_lamp_lights_by_the_angle() {
    for view in VIEWS {
        let lamp = Vec3::new(1.0, 0.0, 2.0);
        let Some((img, cam)) = shot(|sc| {
            dark(sc);
            sc.add(sheet(6.0).fill(BLUE, 1.0).clone());
            sc.add(PointLight(lamp));
            look(sc, view);
        }) else {
            return;
        };
        for p in [ORIGIN, RIGHT, LEFT, UP * 1.5] {
            let cos = (lamp - p).normalize().z;
            near(pixel(&img, &cam, p), gray(BLUE, cos), 2);
        }
    }
}

#[test]
fn it_gets_up_to_its_reach() {
    let Some((img, cam)) = shot(|sc| {
        dark(sc);
        sc.add(sheet(7.0));
        sc.add(PointLight(OUT).reach(2.0));
        // on a camera twice as near, all is the same
        let cam = sc.camera();
        sc.set(cam, |c| c.height = 4.0);
    }) else {
        return;
    };
    for x in [0.0, 0.5, 1.0, 1.7, 2.5] {
        let far = 1.0 + x * x;
        let left = (1.0 - far / 4.0_f32).max(0.0).powi(2);
        let want = gray(WHITE, left / far.sqrt());
        near(pixel(&img, &cam, RIGHT * x), want, 2);
    }
}

#[test]
fn colors_multiply_and_lights_add_up() {
    let red = Color(1.0, 0.0, 0.0, 1.0);
    let shown = |color: Color, lights: &[(Color, f32)]| {
        let (img, cam) = shot(|sc| {
            dark(sc);
            sc.add(sheet(2.0).fill(color, 1.0).clone());
            for (color, intensity) in lights {
                sc.add(DirectionalLight(OUT).color(*color).intensity(*intensity));
            }
        })?;
        Some(pixel(&img, &cam, ORIGIN))
    };
    let blue = Color(0.0, 0.0, 1.0, 1.0);
    let Some(both) = shown(WHITE, &[(red, 0.5), (blue, 0.25)]) else {
        return;
    };
    near(both, lit(WHITE, [0.5, 0.0, 0.25]), 1);
    assert_eq!(shown(blue, &[(red, 1.0)]), Some([0; 3]));
    assert_eq!(shown(WHITE, &[(WHITE, 3.0)]), Some([255; 3]));
    // what makes no sense gives no light
    let bad = [
        (WHITE, f32::NAN),
        (WHITE, -2.0),
        (Color(f32::NAN, 0.0, 0.0, 1.0), 1.0),
    ];
    assert_eq!(shown(WHITE, &bad), Some([0; 3]));
    assert_eq!(shown(WHITE, &[(WHITE, f32::INFINITY)]), Some([255; 3]));
}

#[test]
fn a_spot_lights_its_cone() {
    let Some((img, cam)) = shot(|sc| {
        dark(sc);
        sc.add(sheet(7.0));
        let spot = SpotLight((-1.0, 0.0, 3.0), LEFT);
        sc.add(spot.angle(0.3).edge(0.1));
        // it has no direction
        sc.add(SpotLight(OUT, OUT));
    }) else {
        return;
    };
    let radius = 3.0 * 0.3_f32.tan();
    for way in [LEFT, UP, RIGHT, DOWN] {
        near(pixel(&img, &cam, LEFT + way * radius * 1.1), [0; 3], 0);
        let cos = 3.0 / (9.0 + (radius * 0.8).powi(2)).sqrt();
        let inside = pixel(&img, &cam, LEFT + way * radius * 0.8);
        near(inside, gray(WHITE, cos), 1);
    }
}

#[test]
fn a_direction_does_not_depend_on_the_camera() {
    let from = Vec3::new(1.0, -1.0, 1.0);
    for view in VIEWS {
        let Some((img, cam)) = shot(|sc| {
            dark(sc);
            sc.add(sheet(3.0));
            // where it is does not matter
            sc.add(DirectionalLight(from).shift(RIGHT * 100.0));
            look(sc, view);
        }) else {
            return;
        };
        near(
            pixel(&img, &cam, ORIGIN),
            gray(WHITE, from.normalize().z),
            1,
        );
    }
}

/// The light that there was goes away as much as another one comes.
#[test]
fn a_light_takes_the_place_of_that_of_the_camera() {
    let shown = |opacity: f32, ambient: Option<f32>| {
        let (img, cam) = shot(|sc| {
            sc.add(sheet(2.0).fill(BLUE, 1.0).clone());
            // nothing comes to this side
            let mut sun = DirectionalLight(IN).build();
            sun.fill.opacity = opacity;
            sc.add(sun);
            if let Some(ambient) = ambient {
                sc.add(AmbientLight(ambient));
            }
        })?;
        Some(pixel(&img, &cam, ORIGIN))
    };
    let Some(before) = shown(0.0, None) else {
        return;
    };
    let camera = 0.65 * Vec3::new(-0.3, 0.4, 1.0).normalize().z;
    near(before, gray(BLUE, 0.35 + camera), 1);
    near(
        shown(0.5, None).unwrap(),
        gray(BLUE, 0.35 + camera / 2.0),
        1,
    );
    near(shown(1.0, None).unwrap(), gray(BLUE, 0.35), 1);
    near(shown(1.0, Some(0.1)).unwrap(), gray(BLUE, 0.1), 1);
    near(shown(0.0, Some(0.1)).unwrap(), gray(BLUE, 0.1 + camera), 1);
}

/// A square of side 1 at `UP`, between a floor and each light, which is where it says.
fn under(light: VItem, view: (f32, f32, f32), opacity: f32) -> Option<(Image, Camera)> {
    shot(|sc| {
        dark(sc);
        sc.add(sheet(7.0));
        let mut lid = sheet(1.0);
        lid.fill.opacity = opacity;
        sc.add(lid.shift(OUT + LEFT * 2.0));
        sc.add(light);
        look(sc, view);
    })
}

#[test]
fn there_is_a_shadow_behind_what_is_lit() {
    // from there, the middle of the shadow is at the origin
    let from = Vec3::new(-4.0, 0.0, 2.0);
    let lights = [
        PointLight(from).shadows().build(),
        SpotLight(from, ORIGIN).angle(0.7).shadows().build(),
        DirectionalLight(from).shadows().build(),
    ];
    for light in lights {
        for view in VIEWS {
            let Some((img, cam)) = under(light.clone(), view, 1.0) else {
                return;
            };
            near(pixel(&img, &cam, ORIGIN), [0; 3], 0);
            // twice as large from a point, and as large from the sun
            for out in [Vec3::new(1.4, 0.0, 0.0), Vec3::new(0.0, 1.4, 0.0)] {
                let is_lit = pixel(&img, &cam, out)[0] > 90;
                assert!(is_lit, "{:?} from {view:?}", light.kind);
            }
        }
    }
}

/// Around a lamp there is a shadow in every direction, and no line between the sides of the cube
/// where they are kept.
#[test]
fn a_lamp_has_shadows_all_around() {
    for turn in 0..8 {
        let angle = turn as f32 * PI / 4.0;
        for tilt in [0.0, 0.6, -0.6] {
            let way = Vec3::new(angle.cos(), angle.sin(), tilt).normalize();
            let wall = |far: f32, side: f32| {
                let mut wall = sheet(side);
                let turn = glam::Quat::from_rotation_arc(OUT, way);
                wall.apply_fn(&|p| turn * p + way * far);
                wall
            };
            let shown = |has_lid: bool| {
                shot(|sc| {
                    dark(sc);
                    sc.add(wall(3.0, 1.6));
                    if has_lid {
                        sc.add(wall(1.0, 0.5));
                    }
                    sc.add(PointLight(ORIGIN).shadows());
                    // from beside the lamp, towards the wall
                    let cam = sc.camera();
                    sc.set(cam, |c| c.focus = way * 3.0);
                    let phi = (-way.z).acos();
                    let theta = (-way.x).atan2(way.y);
                    look(sc, (theta.to_degrees(), phi.to_degrees(), 0.0));
                })
            };
            let Some((bare, cam)) = shown(false) else {
                return;
            };
            let light = pixel(&bare, &cam, way * 3.0);
            assert!(light[0] > 250, "{way}: {light:?}");
            let (img, cam) = shown(true).unwrap();
            // the lid hides the middle from here too, so what is seen is what it covers
            let beside = glam::Quat::from_rotation_arc(OUT, way) * (RIGHT * 0.45);
            let dark = pixel(&img, &cam, way * 3.0 + beside);
            assert!(dark[0] < 10, "{way}: {dark:?}");
        }
    }
}

/// A surface has no shadow on itself where the light gets to it, however it comes, and no pixel at
/// its edge is of the side behind it.
#[test]
fn nothing_shades_itself() {
    let Some(gpu) = common::gpu() else { return };
    let bend = |x: f32, y: f32| Vec3::new(x, y, 0.05 * (x * x - y * y));
    let figures: [VItem; 3] = [
        sheet(6.0),
        Sphere(2.0).fill(WHITE, 1.0).build(),
        Surface(bend)
            .u_range(-3.0..=3.0)
            .v_range(-3.0..=3.0)
            .fill(WHITE, 1.0)
            .build(),
    ];
    for (n, figure) in figures.iter().enumerate() {
        for (m, from) in [(0.0, 0.5, 4.0), (3.0, 1.0, 3.0), (5.0, 0.0, 2.0)]
            .map(Vec3::from)
            .into_iter()
            .enumerate()
        {
            let lights = [
                [PointLight(from), PointLight(from).shadows()].map(VItem::from),
                [DirectionalLight(from), DirectionalLight(from).shadows()].map(VItem::from),
            ];
            for pair in lights {
                let [bare, shaded] = pair.map(|light| {
                    let tl = scene(|sc| {
                        dark(sc);
                        sc.add(figure.clone());
                        sc.add(light);
                        look(sc, (20.0, 30.0, 30.0));
                    });
                    render(gpu, &tl, 0.0)
                });
                let differ = |(a, b): (&[u8], &[u8])| i32::from(a[0]) - i32::from(b[0]);
                let pairs = bare.rgba.chunks(4).zip(shaded.rgba.chunks(4));
                // next to where the light ends, a triangle may hide a bit of another
                let worst = pairs.filter(|(a, _)| a[0] > 90).map(differ).max();
                assert!(worst.unwrap() <= 6, "{n} from {m}: {worst:?}");
            }
        }
    }
}

#[test]
fn what_is_seen_through_has_a_lighter_shadow() {
    let sun = || DirectionalLight((-2.0, 0.0, 1.0)).soft_shadows(0.1).build();
    let shown = |opacity| {
        let (img, cam) = under(sun(), VIEWS[0], opacity)?;
        Some(f32::from(pixel(&img, &cam, ORIGIN)[0]) / 255.0)
    };
    let Some(all) = shown(0.0) else { return };
    let light = |v: f32| fernim_render::srgb_to_linear(v) / fernim_render::srgb_to_linear(all);
    let mut last = 1.0;
    for opacity in [0.25, 0.5, 0.75] {
        let now = light(shown(opacity).unwrap());
        assert!((now - (1.0 - opacity)).abs() < 0.12, "{opacity}: {now}");
        assert!(now < last);
        last = now;
    }
    assert_eq!(shown(1.0), Some(0.0));
}

/// A camera in a corner and an effect see the same lights and the same shadows.
#[test]
fn they_are_the_same_wherever_the_scene_is_drawn() {
    let build = |sc: &mut Scene| {
        dark(sc);
        let floor = sc.add(sheet(7.0));
        let lid = sc.add(sheet(1.0).shift(OUT));
        sc.add(PointLight(OUT * 2.0).shadows());
        look(sc, (0.0, 20.0, 0.0));
        (floor, lid)
    };
    let Some((img, cam)) = shot(|sc| {
        build(sc);
    }) else {
        return;
    };
    let places = [RIGHT * 0.8, LEFT * 0.8, RIGHT * 2.0];
    let want = places.map(|p| pixel(&img, &cam, p));
    assert_eq!((want[0], want[1]), ([0; 3], [0; 3]));
    assert!(want[2][0] > 100);

    // the floor alone in an effect that does nothing, and the lid out of it
    let (img, cam) = shot(|sc| {
        let (floor, _) = build(sc);
        let same = Shader::new("fn effect(uv: vec2<f32>) -> vec4<f32> { return image(uv); }");
        sc.add(FrameEffect(floor, same));
    })
    .unwrap();
    for (p, want) in places.into_iter().zip(want).skip(2) {
        near(pixel(&img, &cam, p), want, 1);
    }

    // twice as small, in the middle
    let (img, cam) = shot(|sc| {
        build(sc);
        let cam = *sc.get(sc.camera());
        let mut view = VItem::view(cam, 7.0, 4.0);
        view.root_mut().fill(BLACK, 1.0);
        sc.add(view);
    })
    .unwrap();
    for (p, want) in places.into_iter().zip(want) {
        let seen = cam.project(p).unwrap().truncate() / 2.0;
        near(pixel(&img, &Camera::default(), seen.extend(0.0)), want, 3);
    }
}

#[test]
fn what_is_fixed_goes_with_the_camera() {
    for view in VIEWS {
        // the light of the scene is not on the screen, nor that of the camera away from it
        let Some((img, _)) = shot(|sc| {
            sc.add(sheet(2.0).fixed());
            sc.add(DirectionalLight(OUT).color(RED));
            look(sc, view);
        }) else {
            return;
        };
        let camera = 0.65 * Vec3::new(-0.3, 0.4, 1.0).normalize().z;
        let middle = at(&img, 160, 90);
        near(middle, gray(WHITE, 0.35 + camera), 1);

        let (img, _) = shot(|sc| {
            dark(sc);
            sc.add(sheet(2.0).facing());
            sc.add(DirectionalLight(Vec3::new(1.0, 0.0, 1.0)).fixed());
            look(sc, view);
        })
        .unwrap();
        near(at(&img, 160, 90), gray(WHITE, 0.5_f32.sqrt()), 1);
    }
}

#[test]
fn what_is_flat_keeps_its_color() {
    let Some((img, cam)) = shot(|sc| {
        dark(sc);
        sc.add(Square(2.0).fill(BLUE, 1.0));
        sc.add(PointLight(OUT).color(RED).shadows());
    }) else {
        return;
    };
    assert_eq!(pixel(&img, &cam, ORIGIN), bytes(BLUE));
}

#[test]
fn it_shines_towards_the_light() {
    let shown = |shine: f32| {
        shot(|sc| {
            dark(sc);
            sc.add(Sphere(2.0).fill(BLUE, 1.0).shine(shine));
            sc.add(DirectionalLight(Vec3::new(1.0, 0.0, 1.0)).intensity(0.6));
        })
    };
    let Some((dull, cam)) = shown(0.0) else {
        return;
    };
    let (shiny, _) = shown(1.0).unwrap();
    // half way between the camera and the light
    let half = Vec3::new((PI / 8.0).sin(), 0.0, (PI / 8.0).cos()) * 2.0;
    let [a, b] = [&dull, &shiny].map(|img| pixel(img, &cam, half));
    assert!(a[0] < 100 && b[0] > 190, "{a:?} {b:?}");
    let far = Vec3::new(-0.6, 0.0, 0.8) * 2.0;
    near(pixel(&dull, &cam, far), pixel(&shiny, &cam, far), 1);
    // a number that makes no sense
    let (odd, _) = shown(f32::NAN).unwrap();
    assert!(odd.rgba == dull.rgba);
}
