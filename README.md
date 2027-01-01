<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/thaleoo/fernim/main/assets/logo-dark.svg">
  <img src="https://raw.githubusercontent.com/thaleoo/fernim/main/assets/logo-light.svg" alt="fernim" width="340">
</picture>

**Math animations, written in Rust**

Write an animation as a function, watch it in a window while you change it, and render it to MP4,
WebM, GIF or PNG.

[Guide](https://github.com/thaleoo/fernim/blob/main/docs/guide.md) · [Examples](https://github.com/thaleoo/fernim/tree/main/fernim/examples) · [Gallery](https://github.com/thaleoo/fernim/tree/main/fernim/gallery) · [Contributing](https://github.com/thaleoo/fernim/blob/main/CONTRIBUTING.md)

</div>

<table>
  <tr>
    <td width="33%"><img src="https://raw.githubusercontent.com/thaleoo/fernim/main/assets/letters.gif" alt="A grid of letters is rolled up into rings by the complex exponential"></td>
    <td width="33%"><img src="https://raw.githubusercontent.com/thaleoo/fernim/main/assets/attractor.gif" alt="Sixty lights with tails go around the Lorenz attractor"></td>
    <td width="33%"><img src="https://raw.githubusercontent.com/thaleoo/fernim/main/assets/surface.gif" alt="A ball goes around over a wavy surface with its axes"></td>
  </tr>
  <tr>
    <td align="center"><a href="https://github.com/thaleoo/fernim/blob/main/fernim/gallery/letters.rs">Complex exponential</a></td>
    <td align="center"><a href="https://github.com/thaleoo/fernim/blob/main/fernim/examples/glow.rs">Lorenz attractor</a></td>
    <td align="center"><a href="https://github.com/thaleoo/fernim/blob/main/fernim/examples/axes_3d.rs">Surface on 3D axes</a></td>
  </tr>
</table>

## A scene is a function

```rust
use fernim::prelude::*;

/// A tangent goes along a sine, and its slope draws the cosine.
#[scene]
fn slope(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=TAU, 1.0)
        .y_range(-1.5..=1.5, 1.0)
        .size(11.0, 5.4)
        .to_edge(DOWN, 0.5)
        .on(sc);
    let sine = axes.plot(f32::sin).stroke(BLUE, 7.0);
    let formula = Tex("dif / (dif x) sin(x) = cos(x)")
        .t2c([("sin(x)", BLUE), ("cos(x)", ORANGE)])
        .to_edge(UP, 0.5);

    // These two are drawn again in every frame, where `x` is.
    let x = sc.add(ValueTracker(0.0));
    let tangent = Redraw(move |cx| {
        let line = cx.get(axes).tangent(f32::sin, cx.value(x));
        line.stroke(YELLOW, 6.0)
    });
    let cosine = Redraw(move |cx| {
        let curve = cx.get(axes).plot(f32::cos);
        curve.domain(0.0..=cx.value(x).max(0.01)).stroke(ORANGE, 7.0)
    });

    sc.play((Create(axes), Create(sine), Write(formula)));
    sc.play((Create(tangent), FadeIn(cosine)));
    sc.play(x.anim().value(TAU).duration(5.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
```

<div align="center">
  <img src="https://raw.githubusercontent.com/thaleoo/fernim/main/assets/slope.gif" alt="A tangent goes along a sine, and its slope draws the cosine" width="720">
</div>

```sh
cargo run --release -- slope -p           # watch it in a window
cargo run --release -- slope -p --watch   # and again each time the code changes
cargo run --release -- slope              # render it to outputs/
```

## What it has

- **Graphs** whose curves, areas, tangents and labels follow the axes when their ranges change.
- **Formulas** with [Typst](https://typst.app), which is compiled into your program: there is no
  LaTeX to install. Any part of a formula can be picked by writing it.
- **3D** on the GPU: surfaces, solids, lights with shadows, transparency and a camera that moves.
- **A preview window** to pause, go frame by frame and drag to any moment.
- **Slides**: `--present` goes through a scene step by step, with another window for your notes.
- **Sound**, videos inside of a scene, SVG files, and scenes saved as text files.
- **Plugins** for algorithms, biology, chemistry, circuits, dynamics, Fourier series, maps,
  physics, the Rubik's cube, statistics and waves. Each one is a
  [feature](https://github.com/thaleoo/fernim/blob/main/docs/guide.md#features-and-build-time) that you turn on if you need it.

## Installation

You need Rust 1.92 or newer, a GPU with Vulkan, Metal or DirectX 12, and
[ffmpeg](https://ffmpeg.org) to render videos.

fernim is not on crates.io yet, so depend on it through git:

```toml
[dependencies]
fernim = { git = "https://github.com/thaleoo/fernim" }
```

Or look at the examples first:

```sh
git clone https://github.com/thaleoo/fernim
cd fernim
cargo run --release -p fernim --example glow -- attractor -p
```

The first build takes some minutes, most of them for Typst. The next ones only build your own code.

> [!NOTE]
> fernim is young. Its API still changes without notice. Its tests pass on Linux, Windows and macOS, but
> it has only been used on Linux.

## Learn more

- The [guide](https://github.com/thaleoo/fernim/blob/main/docs/guide.md) goes through everything, from the first scene to objects of your own.
- [Coming from Manim](https://github.com/thaleoo/fernim/blob/main/docs/guide.md#coming-from-manim) says what each thing is called here.
- [`examples`](https://github.com/thaleoo/fernim/tree/main/fernim/examples) has short scenes, each file about one thing, and
  [`gallery`](https://github.com/thaleoo/fernim/tree/main/fernim/gallery) has others to look at.
- [`editors`](https://github.com/thaleoo/fernim/tree/main/editors) has snippets for VS Code and Zed.

To report a bug or change something, see [CONTRIBUTING.md](https://github.com/thaleoo/fernim/blob/main/CONTRIBUTING.md).

## Inspiration

fernim takes inspiration from [JAnim](https://github.com/jkjkil4/JAnim) and from the two editions of
Manim: [the original](https://github.com/3b1b/manim), by 3Blue1Brown, and
[that of the community](https://github.com/ManimCommunity/manim).

## License

[MIT](https://github.com/thaleoo/fernim/blob/main/LICENSE)
