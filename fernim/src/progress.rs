//! The progress bar of the command line, and the line left when a video is done.

use console::Term;
use fernim_render::Progress;
use indicatif::style::ProgressTracker;
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressState, ProgressStyle, TermLike};
use std::fmt::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The bar is redrawn this often, also while no frame is done, so the clock never stops.
const REDRAW: Duration = Duration::from_millis(100);

/// How long frames are timed before the speed and the time left are shown. The first ones
/// say little: they fill ffmpeg's queues, or wait for it to start.
const SETTLE: Duration = Duration::from_secs(1);

/// The bar itself has at least this many columns: the numbers that leave less are not shown.
const MIN_BAR: usize = 8;

/// The bar of one video.
///
/// ```text
/// ━━━━━━━━━━━━━━━━━╸─────────   62 %  409/660   71 fps  0:05 < 0:03
/// ```
///
/// In a narrow terminal the speed is left out, and then the count.
pub(crate) struct Bar {
    bar: ProgressBar,
    term: Arc<dyn TermLike>,
}

impl Bar {
    /// A bar on stderr at 0 %, whose clock started at `started`. If stderr is not a
    /// terminal nothing is ever drawn.
    pub(crate) fn stderr(total: usize, started: Instant) -> Bar {
        let term = Arc::new(Term::stderr());
        let bar = Bar::new(ProgressDrawTarget::stderr(), term, total, started);
        if !bar.bar.is_hidden() {
            bar.bar.enable_steady_tick(REDRAW);
        }
        bar
    }

    /// `term` is the terminal of `target`.
    fn new(
        target: ProgressDrawTarget,
        term: Arc<dyn TermLike>,
        total: usize,
        started: Instant,
    ) -> Bar {
        let numbers = Numbers {
            term: term.clone(),
            first_frame: None,
        };
        let style = ProgressStyle::with_template("{wide_bar:.cyan/dim}  {numbers}")
            .expect("the template is valid")
            .progress_chars("━╸─")
            .with_key("numbers", numbers);

        let bar = ProgressBar::with_draw_target(Some(total as u64), target)
            .with_style(style)
            .with_elapsed(started.elapsed());
        bar.tick();
        Bar { bar, term }
    }

    /// Shows how far the video has got.
    pub(crate) fn update(&self, p: Progress) {
        let first = self.bar.position() == 0;
        self.bar.set_position(p.done as u64);
        if first {
            // Starting ffmpeg says nothing about the speed.
            self.bar.reset_eta();
        }
    }

    /// Removes the bar.
    pub(crate) fn finish(self) {
        self.bar.finish_and_clear();
    }

    /// Leaves the bar where it stopped, with the cursor on the line below. Removes it if no
    /// frame was done.
    pub(crate) fn fail(self) {
        if self.bar.is_hidden() || self.bar.position() == 0 {
            self.bar.finish_and_clear();
        } else {
            self.bar.abandon();
            let _ = self.term.write_line("");
        }
    }
}

/// What goes after the bar, as much of it as fits in the terminal.
#[derive(Clone)]
struct Numbers {
    term: Arc<dyn TermLike>,
    first_frame: Option<Instant>,
}

impl ProgressTracker for Numbers {
    fn clone_box(&self) -> Box<dyn ProgressTracker> {
        Box::new(self.clone())
    }

    fn tick(&mut self, state: &ProgressState, now: Instant) {
        if state.pos() > 0 {
            self.first_frame.get_or_insert(now);
        }
    }

    fn reset(&mut self, _: &ProgressState, _: Instant) {}

    fn write(&self, state: &ProgressState, w: &mut dyn Write) {
        let (done, total) = (state.pos(), state.len().unwrap_or(0));
        // Rounded down: 100 % is for the last frame.
        let percent = format!("{:>3} %", done * 100 / total.max(1));
        let digits = total.to_string().len();
        let count = format!("  {done:>digits$}/{total}");

        // What comes from the speed is unknown until frames have been timed for a while. A bar
        // that failed has no time left, and a speed of 0 gives none.
        let is_settled = self.first_frame.is_some_and(|t| t.elapsed() >= SETTLE);
        let (speed, left) = if is_settled && !state.is_finished() && state.per_sec() > 0.0 {
            // Rounded up: 0:00 is for the end.
            let left = clock(state.eta() + Duration::from_millis(999));
            (fps(state.per_sec()), left)
        } else {
            ("--".to_owned(), "-:--".to_owned())
        };
        let speed = format!("  {speed:>3} fps");
        let time = format!("  {} < {left}", clock(state.elapsed()));

        let room = usize::from(self.term.width()).saturating_sub(MIN_BAR + 2);
        let all = format!("{percent}{count}{speed}{time}");
        let without_speed = format!("{percent}{count}{time}");
        let shortest = format!("{percent}{time}");
        let text = [all, without_speed]
            .into_iter()
            .find(|text| text.len() <= room)
            .unwrap_or(shortest);
        let _ = w.write_str(&text);
    }
}

/// `660 frames in 9.2 s · 71 fps`. The speed counts the whole `time`.
pub(crate) fn summary(frames: usize, time: Duration) -> String {
    let secs = time.as_secs_f64();
    let took = if secs < 59.95 {
        format!("{secs:.1} s")
    } else {
        clock(time + Duration::from_millis(500))
    };
    format!(
        "{frames} {} in {took} · {} fps",
        if frames == 1 { "frame" } else { "frames" },
        fps(frames as f64 / secs),
    )
}

/// `m:ss`, or `h:mm:ss` from an hour on.
fn clock(time: Duration) -> String {
    let secs = time.as_secs();
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Whole frames per second, with a decimal below 10.
fn fps(speed: f64) -> String {
    let decimals = usize::from(speed < 9.95);
    format!("{speed:.decimals$}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use indicatif::{InMemoryTerm, TermLike};

    fn bar(term: &InMemoryTerm, total: usize, elapsed: u64) -> Bar {
        let started = Instant::now() - Duration::from_secs(elapsed);
        let target = ProgressDrawTarget::term_like(Box::new(term.clone()));
        Bar::new(target, Arc::new(term.clone()), total, started)
    }

    /// Goes to `done` frames, with a first one long enough before for the speed to show.
    fn advance(bar: &Bar, done: usize, total: usize) {
        bar.update(Progress { done: 1, total });
        std::thread::sleep(SETTLE);
        bar.update(Progress { done, total });
    }

    /// The words of what the terminal shows, without the bar.
    fn words(term: &InMemoryTerm) -> Vec<String> {
        let text = term.contents().replace(['━', '╸', '─'], "");
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Seconds in `m:ss`.
    fn seconds(clock: &str) -> u64 {
        let (m, s) = clock.split_once(':').expect(clock);
        assert_eq!(s.len(), 2, "{clock}");
        m.parse::<u64>().unwrap() * 60 + s.parse::<u64>().unwrap()
    }

    #[test]
    fn bar_shows_everything() {
        let term = InMemoryTerm::new(5, 80);
        let bar = bar(&term, 660, 65);
        advance(&bar, 330, 660);

        let words = words(&term);
        let ["50", "%", "330/660", fps, "fps", elapsed, "<", left] =
            &words.iter().map(String::as_str).collect::<Vec<_>>()[..]
        else {
            panic!("{words:?}");
        };
        assert!(fps.parse::<f64>().unwrap() > 0.0, "{words:?}");
        assert!(seconds(elapsed) >= 66, "{words:?}");
        // The other half takes as long as this one did, which is less than the whole clock.
        assert!((1..=seconds(elapsed)).contains(&seconds(left)), "{words:?}");

        // Half of the bar is full.
        let line = term.contents();
        let count = |c| line.chars().filter(|&x| x == c).count();
        assert!(count('━') > 10, "{line}");
        assert!(count('━').abs_diff(count('─')) <= 1, "{line}");
    }

    /// Whatever the numbers are, there is one line, as wide as the terminal, with a bar in it.
    #[test]
    fn bar_fits_narrow_terminals() {
        let check = |term: &InMemoryTerm| {
            let (text, width) = (term.contents(), usize::from(term.width()));
            assert_eq!(text.lines().count(), 1, "{width}: {text}");
            // The bar takes what the numbers leave.
            assert_eq!(text.chars().count(), width, "{text}");
            let cells = text.chars().filter(|c| "━╸─".contains(*c)).count();
            assert!(cells >= MIN_BAR, "{width}: {text}");
            assert!(text.contains(" %  ") && text.contains(" < "), "{text}");
        };
        let mut bars = Vec::new();
        for (total, elapsed) in [(660, 5), (1500, 700), (99_999, 40_000)] {
            for width in [40, 41, 45, 50, 60, 80, 200] {
                let term = InMemoryTerm::new(5, width);
                let bar = bar(&term, total, elapsed);
                check(&term);
                bar.update(Progress { done: 1, total });
                check(&term);
                bars.push((term, bar, total));
            }
        }
        std::thread::sleep(SETTLE);
        for (term, bar, total) in bars {
            // A frame per second: many hours are left of the longest.
            bar.update(Progress { done: 2, total });
            check(&term);
            let left = words(&term).pop().unwrap();
            let is_long = left.split(':').count() == 3;
            assert_eq!(is_long, total == 99_999, "{left}");
        }
    }

    /// The speed goes first, then the count.
    #[test]
    fn narrow_terminals_have_fewer_numbers() {
        let shown = |width, total, elapsed| {
            let term = InMemoryTerm::new(5, width);
            let bar = bar(&term, total, elapsed);
            bar.update(Progress { done: 1, total });
            let text = term.contents();
            (text.contains(&format!("1/{total}")), text.contains("fps"))
        };
        assert_eq!(shown(80, 99_999, 40_000), (true, true));
        assert_eq!(shown(40, 660, 5), (true, false));
        assert_eq!(shown(40, 1500, 5), (true, false));
        assert_eq!(shown(40, 99_999, 40_000), (false, false));
    }

    /// Before the first frame there is a bar, and nothing made up in it.
    #[test]
    fn nothing_is_guessed_before_the_first_frame() {
        let term = InMemoryTerm::new(5, 80);
        let _bar = bar(&term, 660, 3);
        let words = words(&term);
        assert_eq!(words[..5], ["0", "%", "0/660", "--", "fps"], "{words:?}");
        assert_eq!(words[6..], ["<", "-:--"], "{words:?}");
        assert!(seconds(&words[5]) >= 3, "{words:?}");
    }

    #[test]
    fn first_frames_do_not_give_a_speed() {
        let term = InMemoryTerm::new(5, 80);
        let start = Instant::now();
        let bar = bar(&term, 660, 0);
        for done in [1, 2] {
            bar.update(Progress { done, total: 660 });
        }
        let words = words(&term);
        // On a machine slow enough to take that long, the speed may be there.
        if start.elapsed() < SETTLE {
            assert_eq!(words[3..5], ["--", "fps"], "{words:?}");
            assert_eq!(words[6..], ["<", "-:--"], "{words:?}");
        }
    }

    /// A wait before the first frame is not taken for slow frames.
    #[test]
    fn time_left_does_not_count_the_wait() {
        let term = InMemoryTerm::new(5, 80);
        let bar = bar(&term, 20, 0);
        std::thread::sleep(3 * SETTLE);
        advance(&bar, 11, 20);
        let fps = bar.bar.per_sec();
        let since_first = bar.bar.elapsed() - 3 * SETTLE;
        assert!(fps * since_first.as_secs_f64() > 5.0, "{fps} fps");
    }

    #[test]
    fn only_the_last_frame_looks_like_the_end() {
        let term = InMemoryTerm::new(5, 80);
        let bar = bar(&term, 1000, 0);
        advance(&bar, 999, 1000);
        let before = words(&term);
        assert_eq!((&*before[0], &*before[7]), ("99", "0:01"), "{before:?}");
        bar.update(Progress {
            done: 1000,
            total: 1000,
        });
        let end = words(&term);
        assert_eq!((&*end[0], &*end[7]), ("100", "0:00"), "{end:?}");
    }

    #[test]
    fn finish_leaves_nothing() {
        let term = InMemoryTerm::new(5, 80);
        let bar = bar(&term, 660, 0);
        bar.update(Progress {
            done: 660,
            total: 660,
        });
        assert_ne!(term.contents(), "");
        bar.finish();
        assert_eq!(term.contents(), "");
    }

    #[test]
    fn fail_leaves_the_bar_above_the_error() {
        let term = InMemoryTerm::new(5, 80);
        let bar = bar(&term, 660, 5);
        advance(&bar, 330, 660);
        bar.fail();
        // The return tells the line below from the end of a full one.
        term.write_line("\rerror: disk full").unwrap();

        let text = term.contents();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[1..], ["error: disk full"], "{text}");
        assert!(lines[0].contains("50 %  330/660"), "{text}");
        assert!(lines[0].ends_with("< -:--"), "nothing is left: {text}");
    }

    #[test]
    fn fail_before_the_first_frame_leaves_nothing() {
        let term = InMemoryTerm::new(5, 80);
        let bar = bar(&term, 660, 0);
        assert_ne!(term.contents(), "");
        bar.fail();
        assert_eq!(term.contents(), "");
    }

    #[test]
    fn summary_has_frames_time_and_speed() {
        let line = |frames, ms| summary(frames, Duration::from_millis(ms));
        assert_eq!(line(660, 9_240), "660 frames in 9.2 s · 71 fps");
        assert_eq!(line(6000, 125_000), "6000 frames in 2:05 · 48 fps");
        assert_eq!(line(30, 59_960), "30 frames in 1:00 · 0.5 fps");
        assert_eq!(line(1, 100), "1 frame in 0.1 s · 10 fps");
    }

    #[test]
    fn clock_grows_with_the_time() {
        let text = |secs| clock(Duration::from_secs(secs));
        assert_eq!(text(5), "0:05");
        assert_eq!(text(65), "1:05");
        assert_eq!(text(3_725), "1:02:05");
    }
}
