//! Maps of the world and a globe for [`fernim`](fernim_core) scenes.
//!
//! - [`WorldMap`](struct@WorldMap) has the countries, the sea and the lines of latitude and longitude,
//!   in any [`Projection`]. Routes, places and circles can be drawn on it.
//! - [`Reproject`](struct@Reproject) turns the globe, bends a map into another one, or opens the globe
//!   into a map.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_geo::{Projection, Reproject, WorldMap, WorldMapHandleExt};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let map = WorldMap(Projection::Globe(-100.0, 20.0))
//!     .route((-99.1, 19.4), (2.35, 48.86)) // from Mexico City to Paris
//!     .on(&mut sc);
//! sc.play(FadeIn(map));
//! sc.play(map.country("France").anim().fill(BLUE, 1.0));
//! sc.play(Reproject(map, Projection::Robinson));
//! ```
//!
//! The outlines are those of Natural Earth, which are in the public domain and show who controls each
//! place. They are as coarse as a map of the whole world needs: the smallest countries are not there.
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod clip;
mod countries;
mod map;
mod projection;

pub use countries::{Country, countries};
pub use map::{Reproject, WorldMap, WorldMapHandleExt};
pub use projection::Projection;

/// How far two places are, in kilometers, along the shortest way. Each one is its longitude and its
/// latitude, in degrees.
///
/// ```
/// let far = fernim_geo::distance_km((-99.13, 19.43), (2.35, 48.86)); // Mexico City and Paris
/// assert!((far - 9200.0).abs() < 30.0);
/// ```
pub fn distance_km(from: (f32, f32), to: (f32, f32)) -> f32 {
    let [a, b] = [from, to].map(|p| projection::Spot::degrees(p).up());
    (a.cross(b).length().atan2(a.dot(b)) * EARTH_KM) as f32
}

/// The radius of the Earth.
const EARTH_KM: f64 = 6371.0;
