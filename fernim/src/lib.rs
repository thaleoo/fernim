//! Record a math animation in Rust, then render it to a video, a GIF or a PNG.
//!
//! A scene is a function that takes `&mut Scene` and adds items and
//! animations to it. The `fernim` command line (built into your own binary)
//! picks a scene by name and renders it. Rendering uses the GPU through
//! wgpu; video output needs `ffmpeg` on `PATH`, and `-s` saves just the last
//! frame as a PNG without it.
//!
//! # Items and animations
//!
//! For an item that is used once, the item is enough: its animation adds it to the scene.
//! One that is used several times ends with [`.on(sc)`](core::scene::OnScene::on):
//!
//! ```
//! use fernim::prelude::*;
//!
//! fn shapes(sc: &mut Scene) {
//!     let square = Square(1.0).shift(RIGHT * 3.0);
//!     sc.play(Create(square));
//!
//!     let circle = Circle(1.0).fill(BLUE, 0.5).on(sc);
//!     sc.play(Create(circle));
//!     sc.play(Transform(circle, Triangle(2.0)));
//!     sc.play(circle.anim().shift(LEFT * 3.0));
//! }
//! # shapes(&mut Scene::new(SceneConfig::default()));
//! ```
//!
//! Without `.on(sc)`, the second use of `circle` does not compile. With it, the circle is
//! added there, hidden, and `Create` shows it. [`sc.add(..)`](core::scene::Scene::add) is
//! for what is seen from the start.
//!
//! `Circle(1.0)` is `Circle::new(1.0)`. Every item and animation of the prelude that has a
//! `new` can be written both ways.
//!
//! [`ItemExt`](core::item::ItemExt) has `shift` and the other methods that place
//! an item as it is described. `.anim()` has the same ones to animate it, and
//! [`Subjects`](core::anim::Subjects) can be several items at once:
//!
//! ```
//! use fernim::prelude::*;
//!
//! fn changes(sc: &mut Scene) {
//!     let square = Square(1.0).color(BLUE).fill_opacity(0.5).on(sc);
//!     let circle = Circle(0.5).next_to(square, RIGHT, 0.5).on(sc);
//!     sc.play(FadeIn((square, circle)));
//!     sc.play(square.anim().shift(UP).rotate(PI / 4.0));
//!     sc.play(circle.anim().next_to(square, LEFT, 0.5).opacity(0.3));
//!     sc.play(FadeOut((square, circle)).duration(0.5));
//! }
//! # changes(&mut Scene::new(SceneConfig::default()));
//! ```
//!
//! What is different in every frame is a [`Redraw`](struct@core::scene::Redraw).
//! [`sc.next_slide()`](core::scene::Scene::next_slide) is where a slide of a presentation starts.
//!
//! # Text, formulas and SVG
//!
//! `Text` and `Tex` are typeset with [Typst](https://typst.app), which runs
//! inside the process. Parts of a formula are picked by their source text:
//!
//! ```
//! # #[cfg(feature = "text")]
//! # {
//! use fernim::prelude::*;
//!
//! fn euler(sc: &mut Scene) {
//!     let f = Tex("e^(i pi) + 1 = 0").font_size(96.0).on(sc);
//!     sc.play(Write(f));
//!     sc.play(f.select("pi").anim().color(YELLOW));
//! }
//! # euler(&mut Scene::new(SceneConfig::default()));
//! # }
//! ```
//!
//! `SvgItem` turns an SVG into shapes, and `select_id` picks an element by
//! its `id`. The crates behind them are re-exported as `fernim::text` and
//! `fernim::svg`; their front pages have the details.
//!
//! # Axes and graphs
//!
//! `Axes` and `NumberLine` have coordinates. A curve made from their handle
//! follows them, and so does any item with `pin` or `attach`. It can still be
//! animated on its own:
//!
//! ```
//! # #[cfg(feature = "text")]
//! # {
//! use fernim::prelude::*;
//!
//! fn parabola(sc: &mut Scene) {
//!     let axes = Axes().y_range(0.0..=9.0, 3.0).numbers().labels("x", "y").on(sc);
//!     let curve = axes.plot(|x| x * x).domain(-3.0..=3.0).on(sc);
//!     let dot = Dot(ORIGIN).pin(axes.at(2.0, 4.0)).on(sc);
//!     sc.play(Create(axes));
//!     sc.play((Create(curve), FadeIn(dot)));
//!     sc.play(axes.anim().x_range(-3.0..=3.0, 1.0)); // both follow
//!     sc.play((curve.anim().color(RED), dot.anim().move_to(axes.at(3.0, 9.0))));
//! }
//! # parabola(&mut Scene::new(SceneConfig::default()));
//! # }
//! ```
//!
//! `Axes` also makes areas, Riemann rectangles, tangents and lines to the axes.
//! The numbers and the labels from text need the `text` feature.
//!
//! # Paths, traces and highlights
//!
//! An item can go along another one or in an arc, leave a trace and be highlighted, and
//! its points can go wherever a function says:
//!
//! ```
//! use fernim::prelude::*;
//!
//! fn sine(sc: &mut Scene) {
//!     let axes = sc.add(Axes());
//!     let curve = axes.plot(f32::sin).stroke(BLUE, 4.0).on(sc);
//!     let dot = sc.add(Dot(ORIGIN).pin(axes.at(-6.0, 0.28)));
//!     sc.add(dot.trace().stroke(YELLOW, 4.0).last(1.0));
//!     sc.play((Create(curve), MoveAlongPath(dot, curve)));
//!     sc.play(dot.anim().move_to(axes.at(0.0, 2.0)).path_arc(PI / 2.0));
//!     sc.play(Circumscribe(dot));
//!     sc.play(curve.anim().apply_fn(|p| p + UP * p.x * 0.2));
//! }
//! # sine(&mut Scene::new(SceneConfig::default()));
//! ```
//!
//! The other highlights are `Flash`, `FocusOn`, `ShowPassingFlash` and `ApplyWave`.
//!
//! # Camera and surfaces
//!
//! `sc.camera()` is animated like any other item, and `sc.camera().anim().follow(dot)` goes
//! with one that moves. What is `fixed()` stays on the
//! screen, and what is `facing()` moves with the scene and is always upright:
//!
//! ```
//! # #[cfg(feature = "text")]
//! # {
//! use fernim::prelude::*;
//!
//! fn ball(sc: &mut Scene) {
//!     sc.add(Text("A ball on a plane").to_edge(UP, 0.5).fixed());
//!     let axes = sc.add(Axes().grid());
//!     sc.add(Sphere(1.0).fill(Paint::gradient(IN, OUT, [BLUE, GREEN]), 1.0));
//!     sc.add(Tex("P").facing().pin(axes.at(2.0, 1.0)));
//!
//!     sc.play(sc.camera().anim().orbit(0.0, 60.0 * DEGREES).fov(40.0 * DEGREES));
//!     sc.play(sc.camera().anim().orbit_by(TAU, 0.0).duration(8.0)); // a full turn
//! }
//! # ball(&mut Scene::new(SceneConfig::default()));
//! # }
//! ```
//!
//! What is nearer to the camera is drawn over what is farther. Of two things that cross, as
//! two flat shapes or a curve and a surface, each one is seen where it is in front, whether
//! they are opaque or not. The rules are in [`Frame`](core::timeline::Frame).
//!
//! # Titles, captions and steps
//!
//! `fernim::recipes` has what most scenes repeat: a `Title` and its `Subtitle`, a `Caption`
//! under a figure, the `Steps` of a proof, `retitle`, which changes the words of a title, and
//! `Clear`, which takes away all that is in sight. The
//! [`Theme`](struct@core::scene::Theme) of the scene has the font, the colors and the sizes of
//! these texts. They have a `use` of their own, and need the `text` feature. Without it,
//! [`fernim::core::anim::Clear`](struct@core::anim::Clear) and
//! [`fernim::core::scene::Theme`](struct@core::scene::Theme) are still there.
//!
//! ```
//! # #[cfg(feature = "text")]
//! # {
//! use fernim::prelude::*;
//! use fernim::recipes::*;
//!
//! fn circle(sc: &mut Scene) {
//!     sc.set_theme(Theme().accent(YELLOW)); // the numbers of the steps
//!     let title = Title("A circle").on(sc);
//!     let circle = Circle(1.0).on(sc);
//!     sc.play((Write(title), Create(circle)));
//!     sc.play(FadeIn(Caption("of radius 1", circle)));
//!
//!     sc.play((Clear().keep(title), title.retitle("Its area")));
//!     let steps = Steps(["Take $pi r^2$", "With $r = 1$ it is $pi$"]).on(sc);
//!     sc.play(steps.step(1));
//!     sc.play(steps.step(2));
//! }
//! # circle(&mut Scene::new(SceneConfig::default()));
//! # }
//! ```
//!
//! # Images and points
//!
//! `ImageItem` is a PNG or JPEG file, or pixels of your own, and moves like any other
//! item. `Dots` draws thousands of points as one item:
//!
//! ```no_run
//! # #[cfg(feature = "images")]
//! # {
//! use fernim::prelude::*;
//!
//! fn photo(sc: &mut Scene) {
//!     let photo = ImageItem::open("photo.jpg").expect("the photo is there");
//!     sc.play(FadeIn(photo.height(5.0)));
//!     let stars = (0..500).map(|i| Vec3::new((i * i % 97) as f32, (i % 53) as f32, 0.0) / 8.0);
//!     sc.play(Create(Dots(stars).radius(2.0).fill(YELLOW, 1.0)));
//! }
//! # photo(&mut Scene::new(SceneConfig::default()));
//! # }
//! ```
//!
//! # Insets
//!
//! An [`Inset`](struct@prelude::Inset) shows a part of the scene from near, in a corner of the
//! screen:
//!
//! ```
//! use fernim::prelude::*;
//!
//! fn a_dot(sc: &mut Scene) {
//!     Square(4.0).on(sc);
//!     let dot = Dot(UR * 2.0).radius(0.03).color(YELLOW).on(sc);
//!     let lens = Inset(4.2, 3.0)
//!         .to_edge(DR, 0.4)
//!         .look_at(dot, 0.6)
//!         .framed()
//!         .on(sc);
//!     sc.play(lens.open());
//!     sc.play(dot.anim().move_to(UL * 2.0).duration(3.0)); // it goes along
//!     sc.play(lens.close());
//! }
//! # a_dot(&mut Scene::new(SceneConfig::default()));
//! ```
//!
//! What is `fixed()` is not seen in an inset. A [`Follow`](struct@core::scene::Follow) is a point
//! that moves as a function says, for `look_at` and for updaters.
//!
//! # Saving scenes
//!
//! `fernim::file` writes a scene as text, with its objects and its steps, and records it again:
//! see [`SceneFile::of`](file::SceneFile::of). Objects and animations of your own can be there
//! too. What is a closure cannot, and it is told:
//!
//! ```
//! # #[cfg(feature = "files")]
//! # {
//! use fernim::file::{SceneFile, registry};
//! use fernim::prelude::*;
//!
//! let saved = SceneFile::of(SceneConfig::default(), |sc| {
//!     let circle = Circle(1.0).on(sc);
//!     sc.play(Create(circle));
//!     sc.play(circle.anim().shift(RIGHT));
//! });
//! assert!(saved.left_out.is_empty());
//! let text = saved.file.to_string();
//!
//! let again = SceneFile::parse(&text).unwrap().record(&registry()).unwrap();
//! assert_eq!(again.scene.time(), 2.0);
//! # }
//! ```
//!
//! It also writes objects by themselves, each one with what draws it and its parameters:
//!
//! ```
//! # #[cfg(feature = "files")]
//! # {
//! use fernim::file::{SceneFile, registry};
//! use fernim::prelude::*;
//!
//! let mut file = SceneFile::new();
//! file.add("sun", Circle(1.0).fill(YELLOW, 1.0).shift(LEFT * 3.0)).unwrap();
//! let text = file.to_string();
//!
//! let opened = SceneFile::parse(&text).unwrap().open(&registry()).unwrap();
//! let sun: VItem = opened.get("sun").unwrap();
//! assert_eq!(sun.center(), LEFT * 3.0);
//! # }
//! ```
//!
//! # Two ways to register scenes
//!
//! Mark each scene with [`scene`] and call [`run`]. With one scene the name
//! can be left out; with several, `cargo run -- intro` renders `intro`:
//!
//! ```no_run
//! use fernim::prelude::*;
//!
//! #[scene]
//! fn intro(sc: &mut Scene) {
//!     let c = sc.add(Circle(1.0).fill(BLUE, 0.8));
//!     sc.play(c.anim().shift(RIGHT * 2.0));
//! }
//!
//! # #[cfg(feature = "auto-register")]
//! fn main() {
//!     fernim::run();
//! }
//! # #[cfg(not(feature = "auto-register"))]
//! # fn main() {}
//! ```
//!
//! Or list the scenes by hand and call [`run_scenes`]. No attribute, no
//! registry, nothing that runs before `main`:
//!
//! ```no_run
//! use fernim::prelude::*;
//!
//! fn intro(sc: &mut Scene) {
//!     sc.add(Square(2.0).fill(RED, 1.0));
//!     sc.wait(1.0);
//! }
//!
//! fn main() {
//!     fernim::run_scenes(scenes![intro]);
//! }
//! ```
//!
//! # Why `run_scenes` exists
//!
//! [`scene`] collects functions with the `inventory` crate. Each use of the
//! attribute puts an `unsafe extern "C"` constructor in *your* crate that
//! the loader runs before `main`. `fernim` itself is
//! `#![forbid(unsafe_code)]`, but your crate contains that `unsafe`
//! expansion, and a `#![forbid(unsafe_code)]` in your crate does **not**
//! catch it: rustc does not report the lint inside expansions of external
//! macros. If you want that guarantee, use `default-features = false` (adding
//! back `images`, `text`, `svg`, `player` and `slides` if you need them) and [`run_scenes`].
//!
//! On wasm, `inventory` relies on the module's constructor function
//! (`__wasm_call_ctors`, Rust 1.85 or newer) being called, which depends on
//! how the module is linked and loaded; if nothing calls it the registry is
//! empty. [`run_scenes`] takes the list as an argument and needs none of it.
//!
//! # Features
//!
//! All of these are on by default, and each one works without the others, but `video`, which brings
//! `audio`.
//!
//! - `auto-register`: `#[scene]` registers the function, [`object!`] and [`animation!`] let a
//!   file have the types, and [`run`] and [`registered_scenes`] exist. Brings in `inventory`.
//! - `images`: `Image("a.png")` and `ImageItem::open`, which read PNG and JPEG files. Brings in `image`.
//!   Without it there still are images made with `ImageItem::from_pixels`.
//! - `text`: `Tex`, `Text`, `DecimalNumber`, `Code`, `Matrix`, `Table`, `BarChart`, their
//!   animations, the numbers and labels of `Axes` and `NumberLine` (`numbers()`, `labels("x", "y")`),
//!   `fernim::recipes` and `fernim::text`. Brings in Typst, which is most of the build
//!   time.
//! - `svg`: `Svg("a.svg")`, `SvgItem`, `select_id` and `fernim::svg`. Brings in `usvg`.
//! - `audio`: `Sound`, `AddSound` and `fernim::audio`. No other crate; it runs `ffmpeg`.
//! - `video`: `Video("a.mp4")`, `VideoItem` and `fernim::video`. No other crate; it runs `ffmpeg`.
//! - `files`: `fernim::file`, which saves scenes and opens them. Brings in `serde`.
//! - `player`: `-p`, which shows a scene in a window, and `fernim::player`. Brings in
//!   `winit`.
//! - `slides`: `--present`, which shows a scene slide by slide, and `fernim::slides`. Brings in
//!   what `player` does.
//!
//! The plugins are not on by default. Each one is a crate for a subject, with its own feature and
//! its own module, such as `fernim::waves`; `plugins` turns on all of them:
//!
//! - `algorithms`: lists, trees, graphs, mazes and searches, step by step.
//! - `bio`: DNA, plants, phylogenies and Punnett squares.
//! - `chemistry`: molecules, flat and in space, orbitals and the periodic table.
//! - `circuits`: electric circuits and logic gates.
//! - `dynamics`: differential equations, pendulums, springs and maps.
//! - `fourier`: drawings made with turning circles.
//! - `geo`: maps of the world and a globe.
//! - `physics`: collisions, light and electric charges.
//! - `rubik`: the cube and its turns.
//! - `stats`: distributions, samples and the Galton board.
//! - `waves`: Fourier series, spectra and the winding machine.
//!
//! For shapes only, with none of those dependencies:
//!
//! ```toml
//! fernim = { version = "0.1", default-features = false }
//! ```
//!
//! Without `auto-register`, `#[scene]` still compiles but registers nothing;
//! use [`run_scenes`].
//!
//! Cargo unifies features across the dependency graph: if any crate in it
//! depends on fernim with `auto-register` on, it is on for every crate, and
//! `#[scene]` puts inventory's `unsafe` constructor in yours again.
//!
//! # What `#[scene]` accepts
//!
//! Exactly `fn name(sc: &mut Scene)`: one parameter, no generics, not
//! `async`, no return value. Anything else fails with
//! `#[scene] expects fn name(sc: &mut Scene)` pointing at the offending part:
//!
//! ```compile_fail
//! use fernim::prelude::*;
//!
//! #[scene]
//! fn no_params() {}
//! ```
//!
//! ```compile_fail
//! use fernim::prelude::*;
//!
//! #[scene]
//! async fn later(sc: &mut Scene) {}
//! ```
//!
//! # Items and animations of your own
//!
//! A struct with a drawing inside is an item with [`derive@Visual`]. What is drawn is its field
//! `root`, the only one, or the one with `#[visual(root)]`, and the others are yours:
//!
//! ```
//! use fernim::prelude::*;
//!
//! #[derive(Clone, Visual)]
//! struct Gear {
//!     root: VItem,
//!     teeth: usize,
//! }
//!
//! fn gear(teeth: usize) -> Gear {
//!     let tooth = |k: usize| {
//!         let tooth = Square(0.3).shift(RIGHT);
//!         tooth.rotate_about(TAU * k as f32 / teeth as f32, ORIGIN)
//!     };
//!     let teeth_around = Group((0..teeth).map(tooth));
//!     let root = vgroup![Circle(1.0), teeth_around];
//!     Gear { root, teeth }
//! }
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let small = gear(8).shift(LEFT).on(&mut sc);
//! sc.play(Create(small));
//! sc.play(small.anim().rotate(TAU / sc.get(small).teeth as f32));
//! ```
//!
//! An enum, or a struct that does not say what is drawn, does not compile:
//!
//! ```compile_fail
//! use fernim::prelude::*;
//!
//! #[derive(Clone, Visual)]
//! struct Pair {
//!     a: VItem,
//!     b: VItem,
//! }
//! ```
//!
//! ```compile_fail
//! use fernim::prelude::*;
//!
//! #[derive(Clone, Visual)]
//! enum Shape {
//!     Round(VItem),
//! }
//! ```
//!
//! An animation of your own implements [`Animation`](core::anim::Animation). For those that a
//! scene file can have, there are [`object!`] and [`animation!`].
//!
//! # Command line
//!
//! ```text
//! <your-binary> [SCENE] [-q preview|hd|fhd|uhd] [--fps N] [-s] [--msaa N]
//!                          [-o PATH | --output-dir DIR]
//! <your-binary> [SCENE] -p [--at SECONDS] [-q preview|hd|fhd|uhd] [--fps N] [--msaa N]
//!                          [--output-dir DIR] [--watch [--features LIST]]
//! <your-binary> [SCENE] --present [--slide N] [--screen N] [-q preview|hd|fhd|uhd] [--fps N]
//!                          [--msaa N] [--output-dir DIR] [--watch [--features LIST]]
//! <your-binary> -l
//! ```
//!
//! The output is `outputs/<program>/<scene>-1080p60.mp4`, with its own height and fps, or
//! `outputs/<program>/<scene>-1080p.png` with `-s`. `--output-dir`, or else the variable
//! `FERNIM_OUTPUT_DIR`, changes `outputs`, and `-o` the whole path. With `-p` or `--present`
//! there is only what `S` saves.
//!
//! The flags build the `SceneConfig` before the scene function runs, so
//! `--fps` changes what is recorded, not just how it is encoded.
//!
//! The progress of a video goes to stderr, with a bar if that is a terminal. Stdout only
//! gets `wrote <path>`, once the file is there.
//!
//! # Slides
//!
//! With `--present` the scene waits before each slide, which is where
//! [`sc.next_slide()`](core::scene::Scene::next_slide) is, and the keys → and ← go from one to
//! another. `--slide 3` starts before the third, and `--screen 2` fills the second screen. The rest
//! of the keys are in `fernim::slides`.
//!
//! # Preview
//!
//! With `-p` the scene plays in a window, from the start or from `--at`. Use it with
//! `--release`, or it may skip frames. The keys are in `fernim::player`. `-q preview` is
//! something else: an output size, 854x480.
//!
//! With `--watch`, saving the code builds it again, and a new window replaces the old one
//! at the same point of the scene, or of the slide with `--present`, when it shows its first frame. If the code does not
//! compile, or the scene panics before that frame, the old one stays. If it panics later
//! there is no window until the next save. The error is in the terminal. Closing the window
//! ends the program.
//!
//! It does not work on Windows, where cargo cannot replace a program that is running. A
//! scene that reads the standard input waits for ever, because the window listens there.
//!
//! It needs `cargo run`, and uses the same profile. It looks at the sources of the crate
//! and of its `path` dependencies, not at `Cargo.toml` nor at files that the scene opens
//! when it runs. A save made while that first `cargo run` still compiles is only noticed
//! with the next one. If it had `--features`, repeat them after `--`;
//! `--no-default-features` is not kept:
//!
//! ```text
//! cargo run --release --features extra -- intro -p --watch --features extra
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cli;
#[cfg(all(unix, feature = "player"))]
mod program;
mod progress;
#[cfg(feature = "text")]
pub mod recipes;
pub mod registry;
#[cfg(all(unix, feature = "player"))]
mod watch;

#[cfg(feature = "player")]
pub use cli::WatchError;
pub use cli::{RunError, run_scenes, run_with_args};
pub use fernim_core as core;
/// Objects in files. Only exists with the `files` feature (on by default).
#[cfg(feature = "files")]
pub mod file {
    #[doc(inline)]
    pub use fernim_core::file::*;

    /// A [`Registry`] with what this library draws: shapes, axes and images, and formulas, texts,
    /// numbers and SVGs if those features are on. It also has the objects and the animations of
    /// the program, if they are in [`object!`](crate::object) and
    /// [`animation!`](crate::animation) and the feature `auto-register` is on.
    ///
    /// # Panics
    ///
    /// If two of them have the same name, or an animation has a name with no `/`.
    #[track_caller]
    pub fn registry() -> Registry {
        #[allow(unused_mut)]
        let mut registry = Registry::new();
        #[cfg(feature = "text")]
        fernim_text::register(&mut registry);
        #[cfg(feature = "text")]
        crate::recipes::register(&mut registry);
        #[cfg(feature = "svg")]
        fernim_svg::register(&mut registry);
        #[cfg(feature = "audio")]
        fernim_audio::register(&mut registry);
        #[cfg(feature = "video")]
        fernim_video::register(&mut registry);
        #[cfg(feature = "fourier")]
        fernim_fourier::register(&mut registry);
        #[cfg(feature = "auto-register")]
        for own in inventory::iter::<crate::__private::Own> {
            (own.0)(&mut registry);
        }
        registry
    }
}
/// Sorting, trees, lists, stacks, mazes and searches in graphs. Only exists with the `algorithms` feature.
#[cfg(feature = "algorithms")]
pub use fernim_algorithms as algorithms;
/// Music, voices and short sounds. Only exists with the `audio` feature (on by default).
#[cfg(feature = "audio")]
pub use fernim_audio as audio;
/// DNA, inheritance, trees of life and plants. Only exists with the `bio` feature.
#[cfg(feature = "bio")]
pub use fernim_bio as bio;
/// Molecules, flat and in space, orbitals, reactions, atoms and the periodic table. Only exists with
/// the `chemistry` feature.
#[cfg(feature = "chemistry")]
pub use fernim_chemistry as chemistry;
/// Electric circuits and logic gates. Only exists with the `circuits` feature.
#[cfg(feature = "circuits")]
pub use fernim_circuits as circuits;
/// Differential equations, pendulums, springs and maps. Only exists with the `dynamics` feature.
#[cfg(feature = "dynamics")]
pub use fernim_dynamics as dynamics;
/// Figures drawn by vectors that turn, and their Fourier series. Only exists with the `fourier` feature.
#[cfg(feature = "fourier")]
pub use fernim_fourier as fourier;
/// Maps of the world and a globe. Only exists with the `geo` feature.
#[cfg(feature = "geo")]
pub use fernim_geo as geo;
pub use fernim_macros::{Visual, scene};
/// Collisions, rays of light and electric charges. Only exists with the `physics` feature.
#[cfg(feature = "physics")]
pub use fernim_physics as physics;
/// The window of `-p`. Only exists with the `player` feature (on by default).
#[cfg(feature = "player")]
pub use fernim_player as player;
pub use fernim_render as render;
/// A Rubik's cube that is turned with its moves. Only exists with the `rubik` feature.
#[cfg(feature = "rubik")]
pub use fernim_rubik as rubik;
/// The window of `--present`. Only exists with the `slides` feature (on by default).
#[cfg(feature = "slides")]
pub use fernim_slides as slides;
/// Distributions, histograms, curves through points, intervals of confidence, tests and a Galton board.
/// Only exists with the `stats` feature.
#[cfg(feature = "stats")]
pub use fernim_stats as stats;
/// SVG items. Only exists with the `svg` feature (on by default).
#[cfg(feature = "svg")]
pub use fernim_svg as svg;
/// Text and formulas. Only exists with the `text` feature (on by default).
#[cfg(feature = "text")]
pub use fernim_text as text;
/// Videos inside of a scene, with their sound. Only exists with the `video` feature (on by default).
#[cfg(feature = "video")]
pub use fernim_video as video;
/// Series of functions, their frequencies and the circles that draw them. Only exists with the `waves` feature.
#[cfg(feature = "waves")]
pub use fernim_waves as waves;
pub use registry::SceneDef;

/// Everything a scene file needs: the core prelude, plus [`scene`],
/// [`scenes!`](crate::scenes), [`derive@Visual`], [`SceneDef`] and
/// [`Inset`](struct@crate::core::scene::Inset).
///
/// The `text` feature adds `Tex`, `Text`, `Align`, `TextHandleExt`, `DecimalNumber`,
/// `DecimalAnimExt`, `Matrix`, `Table`, `Cell`, `TableHandleExt`, `BarChart`, `BarChartAnimExt`,
/// `BarChartHandleExt`, `Code`, `CodeTheme`, `CodeHandleExt`, `AxesTextExt`, `Axes3DTextExt`,
/// `NumberLineTextExt`, `PolarPlaneTextExt`, `ComplexPlaneTextExt`, `AddTextLetterByLetter`,
/// `RemoveTextLetterByLetter` and `TransformMatchingStrings`. The `svg` feature adds
/// `Svg`, `SvgItem` and `SvgHandleExt`. Both are on by default. `fourier`, which is not, adds the
/// methods of what is drawn by vectors.
///
/// What it leaves out, the errors and what is for items, animations and renderers of your own, is
/// in `core`, `text` and `svg`.
pub mod prelude {
    pub use crate::{SceneDef, Visual, scene, scenes};
    /// Only exists with the `audio` feature (on by default).
    #[cfg(feature = "audio")]
    pub use fernim_audio::{AddSound, SceneAudioExt, Sound};
    pub use fernim_core::prelude::*;
    pub use fernim_core::scene::Inset;
    /// The methods of what is drawn by vectors. Only exists with the `fourier` feature.
    #[cfg(feature = "fourier")]
    pub use fernim_fourier::{
        DrawingAnimExt, DrawingHandleExt, EpicyclesAnimExt, EpicyclesHandleExt,
    };
    /// Only exists with the `svg` feature (on by default).
    #[cfg(feature = "svg")]
    pub use fernim_svg::{Svg, SvgHandleExt, SvgItem};
    /// Only exists with the `text` feature (on by default).
    #[cfg(feature = "text")]
    pub use fernim_text::{
        AddTextLetterByLetter, Align, Axes3DTextExt, AxesTextExt, BarChart, BarChartAnimExt,
        BarChartHandleExt, Cell, Code, CodeHandleExt, CodeTheme, ComplexPlaneTextExt,
        DecimalAnimExt, DecimalNumber, Matrix, NumberLineTextExt, PolarPlaneTextExt,
        RemoveTextLetterByLetter, Table, TableHandleExt, Tex, Text, TextHandleExt,
        TransformMatchingStrings,
    };
    /// Only exists with the `video` feature (on by default).
    #[cfg(feature = "video")]
    pub use fernim_video::{Video, VideoHandleExt, VideoItem};
}

#[cfg(feature = "auto-register")]
inventory::collect!(SceneDef);

/// The scenes marked with [`scene`], sorted by name.
///
/// Only exists with the `auto-register` feature (on by default).
#[cfg(feature = "auto-register")]
pub fn registered_scenes() -> Vec<SceneDef> {
    let mut scenes: Vec<SceneDef> = inventory::iter::<SceneDef>.into_iter().copied().collect();
    scenes.sort_by_key(|d| d.name);
    scenes
}

/// Runs the command line over every scene marked with [`scene`].
///
/// Exits with status 1 and a message when none is registered. Only exists
/// with the `auto-register` feature (on by default); see [`run_scenes`].
#[cfg(feature = "auto-register")]
pub fn run() {
    run_scenes(&registered_scenes());
}

/// Lets each [`Object`](file::Object) be used as an item: added to a scene, animated, and placed
/// with `shift` and the like. And lets a file have it: [`file::registry`] knows it, with nothing
/// else to do.
///
/// ```
/// use fernim::file::{Object, SceneFile, registry};
/// use fernim::prelude::*;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Clone, Serialize, Deserialize)]
/// struct Eyes {
///     apart: f32,
/// }
///
/// impl Object for Eyes {
///     const NAME: &'static str = "docs/eyes";
///     type Item = VItem;
///     fn draw(&self) -> VItem {
///         vgroup![Dot(LEFT * self.apart), Dot(RIGHT * self.apart)]
///     }
/// }
/// fernim::object!(Eyes);
///
/// let mut file = SceneFile::new();
/// file.add("eyes", Eyes { apart: 1.0 }.shift(UP))?;
/// # let mut registry = registry();
/// # registry.object::<Eyes>(); // for when there is no `auto-register`
/// # let registry = || registry;
/// let eyes: VItem = file.open(&registry())?.get("eyes").unwrap();
/// assert_eq!(eyes.center(), UP);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// It does what [`scene`] does, so the same goes for it: see
/// [the crate](crate#why-run_scenes-exists). Without the feature `auto-register` a file needs
/// [`Registry::object`](file::Registry::object).
#[cfg(feature = "files")]
#[macro_export]
macro_rules! object {
    ($($t:ty),+ $(,)?) => {
        $crate::core::object!($($t),+);
        $($crate::__register_own!(object, $t);)+
    };
}

/// Lets a file have each [`SavedAnimation`](file::SavedAnimation), as [`object!`] does with
/// objects: `fernim::animation!(Hop);`.
///
/// Without the feature `auto-register` it does nothing, and a file needs
/// [`Registry::animation`](file::Registry::animation).
#[cfg(feature = "files")]
#[macro_export]
macro_rules! animation {
    ($($t:ty),+ $(,)?) => {
        $($crate::__register_own!(animation, $t);)+
    };
}

#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "auto-register")]
    pub use inventory;

    /// Adds an object or an animation of the program to a registry.
    #[cfg(all(feature = "auto-register", feature = "files"))]
    pub struct Own(pub fn(&mut crate::file::Registry));

    #[cfg(all(feature = "auto-register", feature = "files"))]
    inventory::collect!(Own);
}

/// Used by the expansion of [`object!`] and [`animation!`]; not part of the API.
#[doc(hidden)]
#[macro_export]
#[cfg(all(feature = "auto-register", feature = "files"))]
macro_rules! __register_own {
    ($how:ident, $t:ty) => {
        $crate::__private::inventory::submit! {
            $crate::__private::Own(|registry| {
                registry.$how::<$t>();
            })
        }
    };
}

/// Used by the expansion of [`object!`] and [`animation!`]; not part of the API.
#[doc(hidden)]
#[macro_export]
#[cfg(all(not(feature = "auto-register"), feature = "files"))]
macro_rules! __register_own {
    ($how:ident, $t:ty) => {};
}

/// Used by the expansion of [`scene`]; not part of the API.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "auto-register")]
macro_rules! __register_scene {
    ($f:ident) => {
        $crate::__private::inventory::submit! {
            $crate::SceneDef { name: stringify!($f), build: $f }
        }
    };
}

/// Used by the expansion of [`scene`]; not part of the API.
#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "auto-register"))]
macro_rules! __register_scene {
    ($f:ident) => {};
}
