//! Images on surfaces: a sheet that closes into a ring, and some solids of wood, tin and paper.
//!
//! cargo run --release -p fernim --example textures -- ring -q preview
//! cargo run --release -p fernim --example textures -- table -q preview
//!
//! The map of the globe was drawn for this example from the coasts, lakes and ice of Natural
//! Earth (naturalearthdata.com), which is in the public domain.

use fernim::prelude::*;

/// An image in which the color of each place is `color(x, y)`, from its upper left corner.
fn painted(width: u32, height: u32, color: impl Fn(f32, f32) -> Color) -> ImageItem {
    let side = |i: u32, size: u32| (i as f32 + 0.5) / size as f32;
    let all = (0..height).flat_map(|j| (0..width).map(move |i| (i, j)));
    let bytes = all.flat_map(|(i, j)| {
        let color = color(side(i, width), side(j, height)).to_array();
        color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    });
    let pixels = Pixels::from_rgba(width, height, bytes.collect());
    ImageItem::from_pixels(pixels.expect("it has all its pixels"))
}

/// A sheet of 4 PI by 1.4 PI that is bent along its width and along its length: with `0` it is
/// flat, and with `1` both edges meet.
fn cloth(width: f32, length: f32) -> Surface {
    let (a, b) = (width.max(1e-3), length.max(1e-3));
    let (radius, tube) = (2.0, 0.7);
    Surface(move |u, v| {
        let (across, along) = (TAU * a * (v - 0.5), TAU * b * (u - 0.5));
        let far = radius / b + tube * across.sin() / a;
        let y = far * along.cos() - radius / b + radius * b;
        Vec3::new(far * along.sin(), y, tube * (1.0 - across.cos()) / a)
    })
    .resolution(144, 48)
}

/// A sheet closes into a tube, and the tube into a ring: the image says which edges meet.
#[scene]
fn ring(sc: &mut Scene) {
    sc.set(sc.camera(), |cam| {
        (cam.phi, cam.fov, cam.height) = (50.0 * DEGREES, 40.0 * DEGREES, 8.6);
        cam.focus = OUT * 0.7;
    });
    let pattern = painted(1536, 512, |x, y| {
        // lines on a color that goes around along the sheet
        let line = |at: f32| (at - at.round()).abs() < 0.03;
        let color = Color::from_hsv(360.0 * x, 0.65, 0.9);
        let dot = Vec2::new((36.0 * x).fract() - 0.5, (12.0 * y).fract() - 0.5);
        if line(12.0 * x) || line(4.0 * y) {
            WHITE
        } else if dot.length() < 0.16 {
            color.lerp(BLACK, 0.55)
        } else {
            color
        }
    });
    let [width, length] = [0.0, 0.0].map(|bent| sc.add(ValueTracker(bent)));
    let item = sc.add_hidden(Redraw(move |cx| {
        let sheet = cloth(cx.value(width), cx.value(length));
        sheet.fill(pattern.clone(), 1.0).shine(0.3)
    }));
    sc.play(FadeIn(item));
    sc.play(width.anim().value(1.0).duration(3.0));
    sc.play(length.anim().value(1.0).duration(3.0));
    let look = sc.camera().anim().orbit_by(TAU / 2.0, -25.0 * DEGREES);
    sc.play(look.duration(5.0));
}

/// Some solids under a lamp, each one with its own image.
#[scene]
fn table(sc: &mut Scene) {
    sc.set(sc.camera(), |cam| {
        (cam.theta, cam.phi, cam.fov) = (-20.0 * DEGREES, 62.0 * DEGREES, 40.0 * DEGREES);
        (cam.focus, cam.height) = (Vec3::new(0.2, 0.0, 1.0), 5.6);
    });
    let wood = painted(1024, 1024, |x, y| {
        let plank = (9.0 * y).floor();
        let along = 1.5 * x + 0.37 * plank;
        let grain = (130.0 * y + 3.0 * (5.0 * along).sin() + 1.5 * (13.0 * along).sin()).sin();
        let shade = 0.5 + 0.18 * grain + 0.12 * (7.0 * plank).sin();
        let color = Color::rgb(0.42, 0.26, 0.15).lerp(Color::rgb(0.68, 0.46, 0.28), shade);
        let gap = (9.0 * y).fract();
        if gap.min(1.0 - gap) < 0.015 {
            color.lerp(BLACK, 0.6)
        } else {
            color
        }
    });
    let floor = Surface(|u, v| Vec3::new(u - 0.5, v - 0.5, 0.0) * 24.0).resolution(8, 8);
    sc.add(floor.fill(wood, 1.0).shine(0.1));

    let label = painted(1024, 512, |x, y| {
        // tiles of two greens, between two bands
        let tile = (4.0 * TAU * x).sin() * (3.0 * PI * (y - 0.18) / 0.64).sin();
        match y {
            y if !(0.08..0.92).contains(&y) => GRAY,
            y if !(0.18..0.82).contains(&y) => YELLOW,
            _ if tile.abs() < 0.12 => WHITE,
            _ if tile > 0.0 => GREEN_D,
            _ => TEAL,
        }
    });
    let can = Cylinder(0.75, 1.9).fill(label, 1.0).shine(0.7);
    let can = sc.add_hidden(can.shift(Vec3::new(-2.5, 0.2, 0.95)));
    let paper = painted(512, 512, |x, y| {
        let (x, y) = (2.0 * x - 1.0, 2.0 * y - 1.0);
        let star = 0.55 + 0.2 * (5.0 * (-x).atan2(-y)).cos();
        let edge = x.abs().max(y.abs());
        match x.hypot(y) {
            _ if edge > 0.9 => ORANGE,
            far if far < star => YELLOW,
            _ => PURPLE_D,
        }
    });
    let gift = Cube(1.5).fill(paper, 1.0);
    let gift = sc.add_hidden(gift.shift(Vec3::new(2.5, 0.0, 0.75)));
    // longitudes and latitudes are at equal distances in it
    let earth = Image(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/earth_day.jpg"));
    let globe = Sphere(1.0).fill(earth, 1.0).shine(0.4);
    let globe = sc.add_hidden(globe.shift(Vec3::new(0.0, 0.6, 1.0)));

    let lamp = PointLight((-1.0, -3.5, 4.0)).color(YELLOW_A).intensity(1.1);
    sc.add(lamp.soft_shadows(0.15));
    sc.add(AmbientLight(0.15));
    let solids = [can, globe, gift];
    sc.play(LaggedStart(solids.map(FadeIn), 0.4));
    sc.play(solids.map(|solid| solid.anim().rotate(TAU).duration(7.0)));
}

fn main() {
    fernim::run();
}
