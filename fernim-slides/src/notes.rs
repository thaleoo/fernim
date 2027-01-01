//! The window of who presents: the notes, the time and how the next slide ends.

use crate::presenter::Page;
use fernim_core::prelude::*;
use fernim_core::timeline::{Frame, Timeline};
use fernim_player::stage::Painter;
use fernim_render::{GpuContext, RenderError, RenderOptions, Renderer};
use fernim_text::Text;
use std::collections::HashMap;

/// Space to the sides of the window.
const MARGIN: f32 = 0.45;
/// How wide the notes are, and the picture of the next slide.
const NOTES: f32 = 8.2;
const NEXT: f32 = 4.7;
/// How high the line below the notes is, with the time.
const FOOT: f32 = 1.3;
/// The sizes of the notes: the first one with which they fit.
const SIZES: [f32; 5] = [36.0, 30.0, 25.0, 21.0, 17.0];
/// How wide the picture of the next slide is, in pixels.
const PIXELS: u32 = 800;

pub(crate) struct Notes<'a> {
    timeline: &'a Timeline,
    config: SceneConfig,
    /// How the slides that were next end, or nothing if it cannot be drawn.
    ends: HashMap<usize, Option<ImageItem>>,
    /// The last notes, which are set only once.
    last: Option<(String, VItem)>,
}

/// `words` so that Typst writes them as they are, with their lines.
fn plain(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.trim().chars() {
        if c == '\n' {
            out.push_str(" \\");
        } else if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Like `12:07`, or `1:12:07`.
fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

/// The notes as large as they fit in `height`.
fn set(words: &str, height: f32) -> VItem {
    let words = plain(words);
    let text = |size| -> VItem { Text(&*words).font_size(size).wrap(NOTES).into() };
    let mut fits = SIZES.iter().map(|size| text(*size));
    let found = fits.find(|t| t.height() <= height);
    found.unwrap_or_else(|| text(SIZES[SIZES.len() - 1]).fit_height(height))
}

impl<'a> Notes<'a> {
    pub(crate) fn new(timeline: &'a Timeline) -> Self {
        let config = SceneConfig {
            width: 1280,
            height: 720,
            ..SceneConfig::default()
        };
        Self {
            timeline,
            config,
            ends: HashMap::new(),
            last: None,
        }
    }

    /// How the slide `n` ends.
    fn end(&self, n: usize, gpu: &GpuContext) -> Result<ImageItem, RenderError> {
        let time = self.timeline.slides()[n].times.end;
        let frame = self.timeline.frame_before(time);
        let frame = frame.map_err(|source| RenderError::Eval { time, source })?;
        let options = RenderOptions::from(self.timeline.config());
        let height = u64::from(options.height) * u64::from(PIXELS) / u64::from(options.width);
        let options = RenderOptions {
            width: PIXELS,
            height: (height as u32).clamp(1, 2 * PIXELS),
            ..options
        };
        let image = Renderer::new(gpu, options)?.render(&frame)?;
        let pixels = Pixels::from_rgba(image.width, image.height, image.rgba);
        Ok(ImageItem::from_pixels(
            pixels.expect("fernim: an image has all its pixels"),
        ))
    }
}

impl Painter<Page> for Notes<'_> {
    fn options(&self) -> RenderOptions {
        RenderOptions::from(&self.config)
    }

    fn paint(&mut self, page: &Page, gpu: &GpuContext) -> Frame {
        let mut scene = Scene::new(self.config.clone());
        let sc = &mut scene;
        let corner = sc.frame().corner(UL) + RIGHT * MARGIN + DOWN * MARGIN;
        let (left, top) = (corner.x, corner.y);

        if self
            .last
            .as_ref()
            .is_none_or(|(words, _)| *words != page.notes)
        {
            let notes = set(&page.notes, 2.0 * top - FOOT);
            self.last = Some((page.notes.clone(), notes));
        }
        if let Some((_, notes)) = self.last.clone().filter(|_| !page.notes.trim().is_empty()) {
            sc.add(put(notes, UL, corner));
        }

        let right = Vec3::new(-left - NEXT / 2.0, top, 0.0);
        match page.next {
            Some(n) => {
                if !self.ends.contains_key(&n) {
                    let end = self.end(n, gpu);
                    let end = end.inspect_err(|e| eprintln!("error: the next slide: {e}"));
                    self.ends.insert(n, end.ok());
                }
                let mut under = right;
                if let Some(Some(image)) = self.ends.get(&n) {
                    let mut image = image.clone().width(NEXT).build();
                    let most = 2.0 * top - FOOT - 0.6;
                    if image.height() > most {
                        image = image.fit_height(most);
                    }
                    let image = put(image, UP, right);
                    let edge = Rectangle(image.width(), image.height()).stroke(GRAY, 1.5);
                    let edge = edge.move_to(image.center());
                    under += DOWN * image.height();
                    sc.add(image);
                    sc.add(edge);
                }
                sc.add(put(small("Next"), UP, under + DOWN * 0.15));
            }
            None => drop(sc.add(put(small("This is the last one"), UP, right))),
        }

        let foot = -top;
        let seconds = page.since.map_or(0, |since| since.elapsed().as_secs());
        let time = Text(plain(&clock(seconds))).font_size(56.0);
        sc.add(put(time.into(), DL, Vec3::new(left, foot, 0.0)));
        let label = Text(plain(&page.label)).font_size(30.0);
        sc.add(put(label.into(), DR, Vec3::new(-left, foot, 0.0)));

        let timeline = scene.finish();
        let frame = timeline.frame_at(0.0);
        frame.expect("fernim: nothing here depends on the time")
    }
}

fn small(words: &str) -> VItem {
    Text(words).font_size(24.0).color(GRAY).into()
}

/// Moves `v` so that its corner, or the middle of its side, is at `at`.
fn put(v: VItem, corner: Vec3, at: Vec3) -> VItem {
    let Some((min, max)) = v.bounding_box() else {
        return v;
    };
    let part = (corner + Vec3::ONE) / 2.0;
    v.shift(at - (min + (max - min) * part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::item::Kind;
    use std::time::{Duration, Instant};

    fn page(notes: &str, next: Option<usize>) -> Page {
        Page {
            label: "2/3 proof".into(),
            notes: notes.into(),
            next,
            since: Instant::now().checked_sub(Duration::from_secs(754)),
        }
    }

    #[test]
    fn a_clock_has_hours_only_if_it_needs_them() {
        for (seconds, text) in [
            (0, "00:00"),
            (754, "12:34"),
            (3600, "1:00:00"),
            (45_296, "12:34:56"),
        ] {
            assert_eq!(clock(seconds), text);
        }
    }

    #[test]
    fn notes_are_written_as_they_are() {
        for words in [
            "1. $5 * 3 #let \\ [a] _b_ `c` <d> @e // f",
            "- one\n\n+ two\n= three",
            "Café? \"Élan\" ~ it's",
            "\n",
            "",
        ] {
            Text(plain(words)).try_build().unwrap();
        }
        let [one, two] = ["a", "a\nb"].map(|words| set(words, 9.0).height());
        assert!(two > 1.5 * one, "{one} {two}");
        // a line may start with a sign
        let signs = ["a\n-b", "a\n#b", "a\n\\b"].map(|words| set(words, 9.0).children.len());
        assert_eq!(signs, [3; 3]);
    }

    #[test]
    fn long_notes_get_smaller_until_they_fit() {
        for times in [1, 30, 100, 600] {
            let notes = set(&"some words ".repeat(times), 5.0);
            assert!(notes.height() <= 5.001 && notes.width() <= NOTES + 0.01);
        }
    }

    #[test]
    fn everything_is_in_the_window() {
        let Ok(gpu) = GpuContext::new() else { return };
        let mut sc = Scene::new(SceneConfig::default());
        for color in [BLUE, RED, GREEN] {
            sc.next_slide();
            sc.play(FadeIn(Circle(2.0).fill(color, 1.0)));
        }
        let timeline = sc.finish();
        let mut notes = Notes::new(&timeline);
        for (words, next) in [("Why is it a circle?", Some(1)), ("", None)] {
            let frame = notes.paint(&page(words, next), &gpu);
            let images = frame
                .items
                .iter()
                .filter(|v| matches!(v.kind, Kind::Image(_)));
            assert_eq!(images.count(), usize::from(next.is_some()));
            for v in &frame.items {
                let Some((min, max)) = v.bounding_box() else {
                    continue;
                };
                assert!(min.x > -7.1 && max.x < 7.1 && min.y > -4.0 && max.y < 4.0);
            }
        }
        assert!(notes.ends[&1].is_some());
    }
}
