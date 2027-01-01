//! The progress bar: where its rectangles go and what a click on it means.

use crate::playback::Playback;
use crate::stage::Progress;
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLACK, WHITE};
use fernim_render::ScreenRect;

// sizes in logical pixels
/// Height of the strip along the bottom, all of which can be clicked.
const STRIP: f64 = 24.0;
/// Space between the track and each side of the window.
const INSET: f64 = 12.0;
const TRACK: f64 = 4.0;
const MARK_WIDTH: f64 = 2.0;
const MARK_HEIGHT: f64 = 10.0;
/// The mark of a slide goes from the top of the strip to the bottom, almost.
const SLIDE_HEIGHT: f64 = 18.0;
/// Least distance between two marks.
const MARK_GAP: f64 = 3.0;

/// The bar of a window of a given size, in the pixels of the window.
pub(crate) struct Bar {
    width: f64,
    height: f64,
    /// Physical pixels for each logical one.
    scale: f64,
    /// Height of the strip.
    strip: f64,
    /// Left side of the track.
    left: f64,
    /// Width of the track.
    track: f64,
}

impl Bar {
    pub(crate) fn new(window: (u32, u32), scale: f64) -> Self {
        let (width, height) = (f64::from(window.0), f64::from(window.1));
        let left = (INSET * scale).min(width / 4.0);
        Self {
            width,
            height,
            scale,
            strip: (STRIP * scale).min(height),
            left,
            track: width - 2.0 * left,
        }
    }

    /// The strip, the track, the part already played, a mark for each slide and one for each
    /// cut.
    pub(crate) fn rects(&self, progress: Progress<'_>) -> Vec<ScreenRect> {
        let Progress { playback, slides } = progress;
        let top = self.height - self.strip;
        // centered in the strip
        let rect = |x: f64, width: f64, height: f64, color: Color, opacity: f32| {
            let height = height.min(self.strip);
            ScreenRect {
                x: x as f32,
                y: (top + (self.strip - height) / 2.0) as f32,
                width: width as f32,
                height: height as f32,
                color,
                opacity,
            }
        };
        let thickness = TRACK * self.scale;
        let played = self.position(playback.frame(), playback) - self.left;
        let mut rects = vec![
            rect(0.0, self.width, self.strip, BLACK, 0.6),
            rect(self.left, self.track, thickness, WHITE, 0.25),
            rect(self.left, played, thickness, WHITE, 0.85),
        ];

        let width = (MARK_WIDTH * self.scale).min(self.left);
        // in order, where there is a mark; a slide goes before a cut
        let mut marks: Vec<f64> = Vec::new();
        for (frames, height, opacity) in [
            (slides, SLIDE_HEIGHT, 0.95),
            (playback.cuts(), MARK_HEIGHT, 0.55),
        ] {
            // the first frame is where the track starts
            for &frame in frames.iter().filter(|&&frame| frame > 0) {
                let x = self.position(frame, playback);
                let i = marks.partition_point(|mark| *mark < x);
                let near = marks[i.saturating_sub(1)..].iter().take(2);
                if near
                    .into_iter()
                    .all(|m| (x - m).abs() >= MARK_GAP * self.scale)
                {
                    let height = height * self.scale;
                    rects.push(rect(x - width / 2.0, width, height, WHITE, opacity));
                    marks.insert(i, x);
                }
            }
        }
        rects
    }

    /// The frame that a click at `(x, y)` asks for, or `None` if it misses the bar.
    pub(crate) fn frame_at(&self, x: f64, y: f64, playback: &Playback) -> Option<usize> {
        let is_across = (0.0..self.width).contains(&x);
        let is_down = (self.height - self.strip..self.height).contains(&y);
        (is_across && is_down).then(|| self.frame_along(x, playback))
    }

    /// The frame nearest to `x`, at any height: what dragging asks for once it has
    /// started on the bar.
    pub(crate) fn frame_along(&self, x: f64, playback: &Playback) -> usize {
        if self.track <= 0.0 {
            return 0;
        }
        let part = ((x - self.left) / self.track).clamp(0.0, 1.0);
        (part * (playback.frames() - 1) as f64).round() as usize
    }

    /// Where `frame` is on the track: the first one at its left end, the last at its right.
    fn position(&self, frame: usize, playback: &Playback) -> f64 {
        let last = (playback.frames() - 1).max(1);
        self.left + self.track * frame as f64 / last as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::Command;

    fn playback(frames: usize, cuts: &[usize]) -> Playback {
        Playback::new(frames, 60, cuts.to_vec())
    }

    fn rects(bar: &Bar, playback: &Playback) -> Vec<ScreenRect> {
        let slides = &[];
        bar.rects(Progress { playback, slides })
    }

    /// The rectangles after the strip, the track and the played part.
    fn marks(bar: &Bar, p: &Playback) -> Vec<ScreenRect> {
        rects(bar, p).split_off(3)
    }

    #[test]
    fn a_click_picks_the_frame_under_it() {
        let p = playback(101, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        assert_eq!(bar.frame_at(500.0, 590.0, &p), Some(50));
        assert_eq!(bar.frame_at(0.0, 590.0, &p), Some(0));
        assert_eq!(bar.frame_at(999.9, 599.9, &p), Some(100));
    }

    #[test]
    fn outside_the_bar_there_is_no_frame() {
        let p = playback(101, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        for (x, y) in [
            (500.0, 575.0),
            (500.0, 600.0),
            (-1.0, 590.0),
            (1000.0, 590.0),
        ] {
            assert_eq!(bar.frame_at(x, y, &p), None, "{x} {y}");
        }
    }

    #[test]
    fn the_grab_zone_is_taller_than_the_track() {
        let p = playback(101, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        let track = rects(&bar, &p)[1];
        assert!(bar.frame_at(500.0, f64::from(track.y) - 5.0, &p).is_some());
    }

    #[test]
    fn dragging_reaches_past_the_bar() {
        let p = playback(101, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        assert_eq!(bar.frame_along(-50.0, &p), 0);
        assert_eq!(bar.frame_along(500.0, &p), 50);
        assert_eq!(bar.frame_along(5000.0, &p), 100);
    }

    #[test]
    fn the_played_part_grows_to_the_end_of_the_track() {
        let mut p = playback(101, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        let played = |p: &Playback| (rects(&bar, p)[1], rects(&bar, p)[2]);
        assert_eq!(played(&p).1.width, 0.0);
        p.apply(Command::Seek(50));
        let (track, part) = played(&p);
        assert_eq!((part.x, part.width), (track.x, track.width / 2.0));
        p.apply(Command::End);
        let (track, part) = played(&p);
        assert_eq!(part.width, track.width);
    }

    #[test]
    fn a_click_on_the_end_of_the_played_part_keeps_the_frame() {
        let mut p = playback(101, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        for frame in [1, 33, 99] {
            p.apply(Command::Seek(frame));
            let part = rects(&bar, &p)[2];
            let end = f64::from(part.x + part.width);
            assert_eq!(bar.frame_along(end, &p), frame);
        }
    }

    #[test]
    fn scale_multiplies_the_sizes() {
        let p = playback(101, &[0, 50]);
        let one = rects(&Bar::new((1000, 600), 1.0), &p);
        let two = rects(&Bar::new((1000, 600), 2.0), &p);
        assert_eq!(one.len(), two.len());
        // the played part has no width at the first frame
        for i in [0, 1, 3] {
            assert_eq!(two[i].height, 2.0 * one[i].height, "{i}");
        }
        assert_eq!(two[3].width, 2.0 * one[3].width);
        assert!(
            Bar::new((1000, 600), 2.0)
                .frame_at(500.0, 560.0, &p)
                .is_some()
        );
    }

    #[test]
    fn a_mark_for_each_cut_but_the_first() {
        let p = playback(101, &[0, 25, 50]);
        let bar = Bar::new((1000, 600), 1.0);
        let marks = marks(&bar, &p);
        assert_eq!(marks.len(), 2);
        let centers: Vec<f64> = marks
            .iter()
            .map(|m| f64::from(m.x + m.width / 2.0))
            .collect();
        assert_eq!(bar.frame_along(centers[0], &p), 25);
        assert_eq!(bar.frame_along(centers[1], &p), 50);
    }

    #[test]
    fn the_mark_of_a_slide_is_taller_and_goes_before_that_of_a_cut() {
        let playback = &playback(1001, &[0, 99, 100, 101, 500]);
        let bar = Bar::new((1000, 600), 1.0);
        let slides = &[0, 100, 300];
        let marks = bar.rects(Progress { playback, slides }).split_off(3);
        let found: Vec<_> = (marks.iter())
            .map(|m| {
                let x = f64::from(m.x + m.width / 2.0);
                (bar.frame_along(x, playback), m.height)
            })
            .collect();
        assert_eq!(found, [(100, 18.0), (300, 18.0), (500, 10.0)]);
    }

    #[test]
    fn marks_too_close_are_left_out() {
        // under 1 px for each frame, so 3 px are more than 3 frames
        let cuts: Vec<usize> = (0..1000).collect();
        let p = playback(1000, &cuts);
        let marks = marks(&Bar::new((1000, 600), 1.0), &p);
        assert!(marks.len() > 200, "{}", marks.len());
        for pair in marks.windows(2) {
            let gap = pair[1].x - pair[0].x;
            assert!((3.0..5.0).contains(&gap), "{gap}");
        }
    }

    #[test]
    fn one_frame_or_a_tiny_window() {
        for window in [(1000, 600), (1, 1), (0, 0)] {
            for p in [playback(1, &[0]), playback(100, &[0, 50])] {
                let bar = Bar::new(window, 2.0);
                for r in rects(&bar, &p) {
                    let values = [r.x, r.y, r.width, r.height];
                    assert!(
                        values.iter().all(|v| v.is_finite() && *v >= 0.0),
                        "{window:?} {r:?}"
                    );
                }
                bar.frame_at(0.0, 0.0, &p);
                assert!(bar.frame_along(0.5, &p) < p.frames());
            }
        }
        let p = playback(1, &[0]);
        let bar = Bar::new((1000, 600), 1.0);
        assert_eq!(bar.frame_at(700.0, 590.0, &p), Some(0));
    }
}
