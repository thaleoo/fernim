//! The projections against what is known of them, and what is seen of the countries on a globe.

use fernim_core::item::IntoPaint;
use fernim_core::prelude::*;
use fernim_geo::{Projection, Reproject, WorldMap, WorldMapHandleExt, countries, distance_km};
use std::f32::consts::PI;

const FLAT: [Projection; 5] = [
    Projection::Equirectangular,
    Projection::Mercator,
    Projection::GallPeters,
    Projection::Mollweide,
    Projection::Robinson,
];

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

/// The area inside of the outlines of an item, whose sides are straight.
fn area(v: &VItem) -> f32 {
    let mut sum = 0.0;
    for range in v.subpath_ranges() {
        for curve in v.points[range].chunks(4) {
            sum += curve[0].truncate().perp_dot(curve[3].truncate()) / 2.0;
        }
    }
    sum
}

/// How large a country is drawn.
fn size(map: &WorldMap, name: &str) -> f32 {
    let i = countries().position(|c| c.name == name).unwrap();
    area(&map.root().children[2].children[i])
}

fn width(map: &WorldMap, y: f32) -> f32 {
    map.at((179.999, y)).unwrap().x - map.at((-179.999, y)).unwrap().x
}

#[test]
fn the_countries_are_there() {
    assert_eq!(countries().count(), 177);
    let map = WorldMap(Projection::Equirectangular);
    // all of them go counterclockwise, so they have an area
    for (v, country) in map.root().children[2].children.iter().zip(countries()) {
        assert!(area(v) > 0.0, "{}", country.name);
    }
    // by any of its names
    let paint = |name: &str| {
        let map = WorldMap(Projection::Mercator).paint(name, RED);
        let painted = |v: &&VItem| v.fill.paint == RED.into_paint();
        map.root().children[2]
            .children
            .iter()
            .filter(painted)
            .count()
    };
    for name in [
        "France",
        "FRA",
        "fra",
        "Dem. Rep. Congo",
        "Democratic Republic of the Congo",
    ] {
        assert_eq!(paint(name), 1, "{name}");
    }
}

#[test]
#[should_panic(expected = "there is no country called \"Frence\"")]
fn a_country_that_is_not_there() {
    let _ = WorldMap(Projection::Mercator).paint("Frence", RED);
}

#[test]
fn projections_keep_what_they_should() {
    // in square kilometers: 9.6 millions and 2.2 millions
    for keeps in [Projection::GallPeters, Projection::Mollweide] {
        let map = WorldMap(keeps);
        near(
            size(&map, "China") / size(&map, "Greenland"),
            9.41 / 2.17,
            0.12,
        );
        near(
            size(&map, "Brazil") / size(&map, "Greenland"),
            8.54 / 2.17,
            0.12,
        );
    }
    let map = WorldMap(Projection::Mercator);
    assert!(size(&map, "Greenland") > 2.0 * size(&map, "Brazil"));

    // a small step to the north and to the east is as long, everywhere, times how far it goes
    for lat in [0.0, 40.0, 70.0] {
        let [p, up, side] =
            [(10.0, lat), (10.0, lat + 0.1), (10.1, lat)].map(|p| map.at(p).unwrap());
        let shape = p.distance(up) / (p.distance(side) / f32::to_radians(lat).cos());
        near(shape, 1.0, 0.01);
    }
}

#[test]
fn they_are_as_large_as_there_is_room_for() {
    for flat in FLAT {
        let map = WorldMap(flat);
        let sea = &map.root().children[0];
        assert!(sea.width() < 12.61 && sea.height() < 6.61, "{flat:?}");
        assert!(sea.width() > 12.59 || sea.height() > 6.59, "{flat:?}");
        near(map.at((0.0, 0.0)).unwrap().length(), 0.0, 1e-4);
        near(width(&map, 0.0), sea.width(), 1e-2);
    }
    // known numbers: how long is the parallel at 60 degrees
    let share = |p| width(&WorldMap(p), 60.0) / width(&WorldMap(p), 0.0);
    near(share(Projection::Robinson), 0.7986, 1e-3);
    near(share(Projection::Mollweide), 0.6470, 1e-3);
    near(share(Projection::Mercator), 1.0, 1e-4);
}

#[test]
fn a_globe_shows_half_of_the_world() {
    let map = WorldMap(Projection::Globe(-100.0, 20.0));
    assert!(map.at((80.0, -20.0)).is_none());
    near(map.at((-100.0, 20.0)).unwrap().length(), 0.0, 1e-5);
    // to the east is right, and to the north is up
    assert!(map.at((-60.0, 20.0)).unwrap().x > 1.0);
    assert!(map.at((-100.0, 60.0)).unwrap().y > 1.0);
    assert!(size(&map, "Mexico") > 0.05);
    assert_eq!(size(&map, "India"), 0.0);
    // what is half behind has its area, which is not all of the globe
    for (lon, lat) in [
        (0.0, 0.0),
        (100.0, 40.0),
        (-170.0, 60.0),
        (30.0, -80.0),
        (179.0, 5.0),
    ] {
        for round in [Projection::Globe(lon, lat), Projection::Azimuthal(lon, lat)] {
            let map = WorldMap(round);
            let whole = area(&map.root().children[0]);
            let mut land = 0.0;
            for (v, country) in map.root().children[2].children.iter().zip(countries()) {
                let size = area(v);
                assert!(size > -1e-3, "{} {round:?}: {size}", country.name);
                land += size;
                for p in v.points.iter().chain(&v.children[0].points) {
                    assert!(p.length() < 3.2001, "{} {round:?}: {p}", country.name);
                }
            }
            let share = land / whole;
            assert!((0.05..0.75).contains(&share), "{round:?}: {share}");
        }
    }
}

/// On a globe, the area of a small part is as that on the sphere, times how it is seen.
#[test]
fn the_middle_of_a_globe_is_as_it_is() {
    let map = WorldMap(Projection::Globe(2.5, 46.5)).circle((2.5, 46.5), 300.0);
    let circle = &map.root().children[3].children[0];
    let radius = 300.0 / 6371.0 * 3.2_f32;
    near(area(circle), PI * radius * radius, 1e-3);
}

#[test]
fn what_is_drawn_goes_with_the_map() {
    let paris = (2.35, 48.86);
    let mexico = (-99.13, 19.43);
    let mut sc = Scene::new(SceneConfig::default());
    let map = WorldMap(Projection::Globe(-50.0, 40.0))
        .route(mexico, paris)
        .place(paris);
    let map = map.on(&mut sc);
    for to in [
        Projection::Robinson,
        Projection::Mercator,
        Projection::Globe(140.0, 0.0),
    ] {
        let ends = |sc: &Scene| {
            let drawn = &sc.get(map).root().children[3].children;
            let line = &drawn[0].points;
            (
                line.first().copied(),
                line.last().copied(),
                !drawn[1].points.is_empty(),
            )
        };
        let (first, last, is_there) = ends(&sc);
        let now = sc.get(map);
        assert!(first.unwrap().distance(now.at(mexico).unwrap()) < 1e-3);
        assert!(last.unwrap().distance(now.at(paris).unwrap()) < 1e-3);
        assert!(is_there);
        sc.play(Reproject(map, to).duration(0.5));
        assert_eq!(sc.get(map).projection(), to);
    }
    // on the other side of the world
    let drawn = &sc.get(map).root().children[3].children;
    assert!(drawn[1].points.is_empty());
}

#[test]
fn a_route_across_the_pacific_is_cut_on_a_flat_map() {
    let map = WorldMap(Projection::Equirectangular).route((139.7, 35.7), (-122.4, 37.8));
    let line = &map.root().children[3].children[0];
    assert_eq!(line.subpath_ranges().len(), 2);
    for curve in line.points.chunks(4) {
        assert!(curve[0].distance(curve[3]) < 0.5);
    }
    let map = WorldMap(Projection::Equirectangular).circle((179.0, 0.0), 1000.0);
    let whole = WorldMap(Projection::Equirectangular).circle((0.0, 0.0), 1000.0);
    let [cut, whole] = [map, whole].map(|m| m.root().children[3].children[0].clone());
    assert_eq!(cut.subpath_ranges().len(), 2);
    near(area(&cut), area(&whole), 1e-4);
}

#[test]
fn a_change_goes_little_by_little() {
    let all = [
        (Projection::Globe(-100.0, 30.0), Projection::Mollweide),
        (Projection::Mercator, Projection::Globe(60.0, -30.0)),
        (
            Projection::Azimuthal(0.0, 90.0),
            Projection::Globe(0.0, 90.0),
        ),
        (Projection::Mercator, Projection::GallPeters),
    ];
    for (from, to) in all {
        let mut sc = Scene::new(SceneConfig::default());
        let map = WorldMap(from).on(&mut sc);
        let mut before = sc.get(map).root().children[0].clone();
        for i in 1..=60 {
            // each piece of the change starts where it was
            let a = i as f32 / 60.0;
            let mut other = Scene::new(SceneConfig::default());
            let map = WorldMap(from).on(&mut other);
            other.play(Reproject(map, to).rate(linear).duration(1.0));
            let frame = other.finish().frame_at(a).unwrap();
            let sea = frame
                .items
                .iter()
                .flat_map(VItem::family)
                .find(|v| v.points.len() > 300);
            let sea = sea.unwrap();
            near(sea.width(), before.width(), 0.9);
            near(sea.height(), before.height(), 0.9);
            assert!(area(sea) > 10.0, "{from:?} {to:?} {a}");
            before = sea.clone();
        }
    }
}

#[test]
fn colors_stay_and_countries_are_parts() {
    let mut sc = Scene::new(SceneConfig::default());
    let map = WorldMap(Projection::Globe(0.0, 40.0)).on(&mut sc);
    sc.play(map.country("Spain").anim().fill(RED, 1.0));
    sc.play(Reproject(map, Projection::Mollweide));
    let i = countries().position(|c| c.name == "Spain").unwrap();
    assert_eq!(
        sc.get(map).root().children[2].children[i].fill.paint,
        RED.into_paint()
    );
}

#[test]
fn distances() {
    near(distance_km((0.0, 0.0), (180.0, 0.0)), 20015.0, 1.0);
    near(distance_km((10.0, 90.0), (50.0, 0.0)), 10007.5, 1.0);
    near(distance_km((-0.13, 51.5), (2.35, 48.86)), 344.0, 3.0);
    near(distance_km((5.0, 5.0), (5.0, 5.0)), 0.0, 1e-3);
}

#[test]
#[should_panic(expected = "has a pole in it")]
fn a_circle_with_a_pole() {
    let _ = WorldMap(Projection::Mercator).circle((0.0, 85.0), 1000.0);
}
