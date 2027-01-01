# The guide of fernim

From the first scene to objects of your own. The [README](../README.md) has a shorter look at it.

- **To start**: [Requirements](#requirements) · [Using fernim in your project](#using-fernim-in-your-project) · [Running](#running) · [Preview](#preview) · [Registering scenes](#registering-scenes)
- **Objects**: [Items and animations](#items-and-animations) · [Text and formulas](#text-and-formulas) · [Blocks of code](#blocks-of-code) · [Titles, captions and steps](#titles-captions-and-steps)
- **Graphs**: [Axes and graphs](#axes-and-graphs) · [Vector fields](#vector-fields) · [Planes, braces and rectangles](#planes-braces-and-rectangles)
- **More objects**: [Shapes made of others, and other shapes](#shapes-made-of-others-and-other-shapes) · [Tables, networks and charts](#tables-networks-and-charts) · [Many at once](#many-at-once) · [Sound](#sound) · [Videos in a scene](#videos-in-a-scene)
- **Plugins**: [Differential equations, pendulums and maps](#differential-equations-pendulums-and-maps) · [Probability and statistics](#probability-and-statistics) · [The cube of Rubik](#the-cube-of-rubik) · [Molecules, atoms and reactions](#molecules-atoms-and-reactions) · [Sorting, structures, mazes and graphs](#sorting-structures-mazes-and-graphs) · [Circuits and logic gates](#circuits-and-logic-gates) · [Collisions, light and charges](#collisions-light-and-charges) · [Maps of the world](#maps-of-the-world) · [DNA, inheritance and plants](#dna-inheritance-and-plants) · [Waves and their frequencies](#waves-and-their-frequencies) · [Figures drawn by vectors](#figures-drawn-by-vectors)
- **Movement and looks**: [Moving, bending and highlighting](#moving-bending-and-highlighting) · [Camera](#camera) · [Gradients](#gradients)
- **3D**: [Surfaces](#surfaces) · [Lights](#lights) · [Axes in space](#axes-in-space) · [Lines, arrows and dots with a body](#lines-arrows-and-dots-with-a-body)
- **Images and effects**: [Shaders over the scene](#shaders-over-the-scene) · [Images and dots](#images-and-dots) · [Dots that shine](#dots-that-shine) · [SVG](#svg) · [Insets](#insets)
- **The rest**: [Slides](#slides) · [Saving scenes](#saving-scenes) · [Features and build time](#features-and-build-time) · [Flags](#flags)

## Requirements

A GPU with Vulkan (or Metal/DX12) and `ffmpeg` on the `PATH` for video,
built with libx264, or with libvpx-vp9 for WebM. PNG output (`-s`) and the preview (`-p`) do not need ffmpeg.

```sh
sudo dnf install ffmpeg      # Fedora: RPM Fusion's ffmpeg; Fedora's ffmpeg-free has no libx264
sudo apt install ffmpeg      # Debian, Ubuntu
brew install ffmpeg          # macOS
```

On Linux, the preview window works on Wayland and on X11. It loads their libraries, and
xkbcommon, when it opens; building it needs none of their development packages.

## Using fernim in your project

fernim is not on crates.io yet. Depend on it through git:

```toml
[dependencies]
fernim = { git = "https://github.com/thaleoo/fernim" }
```

or, with a local checkout, through the `fernim` directory inside it:

```toml
[dependencies]
fernim = { path = "path/to/checkout/fernim" }
```

## Running

```sh
cargo run -p fernim --example shapes -- --list
cargo run -p fernim --example shapes -- circle_to_square -q preview
cargo run -p fernim --example explicit -- -s
cargo run -p fernim --example formulas -- pythagoras -q hd
cargo run -p fernim --example graphs -- parabola -q hd
cargo run -p fernim --example log_axes -- powers -q hd
cargo run -p fernim --example planes -- vector -q hd
cargo run -p fernim --example polar_complex -- polar -q hd
cargo run -p fernim --example data -- formulas -q hd
cargo run -p fernim --example tables -- search -q hd
cargo run -p fernim --example combine -- venn -q hd
cargo run -p fernim --example camera -- space -q hd
cargo run --release -p fernim --example axes_3d -- waves -q hd
cargo run --release -p fernim --example arrows_3d -- normals -q hd
cargo run -p fernim --example motion -- paths -q hd
cargo run -p fernim --example svg -- -q hd
cargo run --release -p fernim --example glow -- light -q hd
cargo run -p fernim --example lesson -- -q hd
cargo run --release -p fernim --features fourier --example fourier -- pi -q hd
```

`examples/` has short scenes, each file about one thing, and `gallery/` has others to look at:

```sh
cargo run --release -p fernim --example letters -- -q hd
cargo run --release -p fernim --example lorenz -- -q hd
cargo run --release -p fernim --example globe -- -q hd
```

With a single scene the name can be left out. Each program, scene and quality has its own file:

```text
outputs/graphs/parabola-720p60.mp4
outputs/graphs/parabola-1080p60.mp4
outputs/graphs/parabola-1080p.png     the last frame, with -s
```

`--output-dir DIR` puts them in another directory instead of `outputs`, and so does the variable
`FERNIM_OUTPUT_DIR`, for all the times. `-o PATH` says the whole path, and then neither counts.

### GIF, and videos without background

```sh
cargo run --release -p fernim --example overlay -- turns -q preview --format gif
cargo run --release -p fernim --example overlay -- label -t                  # a .mov
cargo run --release -p fernim --example overlay -- label -t --format webm
```

`-t` leaves out the background of the scene, to put the video over another one:

| File | For | With `-t` |
| --- | --- | --- |
| `.mp4` | playing it, uploading it | cannot be |
| `.mov` | video editors | ProRes 4444; large |
| `.webm` | web pages | VP9 |
| `.gif` | where a video cannot be | each pixel is there or is not |
| `.png`, with `-s` | an image | as it is drawn |

With `-o` the extension says the kind of file. A GIF has 25 frames per second unless `--fps` says
another number, and at most 50. It has 256 colors and is much larger than a video: `-q preview`
is enough for most. It goes round for ever, without a cut if the scene ends as it starts.

## Preview

```sh
cargo run --release -p fernim --example motion -- paths -p
cargo run --release -p fernim --example motion -- paths -p --at 12.5
cargo run --release -p fernim --example motion -- paths -p --watch
```

`-p` plays the scene in a window and writes no file. `--at` starts at that second, and
`--watch` opens the window again when the code changes.

| Key | |
| --- | --- |
| Space | pause and resume; at the end, start again |
| ← → | one frame back or forward, and pause |
| Shift + ← → | the previous or next `play` or `wait` |
| Home, `R` | the first frame |
| End | the last frame |
| `L` | repeat, or stop repeating |
| `S` | save the frame to `outputs/<program>/<scene>-1080p-<frame>.png`, at the size of the scene |
| `F` | full screen |
| `M` | mute the sound, or let it be heard |
| Esc, `Q` | close |

Moving the mouse shows a bar with a mark at each `play` and `wait`. Click or drag on it to
go to a frame.

Frames that are not ready in time are skipped, so the scene lasts what it should. Use
`--release` for that: without it, two out of three frames of the examples took longer
than 1/60 s at 1080p, on the laptop of [Features and build time](#features-and-build-time).

`-q preview` has nothing to do with `-p`. It is an output size, 854x480.

### `--watch`

When a source file is saved, it builds again and opens a new window at the same point of
the scene, paused if the old one was. With `--present` it is the same point of the same slide. The old one closes when the new one shows its first
frame, or 2 s after it opens if it is hidden. If the code does not compile, or the scene
panics before that frame, the old window stays. If it panics later there is no window until
the next save. The error is in the terminal. Closing the window, or Ctrl-C in the terminal,
ends everything.

- It does not work on Windows, where cargo cannot replace a program that is running.
- It only works from `cargo run`, and builds with the same profile.
- It looks at the sources of your crate and of its `path` dependencies. A change in
  `Cargo.toml`, or in an image or SVG that the scene opens when it runs, is not noticed.
- Neither is a save made while the first `cargo run` still compiles, until the next save.
- A scene that reads the standard input waits for ever, because the window listens there.
- If `cargo run` had `--features`, repeat them after `--`. `--no-default-features` is not
  kept.

```sh
cargo run --release --features extra -- intro -p --watch --features extra
```

## Registering scenes

With `#[scene]`, the scene is found by `fernim::run()`:

```rust
use fernim::prelude::*;

#[scene]
fn intro(sc: &mut Scene) {
    sc.add(Circle(1.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
```

Or list them by hand with `run_scenes`:

```rust
use fernim::prelude::*;

fn intro(sc: &mut Scene) {
    sc.add(Circle(1.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run_scenes(scenes![intro]);
}
```

`run_scenes` exists because `#[scene]` uses `inventory`, which puts `unsafe`
constructors in your crate, and `#![forbid(unsafe_code)]` does not catch them.
To avoid them, turn off the `auto-register` feature; see
[Features and build time](#features-and-build-time).

## Items and animations

```rust
// Used once: the item is enough.
let name = Text("Shapes").to_edge(UP, 0.5);
sc.play(Write(name));

// Used several times: `.on(sc)` at the end.
let circle = Circle(1.0).fill(BLUE, 0.5).on(sc);
sc.play(Create(circle));
sc.play(Transform(circle, Triangle(2.0)));
sc.play((circle.anim().shift(LEFT * 3.0), FadeIn(Square(1.0))).duration(2.0));
```

`Circle(1.0)` is `Circle::new(1.0)`. Every item and animation of the prelude that has a
`new` can be written both ways.

**Once, or several times.** An animation keeps the item that it is given, and adds it to
the scene when its `play` begins. Using the variable again does not compile. With
`.on(sc)` the item is added there, hidden, and the variable is its handle, which can be
used any number of times. `.on(sc)` is `sc.add_hidden(..)`. The compiler suggests
`.clone()` instead, but a clone is another item: a second circle. `sc.add(item)` gives a
handle too, and shows the item from the start.

**Together, or one after another.** The animations of a tuple start together, and also those of an
array or a `Vec`: `sc.play(dots.map(|dot| dot.anim().shift(UP)))`. Those of `Succession((a, b))` go
one after another. After any of them, `.rate(linear)` sets the rate of each animation, and
`.duration(2.0)` is how long the whole lasts: what is inside is stretched or shortened in
proportion. So in a tuple, what is shorter than the longest one ends before the whole, also if it
was given that same duration: 0.6 s next to 1 s, in a tuple of 0.6 s, end at 0.36 s.

**Colors.** `BLUE`, `TEAL`, `GREEN`, `YELLOW`, `ORANGE`, `RED`, `MAROON`, `PINK`, `PURPLE` and
`GRAY` have five each, from light to dark: `BLUE_A`, `BLUE_B`, `BLUE`, `BLUE_D` and `BLUE_E`. There
are also `WHITE`, `BLACK` and `BACKGROUND`. Where a color goes, its text does too:
`.color("#58c4dd")`, `.fill("#fff", 0.5)`. One that is wrong panics with your line.
`Color::from_hex` returns the error instead.

**One thing of the style.** `fill` and `stroke` set two things of a shape. `color`,
`fill_opacity` and `stroke_width` set one and leave the rest. With `fill_opacity` alone, the
fill has the color of the stroke.

**Placing.** `move_to`, `shift`, `scale`, `rotate`, `to_edge`, `next_to`, `align_to` and
`arrange` place an item as it is described: they take it and give it back. They go before or
after its style (`color`, `fill`, `stroke`, `opacity`, ...), and before `pin` and `attach`. What
only one shape has, such as the `radius` of a dot, goes first. `scale`, `rotate` and `stretch`
are around the center of the item, and `scale_about` and `rotate_about` around a point. A point
of the plane can be `(x, y)`, but `shift` takes a vector, such as `LEFT * 2.0`.

**An item is a place too.** What takes a point in an animation takes an item for its center, or an
edge of one, where they are when the `play` begins: `dot.anim().move_to(square)`,
`.move_to(square.edge(UR))`, `.rotate_about(PI, square)`, `GrowFromPoint(dot, square)`. And
`Dot(ORIGIN).move_to(square)` makes one there. `square.edge(UR)` and `square.center()` also serve to
follow the item: `cam.anim().follow(square.edge(UP))`, or `cx.at(&corner)` in an updater.

`next_to(near, direction, buff)` puts an item next to a point, a `&item`, a handle or some
coordinates. Next to a point or a `&item`, it is written where the others are. Next to a
handle or coordinates, or on them with `move_to`, it goes last, after `.color(..)`, `.fixed()` and
the rest, with only
`.on(sc)` behind it, and is not combined with `.pin(..)`. There the item is placed when it
is added: by `.on(sc)`, or when the `play` that takes it begins. To go where something ends
up, use a separate `play`. For a label that also follows its point, there is `sc.pin`:

```rust
let label = Tex("P")
    .color(YELLOW)
    .next_to(axes.at(2.0, 4.0), UP, 0.2)
    .on(sc);
sc.pin(label, axes.at(2.0, 4.0));
```

`to_edge(UL, 0.4)` goes to the edges of the video that there is, also if it is vertical. An item
that is not in a scene yet does not know which they are, so until then `left()` and the like
say where it is in a 16:9 one. For the edges of another rectangle there is `to_edge_of`.

### Changing an item

```rust
let square = Square(1.0).color(BLUE).fill_opacity(0.5).on(sc);
let dots = [LEFT, RIGHT].map(|p| Dot(p * 4.0).on(sc));
sc.play(FadeIn((square, dots[0], dots[1]))); // or an array, or a `Vec`
sc.play(square.anim().shift(UP).rotate(PI / 4.0).opacity(0.3));
sc.play(square.anim().next_to(dots[0], RIGHT, 0.5).fit_width(2.0));
sc.play(square.anim().to(|s| {
    let width = s.width(); // what depends on how it is
    s.fit_height(width / 2.0);
}));
sc.play(FadeOut(dots).duration(0.5));
```

**Several at once.** What only needs items takes one, or several of any type in a tuple, an array or
a `Vec`: `FadeIn`, `FadeOut`, `Create`, `Uncreate`, `Write`, `DrawBorderThenFill`, `Restore`, those
that begin with `GrowFrom`, and `Indicate` and the other highlights. `duration` and `rate` are for
all of them. For what only one kind has, make them one by one:
`sc.play([a, b].map(|x| Flash(x).color(RED)))`. `sc.save`, `sc.show` and `sc.remove` take several
too.

**`.anim()`.** Its methods have the names of those that place an item and give it its style. Each one starts from
what the one before leaves, and they all go on at the same time. So `rotate(PI)` turns, and
does not go through the middle. `to` is for what has no method: its function changes a copy
of the item, and the points go to it in a straight line.

**In place.** `sc.set(x, |v| ..)`, `sc.always(x, |v, cx| ..)` and `to` give a `&mut`, so there
`v.shift(UP);` or `v.color(RED);` changes the item, be it a circle, a text or some axes. A
`VItem` in a variable, or in `v.children[0]`, is taken and given back instead: there it is
`v.children[0].root_mut().shift(UP);`. Without `root_mut()`
the compiler gives an error or a warning.

### Items of your own

A struct with a drawing in its field `root` is an item with `#[derive(Visual)]`:

```rust
#[derive(Clone, Visual)]
struct Eye {
    root: VItem,
    radius: f32,
}

#[allow(non_snake_case)] // to write it as those of fernim
fn Eye(radius: f32) -> Eye {
    let root = vgroup![Dot(ORIGIN), Circle(radius)];
    Eye { root, radius }
}
```

`Eye(0.5).shift(LEFT)` is placed, added and animated as a circle is, and `sc.get(eye).radius` is
still there. What is drawn may be in a field with another name, `#[visual(root)] face: VItem`, and
be another item, such as a `Tex`. For a scene file to have it with its parameters, there is
[`object!`](#only-some-objects).

The snippets of [`editors`](../editors) write that and ten other things in VS Code and Zed, such as
an animation of your own, a scene or a `Redraw`.

### Going back

`sc.save(..)` keeps how an item is, and `Restore` takes it back there, whatever has happened to it:

```rust
let cam = sc.camera();
sc.save((square, cam));
sc.play(square.anim().shift(RIGHT * 3.0).scale(2.0).color(RED));
sc.play(cam.anim().zoom(3.0).move_to(RIGHT * 3.0));
sc.play(Restore((square, cam)).duration(2.0)); // as they were
```

It works for anything: shapes, formulas, axes with their ranges, trackers and the camera. Each item
keeps the last time that it was saved, and can be restored as many times as wanted. `Restore` takes
one of them or several.

### What goes on by itself

```rust
let x = sc.add(ValueTracker(-5.0));
sc.add(Redraw(move |cx| {
    let x = cx.value(x);
    vgroup![Circle(1.0), Line(ORIGIN, UP)]
        .rotate(-x)
        .shift(RIGHT * x)
}));
sc.play(x.run(2.0)); // in 1 s it is at 2 units per second
sc.wait(1.0); // here it goes on
sc.play(Write(Text("It rolls").to_edge(UP, 0.5))); // and here
sc.play(x.run_until(5.0)); // it slows down in the last second, and stops there
```

`x.run(speed)` is the change of speed, and then the value goes on through every `play` and
`wait` until the next one. `run(0.0)` stops it. `run(1.0).until(3.0)` gets to 3 just at that
speed, and goes on.

For a [figure drawn by vectors](#figures-drawn-by-vectors) and for the [camera](#camera) they are
`g.spin(0.3)`, in turns per second, and `g.spin_until(1.0)`.

Meanwhile anything else can be animated, also of the same item. What gives it another value,
such as `value` or `turn`, panics: stop it before.

## Text and formulas

`Text` takes [Typst](https://typst.app) markup and `Tex` takes Typst math.
Typst is compiled into your program: there is no LaTeX to install.

```rust
use fernim::prelude::*;

#[scene]
fn square_of_a_sum(sc: &mut Scene) {
    let colors = [("a", BLUE), ("b", RED)];
    let a = Tex("(a + b)^2").t2c(colors).on(sc);
    let b = Tex("a^2 + 2 a b + b^2").t2c(colors).on(sc);
    sc.play(Write(a));
    sc.play(TransformMatchingStrings(a, b));
    sc.play(Indicate(b.select("2 a b")));
    sc.wait(1.0);
}
```

`TransformMatchingStrings` moves the symbols both formulas share and fades
the rest. `DecimalNumber` is a number that counts, by itself or following a
`ValueTracker`; it does not run Typst again for each value.

`AddTextLetterByLetter` types a text and `RemoveTextLetterByLetter` erases it, with a cursor or
without it:

```rust
let command = Text("cargo run").on(sc);
sc.play(AddTextLetterByLetter(command).blinks(2)); // the cursor stays and blinks twice
sc.play(RemoveTextLetterByLetter(command).cursor());
```

A mistake in the source panics with Typst's message and the line it is in.
`try_new` returns a `Result` instead.

### Coming from LaTeX

| LaTeX | Typst |
| --- | --- |
| `x^{2n}`, `a_{ij}` | `x^(2n)`, `a_(i j)` |
| `\frac{a}{b}` | `a/b` or `frac(a, b)` |
| `\sqrt{x}`, `\sqrt[3]{x}` | `sqrt(x)`, `root(3, x)` |
| `\alpha`, `\pi`, `\Omega` | `alpha`, `pi`, `Omega` |
| `\sum_{i=0}^{n} x_i` | `sum_(i=0)^n x_i` |
| `\int_0^1 f(x)\,dx` | `integral_0^1 f(x) dif x` |
| `\lim_{x \to \infty}` | `lim_(x -> oo)` |
| `\leq`, `\neq`, `\cdot`, `\times` | `<=`, `!=`, `dot`, `times` |
| `\vec{v}`, `\hat{x}`, `\mathbf{A}` | `arrow(v)`, `hat(x)`, `upright(bold(A))` |
| `\mathbb{R}` | `RR` |
| `\text{if } x > 0` | `"if" x > 0` |
| `\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}` | `mat(1, 2; 3, 4)` |
| `\left( \frac{a}{b} \right)` | `(a/b)` |

Letters written together are one name, so `ab` is an error: write `a b`. The
rest is in the [Typst math reference](https://typst.app/docs/reference/math/).

### Selecting parts

`select` finds a part by its source text. There is nothing to mark beforehand,
unlike with Manim's `isolate`:

```rust
let f = sc.add(Tex("e^(i pi) + 1 = 0"));
let i = f.select("i"); // the lone i, not the one in `pi`
let exponent = f.select("i pi");
sc.play(exponent.anim().color(YELLOW));
```

It returns every occurrence; `select_nth` picks one. `^`, `_` and the
parentheses that only group draw nothing, so they select nothing. When a
symbol has no source text of its own, such as the bars of `abs(x)`,
`f.glyphs(0..1)` picks by position.

A selection is looked up each time it is used; `sc.get` needs `sc.resolve` on
it first. After `sc.set` with a new source, it goes by the new source.

A `Transform` changes the drawing but not the source, so a later selection
still goes by the old text: once `a + b` has turned into `b + a`,
`select("a")` gives the `b`, and if the number of pieces changed, using it
panics. `sc.resolve` before the `Transform` keeps positions, not symbols. To
follow the symbols, use `TransformMatchingStrings` or `ReplacementTransform`
and select on the target.

### Fonts

New Computer Modern (the default, for text and math), Libertinus Serif and
DejaVu Sans Mono are inside the binary. `.font("Name")` with another family
looks for it among the installed fonts, and it is an error if it is not there.

Nothing is downloaded, and Typst cannot read files: `#import "@preview/..."`
and `#image("...")` are errors.

## Blocks of code

`Code` is a block of code with the colors of its language, on a panel:

```rust
let source = "
    fn double(x: i32) -> i32 {
        x * 2
    }
";
let code = Code(source).line_numbers().to_edge(LEFT, 0.5).on(sc);
sc.play(code.type_in()); // letter by letter, with a cursor
sc.play(code.focus(2)); // a band goes behind the line, and the rest is dimmed
sc.play(code.edit().replace(2, "    x + x"));
sc.play(code.edit().insert_after(2, "    // the same"));
sc.play(code.unfocus());
```

What all the lines are indented is left out. Lines count from 1, and where one goes, several
can go too: `code.focus(2..=3)`. In a row, `focus` takes the band from some lines to others, so
it can follow a program while something else shows what it does: the example `code` has a
tutorial and an algorithm made like that.

`edit` has `insert_after`, `replace` and `remove`, one after another in the same animation, and
`to` for another code. The words that stay go to their new places, and the panel grows if it has
to. `.room(40, 10)` makes it large enough from the start, in columns and lines.

`code.line(2)` and `code.find("x")` are parts of it, for `Indicate`, `color` and the like.

It is Rust unless `.language("python")` says another one. `.theme(CodeTheme::light())` is for
light backgrounds, and each color of a `CodeTheme` can be changed.

## Titles, captions and steps

`fernim::recipes` has what most lessons repeat. It needs the `text` feature, and its names
are very common, so it has a `use` of its own:

```rust
use fernim::prelude::*;
use fernim::recipes::*;

#[scene]
fn derivative(sc: &mut Scene) {
    let title = Title("The derivative").on(sc);
    let axes = Axes().size(9.0, 4.4).on(sc); // leaves room for the title
    sc.play((Write(title), Create(axes)));
    sc.play(FadeIn(Caption("The $x$ and the $y$ axes", axes)));

    // all but the title, which is the same variable with other words
    sc.play((Clear().keep(title), title.retitle("How to find it")));
    let steps = Steps(["Take two points", "Bring them closer"]).on(sc);
    sc.play(steps.step(1));
    sc.play(steps.step(2));
}
```

| | |
| --- | --- |
| `Title("..")` | at the top of the frame, or at another side with `.side(UL)` |
| `Subtitle("..", title)` | under that title |
| `Caption("..", figure)` | under a figure, or on another side with `.side(UP)` |
| `text.retitle("..")` | other words for a title, a caption or any `Text` |
| `Steps([..])`, `steps.step(n)` | a numbered list, and its first `n` steps in sight |
| `Subtitles(voice.spoken())` | what a [voice](#sound) says, at the foot, each line in its time |
| `Clear()` | fades out all that is in sight, but for what it `.keep(..)`s |

Titles and subtitles stay on the screen when the camera moves. Texts that do not fit
between the sides of the frame wrap, also in a vertical video. But a title does not push
what is under it, and `Axes()` without a `size` reaches it.

The command line has no vertical size: for one, make the scene with
`Scene::new(SceneConfig { width: 1080, height: 1920, ..SceneConfig::default() })` and give
what its `finish()` returns to `fernim::render::render_video`.

The font, the colors, the sizes and the margin of all of them come from the theme of the
scene. To use one in several scenes, write a function:

```rust
fn paper() -> Theme {
    Theme()
        .font("Libertinus Serif")
        .color(BLACK)
        .muted(GRAY)
        .accent(RED)
        .background(WHITE)
}
```

`sc.set_theme(paper())` applies to what is added after it, except the background, which is
that of the whole video. The theme is only for these texts: on a light background, give a color
to the axes and the rest.

`cargo run -p fernim --example lesson` is a whole lesson.

## Axes and graphs

```rust
use fernim::prelude::*;

#[scene]
fn parabola(sc: &mut Scene) {
    let axes = Axes()
        .x_range(-3.0..=3.0, 1.0) // with a tick at each unit
        .y_range(0.0..=9.0, 3.0)
        .size(8.0, 5.0)
        .numbers()
        .labels("x", "f(x)")
        .on(sc);
    let curve = axes.plot(|x| x * x).stroke(BLUE, 4.0).on(sc);
    let dot = Dot(ORIGIN).pin(axes.at(2.0, 4.0)).on(sc);
    sc.play(Create(axes));
    sc.play((Create(curve), FadeIn(dot)));

    // The curve and the dot follow the axes...
    sc.play(
        axes.anim()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(0.0..=16.0, 4.0),
    );
    // ...and can still change on their own.
    sc.play((
        curve.anim().color(RED),
        dot.anim().move_to(axes.at(3.0, 9.0)),
    ));
}
```

What happens to the scene goes through `sc`: `add`, `play`, `wait`, `remove`,
`set`. Everything else comes from the object or its handle: `axes.plot(..)`,
`axes.at(..)`, `formula.select("x")`. Those do nothing by themselves: they
describe something, which is looked up when it gets to `.on(sc)`, `sc.add` or `sc.play`.

`NumberLine` works in the same way, with `range`, `label` and `line.at(x)`.
`axes.x_axis()`, `axes.y_axis()` and `axes.part(..)` pick pieces to animate on
their own.

### Logarithmic axes

`x_log()` and `y_log()` make an axis logarithmic. Its range still has the numbers that are seen,
and the step says how many powers there are from a tick to the next:

```rust
let axes = Axes()
    .x_log()
    .y_log()
    .x_range(1.0..=100.0, 1.0) // 1, 10, 100
    .y_range(1.0..=1e6, 2.0) // 1, 100, 10,000, 1,000,000
    .faded_lines(1) // a grid with lines at 2, 3... 9 too
    .numbers()
    .on(sc);
let cube = axes.plot(|x| x.powi(3)).on(sc); // a straight line
sc.play(axes.anim().x_range(0.01..=100.0, 1.0));
```

`x_log_base(2.0)` has ticks at 1, 2, 4, 8... Curves, areas, tangents, fields and what is pinned or
attached work as on other axes. 0 and negative numbers are nowhere on a logarithmic one: a curve has
a gap there, and a range with them is an error. `NumberLine().log()` and `Axes3D().z_log()` are the
same.

### Following the axes

What `axes.plot(..)`, `area`, `riemann`, `tangent` and the rest give is
attached to the axes when it is added. Other items can be linked too:

| | |
| --- | --- |
| `x.attach(axes)` | is deformed with the axes, for shapes |
| `x.pin(axes.at(2.0, 4.0))` | only moves with that coordinate, for dots and labels; it is placed there. `Dot(axes.at(2.0, 4.0))` is the same for a dot |
| `sc.attach(h, axes)`, `sc.pin(h, axes.at(2.0, 4.0))` | the same for an item that is already in the scene, without moving it: a label keeps its distance to the point |
| `sc.detach(h)` | lets it go where it is |

The link is applied after the item's own animations, so both can go in the same
`play`. A curve covers the x range of the axes, and its function is sampled
again when the range changes, unless the curve was scaled, rotated or turned
into something else: then it is only stretched.

`move_to(axes.at(..))` takes the point an item is pinned by to those
coordinates, so a dot and its label move alike. `move_to` with a point of the
scene moves its center.

For something that is different in every frame, such as a tangent that goes
along a curve, use `Redraw` with the axes of that frame:

```rust
let x = sc.add(ValueTracker(-2.0));
let line = Redraw(move |cx| {
    let x = cx.value(x);
    cx.get(axes).tangent(f32::sin, x).stroke(YELLOW, 4.0)
})
.on(sc);
sc.play(Create(line));
sc.play(x.anim().value(2.0));
sc.play(FadeOut(line));
```

It is not drawn again while an animation of its own lasts, so `Create` and `FadeOut` are
seen, and it goes on as soon as they end. `sc.always(x, |x, cx| ..)` changes an item at every
instant instead of drawing it again. Both are closures. [With a formula](#what-follows-a-formula)
the same can be written as text, and saved.

### Formulas and rates as text

A closure can only be called. A formula and a rate written as text can also be shown, changed
by someone who does not write Rust, and saved:

```rust
let curve = axes.plot_expr("x^2/2 - 2").stroke(YELLOW, 5.0).on(sc);
sc.play(Create(curve).rate(ease_out_bounce));
assert_eq!(sc.get(curve).expr().unwrap().as_str(), "x^2/2 - 2");

let rate = squish(smooth, 0.3, 0.7);
assert_eq!(rate.name(), Some("squish(smooth, 0.3, 0.7)"));
assert!(Rate::named("squish(smooth, 0.3, 0.7)").is_ok());
assert_eq!(Rate::from(there_and_back).name(), Some("there_and_back"));
sc.play(curve.anim().shift(UP).rate(rate));
```

**Formulas.** `plot_expr` draws the same curve as `plot`, on any `Axes` or `NumberPlane`. The
variable is `x`. There are `+ - * / ^`, `pi`, `tau` and `e`, and `sin`, `sqrt`, `ln`, `abs`,
`max` and [the rest](../fernim-core/src/math/expr.rs), with angles in radians. The `*` can be
left out, as in `2x` or `x sin(x)`. `log` is an error, because it may be base 10 or natural:
write `log10` or `ln`. Most formulas are also what `Tex` takes, so the same text can be the
label of its curve.

A mistake panics with the place. `Expr::parse` returns a `Result` instead, and what it gives
can go to `plot_expr`:

```text
cannot read the formula: there is no `sen`; did you mean `sin`?
  2 sen(x)
    ^^^
```

Areas, tangents and the others take a text too: `area_expr`, `area_between_expr`, `riemann_expr`,
`tangent_expr` and `secant_expr`, as in `axes.area_expr("x^2", 0.0..=2.0)`.

**Rates.** One made from a function of fernim knows its name, with its arguments if it has them,
and `Rate::named` goes back from the name. `squish` and `not_quite_there` take any other rate, as
in `squish(wiggle(3.0), 0.5, 1.0)`. For a function of your own, `Rate::new(f).with_name("mine/late")`
sets what `name()` says, but only your program can go back from that.

`cargo run -p fernim --example data -- --list` has a scene of each.

### What follows a formula

`live` makes something of an item be what a formula gives, at every instant:

```rust
let radius = sc.add(ValueTracker(1.0));
sc.name(radius, "r"); // the name that the formulas know
sc.name(axes, "axes");

let circle = Circle(1.0).color(BLUE).live("radius", "2 r").on(sc);
let height = Line(ORIGIN, UP)
    .live("start", "axes(r, 0)")
    .live("end", "axes(r, r^2)")
    .on(sc);
let area = DecimalNumber(0.0)
    .live("value", "pi (2 r)^2")
    .live("move_to", "axes(r, r^2) + 0.4 UP");
sc.play((Create(circle), Create(height), FadeIn(area)));

let dot = sc.add(Dot(ORIGIN));
sc.live(dot, "move_to", "axes(r, r^2)"); // one that is in the scene already
sc.play(radius.anim().value(1.5));
sc.clear_updaters(dot); // it stays there
```

The first text is what changes. It can be:

- **A parameter** of what draws the item, with the name that it has in a [file](#saving-scenes):
  `radius` of a `Circle`, `width` and `height` of a `Rectangle`, `start` and `end` of a `Line`,
  `value` of a `DecimalNumber`, or `stroke.width`. Those of a
  [object of your own](#only-some-objects) too, with nothing else to write.
- **A step** of `anim()`, which is done to the item as it is drawn: `move_to`, `shift`, `rotate`,
  `scale`, `opacity`, `next_to`. If it takes several values, they go with commas:
  `.live("next_to", "dot.top, UP, 0.2")`.

The curves of `plot_expr`, the areas, the tangents and the lines to the axes have parameters too.
They are drawn on the axes as they are at each instant:

```rust
let x = sc.add(ValueTracker(0.0));
sc.name(x, "a");
let area = axes.area_expr("x^2", 0.0..=1.0).live("to", "a").on(sc);
let tangent = axes.tangent_expr("x^2", 0.0).live("x", "a").on(sc);
let height = axes
    .vertical_line(0.0, 0.0)
    .live("x", "a")
    .live("y", "a^2")
    .on(sc);
sc.play((x.anim().value(1.5), axes.anim().x_range(-1.0..=4.0, 1.0)));
```

The parameters are the `from` and `to` of an area and of rectangles, their `count`, the `domain` of a
curve, `x` and `length` of a tangent, `x1` and `x2` of a secant, and `x` and `y` of a line to an axis.

A formula has all that one of `plot_expr` has, but for its `x`, and also:

- The name that `sc.name(..)` gave to an item before: the value of a `ValueTracker` or a
  `DecimalNumber`, or the center of what is drawn.
- `dot.x`, `y`, `z`, `width`, `height`, `center`, `top`, `bottom`, `left` and `right`, and `start`
  and `end` of a line.
- `axes(x, x^2)`, with no space before the parenthesis: where those coordinates are now.
- `t`, the seconds since it was added.
- Points, `(1, 2)`, `UP` and the others, which are added and multiplied by numbers.

`x.live(..)` is as a `Redraw`: it makes way for the animations of the item. `sc.live(x, ..)` is as
`sc.always`: it goes on during them, and it takes only steps. The camera has it too:
`sc.live(sc.camera(), "zoom", "1 + 0.1 t")`. What is wrong panics when the item is added, and says
where, as with `plot_expr`.

What needs more than numbers, such as a brace around an item that grows or a curve with a
parameter inside, as `sin(k x)`, is still a `Redraw`.

### Coming from Manim

| Manim | fernim |
| --- | --- |
| `self.play(FadeOut(a, b))` | `sc.play(FadeOut((a, b)))` |
| `self.play(a.animate.next_to(b, RIGHT))` | `sc.play(a.anim().next_to(b, RIGHT, 0.25))` |
| `always_redraw(lambda: ...)` | `Redraw(move \|cx\| ...)` |
| `VGroup(a, b).arrange(RIGHT, buff=0.5)` | `vgroup![a, b].arrange(RIGHT, 0.5)` |
| `VGroup(*items).arrange_in_grid(cols=10, buff=0.2)` | `Group(items).arrange_in_grid(10, 0.2)` |
| `LaggedStartMap(FadeIn, group, lag_ratio=0.05)` | `LaggedStartMap(FadeIn, group, 0.05)` |
| `group.animate.apply_complex_function(np.exp)` | `group.anim().apply_complex_fn(\|z\| z.exp())` |
| `manim -t scene.py`, `manim --format gif scene.py` | `-t`, `--format gif` |
| `self.add_sound("a.wav", gain=-6)` | `sc.add_sound(Sound::open("a.wav")?.volume(0.5))` |
| `with self.voiceover("..") as tracker:` of manim-voiceover | `sc.narrate(voice.says(".."), \|sc, voice\| ..)`, with a voice in a file |
| `self.next_section("name")` | `sc.next_slide().name("name")` |
| `Axes([-3, 3, 1], [0, 9, 3], x_length=8, y_length=5)` | `Axes().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0).size(8.0, 5.0)` |
| `axes.add_coordinates()`, `axes.get_axis_labels("x", "y")` | `.numbers()`, `.labels("x", "y")` |
| `NumberPlane()` | `NumberPlane()` |
| `Axes3D()`, `axes.plot_surface(f, colorscale=[BLUE, GREEN])` | `Axes3D()`, `axes.plot_surface(f).colorscale([BLUE, GREEN])` |
| `Line3D(a, b, thickness=0.02)`, `Dot3D([1, 2, 3])` | `Line3D(a, b).radius(0.02)`, `Dot3D((1.0, 2.0, 3.0))` |
| `GlowDot([1, 2, 0], radius=0.2, glow_factor=2)` of ManimGL | `GlowDot((1.0, 2.0)).radius(0.2).glow_factor(2.0)`: the light falls in another way |
| `Arrow3D(a, b, thickness=0.02, height=0.3, base_radius=0.08)` | `Arrow3D(a, b).radius(0.02).tip_size(0.3, 0.16)` |
| `self.set_camera_orientation(phi=1.2, theta=0.5)`, `self.move_camera(phi=1.2, theta=0.5)` | `sc.set_camera(Camera::default().orbit(theta, phi))`, `sc.play(sc.camera().anim().orbit(theta, phi))` |
| `ArrowVectorField(f)`, `StreamLines(f)`, `lines.start_animation(flow_speed=1)` | `axes.vector_field(f)`, `axes.stream_lines(f)`, `sc.play(lines.flow(1.0))` |
| `PhaseFlow(f, mob, virtual_time=3, run_time=3)` | `axes.phase_flow(mob, f).duration(3.0)` |
| `self.begin_ambient_camera_rotation(rate=0.6)`, `self.stop_ambient_camera_rotation()` | `sc.play(sc.camera().spin(0.1))`, `sc.play(sc.camera().spin(0.0))`: in turns per second, not radians |
| `mob.save_state()`, `self.play(Restore(mob))` | `sc.save(mob)`, `sc.play(Restore(mob))` |
| `PolarPlane(radius_max=3)`, `plane.plot_polar_graph(f)`, `plane.pr2pt(1, PI)` | `PolarPlane().radius(3.0)`, `plane.plot(f)`, `plane.at(1.0, PI)` |
| `ComplexPlane()`, `plane.n2p(1 + 2j)` | `ComplexPlane()`, `plane.at(Complex::new(1.0, 2.0))` |
| `FadeIn(x, shift=UP, scale=0.5)`, `FadeOut(x, shift=DOWN)` | `FadeIn(x).shift(UP).scale(0.5)`, `FadeOut(x).shift(DOWN)` |
| `Swap(a, b)`, `CyclicReplace(a, b, c)` | `Swap(a, b)`, `Cycle((a, b, c))` |
| `TransformMatchingShapes(a, b)`, `FadeTransform(a, b)`, `TransformFromCopy(a, b)` | the same |
| `TypeWithCursor(text, cursor)`, `UntypeWithCursor(text, cursor)` | `AddTextLetterByLetter(text).cursor()`, `RemoveTextLetterByLetter(text).cursor()` |
| `Blink(x, blinks=2)`, `Succession(a, Add(x), b)` | `Blink(x).times(2)`, `Succession((a, Add(x), b))` |
| `Wiggle(x)`, `Broadcast(Circle(2), focal_point=p)` | `Wiggle(x)`, `Broadcast::at(p)`, or `Broadcast(x)` from an item |
| `ChangeSpeed(anim, speedinfo={0.3: 1, 0.5: 0.2})` | `ChangeSpeed(anim, [(0.3, 1.0), (0.5, 0.2)])` |
| `a.animate.match_style(b)` | `a.anim().match_style(b)` |
| `Union(a, b)`, `Intersection(a, b)`, `Difference(a, b)`, `Exclusion(a, b)` | the same |
| `ImplicitFunction(f, x_range=[-2, 2])`, `axes.plot_implicit_curve(f)` | `ImplicitFunction(f).x_range(-2.0..=2.0)`, `axes.plot_implicit(f)` |
| `CurvedArrow(a, b, angle=PI/2)`, `CurvedDoubleArrow(a, b)`, `DoubleArrow(a, b)` | `CurvedArrow(a, b, PI / 2.0)`, `CurvedDoubleArrow(a, b, PI / 2.0)`, `DoubleArrow(a, b)` |
| `Star(5, outer_radius=2, inner_radius=1)` | `Star(5, 2.0).inner_radius(1.0)` |
| `Polyhedron(vertices, faces)`, `Icosahedron(edge_length=2)` | `Polyhedron(vertices, faces)`, `Icosahedron(2.0)` |
| `Matrix([[1, 2], [3, 4]])`, `m.get_rows()[0]`, `m.get_entries()[2]` | `Matrix([[1, 2], [3, 4]])`, `m.row(0)`, `m.cell(1, 0)` |
| `Table([["a", "b"]], include_outer_lines=True)`, `t.get_cell((1, 2))` | `Table([["a", "b"]]).border()`, `t.cell(0, 1)` |
| `Graph([1, 2], [(1, 2)], layout="tree", root_vertex=1)`, `g.vertices[1]`, `g.edges[(1, 2)]` | `Network(2, [(0, 1)]).layout(Layout::Tree(0))`, `g.vertex(0)`, `g.edge_between(0, 1)` |
| `DiGraph(..)`, `g.animate.change_layout("spring")` | `Network(..).directed()`, `g.anim().layout(Layout::Spring)` |
| `BarChart([1, 2], bar_names=["a", "b"], y_range=[0, 5, 1])`, `c.animate.change_bar_values([2, 3])` | `BarChart([1.0, 2.0]).names(["a", "b"]).range(0.0..=5.0, 1.0)`, `c.anim().values([2.0, 3.0])` |
| `ManimBanner()`, `banner.create()`, `banner.expand()` | `FernimBanner()`, `Create(banner)`, `banner.anim().expand()` |
| `Angle(Line(v, a), Line(v, b), radius=0.5)`, `RightAngle(..)` | `Angle(a, v, b).radius(0.5)`, `RightAngle(a, v, b)` |
| `NumberPlane(faded_line_ratio=2)` | `NumberPlane().faded_lines(1)` |
| `NumberPlane(background_line_style={"stroke_color": TEAL, "stroke_width": 1})` | `NumberPlane().grid_stroke(TEAL, 1.0)` |
| `axes.c2p(2, 4)` | `axes.at(2.0, 4.0)` in animations, `pin` and `next_to`, `sc.get(axes).c2p(2.0, 4.0)` for a point |
| `axes.plot(f)`, `axes.plot_parametric_curve(f, t_range=[0, 1])` | `axes.plot(f)`, `axes.parametric(f, 0.0..=1.0)` |
| `axes.plot(f, x_range=[0, 2])` | `axes.plot(f).domain(0.0..=2.0)` |
| `axes.get_area(curve, x_range=[0, 2])` | `axes.area(f, 0.0..=2.0)` |
| `axes.get_riemann_rectangles(curve, [0, 2], dx=0.5)` | `axes.riemann(f, 0.0..=2.0, 4)` |
| `axes.get_vertical_line(p)` | `axes.vertical_line(x, y).dashed()` |
| `TangentLine(curve, alpha)` | `axes.tangent(f, x)` |
| `dot.add_updater(lambda d: d.move_to(axes.c2p(2, 4)))` | `Dot(axes.at(2.0, 4.0))` |
| `Brace(bar, DOWN)`, `brace.get_tex("x")` | `Brace(bar, DOWN)`, `brace.label(Tex("x"))` |
| `BraceBetweenPoints(p, q)` | `Brace([p, q], DOWN)` |
| `SurroundingRectangle(formula[2], buff=0.2)` | `SurroundingRectangle(formula.select("x")).buff(0.2)` |

The functions take and return `f32`, and areas and tangents take the function,
not the curve. With `_expr` in the name they take a text: `axes.tangent_expr("x^2", 1.0)`.

## Vector fields

A field is a function from coordinates to a vector. The axes draw it as arrows or as lines, and it
can take things with it:

```rust
// the angle of a pendulum, and how fast it changes
let pendulum = |angle: f32, speed: f32| (speed, -angle.sin());

let arrows = axes.vector_field(pendulum).on(sc);
sc.play(LaggedStartMap(GrowFromCenter, arrows, 0.004));

let lines = axes.stream_lines(pendulum).on(sc);
sc.play((FadeOut(arrows), Create(lines)));
sc.play(lines.flow(1.0)); // from here on they run by themselves
sc.wait(2.0);

let some = Circle(0.5).fill(YELLOW, 0.5).move_to((-3.0, 1.5)).on(sc);
sc.play(axes.phase_flow(some, pendulum).duration(5.0)); // 5 s of the field
```

- **`vector_field`** has an arrow at each place of a grid. Its color and its length say the
  magnitude. `count([20, 12])` sets how many there are, and `colorscale(..)` and `full(..)` what
  the colors mean. It is drawn again when the ranges of the axes change.
- **`stream_lines`** has the ways of the field, as far from each other everywhere. With
  `flow(speed)` a part of each one is lit and goes along it as fast as the field is there, during
  every `play` and `wait`, until `flow(0.0)`.
- **`phase_flow`** moves each point of an item as the field says. A shape bends, `Dots` go each one
  on its own, and with `.whole()` an item moves without bending, to leave a `trace()` for example.

In [`Axes3D`](#axes-in-space) they are the same, with `|x, y, z| (vx, vy, vz)`, and in the
[polar and complex planes](#polar-and-complex-planes), with `|r, angle| (out, along)` and `|z| w`. Without axes there are
`VectorField(f)`, `StreamLines(f)` and `PhaseFlow(item, f)`, in the coordinates of the scene.

`cargo run --release -p fernim --example fields -- --list` has a pendulum and the field of two
charges, and `--example lorenz` is the attractor of Lorenz.

## Planes, braces and rectangles

```rust
let plane = NumberPlane().faded_lines(1).numbers().on(sc);
let v = Vector((2.0, 1.0)).color(YELLOW).attach(plane).on(sc);
sc.play((Create(plane), Create(v)));

let brace = Brace([plane.at(0.0, 0.0), plane.at(2.0, 0.0)], DOWN)
    .buff(0.45)
    .on(sc);
sc.play((GrowFromCenter(brace), FadeIn(brace.label(Tex("2")))));

let sum = Tex("v = 2 i + 1 j").to_edge(UL, 0.6).on(sc);
let frame = SurroundingRectangle(sum.select("2 i")).on(sc);
sc.play((Write(sum), Create(frame)));
sc.play(Transform(frame, SurroundingRectangle(sum.select("1 j")))); // to the other term
```

**The plane.** `NumberPlane()` gives an `Axes`, with a blue grid and neither ticks nor tips, so
all that is said of axes is for it too. A unit of it is one of the scene, unless it has a
`size`. `grid_stroke` and `faded_lines` are for any axes. For a linear map there is
`plane.anim().apply_matrix([[1.0, 1.0], [0.0, 1.0]])`, and what is attached to the plane goes
with it.

For a map that bends it there is `plane.anim().apply_fn(f)`. Its coordinates stay where they were, so
a curve or a point on it goes with the same `f`:
`sc.play((plane.anim().apply_fn(f), curve.anim().apply_fn(f)))`.

### Polar and complex planes

```rust
let plane = PolarPlane().radius(2.0).numbers().on(sc);
let heart = plane.plot(|angle| 1.0 + angle.cos()).color(YELLOW).on(sc);
let dot = Dot(plane.at(2.0, PI / 3.0)).on(sc); // r and the angle
sc.play((Create(plane), Create(heart), FadeIn(dot)));
sc.play(plane.anim().radius(4.0)); // all of it goes with the plane

let complex = ComplexPlane().numbers().on(sc); // 1, 2... and i, 2i...
let z = Complex::new(1.0, 2.0);
let dot = Dot(complex.at(z)).color(YELLOW).on(sc);
sc.play((Create(complex), FadeIn(dot)));
sc.play(dot.anim().move_to(complex.at(z * Complex::I))); // a quarter of a turn
```

**`PolarPlane()`** has circles, rays and coordinates `(r, angle)`, with the angle in radians.
`rays(8)` says how many there are, `step(0.5)` how far apart the circles go, `faded_lines(1)` puts
fainter ones between them, and `size(6.0)` is how wide it is, whatever its radius. `plot(f)` draws
`r = f(angle)` for a whole turn, `.domain(0.0..=6.0 * PI)` for three, and `plot_expr("1 + cos(x)")`
is the same from a text, where `x` is the angle. `numbers()` writes the angles in multiples of π;
`radii()` and `angles()`, only one of them, and `angles_with` anything else, such as degrees.

**`ComplexPlane()`** is a `NumberPlane` whose points are [`Complex`] numbers. `parametric` draws
the curve of a function that gives them: `complex.parametric(|t| Complex::polar(1.0, t), 0.0..=TAU)`
is the circle of radius 1. To do a function to the whole plane there is
[`apply_complex_fn`](#many-at-once).

**What explains a curve** has the same names as on the axes:

```rust
let heart = |angle: f32| 1.0 + angle.cos();
sc.play(FadeIn(plane.area(heart, 0.0..=TAU))); // what a ray from the center sweeps
sc.play(Create(plane.tangent(heart, PI / 2.0).color(RED)));
sc.play(FadeIn(plane.vector_field(|r, _angle| (0.0, r)))); // it turns as a wheel

let path = |t: f32| Complex::polar(2.0, t);
sc.play(Create(complex.tangent(path, 1.0)));
sc.play(Create(complex.vertical_line(path(1.0)).dashed())); // the imaginary part
sc.play(FadeIn(complex.vector_field(|z| z * z - 1.0)));
```

- In a **`PolarPlane`**, `area` is between the curve and the center, `area_between` between two
  curves along each ray, and `riemann` has sectors of a circle. `tangent` and `secant` are the lines
  that are seen. All of them have their `_expr`, where `x` is the angle.
- A polar field gives `(out, along)`: how long the vector is away from the center, and to where the
  angle grows. So its length is the one that is seen. For the equations `r' = a` and `angle' = b`
  it is `(a, r * b)`.
- In a **`ComplexPlane`**, `tangent` and `secant` are those of a path `z = f(t)`, and
  `vertical_line(z)` and `horizontal_line(z)` are the two parts of a number. There is no `area`:
  what a closed path has inside is the `fill` of its `parametric`.
- `vector_field`, `stream_lines` and `phase_flow` are in both: see [Vector fields](#vector-fields).

**`ComplexTracker(re, im)`** is a `ValueTracker` of one of those numbers:

```rust
let z = sc.add(ComplexTracker(1.0, 0.0));
let square = Redraw(move |cx| {
    let (z, plane) = (cx.value(z), cx.get(complex)); // `z` is a `Complex`
    Dot(plane.c2p(z * z))
});
sc.add(square);
sc.play(z.anim().value(Complex::I)); // in a straight line
sc.play(z.anim().turn_to((-2.0, 0.5))); // around 0, to the nearer side
sc.play(z.anim().rotate(-TAU).duration(3.0)); // a whole turn
sc.play(z.anim().increment(1.0));
```

`turn_to` changes the angle and the distance to 0, each one evenly. All but `rotate`, which takes an
angle, take a `Complex`, a real number or `(re, im)`. In a [formula](#what-follows-a-formula) its
parts are `z.re` and `z.im`.

`cargo run -p fernim --example polar_complex -- --list` has three scenes of the first and four of the
second.

### Braces and rectangles

**What they go around.** `Brace` and `SurroundingRectangle` take a handle, a part such as
`g.part(&[1])` or `formula.select("x")`, a `&` of an item, a point or some coordinates. For
several at once, a tuple, an array or a `Vec` of them: `Brace((a, b), UP)`.

**The label** goes past the tip, whatever the brace points to. It is an item of its own, so
`brace.label(Tex("x")).on(sc)` can be selected and animated. `brace.tip()` is a point to follow
or to put something [next to](#items-and-animations).

**They are placed once**, when they are added, and do not follow the item. For that, draw them
again, from a `&` of the item at each instant:

```rust
let brace = Redraw(move |cx| Brace(&cx.get(bar), DOWN)).on(sc);
let name = Tex("x");
let label = Redraw(move |cx| cx.get(brace).label(name.clone())).on(sc);
```

`cargo run -p fernim --example planes -- area` has four braces that do so.

### Angles

```rust
let [a, b, c] = [DL * 2.0, DR * 2.0, UL * 2.0];
let angle = Angle(c, b, a).radius(0.8).fill(BLUE, 0.4);
let name = angle.label(Tex("beta")).on(sc);
let corner = RightAngle(b, a, c).color(YELLOW).on(sc);
sc.play((Create(Polygon([a, b, c])), Create(corner)));
sc.play((FadeIn(angle), FadeIn(name)));
```

**`Angle(a, vertex, b)`** is the arc between two sides, whatever their order. `reflex()` goes around
the other way, `value()` is how large it is, in radians, and `label` puts something past its middle.
**`RightAngle`** is the same with a corner. They are placed once too: in a `Redraw` they follow what
makes the angle.

## Shapes made of others, and other shapes

```rust
let (a, b) = (Circle(1.5).shift(LEFT), Square(2.5).shift(RIGHT));
let both = Intersection(a.clone(), b.clone()).fill(YELLOW, 0.6).on(sc);
sc.play(Create((a, b)));
sc.play(FadeIn(both)); // or Union, Difference, Exclusion
sc.play(both.anim().shift(DOWN * 2.0));

sc.play(Create(Star(5, 1.0).fill(YELLOW, 1.0).to_edge(UL, 0.5)));
sc.play(Create(CurvedArrow(LEFT * 3.0, RIGHT * 3.0, -PI / 2.0)));
sc.play(Create(DoubleArrow(LEFT * 3.0, RIGHT * 3.0).color(BLUE)));

let heart = |x: f32, y: f32| (x * x + y * y - 1.0).powi(3) - x * x * y.powi(3);
sc.play(Create(ImplicitFunction(heart).fill(RED, 0.8)));

let solid = Icosahedron(1.5).fill(BLUE, 1.0).shift(RIGHT * 4.0).on(sc);
sc.play(FadeIn(solid));
sc.play(solid.anim().rotate_axis(PI, UP, RIGHT * 4.0));
```

**`Union(a, b)`**, **`Intersection`**, **`Difference`** (what is in `a` and not in `b`) and
**`Exclusion`** (in one of them only) take anything with an outline: figures, text, groups, or
another one of these. They are made once, white and without fill; in a `Redraw` they follow both:
`Redraw(move |cx| Difference(cx.get(sun).clone(), cx.get(moon).clone()))`.

**`ImplicitFunction(f)`** is where `f(x, y)` is 0, in the frame or in its `x_range` and `y_range`.
It is looked for in cells, 128 along the longest side: with more `samples` it finds smaller pieces,
and `smoothing(false)` leaves the corners of a curve that has them. On axes it is
`axes.plot_implicit(f)`, which goes with them when their ranges change.

**Arrows.** `CurvedArrow(a, b, angle)` turns that much on its way, counterclockwise if the angle is
positive, and `CurvedDoubleArrow` has a tip at each end. They are `Arrow`s, with `tip_size`, `color`
and the rest. **`Star(n, radius)`** has an `inner_radius` too.

**Solids with flat faces.** `Tetrahedron`, `Octahedron`, `Dodecahedron` and `Icosahedron` take how
long their edges are, and `Polyhedron(vertices, faces)` any others: `faces` says which vertices each
one has, from 0. `edges()` has the ends of each edge, to draw them with `Line3D`.

`cargo run -p fernim --example combine -- --list` has scenes of all of these.

## Tables, networks and charts

```rust
let m = Matrix([[1, 2], [3, 4]]).on(sc); // formulas are cells too: "x^2"
sc.play(Create(m));
sc.play((m.row(0).anim().color(YELLOW), Indicate(m.cell(1, 0))));
sc.play(FadeOut(m));

let net = Network(5, [(0, 1), (0, 2), (2, 3), (2, 4)]).on(sc);
sc.play(Create(net));
sc.play(net.anim().layout(Layout::Tree(0)));
sc.play(net.vertex(4).anim().shift(RIGHT).color(RED)); // its edge goes with it
sc.play(FadeOut(net));

let chart = BarChart([12.0, 19.0, 7.0]).names(["May", "June", "July"]);
let chart = chart.range(0.0..=25.0, 5.0).show_values(0).on(sc);
sc.play(Create(chart));
sc.play(chart.anim().values([20.0, 11.0, 16.0]));
```

**`Matrix`** and **`Table`** take their rows. A cell is a number, a text or an item: a text is a
formula in a matrix, and in a table it is as in `Text`, with `$x^2$` for a formula. For cells of
several kinds there is `Cell::from`. `cell(i, j)`, `row(i)`, `column(j)`, `cells()` and `lines()` are
parts, counted from 0, and to have a cell come later, `sc.remove(m.cell(0, 1))` before it is shown.
A matrix has `brackets("(")`, or `"|"` or `""`; a table, `border()`; and both, `gaps`, `font_size`,
`color` and `stroke`.

**`Network(n, edges)`** is a graph of vertices and edges. A `Layout` says where they are: `Circle`,
`Spring`, `Tree(root)`, or `Layout::at([..])`. `labels(["a", "b"].map(Tex))` puts something in each
vertex, and `directed()` a tip on each edge. `vertex(i)` and `edge_between(a, b)` are parts, and the
edges follow the vertices, whatever moves them.

**`BarChart(values)`** has an axis with numbers, which `range` sets: it stays when the values change.
`bar(i)`, `name(i)` and `value(i)` are parts.

`cargo run -p fernim --example tables -- --list` has a scene of each.

## Many at once

```rust
let dot = Dot(ORIGIN).radius(0.08).build();
let dots = Group(vec![dot; 100]).arrange_in_grid(10, 0.4).on(sc);
sc.play(LaggedStartMap(GrowFromCenter, dots, 0.02)); // one after another
let up = |dot: Target<VItem>| dot.anim().shift(UP * 0.5);
sc.play(LaggedStartMap(up, dots, 0.02));
sc.play(dots.column(0).anim().color(RED));
sc.play(dots.anim().fit_height(6.0));
sc.play(
    dots.anim()
        .apply_complex_fn(|z| (z * 0.5).exp())
        .duration(3.0),
);
```

`Group` makes one item of several: of a tuple, of a list, or of what an iterator gives, as
`Group((1..=5).map(|i| Circle(0.1 * i as f32)))`. `vgroup![a, b]` is the same as `Group((a, b))`.
`arrange_in_grid(columns, buff)` puts the children of a group in rows, and `dots.column(i)` and
`dots.row(i)` are those in a line of it, from the left and from the top. `LaggedStartMap` plays the
same animation for each of them, given by its name or by a function of the child, each one starting
when the previous one is that much done. `apply_complex_fn` moves every point of the plane as a
[`Complex`] number, which has the usual operations, `exp`, `ln`, `sin`, `powi` and more.

`cargo run --release -p fernim --example letters` rolls up a grid of letters like this, and
`--example collisions` has forty balls that `sc.simulate` moves.

[`Complex`]: ../fernim-core/src/math/complex.rs

### At random

```rust
let mut random = Random(7);
let sky = (0..80).map(|_| {
    let place = random.point(DL * 3.0, UR * 3.0);
    Dot(place).radius(random.uniform(0.02..=0.08))
});
sc.play(LaggedStartMap(FadeIn, Group(sky), 0.1));
```

`Random(seed)` gives the same numbers each time for the same seed, so the scene comes out the same in
each render. It has `uniform(a..=b)`, `normal(mean, deviation)`, `integer(1..=6)`, `chance(0.3)`,
`point(corner, opposite)`, `direction()`, `pick(&items)` and `shuffle(&mut items)`. Each call takes the
next number, so `split()` gives others to a part of the scene that should not change with the rest.

`cargo run -p fernim --example random -- --list` has scenes with them.

## Sound

```rust
let square = Square(2.0).on(sc);
sc.add_sound(Sound::pop()); // from this moment on, and what is played next goes along with it
sc.play(GrowFromCenter(square));
sc.play(Succession((
    square.anim().shift(RIGHT),
    AddSound(Sound::ding().volume(0.5)), // in its turn
    square.anim().shift(LEFT),
)));

let note = |t: f32| 0.2 * (TAU * 440.0 * t).sin() * (-3.0 * t).exp();
let note = sc.add_sound(Sound::from_fn(2.0, note));
let end = note.end();
sc.add(Redraw(move |cx| Circle(0.5 + note.level(cx.t())))); // as large as it is loud
sc.wait_until(end);
```

```rust
let music = Sound::open("music.mp3")?.volume(0.3);
sc.add_sound(music.from(12.0).lasting(30.0).fade_in(1.0).fade_out(3.0));

let voice = Sound::open("voice.wav")?.says("This is a circle.");
sc.narrate(voice, |sc, voice| {
    let circle = Circle(1.0).on(sc);
    sc.play(Create(circle));
    sc.wait_until(voice.end() - 1.0);
    sc.play(FadeOut(circle));
});
```

- **Where they come from.** `Sound::open` reads any file that `ffmpeg` can, and `Sound::from_fn`
  takes the wave from a function of the seconds. `pop`, `click`, `tick`, `ding`, `whoosh`, `thud`,
  `success`, `failure` and `note(440.0, 1.0)` are ready, and need no file.
- **How they sound.** `volume`, `from`, `lasting`, `speed`, `fade_in`, `fade_out` and `delay`. Many at
  once are added up, and what would be too loud is bent and not cut.
- **To draw with them.** What `add_sound` returns has `start()` and `end()`, `level(t)`, and
  `bands(t, 40)` with how loud each band is, from the lowest to the highest, all from 0 to 1.
- **A voice.** `narrate` waits for its end if what is played takes less. `phrases()` has the moments at
  which it starts again after a silence, and `wait_until` waits for one. With `says`, the command line
  writes an `.srt` next to the video, and the recipe `Subtitles(voice.spoken())` draws them.

The sound is in the video: AAC in an `.mp4`, Opus in a `.webm`, and without loss in a `.mov`. A GIF
has none. `-p` plays it with `ffplay`, which comes with ffmpeg. [Scene files](#saving-scenes) say
which sounds there are and when; those of a file are not copied, only its path.

`cargo run -p fernim --example sound -- --list` has scenes with them.

## Videos in a scene

```rust
let clip = Video("clip.mp4").height(5.0).to_edge(LEFT, 0.5).on(sc);
sc.play(FadeIn(clip)); // its first frame
sc.play(clip.play().duration(3.0)); // three seconds of it
let note = Text("Here it turns").to_edge(RIGHT, 1.0).on(sc);
sc.play(Write(note)); // it waits where it was
sc.play(clip.play()); // and goes on to its end

sc.play(clip.start().from(0.0)); // it goes on by itself, through what comes next
sc.play(clip.anim().scale(0.5).to_edge(UR, 0.4));
sc.play(FadeOut(note));
sc.play((clip.stop(), FadeOut(clip)));
```

- **Which file.** Any that `ffmpeg` can read, and its `ffprobe` has to be on the `PATH` too. What is
  transparent in a `.webm`, a `.mov` or a `.gif` is transparent here. `Video` stops the program if it
  cannot be read, and `VideoItem::open` returns the error.
- **Which part, and how.** `from`, `lasting`, `speed`, `looped`, `volume`, `width`, `height` and
  `opacity`, before it is in the scene: `Video("a.mp4").from(12.0).lasting(8.0).speed(0.5).on(sc)`.
- **`play` waits for its end**, or for its `duration`, and **`start` does not**: the video goes on until
  it ends or there is a `stop`. Its sound goes with it. An item that is hidden is still heard, so
  `stop` it when it fades out.
- **It is an item like an image**, so it moves, turns and fades while it plays, it can be a screen in
  space or stay in its place with `.fixed()` while the camera moves, and a `Transform` fades it into
  something else, or something into it.

The same instant of the scene always has the same frame, whatever the frames per second of each one.
Only a few frames are in memory at a time. A [scene file](#saving-scenes) has the path of the video
and what is done with it.

`cargo run -p fernim --example video -- --list` has scenes with them.

## Differential equations, pendulums and maps

They are in the plugin `dynamics`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["dynamics"] }
```

```rust
use fernim::dynamics::*;

// a weight on a spring: its place and its speed
let orbit = Orbit(|_, [x, v]| [v, -4.0 * x - 0.3 * v], [1.5, 0.0], 10.0);
let axes = Axes().x_range(0.0..=10.0, 2.0).on(sc);
sc.play(Create(axes.plot(orbit.coord(0)))); // its place over time
let turns = orbit.turn_times(0); // when it turns

let double = Pendulum([1.5, 1.5]).angles([2.0, 2.0]).hang_from(UP).on(sc);
sc.add(double.bob(1).trace().stroke(YELLOW, 2.0).last(1.0));
sc.play(Swing(double).duration(5.0));
```

- **`Orbit(f, start, seconds)`** solves `x' = f(t, x)` for any number of coordinates, in steps as long
  as the equation allows. `coord(i)`, `pair(i, j)` and `triple(i, j, k)` go into `axes.plot` and
  `axes.parametric`. `turn_times(i)` and `crossings(f)` have the instants when something happens.
- **`Travel(item, path)`** takes an item to `path(t)`, second by second. With
  `orbit.on(sc.get(axes).coord_map(), [0, 1])` it goes along the solution.
- **`Pendulum([..])`** has a weight for each length, and `Swing(pendulum)` goes on from where the last
  one ended.
- **`Spring(a, b)`** is drawn between two points. In a `Redraw` it stretches.
- **`equilibria(f, x, y)`** finds where a field of the plane is zero, and whether what is near goes in,
  out or around.
- **`Cobweb`** and **`Bifurcation`** are of a map `x -> f(x)` that is applied again and again.
- **`systems`** has the equations of Lorenz, Rössler, van der Pol, Lotka and Volterra, three bodies and
  others.

`cargo run -p fernim --features dynamics --example dynamics -- --list` has scenes with them.

## Probability and statistics

They are in the plugin `stats`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["stats"] }
```

```rust
use fernim::stats::*;

let axes = Axes()
    .x_range(-4.0..=4.0, 1.0)
    .y_range(0.0..=0.5, 0.1)
    .on(sc);
let bell = Normal(0.0, 1.0);
let data = bell.samples(2000, &mut Random(3));
sc.play(FadeIn(Histogram(sc.get(axes), data, 40).density()));
sc.play(Create(axes.plot(bell.curve()).stroke(YELLOW, 5.0)));
sc.play(FadeIn(axes.area(bell.curve(), -1.0..=1.0)));
let chance = bell.between(-1.0, 1.0); // 0.6827

let board = GaltonBoard(10).on(sc);
sc.play(DropBalls(board, 100, 7).duration(8.0)); // 100 balls, with the seed 7

let grown = [(0.0, 1.1), (1.0, 1.4), (2.0, 2.4), (3.0, 3.1), (4.0, 5.2)];
let fit = CurveFit(grown, Model::Exponential); // y = 1.0 e^(0.4 x)
let (low, high) = fit.band(0.95); // where the real curve is, for axes.area_between
let weight = MeanInterval([0.9, 1.1, 1.0, 1.3], 0.95); // from 0.80 to 1.35
sc.play(FadeIn(ErrorBar(sc.get(axes), weight).at(0.2)));
let test = TTest([4.7, 4.9, 4.6, 5.0], 5.0); // whether their mean is 5
let is_not = test.rejects(0.05); // no: p is 0.12
```

- **Distributions**: `Normal`, `Uniform`, `Exponential`, `Gamma`, `Beta`, `ChiSquared`, `StudentT`,
  `FisherF`, `Binomial` and `Poisson`. Each one has `density`, `below`, `above`, `between`, `quantile`, `mean`,
  `deviation`, `samples`, and `curve()` for the axes.
- **On some axes**: `Histogram(sc.get(axes), data, bars)`, `Columns(sc.get(axes), dist.chances(0..=10))`
  and `BoxPlot(sc.get(axes), data)`. With as many bars, one changes into another with `Transform`.
- **Data**: `Summary(data)` has the mean, the deviation and the quartiles, and `Fit(points)` the line
  that is nearest to some points.
- **Curves**: `CurveFit(points, model)` is one of `Polynomial(n)`, `Exponential`, `Power`, `Logarithm`,
  `Logistic`, `Bell` and `Sine`, or your own with `CurveFit::of(points, start, |x, p| ..)`. It has its
  `numbers` with their `errors`, R², `curve()`, `band(..)`, `point_band(..)` and `tex(digits)`.
- **Intervals of confidence**: `MeanInterval`, `DeviationInterval`, `ShareInterval`,
  `DifferenceInterval`, and `Bootstrap` for anything else. `ErrorBar(sc.get(axes), interval)` draws one.
- **Tests**: `TTest`, `PairedTTest`, `WelchTest`, `ZTest`, `BinomialTest`, `ChiSquaredTest`,
  `IndependenceTest`, `VarianceTest`, `Anova` and `CorrelationTest`. Each one has its `statistic`, its
  `distribution`, `p()` and `rejects(level)`, for both sides, `.less()` or `.more()`. `tails(range)` and
  `rejection(level, range)` are the parts to paint with `axes.area`.

`cargo run -p fernim --features stats --example stats -- --list` has scenes with them.

## The cube of Rubik

It is in the plugin `rubik`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["rubik"] }
```

```rust
use fernim::rubik::*;

sc.set_camera(Camera::default().orbit(35.0 * DEGREES, 62.0 * DEGREES));
let cube = sc.add(RubikCube(3));
sc.play(Twist(cube, "R U R' U'").each(0.4));

let mix = Moves::random(3, 20, &mut Random(12)); // always the same ones
let back = mix.inverse();
sc.play(Twist(cube, mix).duration(3.0));
sc.play(Twist(cube, back).duration(8.0));
```

- **`RubikCube(n)`** has any size from 1 to 20. `.before("R U2")` is the one that those moves solve, and
  `.after(..)` the one that they leave. White is up and green is at the front.
- **Moves** are `R L U D F B`, `Rw` or `r` for two layers, `M E S` and `x y z`, with `'` for the other
  way and `2` for half a turn. `"..".parse::<Moves>()` reads them without a panic.
- **`cube.net(side)`** is a drawing of the six faces flat, `face(Face::Up)` has the stickers of one,
  and `is_solved()` tells whether it is.
- **`Twist(cube, moves).turn_times()`** has the instants when each move starts, for a sound.

`cargo run -p fernim --features rubik --example rubik -- --list` has scenes with it.

## Molecules, atoms and reactions

They are in the plugin `chemistry`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["chemistry"] }
```

```rust
use fernim::chemistry::*;

let coffee = Molecule("CN1C=NC2=C1C(=O)N(C(=O)N2C)C").colored().on(sc); // as it is written in SMILES
sc.play(Create(coffee).duration(2.0));
sc.play(Indicate(coffee.atom(1)));

let fire: Reaction = "C3H8 + O2 -> CO2 + H2O".parse().unwrap();
let fire = fire.balanced().unwrap(); // C3H8 + 5 O2 -> 3 CO2 + 4 H2O
sc.play(Write(Tex(fire.tex()).to_edge(DOWN, 0.5)));

let sodium = BohrAtom("Na").shift(LEFT * 5.0).on(sc);
sc.play(FadeIn(sodium));
sc.play(sodium.electron(2, 0).anim().shift(RIGHT * 2.0));

let glucose = Molecule3D("OC[C@H]1OC(O)[C@H](O)[C@@H](O)[C@@H]1O")
    .unit(0.6)
    .on(sc); // in space
sc.play(glucose.anim().rotate_axis(TAU, UP, ORIGIN).duration(4.0));
let shape = Orbital("3d_xy").shift(RIGHT * 4.0).on(sc); // where nine of every ten electrons are
sc.play(FadeIn(shape));
```

- **`Molecule(smiles)`** reads rings, branches, double and triple bonds, aromatic atoms and charges, and
  finds where each atom goes. `formula()` and `mass()` tell what it is, `.letters()` also writes the
  carbons, and `atom(i)` and `bond(i)` of the handle are its parts.
- **`Molecule3D(smiles)`** is one in space, with its hydrogens and as the marks `@`, `/` and `\` say. It
  finds where the atoms go by itself, near to the real places but not measured. Those of a file are where
  the file says: `Molecule3D::open("1crn.pdb")` reads MOL, SDF, PDB and XYZ. It is drawn with balls and
  rods, `.sticks()` or `.space_filling()`, and `distance(a, b)`, `angle(a, b, c)` and `mirrored()` are
  there too.
- **`Orbital("3d_xy")`** is one of a nucleus with one electron, from `1s` to those of `9f`, in blue where
  the wave is positive and in orange where it is negative. `Orbital::mix` adds some of them: hybrids, and
  the ones of two nuclei with `.at(place)`. `.cloud(dots, random)` is where the electron is found, and
  `.radial()` how far, for `axes.plot`.
- **`Reaction`** and **`Formula`** read `Ca(OH)2` and `SO4^2-`, `balanced()` finds the smallest whole
  numbers, also with charges, and `tex()` writes it for `Tex`.
- **`BohrAtom("Na")`** has its electrons by shells, and `BohrAtom::ion("Na", &[2, 8])` those that it is
  told.
- **`PeriodicTable()`** has the 118 elements, and `table.element("Fe")` is one of them. `Element` has
  their numbers, masses, shells and families.

`cargo run -p fernim --features chemistry --example chemistry -- --list` has scenes with them.

## Sorting, structures, mazes and graphs

They are in the plugin `algorithms`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["algorithms"] }
```

```rust
use fernim::algorithms::*;

let mut numbers: Vec<f32> = (1..=40).map(|x| x as f32).collect();
Random(8).shuffle(&mut numbers);
let bars = Bars(numbers).on(sc);
sc.play(FadeIn(bars));
sc.play(Sort(bars, Sorting::Quick).duration(6.0));
sc.play(FadeOut(bars));

let tree = BinaryTree([5, 2, 8, 1, 4]).balanced().on(sc);
sc.play(tree.insert(3)); // it goes down from the top until it finds its place
sc.play(tree.visit(Order::In)); // 1 2 3 4 5 8
sc.play(FadeOut(tree));

let list = LinkedList(["ant", "cat"]).on(sc);
sc.play(list.insert(1, "bee"));
sc.play(FadeOut(list));

let maze = Maze(30, 16, 7).on(sc); // 30 columns, 16 rows, and the seed
sc.play(Create(maze));
sc.play(Flood(maze).duration(6.0)); // from a corner to the other one

let edges = [(0, 1), (1, 2), (2, 3), (0, 3), (3, 4)];
let way = Edges::new(5, edges).shortest(0).way_to(4); // [0, 3, 4]
```

- **`Sort(bars, how)`** is one of `Bubble`, `Insertion`, `Selection`, `Shell`, `Merge`, `Quick` and
  `Heap`. With `.each(0.03)` every step takes as long, so the fast ones end before.
  `Sorting::Quick.steps(&numbers)` has what it does, for something of yours.
- **`BinaryTree(values)`** is a search tree. `tree.insert(x)`, `remove(x)`, `find(x)` and
  `visit(order)` are played step by step, and with `.balanced()` it turns so that it stays short.
- **`Stack`** and **`Queue`** have `push(x)` and `pop()`, and **`LinkedList`** has `insert(place, x)`,
  `remove(place)` and `find(x)`, with the arrows that change.
- **`Array(values)`** looks for a value by halves with `array.search(x)`, or one after another with
  `find(x)`.
- **Values** are numbers or texts. Each step takes 0.6 s, or what `.each(..)` says. `tree.node(i)`
  and `list.cell(i)` are the parts, and `sc.get(tree).values()` has what there is.
- **`Maze(columns, rows, seed)`** has one way between any two cells, which `maze.way(a, b)` tells.
  `Flood` looks for it as water would.
- **`Edges`** goes through the vertices of a `Network`: `breadth_first`, `depth_first`, `shortest`, as
  Dijkstra, and `smallest_tree`, as Prim. Each one has the `order`, what it `cost` and the `way_to` a
  vertex.

`cargo run -p fernim --features algorithms --example algorithms -- --list` has scenes with them.

## Circuits and logic gates

They are in the plugin `circuits`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["circuits"] }
```

```rust
use fernim::circuits::*;

let circuit = Circuit()
    .battery((-3.0, -2.0), (-3.0, 2.0), 5.0) // 0, with its positive end above
    .switch((-3.0, 2.0), (0.0, 2.0), false) // 1
    .resistor((0.0, 2.0), (3.0, 2.0), 1000.0) // 2
    .capacitor((3.0, 2.0), (3.0, -2.0), 0.001) // 3
    .wire((3.0, -2.0), (-3.0, -2.0)) // 4
    .on(sc);
sc.play(Create(circuit));
sc.play(Toggle(circuit, 1)); // it is closed
let volts = sc.get(circuit).run(5.0).voltage(3); // over time, for axes.plot
sc.play(Flow(circuit).duration(5.0)); // the charges move as the current
let end = sc.get(circuit).solve().voltage(3); // 5 V, when nothing changes any more

let gate = Gate::Nand.shift(RIGHT * 5.0).on(sc);
sc.play(FadeIn(gate));

// gates that are joined by their numbers: the sum of two bits
let sum = Logic()
    .input((-3.0, 1.25)) // 0
    .input((-3.0, 0.75)) // 1
    .gate(Gate::Xor, (1.0, 1.0), [0, 1]) // 2
    .gate(Gate::And, (1.0, -1.0), [0, 1]) // 3
    .output((3.0, 1.0), 2)
    .output((3.0, -1.0), 3)
    .on(sc);
sc.play(Feed(sum, [true, true])); // it goes from a gate to the next one
let bits = sc.get(sum).outputs(); // [false, true]
```

- **Parts** go between two points, and are joined where they end at the same one: `battery`,
  `alternating`, `resistor`, `lamp`, `capacitor`, `inductor`, `switch`, `diode`, `led`, `wire` and `wires`.
  `circuit.part_at(i)` of the handle is the drawing of one, in the order in which they were added.
  `joints()` draws a dot where three or more are joined.
- **`npn` and `pnp`** are transistors, between a base, a collector and an emitter, with their gain. Diodes
  and transistors have the curves of real ones: a diode takes some 0.7 V, and a LED some 2 V.
- **`solve()`** has the current, the voltage and the power of each part when nothing changes, and
  **`run(seconds)`** how they get there.
- **`Flow`** moves the charges and lights the lamps. It goes on from where the last one ended, and
  `times(0.01)` is slower, for what is too fast to be seen, such as 50 Hz.
- **`Gate`** is one of the seven logic gates, with `of(a, b)`, `table()` and the points of its wires.
- **`Logic`** has gates that are joined, with their wires. `of(inputs)` and `table()` are what it gives, and
  `Feed` turns its inputs on or off. A gate can take what a later one gives, so it can remember.

`cargo run -p fernim --features circuits --example circuits -- --list` has scenes with them.

## Collisions, light and charges

They are in the plugin `physics`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["physics"] }
```

```rust
use fernim::physics::*;

let gas = Balls(12.0, 6.0).many(80, 0.15, 3.0, &mut Random(4)).on(sc);
sc.play(FadeIn(gas));
sc.play(Bounce(gas).duration(5.0)); // on each other and on the walls

let blocks = Blocks(100.0).on(sc); // one weighs 100 times as much
sc.play((FadeOut(gas), FadeIn(blocks)));
sc.play(Collide(blocks)); // 31 hits, the digits of π

let bench = Bench()
    .glass([(-1.5, -1.0), (1.5, -1.0), (0.0, 1.6)], 1.5)
    .white((-6.0, -1.2), (-0.8, 0.2)) // towards the second point
    .dark() // until it shines
    .on(sc);
sc.play((FadeOut(blocks), FadeIn(bench)));
sc.play(Shine(bench));

let charges = Charges([((-2.0, 0.0), 1.0), ((2.0, 0.0), -1.0)]);
sc.play((FadeOut(bench), Create(charges.lines(16))));
sc.play(FadeIn(charges));
```

- **`Balls`** is a box with balls: `ball(place, speed, radius)`, `mass`, `many`, and `gravity`. Each hit is
  found exactly, and no energy is lost. `hits(seconds)` and `wall_hits(seconds)` tell when they are, for a
  sound.
- **`Blocks`** has the number of `hits()` as they go, for a counter.
- **`Bench`** has `glass` with any corners, `mirror`, `lens`, `screen` and `drop`, and light: `ray`, `beam`,
  `fan` and `white`. `ray_points(i)` are the points where one turns.
- **`Charges`** gives its `field()` for a `VectorField` or `StreamLines`, its `potential()`, its `lines(n)`
  and `level_through(x, y)`, the line of the points with the same potential.

`cargo run -p fernim --features physics --example physics -- --list` has scenes with them.

## Maps of the world

They are in the plugin `geo`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["geo"] }
```

```rust
use fernim::geo::*;

let (mexico, paris) = ((-99.13, 19.43), (2.35, 48.86)); // longitude and latitude
let map = WorldMap(Projection::Globe(-50.0, 30.0)) // what is in the middle
    .paint("Mexico", GREEN)
    .paint("FRA", BLUE)
    .route(mexico, paris)
    .place(paris)
    .on(sc);
sc.play(FadeIn(map));
sc.play(Reproject(map, Projection::Globe(310.0, 30.0))); // a whole turn
sc.play(Reproject(map, Projection::Robinson)); // it opens
sc.play(map.country("Brazil").anim().fill(YELLOW, 1.0));

let far = distance_km(mexico, paris); // 9200
let at = sc.get(map).at(paris); // where it is in the scene, if it is seen
```

- **`Projection`**: `Equirectangular`, `Mercator`, `GallPeters`, `Mollweide`, `Robinson`, and two with a
  place in the middle, `Globe` and `Azimuthal`. `Reproject` goes from any of them to any other one.
- **`route`** is the shortest way between two places, **`place`** a dot, and **`circle`** all that is up to
  some kilometers away, to show how a map stretches the world. They move with the map, and
  `map.drawn(i)` of the handle is one of them.
- **`paint_all`** paints each country with what a function gives for it, and `countries()` are all there are,
  with their continents.

The outlines are those of [Natural Earth](https://www.naturalearthdata.com), in the public domain, at the scale
of a map of the whole world: the smallest countries are not there.

`cargo run -p fernim --features geo --example geo -- --list` has scenes with them.

## DNA, inheritance and plants

They are in the plugin `bio`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["bio"] }
```

```rust
use fernim::bio::*;

let gene = "ATGGCTTGGCACTAA";
let dna = Dna(gene).ladder().shift(UP * 2.0).on(sc);
sc.play(FadeIn(dna));
sc.play(Wind(dna, 1.0)); // into a double helix
sc.play(Wind(dna, 1.0).turns(2.0).rate(linear)); // it turns

let rna = Strand(&transcribe(gene)).on(sc); // letters
sc.play(LaggedStartMap(FadeIn, rna, 0.2));
let first = translate(gene)[0].name(); // "methionine"

let square = Punnett("Aa", "Aa"); // AA, Aa and aa
let shown = square.phenotypes(); // 3 with A, and 1 with a

let tree = Phylogeny("((Human:6,Chimpanzee:6):2,Gorilla:8);");
let years = tree.distance("Human", "Gorilla") / 2.0;

let fern = Plant("X")
    .rule('X', "F+[[X]-X]-F[-FX]+X")
    .rule('F', "FF")
    .steps(5);
sc.play((FadeOut(dna), FadeOut(rna), Create(fern)));
```

- **`Dna`** is a double helix, and **`Wind`** takes it from a ladder, `0.0`, to a helix, `1.0`, and turns it.
- **`Strand`** is a row of letters: `strand.part(&[i])` of the handle is one of them, and `codon(i)` where
  three of them are. `complement`, `transcribe` and `translate` give the other strand, the RNA and the
  protein.
- **`Punnett`** takes up to four genes, and counts what the children may have and what shows.
- **`Phylogeny`** reads a tree in the Newick format. `tree.branch(sc, "Human")` of the handle is a branch.
- **`Plant`** is an L-system: letters that are replaced and then drawn.

`cargo run -p fernim --features bio --example bio -- --list` has scenes with them.

## Waves and their frequencies

They are in the plugin `waves`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["waves"] }
```

```rust
use fernim::waves::*;

let wave = Harmonics::of(square, 1.0, 15); // a function, its period and how many
let axes = Axes().x_range(0.0..=2.0, 1.0).y_range(-1.5..=1.5, 1.0);
let axes = axes.on(sc);
sc.play(Create(axes.plot(wave.partial(3)))); // the sum of the first ones
sc.play(Create(axes.plot(wave.wave(3)))); // the third one alone

let circles = Phasors(&wave, 15).on(sc);
sc.play(FadeIn(circles));
sc.play(Roll(circles).turns(3.0)); // they turn, and draw the wave

let signal = |t: f32| 1.0 + (TAU * 3.0 * t).cos();
let winding = Winding(signal, 4.0).on(sc);
sc.play((FadeOut(circles), FadeIn(winding)));
sc.play(Tune(winding, 3.0)); // from 0 turns per second to 3
let peaks = sc.get(winding).transform(); // for axes.plot
```

- **`Harmonics`** are the sines of any function that repeats itself: `amplitude(k)`, `wave(k)` and
  `partial(n)`. `square`, `sawtooth` and `triangle` are functions with a period of 1.
- **`Phasors`** are circles on the tip of others, each one a sine.
- **`Winding`** winds a signal around a point. `center_of_mass()` goes away from the middle at the
  frequencies that are in it.
- **`spectrum(samples, rate)`** is how much there is of each frequency, for a chart.

What draws the outline of a figure with vectors that turn is in another plugin:
[Figures drawn by vectors](#figures-drawn-by-vectors).

`cargo run -p fernim --features waves --example waves -- --list` has scenes with them.

## Figures drawn by vectors

They are in the plugin `fourier`, which is not on by default:

```toml
fernim = { git = "https://github.com/thaleoo/fernim", features = ["fourier"] }
```

```rust
use fernim::fourier::FourierDrawing;
use fernim::prelude::*;

#[scene]
fn letter(sc: &mut Scene) {
    let g = FourierDrawing(Text("G"), 100).vectors(5).on(sc);
    sc.play(FadeIn(g));
    sc.play(g.spin(0.1)); // turns per second, from now on
    sc.play(g.anim().vectors(100)); // the new ones grow from nothing
    sc.play(g.restart()); // the line goes out and another one begins

    // the tip of the last vector from near, in a corner of the screen
    let lens = Inset(4.2, 3.0)
        .to_edge(DR, 0.4)
        .look_at(g.tip(), 0.6)
        .framed()
        .on(sc);
    sc.play(lens.open());
    sc.play(g.spin_until(1.0)); // it stops when the figure is drawn
    sc.play((g.finish().fill(0.3), lens.close()));
}
```

With the feature, the prelude has the methods of these items. The items have a `use` of their own,
`fernim::fourier::*`.

**A figure drawn by vectors.** `FourierDrawing(figure, n)` is one item: the outline of a text, an
`SvgItem` or a shape, drawn by the `n` vectors of its Fourier series, with their circles, the line
that they leave, its glow and a point at the tip. It fills the frame and has the accent color of
the theme, unless it is told otherwise.

| | |
|---|---|
| `.height(3.0)`, `.move_to(UR)` | how large the figure is, and where |
| `.vectors(5)` | how many are seen at first |
| `.outline(0.1)` | the whole figure behind, with that opacity |
| `.largest_first()` | the largest vectors instead of the slowest: more like the figure with a few |
| `.color(..)`, `.line_width(6.0)`, `.glow(false)`, `.fading(1.0)` | the line |
| `.circles_stroke(..)`, `.vectors_stroke(..)` | paint and width of the rest |
| `g.spin(0.1)`, `g.spin(0.1).until(0.5)`, `g.spin_until(1.0)` | they turn: see [What goes on by itself](#what-goes-on-by-itself) |
| `g.anim().vectors(100)` | more of them, or fewer |
| `g.restart()` | another line begins where the tip is, and turns count from 0 |
| `g.finish()`, `g.finish().fill(0.3)` | only the line is left |
| `g.tip()`, `g.tip_of(50)` | a point for the camera, an inset or an updater |

All of them can go in the same `play`. With many vectors `g.tip()` shakes from near:
`g.tip_of(50)`, the end of the first 50, goes near it and more smoothly.

**Epicycles.** `Epicycles(&figure, n)` are only the vectors, for anything else than that.
`arms.curve()` is what they draw, an item apart, and at turn 1 they have drawn it once. Both this
and `FourierDrawing` work the same way:

- They draw one path, the longest one of the figure: a letter without its holes. To draw a
  picture, it must be a single line.
- An open path is closed with a straight line. A closed one goes counterclockwise, whatever
  its direction is.
- Of some epicycles, `arms.anim().turn(1.0)` is a turn with a `rate` of its own.
- Thousands of small strokes take time. With 1000 vectors and an inset, a frame at 1080p took
  more than 1/60 s on the laptop of [Features and build time](#features-and-build-time), so
  the preview may skip some. The video has them all.

```sh
cargo run --release -p fernim --features fourier --example fourier -- letter -q hd
cargo run --release -p fernim --features fourier --example fourier -- pi -q hd
cargo run --release -p fernim --features fourier --example fourier -- portrait -q hd
```

The first one is four lines, the second one draws a π with 150 vectors, and the third one Joseph
Fourier with 1000. All of them also work in a vertical video, but these commands do not make one:
[Titles, captions and steps](#titles-captions-and-steps) says how to.

`cargo run -p fernim --features fourier --example running -- vectors` has them turning by themselves.

## Moving, bending and highlighting

```rust
let curve = axes.plot(f32::sin).stroke(BLUE, 4.0).on(sc);
let dot = sc.add(Dot(ORIGIN).pin(axes.at(-6.0, 0.28))); // where the curve starts
let trail = sc.add(dot.trace().stroke(YELLOW, 4.0)); // the line that it leaves
sc.play((Create(curve), MoveAlongPath(dot, curve)).duration(3.0)); // at the tip of the curve
sc.play((Flash(dot), FadeOut(trail)));
sc.play(dot.anim().move_to(axes.at(0.0, 2.0)).path_arc(PI / 2.0)); // in an arc
sc.play(curve.anim().apply_matrix([[1.0, 1.0], [0.0, 1.0]]));
sc.play(ApplyWave(curve));
```

- **In an arc.** `path_arc(angle)` is for `x.anim()`, `Transform`, `ReplacementTransform`,
  `TransformMatchingStrings`, `TransformMatchingShapes`, `Swap` and `Cycle`. A positive angle
  turns counterclockwise. Each point goes in its own arc, so what ends up turned turns on the way.
- **Traces.** `x.trace()` follows the center of an item, whatever moves it, and
  `.last(2.0)` leaves only the last two seconds. `Trace` follows any point. A curve looks like
  one whatever the frames per second, and a corner is still a corner.
- **Changing the shape.** `anim().apply_matrix(..)` and `anim().apply_fn(|p| ..)` go to the
  new shape, and `Homotopy(x, |p, t| ..)` says where each point is at each moment.
  `GrowFromPoint` and `GrowFromEdge` make an item grow from a place.
- **Highlights.** `Flash`, `FocusOn`, `Circumscribe`, `ShowPassingFlash`, `ApplyWave`, `Wiggle`,
  `Blink` and `Broadcast` leave the item as it was. They take parts too, such as
  `formula.select("x")`.

### From one thing to another, and at another speed

```rust
let [a, b, c] = [LEFT, ORIGIN, RIGHT].map(|p| Square(1.0).shift(p * 3.0).on(sc));
let word = Text("listen").to_edge(UP, 0.5).on(sc);
sc.play((FadeIn((a, b, c)).shift(UP), FadeIn(word).scale(0.5))); // they come from below
sc.play(Cycle((a, b, c))); // each one to the place of the next one
sc.play(a.anim().match_style(axes)); // the colors and the width of another item
let silent = Text("silent").to_edge(UP, 0.5);
sc.play(TransformMatchingShapes(word, silent)); // the letters travel
sc.play(FadeTransform(b, Tex("x^2").move_to(b)));
sc.play((Broadcast(c), Wiggle(c)));
// at a fifth of the speed around the middle
let slow = [(0.4, 1.0), (0.45, 0.2), (0.55, 0.2), (0.6, 1.0)];
sc.play(ChangeSpeed((a.anim().shift(DOWN * 2.0), Indicate(c)), slow));
```

- **Fades.** `FadeIn(x).shift(way)` ends its way where the item is, and `FadeOut(x).shift(way)`
  starts there. `scale` is the size that the item has when it is not seen.
- **What turns into what.** `Transform` moves every point. `TransformMatchingShapes` takes each
  piece to the same shape of the other item and fades the rest; for formulas,
  `TransformMatchingStrings` looks at what is written. `FadeTransform` only fades, on the way from
  one place and size to the other. `TransformFromCopy` leaves the first one where it was.
- **At once.** `Add(x)` shows an item without any animation, when its turn comes in a
  `Succession` or a `LaggedStart`.
- **Speed.** `ChangeSpeed(animations, speeds)` takes pairs of a fraction of the animation and the
  speed there, between which it changes evenly. Updaters and simulations keep the time of the scene.

`cargo run -p fernim --example transitions -- --list` and `--example typing` have scenes of all
of these.

`cargo run -p fernim --example motion -- --list` has scenes with most of this. The formula
of `cargo run -p fernim --example formulas -- pythagoras` changes in an arc.

## Camera

`sc.camera()` is animated like any other item:

```rust
sc.play(sc.camera().anim().zoom(2.0).move_to(axes.at(2.0, 4.0)));
sc.play(sc.camera().anim().frame(curve, 0.5)); // the curve and half a unit around it
sc.play(sc.camera().anim().reset()); // back to the start
sc.play(sc.camera().anim().orbit(30.0 * DEGREES, 60.0 * DEGREES));
sc.play(sc.camera().anim().fov(40.0 * DEGREES));
sc.play(sc.camera().anim().orbit_by(TAU, 0.0).duration(8.0)); // a full turn
```

`theta` is the turn around `OUT` and `phi` the tilt away from it: at `phi = 0` the XY
plane is seen from the front. `orbit(theta, phi)` goes to those angles, wherever the
camera is. `orbit_by(theta, phi)` adds them to the present ones. After a full turn
`theta` is `TAU` more than before and not the same, so a `reset()` then turns all the way
back.

Without an animation, as at the start of a scene, `set_camera` places it with the same words:

```rust
sc.set_camera(
    Camera::default()
        .orbit(-40.0 * DEGREES, 68.0 * DEGREES)
        .fov(30.0 * DEGREES),
);
sc.set_camera(sc.get(sc.camera()).zoom(1.5)); // from where it is
```

They are `orbit`, `orbit_by`, `roll`, `fov`, `zoom`, `move_to` and `shift`, and these last two take
points. `frame` and `follow` are only for `anim()`. To change a single field there is
`sc.set(sc.camera(), |cam| cam.height = 6.0)`.

`spin` keeps it turning by itself, during every `play` and `wait` that comes:

```rust
let cam = sc.camera();
// a turn each 10 s, and it leans meanwhile
sc.play((cam.spin(0.1), cam.anim().orbit_by(0.0, 60.0 * DEGREES)));
sc.play(Create(surface)); // it goes on
sc.play(cam.anim().zoom(2.0)); // and here
sc.wait(3.0); // and here
sc.play(cam.spin(0.0)); // it stops
```

The number is in turns per second, and a negative one goes to the other side. All the other steps
work meanwhile. `orbit_by` goes on top of it, and `orbit`, `reset` and `Restore` stop it: they go
from where it is to their angle, by the shortest way.

`follow` keeps something that moves in the middle, during every `play` and `wait` that comes:

```rust
sc.play(sc.camera().anim().zoom(3.0).follow(dot));
sc.play(dot.anim().shift(RIGHT * 4.0)); // the camera goes with it
sc.play(sc.camera().anim().shift(RIGHT)); // still with it, but the dot is on the left now
sc.play(sc.camera().anim().reset()); // and it lets go, from where it is
```

It takes what `look_at` of an [inset](#insets) does. `move_to`, `frame`, `reset` and
another `follow` let go of it. All the other steps work meanwhile.

`fov` is the perspective, and `0`, the default, is none. What the camera looks at keeps
its size when `fov` changes.

A zoom makes fills and text larger, but not the width of the strokes or the radius
of `Dots`, which are in pixels.

`.fixed()` leaves an item on the screen, wherever the camera goes. It is drawn over
everything with its `z_index`, and under what has a higher one. `.facing()` is for
labels: they move with the scene, but are always upright and of the same size.

```rust
sc.add(Text("A helix").to_edge(UP, 0.5).fixed());
sc.add(Tex("P").facing().pin(axes.at(2.0, 4.0)));
```

On fixed axes, what `axes.plot(..)` and the rest give is fixed too. Something that is
only linked to them, with `pin` or `attach`, is not: fix it as well.

### What is in front

Within a `z_index`, what is nearer to the camera is drawn over what is farther, and what
is on the same plane goes in the order in which it was added. So a shape moved
towards `OUT` goes in front of the others. A higher `z_index` is always on top.

What crosses, as two planes, two balls of glass or a curve and a sphere, is drawn in the order of
each pixel, whether it is seen through or not. There is nothing to turn on. Some things to know:

- An opaque surface that fades does it as a whole: its far side is not seen through it, nor
  what fades at the same time and is behind it.
- With more than 8 things seen one over another where they cross, the 7 farthest are in their
  order, and the rest as they are drawn elsewhere.
- What has only strokes, as two curves, is not cut by what has only strokes too.
- A label that faces the camera is as deep as the point from which it faces it, and an image or a
  flat shape is cut where its plane is.
- What crosses is drawn a few times, so a scene full of glass takes longer to render.
- Curves drawn on the concave side of a surface with few cells sink into it when the
  camera is very near. `resolution` gives it more cells.

## Gradients

`stroke`, `fill`, `backdrop`, `color` and the like take a color or a `Paint`.

```rust
let paint = Paint::gradient(LEFT, RIGHT, [BLUE, GREEN]);
let square = sc.add(Square(2.0).fill(paint, 1.0));
sc.play(square.anim().rotate(PI / 2.0)); // the gradient turns too

let colors = Paint::per_point([RED, YELLOW, BLUE]); // along the stroke
sc.add(Circle(2.0).stroke(colors, 8.0));
```

The ends of a gradient are coordinates of the scene when the paint is set: for a square
centered at `UP`, they are around `UP`. From then on they move with the item.
`Paint::linear` takes the position of each color. There are no radial gradients.

The `.color(..)` of texts and formulas takes only a color. For a gradient they have
`fill_color`, as in `Text("Hi").fill_color(paint)`.

`.backdrop(color, width)` draws an outline behind a shape or a text, to read it over
a graph.

## Surfaces

```rust
let ball = Sphere(1.0).fill(RED, 1.0);
let saddle = Surface(|x, y| Vec3::new(x, y, x * x - y * y))
    .u_range(-1.0..=1.0)
    .v_range(-1.0..=1.0)
    .resolution(40, 40)
    .fill(Paint::gradient(IN, OUT, [BLUE, YELLOW]), 1.0);
```

`Torus`, `Cylinder`, `Cone` and `Cube` are solids around the axis that comes out of the
screen. All but the cube are a surface inside, and a surface can be drawn in four ways:

```rust
let ring = Torus(2.0, 0.6).fill(TEAL, 1.0).on(sc);
let board = Cylinder(1.0, 3.0).checkerboard([BLUE_D, BLUE_E]).on(sc);
let lines = Cone(1.5, 3.0).surface().wireframe().on(sc);
let points = Torus(2.0, 0.6).surface().dots().on(sc);
sc.play(Transform(ring, Cylinder(1.0, 3.0).fill(TEAL, 1.0)));
```

Two of them drawn in the same way turn into each other cell by cell, as the example
`solids` does.

A `Transform` between surfaces of the same resolution moves each point; any other one
fades one out and the other in.

### Images on them

An image is one more paint: it goes where a color or a gradient does.

```rust
let earth = Image("earth.jpg");
let globe = Sphere(2.0).fill(earth.clone(), 1.0).shine(0.3).on(sc);
let map = Surface(|u, v| Vec3::new(8.0 * u - 4.0, 4.0 * v - 2.0, 0.0));
let map = map.resolution(64, 32).fill(earth, 1.0); // as many cells as the ball
sc.play(Transform(globe, map));
sc.play(globe.anim().fill(BLUE, 1.0)); // from the image to a color
```

- **It is pinned to the points.** However the surface moves, bends or turns into another, each point
  of the image stays on its own. The lights and the shadows are on it as on a color.
- **Where it goes.** From the first `u` to the last one, and standing on the first `v`. So a map in
  which longitudes and latitudes are at equal distances makes a globe of a `Sphere`. A `Cylinder`
  and a `Cone` have the image around their side, and a `Cube` has it on each face.
- **From one to another.** `fill` and `Transform` blend an image with a color, a gradient or
  another image. Open each file once and clone the item: the same file opened twice is two images.
- **Holes.** Through what is transparent in a PNG one sees what is behind, and light goes through.
- **Pixels.** `ImageItem::from_pixels` takes an image made by your code, and
  `Pixels::color_at(x, y)` reads one, for the height of a terrain or whatever you want.
- **A mesh of your own** says where its vertices are in the image with
  `MeshTopology::with_image_places`. A stroke or a flat shape has only the mean color of the image.

`cargo run --release -p fernim --example textures -- --list` has a sheet that closes into a ring and
a few solids, and `--example globe` is a globe that unrolls into a map.

## Lights

The surfaces and the solids are lit from the camera until there is a light in the scene. It is an
item: it moves, follows others and appears with a `FadeIn`.

```rust
sc.add(Sphere(1.0).fill(WHITE, 1.0).shine(0.5));
let lamp = PointLight((3.0, -2.0, 3.0)).color(YELLOW).bulb(8.0);
let lamp = sc.add_hidden(lamp.shadows());
let night = sc.add_hidden(AmbientLight(0.05));
sc.play((FadeIn(lamp), FadeIn(night)));
sc.play(lamp.anim().move_to((-3.0, -2.0, 3.0)).intensity(0.5));

let spot = SpotLight((0.0, 0.0, 5.0), ORIGIN).angle(15.0 * DEGREES);
let spot = sc.add(spot.reach(8.0).soft_shadows(0.2));
sc.play(spot.anim().aim_at((2.0, 1.0)));
sc.add(DirectionalLight(OUT + LEFT).intensity(0.3)); // as the sun
```

- **Four of them.** `PointLight` goes everywhere from a point, `SpotLight` in a cone, and
  `DirectionalLight` in one direction. `AmbientLight` is what there is in the dark.
- **How much.** With an `intensity` of 1, a surface that faces a white light has the color of its
  paint, at any distance unless there is a `reach`. What several lights add up to stops at white.
- **Shadows.** A light has them if it is told to, with `shadows()` or, for softer edges, with
  `soft_shadows(size)`. Surfaces and solids cast them, and something half seen through casts a
  lighter one. What is flat, such as a `Circle` or a text, has no shadow and keeps its color.
- **Shine.** `.shine(0.5)` on a surface or a solid gives it a highlight, from 0, as paper, to 1.
- **On and off.** The light of the camera goes away as the first light comes, and is back when the
  last one is faded out. To leave the scene in the dark, use `intensity(0.0)`.

`cargo run --release -p fernim --example lights -- --list` has three scenes with them.

`SceneConfig` has the light that there is without any of these:

```rust
let config = SceneConfig {
    light: Light::new(0.5, 0.5),
    ..SceneConfig::default()
};
```

The first number is the light that comes from everywhere, and the second the one that
comes from the camera. They are 0.35 and 0.65 by default. Write
`..SceneConfig::default()` in a `SceneConfig` literal: it may gain fields.

## Axes in space

```rust
let axes = Axes3D()
    .x_range(-3.0..=3.0, 1.0)
    .y_range(-3.0..=3.0, 1.0)
    .z_range(-20.0..=20.0, 10.0)
    .size(6.0, 6.0, 4.0)
    .numbers()
    .labels("x", "y", "z")
    .on(sc);
let waves = axes
    .plot_surface(|x, y| 12.0 * x.sin() * y.cos())
    .colorscale([BLUE, TEAL, YELLOW])
    .on(sc);
let helix = axes
    .parametric(|t| (t.cos(), t.sin(), 3.0 * t), 0.0..=TAU)
    .stroke(RED, 4.0)
    .on(sc);
let ball = Sphere(0.1).pin(axes.at(1.0, 0.0, 0.0)).on(sc);

sc.set_camera(Camera::default().orbit(-40.0 * DEGREES, 70.0 * DEGREES));
sc.play((Create(axes), Create(waves), Create(helix), FadeIn(ball)));
sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(4.0));
sc.play(axes.anim().z_range(-40.0..=40.0, 20.0)); // all of it follows
```

`Axes3D` are [axes](#axes-and-graphs) with a z, so all that is said there about ranges, about
`at`, `pin` and `attach`, and about following the axes is for them too. The box is 10 × 10 × 6
unless it has a `size`, and each axis has its own scale.

**From any side.** Ticks are small crosses, tips are cones, and numbers and labels face the camera.
With the default camera the z axis points at whoever looks, and its numbers are one over another:
tilt the camera before they are drawn.

**On them.** `plot_surface(f)` is the surface `z = f(x, y)` over the ranges of x and y, and
`parametric_surface(f, u, v)` takes an `f` that gives `(x, y, z)`. Both have `resolution`, `fill`,
`checkerboard`, `wireframe()` and `dots()`, as a [`Surface`](#surfaces), and `u_range` and `v_range`
to draw only a part. `colorscale` paints by height, from the first z of the axes to the last one.
`parametric(f, t)` is a curve in space, and `plot(f)` one on the plane `z = 0`.

`cargo run --release -p fernim --example axes_3d -- --list` has two scenes with them.

## Lines, arrows and dots with a body

A `Line`, an `Arrow` and a `Dot` are flat: a line is as wide in pixels from anywhere, and the tip of
an arrow and a dot are seen as a line from their side. In space there are `Line3D`, `Arrow3D` and
`Dot3D`, which are lit, hide what is behind them, and are smaller the farther they are.

```rust
let axes = Axes3D().on(sc);
let arrow = Arrow3D(ORIGIN, (2.0, 1.0, 2.0))
    .color(YELLOW)
    .attach(axes)
    .on(sc);
let line = Line3D((2.0, 1.0, 0.0), (2.0, 1.0, 2.0))
    .color(BLUE)
    .attach(axes)
    .on(sc);
let dot = Dot3D(ORIGIN).color(RED).pin(axes.at(2.0, 1.0, 2.0)).on(sc);
sc.play((Create(arrow), Create(line), FadeIn(dot)));

let to = axes.at(-1.0, 2.0, 1.0);
sc.play((
    arrow.anim().put_end_on(to),
    line.anim()
        .put_start_on(axes.at(-1.0, 2.0, 0.0))
        .put_end_on(to),
    dot.anim().move_to(to),
));
```

`radius` is how thick they are, in units of the scene (0.025, and 0.08 for a dot), and
`tip_size(length, width)` that of the tip of an arrow. `color`, `fill` and `fill_opacity` paint them.

**Their thickness.** A line and an arrow are made again between their ends, so they keep their
thickness and their tip when they get longer (`put_end_on`, `put_start_on`, and
`put_start_and_end_on` in an updater), turn into another one with a `Transform`, or go with some
axes that change (`attach`). An arrow too short for its tip is drawn smaller. `scale`, `apply_matrix`
and `apply_fn` do change it, as they move every point.

`Create` makes them grow from their start, the arrow with its tip on. A dot at some coordinates is
[pinned](#axes-and-graphs), because attached it would be stretched with the axes. To draw a curve on
a tube, use a `Cylinder`: what lies on a `Line3D` may go into it.

`cargo run --release -p fernim --example arrows_3d -- --list` has three scenes with them.

## Shaders over the scene

`FrameEffect` draws some items apart and passes their image through a shader, before it goes
over the rest:

```rust
let title = Text("Signal").font_size(120.0).on(sc);
let glitch = FrameEffect(title, Shader::glitch()).on(sc);
sc.play(FadeIn(title));
sc.play(FadeIn(glitch)); // the opacity is how much of the effect there is
sc.play(glitch.anim().param("strength", 0.06));
sc.play(FadeOut(glitch)); // and the title is as it was
```

It takes a handle, or several in a tuple, an array or a `Vec`. `FrameEffect::scene(shader)`
takes the whole scene, without its background. The items still move and change as always.

These shaders are ready, with the parameters that `param` changes:

| Shader | What it does | Parameters |
| --- | --- | --- |
| `Shader::glitch()` | a bad signal | `strength`, `bands` |
| `Shader::pixelate()` | large pixels | `size` |
| `Shader::ripple()` | waves that go out from a point | `center`, `height`, `length` |
| `Shader::swirl()` | turns what is near a point | `center`, `angle`, `radius` |
| `Shader::glow()` | light around the items | `radius`, `strength` |

To write your own, give the function `effect` in WGSL. It gets a place of the image, from
`(0, 0)` in the lower left corner to `(1, 1)`, and returns its color:

```rust
let red = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let color = image(uv);
    return vec4<f32>(color.r * params.strength, 0.0, 0.0, color.a);
}";
let circle = Circle(1.0).fill(WHITE, 1.0).on(sc);
let shader = Shader::new(red).param("strength", 1.0);
sc.play(FadeIn(FrameEffect(circle, shader)));
```

`image(uv)` is the color of the items there, `soft_image(uv, size)` a blurred one,
`frame.time` the seconds since the effect was added and `params` what you set with `param`: a
number, a point or a color. The rest is in the documentation of `Shader`. If the code is not
right, rendering ends with an error that has the line.

- An effect takes whole items, not a part of a group.
- What is in an effect is not seen in an `Inset`, unless the inset is in it too.
- The items of an effect and the rest do not hide each other by their depth.

The examples `frame_effects` and `shaders` have all of them.

### Masks

`Mask(items, shapes)` shows the items only where the shapes are:

```rust
let photo = Rectangle(8.0, 4.0).fill(BLUE, 1.0).on(sc);
let spot = Circle(1.0).on(sc);
let mask = Mask(photo, spot).feather(0.3).on(sc); // with a soft edge
sc.play(FadeIn(photo));
sc.play(FadeIn(mask));
sc.play(spot.anim().shift(RIGHT * 2.0));
sc.play(mask.anim().param("invert", 1.0)); // all but the circle
```

The shapes are items like any other, so they move, turn into others and can be a text, but since
the mask is added they are not drawn on their own. A shape without fill counts as filled.

Several shapes are their union: `Mask(photo, (one, two))`. For what two have in common, put
a mask in another one: `Mask(Mask(photo, one).on(sc), two)`. The parameters are `feather` and
`invert`, which `.feather(..)` and `.invert()` set from the start. The example is `masks`.

## Images and dots

```rust
let photo = Image("photo.jpg");
sc.play(FadeIn(photo.height(5.0)));

let helix = (0..500).map(|i| {
    let a = i as f32 * 0.05;
    Vec3::new(a.cos(), a.sin(), a * 0.1)
});
sc.add(Dots(helix).radius(3.0).fill(YELLOW, 1.0));
```

`Image` reads PNG and JPEG files of up to 8192 pixels on a side, and panics with the path and
your line if it cannot. `ImageItem::open` returns the error instead.
`ImageItem::from_pixels` takes pixels of your own. Without
`width` or `height`, one pixel of the image is one of a 1080p frame, or less if it does
not fit.

`Dots` is one item with many points, each drawn as a disc. Its radius is in pixels. Use
it instead of `Dot` for thousands of points, or for one that a zoom must not make larger
nor a tilted camera flatten.

## Dots that shine

```rust
let light = GlowDot(LEFT * 3.0).color(YELLOW).radius(0.5).on(sc);
sc.add(light.trace().stroke(YELLOW, 4.0).last(1.0)); // its tail
sc.play(light.anim().shift(RIGHT * 6.0));
sc.play(light.anim().scale(2.0).color(TEAL));
```

A `GlowDot` is a point with light around it, less and less until there is none at its `radius`
(0.32), which is in units of the scene. It is a single point for the renderer, so there can be
hundreds of them. It is round and faces the camera in space too, where it is smaller the farther
it is.

`glow_factor` is how much of the light is in the middle: 2 by default, more for a sharper point, and
0 for an even disc. To make other things shine, there is [`Shader::glow()`](#shaders-over-the-scene). For many at
once, a `Group` of them moves, turns and appears as any other:

```sh
cargo run --release -p fernim --example glow -- attractor -q hd
```

## SVG

```rust
let logo = Svg("logo.svg").height(4.0).on(sc);
sc.play(Write(logo));
let star = logo.select_id("star");
sc.play(star.anim().fill_color(YELLOW).shift(UP));
```

`select_id` finds an element by its `id`; `SvgItem::from_str` takes the SVG as
a string, and `SvgItem::from_file` returns the error of a file that cannot be read.
Linear gradients are kept, a radial one is drawn in its first color,
and filters, masks, clip paths and embedded images are ignored.

## The logo of fernim

To say what a video was made with:

```rust
let banner = FernimBanner().on(sc);
sc.play(Create(banner)); // only the f, written by a pen
sc.play(banner.anim().expand().duration(1.5)); // the name comes out
sc.play(Uncreate(banner));
```

`FernimLogo()` is the f alone. Both are items like any other: they can be scaled, moved and
recolored. `light_background()` gives them the colors for one, and `FernimBanner().expanded()` has the
name from the start. `cargo run -p fernim --example logo -- banner` shows it.

## Insets

```rust
let lens = Inset(4.2, 3.0)
    .to_edge(DR, 0.4)
    .look_at(dot, 0.6)
    .framed()
    .on(sc);
sc.play(lens.open());
sc.play(dot.anim().shift(LEFT * 4.0).duration(3.0)); // it goes along
sc.play(lens.close());
```

An inset is a rectangle on the screen where the scene is seen again, from near.
`look_at` takes a point, a handle, coordinates of some axes, the tip of
some [vectors](#figures-drawn-by-vectors) or a `fernim::core::scene::Follow`, which is a point that moves as a
function says, and how many units are seen from top to bottom. For a part of a group it takes
`sc.resolve(g.part(&[1]))`, which gives its handle, and not `g.part(&[1])`. `open()` starts over
that point and grows to its place.

- `framed()` adds a small frame around what it looks at and the lines from there, which come and
  go with the inset. The frame does not leave the screen: near an edge, the inset looks a bit to
  one side. `lens.frame()` and `lens.lines()` give both as items, to style them on their own.
- What is `fixed()` is not seen in it, and neither is another inset.
- It is always an upright rectangle.
- It covers what is under it, but the small frame is drawn over it. Put it where neither the
  figure nor that frame goes.
- With perspective, if the point is not what the camera looks at, `open()` starts almost over
  it, but not exactly.

## Slides

```rust
let circle = Circle(1.0).on(sc);
sc.play(Create(circle));
sc.next_slide().notes("Where will it stop?");
sc.play(circle.anim().shift(UP));
```

`sc.next_slide()` is where a slide of a presentation starts. What comes before the first one is a
slide too. It draws nothing and takes no time, and the video is the same.

What is said after it is about the slide that starts there:

| | |
|---|---|
| `.name("proof")` | its name |
| `.notes("Slowly")` | what only the one who presents sees |
| `.looped()` | it is shown again and again until one goes on; in the video, once |
| `.auto_next()` | when it ends, the next one starts by itself |

Two without time in between are one slide. If there is only a `sc.add(..)` between them, a
`sc.wait(..)` makes it a slide.

```sh
cargo run --release -- orbit --present
cargo run --release -- orbit --present --slide 3
cargo run --release -- orbit --present --screen 2   # fills the second screen
cargo run --release -- orbit --present --watch      # again each time the code changes
```

It waits before each slide, and these are the keys:

| Key | |
|---|---|
| →, Page Down | the next slide; if this one still moves, its end |
| ←, Page Up | as it was before this slide |
| Space | pauses, and goes on |
| `R` | this slide again |
| `V` | this slide backwards, without sound; again, forward |
| a number, Enter | that slide; 0 is the start, and Esc forgets the number |
| `B` | a black screen, and back; the scene waits |
| `N` | opens the window of the notes, or closes it |
| `F`, Esc | full screen, and back |
| `M` | without sound, and with it |
| `S` | saves the picture, also while the screen is black |
| `Q` | closes the window |

In a slide that is looped, → ends the lap and the next one starts without a jump. Another → does
not wait for it. A sound that goes past the end of its slide is cut there: a `sc.wait(..)` lets it
end. `-p` plays the scene without stops, and its bar has a taller mark where each slide starts. The
[example `orbit`](../fernim/examples/orbit.rs) has four.

The window of the notes has those of the slide on the screen, the time since you started and how the
next slide ends. With another screen it opens by itself. The keys work in both windows. Without the
feature `text`, the notes are in the terminal. `--screen 9` says which screens there are.

`Timeline::slides()` gives them, with their frames. `Timeline::frame_before(t)` is the picture
just before an instant: how a slide ends, with nothing of the next one yet.

## Saving scenes

A scene can be written to a file and opened again. The file has its objects and its steps, and
not the frames, so it can be read and changed:

```rust
use fernim::file::{SceneFile, registry};

fn circles(sc: &mut Scene) {
    let circle = Circle(1.0).color(YELLOW).on(sc);
    sc.play(Create(circle));
    sc.next_slide().notes("Where will it stop?");
    sc.play(circle.anim().shift(RIGHT * 2.0).duration(2.0));
}

let saved = SceneFile::of(SceneConfig::default(), circles); // it records the scene
for what in &saved.left_out {
    eprintln!("not saved: {what}");
}
let text = saved.file.to_string();

let opened = SceneFile::parse(&text)?.record(&registry())?;
let circle = opened.get::<VItem>("circle").unwrap(); // its handle
let mut scene = opened.scene; // it can go on
scene.play(FadeOut(circle));
```

The text is JSON, with one object and one step in each line:

```json
{
  "fernim": 5,
  "settings": {"fps": 60, "size": [1920, 1080], "background": "BACKGROUND"},
  "objects": [
    {"id": "circle", "make": {"Circle": {"radius": 1.0, "stroke": {"paint": "YELLOW", "width": 4.0}, "fill": {"paint": "TRANSPARENT", "opacity": 0.0}}}}
  ],
  "steps": [
    {"play": {"Create": {"item": "circle"}}},
    {"next_slide": {"notes": "Where will it stop?"}},
    {"play": {"anim": {"item": "circle", "do": [{"shift": [2.0, 0.0]}], "duration": 2.0}}}
  ]
}
```

An object has the name that `sc.name(..)` gives it, or one from what it is. If the file is wrong,
the error says where: ``step 3: there is no object `circel` in the scene``.

**What is not saved.** A closure is code, so it cannot be in the file. `saved.left_out` tells each
one with its line, such as `src/main.rs:12: always: it is a closure`, and the rest is saved:

- `sc.always`, `sc.simulate`, `Redraw`, `Trace::new(..)` and `Follow::new(..)`. The item is in the
  file as it is at that moment. With [`live`](#what-follows-a-formula) it is saved whole, because
  its formula is text: `{"id": "circle", "make": .., "live": {"radius": "2 r"}}`. `dot.trace()`, an `Inset` and `camera.anim().follow(..)` are saved
  whole when they go after an item, coordinates or a `tip()`.
- `anim().op(..)`, `.to(..)`, `.apply_fn(..)` and `Homotopy`. The file has a pause as long, and
  then the items as the animation left them.
- A curve, an area or a tangent of a closure. It is saved as its points, and still follows its
  axes. Those of a text, as `plot_expr("x^2")` and `tangent_expr("x^2", 1.0)`, are saved whole.
- A rate that is a closure, unless it has a name: `Rate::new(..).with_name("me/late")`, and
  `registry.rate(..)` to open it.
- A sound of `Sound::from_fn`. Those of a file and the ready ones are saved.
- A surface, and what a vector field has. Its arrows and its lines are saved as they are drawn, and
  the lines do not flow.

### Only some objects

An object can also be written by itself, as what draws it, with its parameters:

```rust
use fernim::file::{SceneFile, registry};

let mut file = SceneFile::new();
file.add("sun", Circle(1.0).fill(YELLOW, 1.0).shift(LEFT * 3.0))?;
file.add("axes", Axes().numbers().labels("x", "y"))?;
file.add("now", sc.get(curve).root().clone())?; // one that is in the scene, as it is now
let text = file.to_string();

let opened = SceneFile::parse(&text)?.open(&registry())?;
let axes = opened.get::<Axes>("axes").unwrap().on(sc);
opened.add_to(sc); // or all of them, shown
```

It is in the text as

```json
{"id": "sun", "make": {"Circle": {"radius": 1.0, "stroke": {"paint": "WHITE", "width": 4.0}, "fill": {"paint": "YELLOW", "opacity": 1.0}}}, "then": [{"shift": [-3.0, 0.0]}]}
```

Shapes, `Dots`, `GlowDot`, `Sphere` and the other solids, `Polyhedron`, `Line3D`, `Arrow3D`, `Dot3D`, `Axes`, `NumberPlane`, `Axes3D`,
`PolarPlane`, `ComplexPlane`, `NumberLine`, `Matrix`, `Table`, `Network`, `BarChart`, `FernimLogo`, `FernimBanner`, `Tex`,
`Text` and `DecimalNumber` are saved like that, and so are `ImageItem` and `SvgItem`, with the path of their
file: `registry().folder(..)` says where a relative one goes from. What was done to them with `shift`, `rotate`, `next_to`, `arrange`, `fixed` and the like
goes in `then`, and `vgroup!` keeps each thing inside with its own parameters.

Anything else made of curves is saved as its points: a function drawn from a closure, what an
animation left, or something changed by hand. It looks the same, but has no radius or text to
edit, and `file.objects[i].is.kind()` is then `"shape"`. What cannot be saved without losing
something is an error that says why.

**Objects of your own.** A type with the parameters, how it is drawn, and a name:

```rust
use fernim::file::{Object, SceneFile, registry};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Plus {
    size: f32,
    color: Color,
}

impl Object for Plus {
    const NAME: &'static str = "me/plus"; // with a prefix, so that it is no one else's
    type Item = VItem;
    fn draw(&self) -> VItem {
        let s = self.size;
        let lines = vgroup![Line((-s, 0.0), (s, 0.0)), Line((0.0, -s), (0.0, s))];
        vgroup![lines, Circle(s).color(self.color)]
    }
}
fernim::object!(Plus); // to use it as an item, and for `registry()` to have it

let plus = Plus {
    size: 0.5,
    color: RED,
};
sc.play(Create(plus.clone().shift(UP))); // as any other

let mut file = SceneFile::new();
file.add("plus", plus.shift(UP))?;
let plus: VItem = file.open(&registry())?.get("plus").unwrap();
```

It needs `serde = { version = "1", features = ["derive"] }` in your `Cargo.toml`. A program
without `Plus` can open the file too: it shows a box of dashes of the same size, tells it in
`missing()`, and does not lose the object if it saves the file again.

**Animations of your own.** Also a type with its parameters, a name, and `written`:

```rust
use fernim::core::scene::Recorder;
use fernim::file::{SavedAnimation, SceneFile, Written, registry, written};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Hop {
    item: Handle<VItem>,
    height: f32,
}

impl Animation for Hop {
    fn duration(&self) -> f32 {
        1.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (from, height) = (rec.state(self.item).clone(), self.height);
        rec.animate(
            self.item,
            0.0,
            1.0,
            Rate::new(there_and_back),
            move |a: f32| from.clone().shift(UP * height * a),
        );
    }
    fn written(&self) -> Written {
        written(self) // so that a scene can save it
    }
}

impl SavedAnimation for Hop {
    const NAME: &'static str = "me/hop";
}
fernim::animation!(Hop); // for `registry()` to have it

let saved = SceneFile::of(SceneConfig::default(), |sc| {
    let ball = sc.add(Circle(0.5));
    sc.play(Hop {
        item: ball,
        height: 2.0,
    });
});
let opened = saved.file.record(&registry())?;
assert!(opened.missing().is_empty());
```

A program without `Hop` opens the file too: nothing moves while it lasts, and `missing()` has its
name.

`object!` and `animation!` register the type as `#[scene]` does with a scene. Without the feature
`auto-register`, do it by hand: `let mut r = registry(); r.object::<Plus>().animation::<Hop>();`.

## Features and build time

All are on by default, but for the plugins, which are in `plugins` all together.

| Feature | What it adds | Main dependency |
| --- | --- | --- |
| `text` | `Text`, `Tex`, `DecimalNumber`, `Code`, their animations, the numbers and labels of the axes, and `fernim::recipes` | `typst` |
| `svg` | `Svg` and `SvgItem` | `usvg` |
| `audio` | `Sound` and what goes with it. It needs `ffmpeg` to read files, and `ffplay` for the preview | |
| `video` | `Video` and what goes with it. It needs `ffmpeg` and `ffprobe`, and brings `audio` | |
| `images` | `Image` and `ImageItem::open`, for PNG and JPEG files | `image`, which Typst uses too |
| `player` | `-p`, the preview window | `winit` |
| `slides` | `--present`, which shows a scene slide by slide. It brings `player` | |
| `files` | `fernim::file`, to save objects | `serde` and `serde_json`, which Typst uses too |
| `auto-register` | `#[scene]` and `fernim::run()`, and that a file knows the types in `object!` and `animation!` | `inventory` |
| `fourier` | Figures drawn by vectors that turn, and their Fourier series. Not on by default | |
| `waves` | Series of functions, their frequencies and the circles that draw them. Not on by default | |
| `bio` | DNA, inheritance, trees of life and plants. Not on by default | |
| `geo` | Maps of the world and a globe. Not on by default | |
| `physics` | Collisions, rays of light and electric charges. Not on by default | |
| `circuits` | Electric circuits and logic gates. Not on by default | |
| `algorithms` | Sorting, trees, lists, stacks, mazes and searches in graphs. Not on by default | |
| `chemistry` | Molecules, also in space, orbitals, reactions, atoms and the periodic table. Not on by default | |
| `rubik` | A Rubik's cube that is turned with its moves. Not on by default | |
| `stats` | Distributions, histograms, curves through points, intervals and tests. Not on by default | |
| `dynamics` | Differential equations, pendulums, springs and maps. Not on by default | |

Typst is large. A clean debug build of fernim on a Ryzen 5 5500U laptop, with
`-j3` and little free memory, before there was a `player` feature, which adds some 50
crates:

| | Time | `target` | Crates |
| --- | --- | --- | --- |
| default features | 5 min 52 s | 1.8 GB | 345 |
| `default-features = false` | 2 min 8 s | 0.5 GB | 100 |

You pay for it once: after that, only your own crate is rebuilt. To leave out
what you do not use:

```toml
[dependencies]
fernim = { git = "https://github.com/thaleoo/fernim", default-features = false, features = ["svg", "auto-register"] }
```

## Flags

| Flag | Meaning |
| --- | --- |
| `-q preview` | 854x480 |
| `-q hd` | 1280x720 |
| `-q fhd` | 1920x1080 (default) |
| `-q uhd` | 3840x2160 |
| `--fps N` | frames per second (default 60, or 25 for a GIF) |
| `--msaa N` | samples per pixel for fill edges: 1, 2, 4 (default) or 8 |
| `-s`, `--save-last-frame` | PNG of the last frame instead of a video |
| `-o PATH` | output file |
| `--format F` | `mp4`, `gif`, `mov` or `webm` |
| `-t`, `--transparent` | without background |
| `-p`, `--preview` | play the scene in a window, without writing a file |
| `--at SECONDS` | where the preview starts |
| `--present` | present the scene slide by slide, without writing a file |
| `--slide NUMBER` | the slide before which the presentation starts |
| `--screen NUMBER` | the screen that the presentation fills |
| `--watch` | build again when the code changes, and replace the window |
| `--features LIST` | the features for those builds |
| `-l`, `--list` | list the scenes |
