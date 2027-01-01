//! A globe that turns and opens, how maps stretch the world, and the shortest way between two cities.
//!
//! cargo run --release -p fernim --features geo --example geo -- open -q preview
//! cargo run --release -p fernim --features geo --example geo -- sizes -q preview
//! cargo run --release -p fernim --features geo --example geo -- flight -q preview

use fernim::geo::*;
use fernim::prelude::*;

/// A color for each continent.
fn continent(country: Country) -> Option<Color> {
    Some(match country.continent {
        "Africa" => ORANGE,
        "Asia" => RED,
        "Europe" => BLUE,
        "North America" => GREEN,
        "South America" => TEAL,
        "Oceania" => PURPLE,
        _ => return None,
    })
}

/// The globe turns, opens into a map, and that one becomes others.
#[scene]
fn open(sc: &mut Scene) {
    let map = WorldMap(Projection::Globe(-260.0, 25.0))
        .paint_all(continent)
        .on(sc);
    sc.play(FadeIn(map));
    sc.play(Reproject(map, Projection::Globe(0.0, 10.0)).duration(4.0));
    sc.play(Reproject(map, Projection::Robinson).duration(3.0));
    sc.wait(0.5);
    for to in [
        Projection::Mercator,
        Projection::GallPeters,
        Projection::Mollweide,
    ] {
        sc.play(Reproject(map, to).duration(1.5));
        sc.wait(0.6);
    }
    sc.play(Reproject(map, Projection::Azimuthal(0.0, 90.0)).duration(3.0));
    sc.wait(1.0);
}

/// All the circles are as large on the Earth.
#[scene]
fn sizes(sc: &mut Scene) {
    let mut map = WorldMap(Projection::Mercator).color(YELLOW);
    for lat in [-60.0, -30.0, 0.0, 30.0, 60.0] {
        for i in 0..6 {
            map = map.circle((-150.0 + 60.0 * i as f32, lat), 700.0);
        }
    }
    let map = map.on(sc);
    let names = [
        (Projection::Mercator, "Mercator"),
        (Projection::Mollweide, "Mollweide"),
        (Projection::GallPeters, "Gall-Peters"),
    ];
    let mut title = Text(names[0].1).font_size(36.0).to_edge(UP, 0.15).on(sc);
    sc.play((FadeIn(map), FadeIn(title)));
    sc.wait(0.8);
    for (projection, name) in &names[1..] {
        let next = Text(*name).font_size(36.0).to_edge(UP, 0.15).on(sc);
        sc.play((
            Reproject(map, *projection).duration(2.0),
            FadeOut(title),
            FadeIn(next),
        ));
        title = next;
        sc.wait(0.8);
    }
}

/// The shortest way from Mexico City to Tokyo goes near Alaska: a straight line on the globe, and a curve on
/// the map.
#[scene]
fn flight(sc: &mut Scene) {
    let (mexico, tokyo) = ((-99.13, 19.43), (139.69, 35.68));
    let map = WorldMap(Projection::Globe(-160.0, 45.0))
        .paint("Mexico", GREEN)
        .paint("Japan", RED)
        .route(mexico, tokyo)
        .place(mexico)
        .place(tokyo)
        .on(sc);
    let route = map.drawn(0);
    sc.set(&route, |v| v.stroke.width = 0.0);
    sc.play(FadeIn(map));
    sc.set(&route, |v| v.stroke.width = 5.0);
    sc.play(Create(route).duration(2.5));
    let km = Text(format!("{:.0} km", distance_km(mexico, tokyo)));
    let km = km.font_size(32.0).to_edge(DL, 0.15).on(sc);
    sc.play(FadeIn(km));
    sc.wait(0.5);
    sc.play(Reproject(map, Projection::Equirectangular).duration(4.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
