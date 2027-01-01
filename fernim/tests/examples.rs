//! The scenes of `examples/` and `gallery/`, saved to a file and opened again.
#![cfg(all(
    feature = "auto-register",
    feature = "files",
    feature = "images",
    feature = "svg",
    feature = "text"
))]
#![allow(dead_code)] // the `main` of each one

use fernim::core::timeline::Timeline;
use fernim::file::{SceneFile, registry};
use fernim::prelude::*;

#[cfg(feature = "algorithms")]
#[path = "../examples/algorithms.rs"]
mod algorithms;
#[path = "../examples/around.rs"]
mod around;
#[path = "../examples/arrows_3d.rs"]
mod arrows_3d;
#[path = "../examples/axes_3d.rs"]
mod axes_3d;
#[cfg(feature = "bio")]
#[path = "../examples/bio.rs"]
mod bio;
#[path = "../examples/camera.rs"]
mod camera;
#[cfg(feature = "chemistry")]
#[path = "../examples/chemistry.rs"]
mod chemistry;
#[cfg(feature = "circuits")]
#[path = "../examples/circuits.rs"]
mod circuits;
#[path = "../examples/code.rs"]
mod code;
#[path = "../gallery/collisions.rs"]
mod collisions;
#[path = "../examples/combine.rs"]
mod combine;
#[path = "../examples/custom.rs"]
mod custom;
#[path = "../examples/data.rs"]
mod data;
#[cfg(feature = "dynamics")]
#[path = "../examples/dynamics.rs"]
mod dynamics;
#[path = "../examples/explicit.rs"]
mod explicit;
#[path = "../examples/fields.rs"]
mod fields;
#[path = "../examples/formulas.rs"]
mod formulas;
#[cfg(feature = "fourier")]
#[path = "../gallery/fourier.rs"]
mod fourier;
#[path = "../examples/frame_effects.rs"]
mod frame_effects;
#[cfg(feature = "geo")]
#[path = "../examples/geo.rs"]
mod geo;
#[path = "../gallery/glass.rs"]
mod glass;
#[path = "../gallery/globe.rs"]
mod globe;
#[path = "../examples/glow.rs"]
mod glow;
#[path = "../examples/graphs.rs"]
mod graphs;
#[path = "../examples/lesson.rs"]
mod lesson;
#[path = "../gallery/letters.rs"]
mod letters;
#[path = "../examples/lights.rs"]
mod lights;
#[path = "../examples/log_axes.rs"]
mod log_axes;
#[path = "../gallery/lorenz.rs"]
mod lorenz;
#[path = "../gallery/masks.rs"]
mod masks;
#[path = "../examples/motion.rs"]
mod motion;
#[path = "../examples/orbit.rs"]
mod orbit;
#[path = "../examples/overlay.rs"]
mod overlay;
#[cfg(feature = "physics")]
#[path = "../examples/physics.rs"]
mod physics;
#[path = "../examples/planes.rs"]
mod planes;
#[path = "../examples/polar_complex.rs"]
mod polar_complex;
#[path = "../examples/random.rs"]
mod random;
#[path = "../gallery/roulette.rs"]
mod roulette;
#[cfg(feature = "rubik")]
#[path = "../examples/rubik.rs"]
mod rubik;
#[cfg(feature = "fourier")]
#[path = "../examples/running.rs"]
mod running;
#[path = "../gallery/shaders.rs"]
mod shaders;
#[path = "../examples/shapes.rs"]
mod shapes;
#[path = "../gallery/solids.rs"]
mod solids;
#[path = "../examples/sound.rs"]
mod sound;
#[cfg(feature = "stats")]
#[path = "../examples/stats.rs"]
mod stats;
#[path = "../examples/svg.rs"]
mod svg;
#[path = "../examples/tables.rs"]
mod tables;
#[path = "../examples/textures.rs"]
mod textures;
#[path = "../examples/transitions.rs"]
mod transitions;
#[path = "../examples/typing.rs"]
mod typing;
#[path = "../examples/updaters.rs"]
mod updaters;
#[cfg(feature = "waves")]
#[path = "../examples/waves.rs"]
mod waves;

/// Those that a file has whole, so that every frame is the same. The others have closures.
const WHOLE: &[&str] = &[
    "anagram",
    "bars",
    "boat",
    "circle_to_square",
    "coordinates",
    "derivative",
    "dice",
    "euler",
    "expand",
    "factors",
    "fade_in_shapes",
    "formulas",
    "inside",
    "label",
    "letter",
    "light",
    "number_line",
    "orbit",
    "paragraph",
    "places",
    "planes",
    "primes",
    "product",
    "prompt",
    "pythagoras",
    "rates",
    "search",
    "shaders",
    "sides",
    "signal",
    "slow_motion",
    "sorting",
    "squares",
    "states",
    "tangent",
    "turns",
    "tutorial",
    "values",
    "vectors",
    "venn",
    "walks",
];

/// Those of the plugins, with whether the plugin is on.
const OF_PLUGINS: [(bool, &str); 5] = [
    (cfg!(feature = "stats"), "boxes"),
    (cfg!(feature = "stats"), "coin"),
    (cfg!(feature = "stats"), "confidence"),
    (cfg!(feature = "algorithms"), "graph"),
    (cfg!(feature = "circuits"), "adder"),
];

fn config() -> SceneConfig {
    SceneConfig {
        fps: 6,
        ..SceneConfig::default()
    }
}

/// The first frame that is not the same.
fn differs(a: &Timeline, b: &Timeline) -> Option<String> {
    let (n, m) = (a.frame_count(), b.frame_count());
    if n != m {
        return Some(format!("it has {m} frames and not {n}"));
    }
    let at = |tl: &Timeline, k| tl.frame_at(tl.frame_time(k)).unwrap();
    let k = (0..n).find(|&k| at(a, k) != at(b, k))?;
    Some(format!("frame {k} of {n} is not the same"))
}

#[test]
fn every_example_opens() {
    let scenes = fernim::registered_scenes();
    assert!(scenes.len() > 30, "{}", scenes.len());
    let registry = registry();
    let mut whole = Vec::new();
    for def in &scenes {
        let name = def.name;
        let mut plain = Scene::new(config());
        (def.build)(&mut plain);
        let saved = SceneFile::of(config(), def.build);
        let before = saved.scene.finish();
        assert_eq!(differs(&plain.finish(), &before), None, "saving {name}");

        let text = saved.file.to_string();
        let read = SceneFile::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(read, saved.file, "{name}");
        let opened = read.record(&registry);
        let opened = opened.unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            opened.missing().is_empty(),
            "{name}: {:?}",
            opened.missing()
        );
        let after = opened.scene.finish();
        if saved.left_out.is_empty() {
            assert_eq!(differs(&before, &after), None, "opening {name}");
            whole.push(name);
        } else {
            // with something missing it still lasts the same, and it is told where
            assert_eq!(before.frame_count(), after.frame_count(), "{name}");
            for lost in &saved.left_out {
                let at = lost.at().unwrap_or_else(|| panic!("{name}: {lost}"));
                let ours = at.contains("examples") || at.contains("gallery");
                assert!(ours, "{name}: {lost}");
            }
        }
    }
    let mut expected = WHOLE.to_vec();
    for (is_on, scene) in OF_PLUGINS {
        expected.extend(is_on.then_some(scene));
    }
    expected.sort_unstable();
    assert_eq!(whole, expected);
}
