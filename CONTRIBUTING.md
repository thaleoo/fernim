# Contributing

Bug reports, ideas and pull requests go in [GitHub](https://github.com/thaleoo/fernim). For a large
change, or a new dependency, open an issue first to talk about it.

A bug is easiest to find with the shortest scene that shows it, the command that you ran, and your
system and GPU.

## Building

You need Rust 1.92 or newer, and `ffmpeg` for the videos.

```sh
git clone https://github.com/thaleoo/fernim
cd fernim
cargo run --release -p fernim --example shapes -- circle_to_square -p
```

| Folder | What is there |
| --- | --- |
| `fernim-core` | scenes, items, animations, the camera and the scene files. It draws nothing |
| `fernim-render` | draws a frame on the GPU, and the video |
| `fernim-text`, `fernim-svg` | text and formulas with Typst, and SVG files |
| `fernim-player`, `fernim-slides` | the preview window, and the presentations |
| `fernim-audio`, `fernim-video` | sound, and videos inside of a scene |
| `fernim-macros` | `#[scene]` and the derives |
| `fernim` | what people use: all of the above, the command line, the examples and the gallery |
| the others | plugins, one for each subject. Each one is a feature of `fernim`, off by default |

## Before a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-features --all-targets
cargo test --workspace --all-features
```

- **Images.** Some tests draw on the GPU and compare the result with the images in `tests/golden`.
  Without a GPU, with a driver that draws on the processor, a few of them can fail by some pixels.
  If a change is meant to look different, `FERNIM_BLESS=1 cargo test` writes the images again: look
  at each one before you commit it.
- **The guide.** Each block of Rust in [`docs/guide.md`](docs/guide.md) and of the README is
  also in `fernim/tests/guide.rs`, where it is compiled. Change both.
- **One subject** for each branch and pull request. Say what someone who uses fernim will notice, and
  add a scene or an image if it is something that is seen.
- **English** in the code, the comments and the docs.

The API can change without keeping what was there before, as long as the guide and the examples change
with it.

## The images of the README

The GIFs of `assets/` come from scenes of this repository. When one of those scenes changes, write its
GIF again:

```sh
render() { cargo run --release -p fernim --example $1 -- $2 -q hd --fps 25 -o /tmp/$3.mp4; }
to_gif() { # name, start, seconds, speed
  ffmpeg -y -ss $2 -t $3 -i /tmp/$1.mp4 -filter_complex "setpts=PTS/$4,fps=15,crop=iw*0.82:ih,scale=400:-1:flags=lanczos,
    split[a][b];[a]palettegen=max_colors=64:stats_mode=diff[p];
    [b][p]paletteuse=dither=none:diff_mode=rectangle" assets/$1.gif
}
render letters letters letters     && to_gif letters 4.8 9.8 1.5
render glow attractor attractor    && to_gif attractor 3 7 1
render axes_3d waves surface       && to_gif surface 4.5 8 1
```

`slope.gif` is the code of the README itself, in a program of its own, without the `crop` and at a width
of 720.
