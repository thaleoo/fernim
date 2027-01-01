//! The countries of the world.

use crate::projection::Spot;
use std::sync::OnceLock;

/// A country, as it is in a [`WorldMap`](struct@crate::WorldMap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Country {
    /// Its short name, such as `"Dem. Rep. Congo"`.
    pub name: &'static str,
    /// Its name, such as `"Democratic Republic of the Congo"`.
    pub long_name: &'static str,
    /// Its code of three letters, such as `"COD"`.
    pub code: &'static str,
    /// Its continent, such as `"Africa"`. A few that are islands have `"Seven seas (open ocean)"`.
    pub continent: &'static str,
}

/// A country with its outlines, counterclockwise as seen from outside.
pub(crate) struct Land {
    pub country: Country,
    pub rings: Vec<Vec<Spot>>,
}

/// The longest side of an outline, in degrees: a longer one is cut, so that it bends with the map.
const SIDE: f64 = 3.0;

pub(crate) fn lands() -> &'static [Land] {
    static LANDS: OnceLock<Vec<Land>> = OnceLock::new();
    LANDS.get_or_init(|| {
        let text = include_str!("../data/countries.txt");
        text.lines().filter_map(land).collect()
    })
}

fn land(line: &'static str) -> Option<Land> {
    let mut parts = line.split('|');
    let mut next = || parts.next();
    let country = Country {
        name: next()?,
        long_name: next()?,
        code: next()?,
        continent: next()?,
    };
    let rings = next()?.split(';').map(ring).collect();
    Some(Land { country, rings })
}

fn ring(text: &str) -> Vec<Spot> {
    let point = |p: &str| {
        let (lon, lat) = p.split_once(',')?;
        Some((lon.parse::<f64>().ok()?, lat.parse::<f64>().ok()?))
    };
    let points: Vec<_> = text.split(' ').filter_map(point).collect();
    let mut out = Vec::with_capacity(points.len());
    for (i, &(x, y)) in points.iter().enumerate() {
        let (u, v) = points[(i + 1) % points.len()];
        let cuts = ((u - x).abs().max((v - y).abs()) / SIDE).ceil().max(1.0) as usize;
        for k in 0..cuts {
            let t = k as f64 / cuts as f64;
            out.push(Spot::new(x + (u - x) * t, y + (v - y) * t));
        }
    }
    out
}

/// All the countries there are, by name.
///
/// ```
/// let africa = fernim_geo::countries().filter(|c| c.continent == "Africa");
/// assert_eq!(africa.count(), 51);
/// ```
pub fn countries() -> impl Iterator<Item = Country> {
    lands().iter().map(|land| land.country)
}

/// Where a country is in the list, by any of its names or its code.
#[track_caller]
pub(crate) fn find(name: &str) -> usize {
    let is_it = |c: &Country| {
        let names = [c.name, c.long_name, c.code];
        names.iter().any(|n| n.eq_ignore_ascii_case(name))
    };
    let found = lands().iter().position(|land| is_it(&land.country));
    found.unwrap_or_else(|| {
        let first: String = name.chars().take(3).collect::<String>().to_lowercase();
        let near = countries().filter(|c| c.name.to_lowercase().contains(&first));
        let near: Vec<_> = near.map(|c| c.name).take(4).collect();
        panic!("fernim: there is no country called {name:?} in the map. Some that are: {near:?}")
    })
}
