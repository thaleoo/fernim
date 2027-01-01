//! A globe that unrolls into a map, by day and by night.
//!
//! cargo run --release -p fernim --example globe -- -q preview
//!
//! The maps were drawn for this example from the coasts, lakes, ice and cities of Natural Earth
//! (naturalearthdata.com), which are in the public domain.

use fernim::prelude::*;

/// A map in which longitudes and latitudes are at equal distances.
fn map(name: &str) -> ImageItem {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");
    Image(format!("{folder}/{name}.jpg"))
}

/// The world with this curvature, from a globe with `1` to a flat map with `0`. The point where
/// the equator meets the meridian of Greenwich is the nearest to the camera, on the side of -Y.
fn world(curvature: f32) -> Surface {
    let k = curvature.max(1e-3);
    let radius = 1.9 + 1.1 * k;
    Surface(move |u, v| {
        // a part of a larger and larger ball
        let (long, lat) = (TAU * k * (u - 0.5), PI * k * (v - 0.5));
        let ahead = (1.0 - lat.cos() * long.cos()) / k - k;
        Vec3::new(lat.cos() * long.sin() / k, ahead, lat.sin() / k) * radius
    })
    .resolution(128, 64)
}

/// The Earth turns under the sun, unrolls into a map, and it gets dark.
#[scene]
fn globe(sc: &mut Scene) {
    let [day, night] = ["earth_day", "earth_night"].map(|name| Paint::from(map(name)));
    sc.set_camera(
        Camera::default()
            .orbit(0.0, 90.0 * DEGREES)
            .fov(30.0 * DEGREES),
    );
    let curvature = sc.add(ValueTracker(1.0));
    let turned = sc.add(ValueTracker(-0.8 * TAU));
    let dark = sc.add(ValueTracker(0.0));
    let earth = sc.add_hidden(Redraw(move |cx| {
        let paint = day.lerp(&night, cx.value(dark));
        let earth = world(cx.value(curvature)).fill(paint, 1.0);
        earth.rotate_about(cx.value(turned), ORIGIN)
    }));
    let sun = DirectionalLight((-1.0, -1.0, 0.7)).intensity(1.1);
    let sun = sc.add(sun);
    let sky = sc.add(AmbientLight(0.12));

    sc.play(FadeIn(earth));
    sc.play(turned.anim().value(0.0).rate(ease_out_sine).duration(6.0));
    let noon = (sun.anim().intensity(0.0), sky.anim().intensity(1.0));
    let unroll = curvature.anim().value(0.0).duration(3.5);
    sc.play((unroll, noon.0.duration(2.5), noon.1.duration(2.5)));
    sc.wait(1.0);
    sc.play(dark.anim().value(1.0).duration(2.5));
    sc.wait(1.0);
    sc.play((
        curvature.anim().value(1.0).duration(3.0),
        turned.anim().value(0.6 * TAU).duration(6.0),
    ));
}

fn main() {
    fernim::run();
}
