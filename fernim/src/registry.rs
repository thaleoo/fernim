//! Scene definitions and how a name is chosen among them.

use fernim_core::prelude::{Scene, SceneConfig};
use fernim_core::timeline::Timeline;

/// A named scene: a function that records animations into a [`Scene`].
///
/// Build a list of them with [`scenes!`](crate::scenes), or let `#[scene]`
/// register them. The fields are public so that a `static` can hold one.
#[derive(Clone, Copy, Debug)]
pub struct SceneDef {
    /// Name used on the command line; the function's name.
    pub name: &'static str,
    /// Records the scene.
    pub build: fn(&mut Scene),
}

/// Builds a `&'static [SceneDef]` from function names, for
/// [`run_scenes`](crate::run_scenes).
///
/// ```
/// use fernim::prelude::*;
///
/// fn intro(sc: &mut Scene) { sc.wait(1.0); }
/// fn outro(sc: &mut Scene) { sc.wait(2.0); }
///
/// let defs: &[SceneDef] = scenes![intro, outro];
/// assert_eq!(defs[1].name, "outro");
/// ```
#[macro_export]
macro_rules! scenes {
    ($($f:ident),* $(,)?) => {
        &[$($crate::SceneDef { name: stringify!($f), build: $f }),*]
    };
}

/// Records `def` with `config`: `Scene::new(config)`, the scene's function,
/// then `finish()`.
///
/// # Panics
///
/// If `config.fps` is `0` (inherited from `Scene::new`).
///
/// The config goes in before the function runs because it changes what is
/// recorded: at 10 fps a one-second wait is 10 frames, at 60 it is 60.
///
/// ```
/// use fernim::prelude::*;
/// use fernim::registry::build_timeline;
///
/// fn one_second(sc: &mut Scene) { sc.wait(1.0); }
///
/// let def = SceneDef { name: "one_second", build: one_second };
/// let tl = build_timeline(&def, SceneConfig { fps: 10, ..SceneConfig::default() });
/// assert_eq!(tl.frame_count(), 10);
/// ```
#[track_caller]
pub fn build_timeline(def: &SceneDef, config: SceneConfig) -> Timeline {
    let mut sc = Scene::new(config);
    (def.build)(&mut sc);
    sc.finish()
}

/// The sorted names of `scenes`, or the first repeated name.
pub(crate) fn names(scenes: &[SceneDef]) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = scenes.iter().map(|d| d.name.to_owned()).collect();
    names.sort();
    if let Some(w) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(w[0].clone());
    }
    Ok(names)
}
