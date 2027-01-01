//! Which frame of a scene is shown: time and orders in, a frame number out.

use std::time::Duration;

/// What the viewer asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Pauses or goes on. At the end, it starts again.
    Toggle,
    /// So many frames further, or back, and pauses.
    Step(isize),
    /// The start of this stretch, or of the one before.
    PreviousCut,
    /// The start of the next stretch.
    NextCut,
    /// The first frame.
    Start,
    /// The last frame.
    End,
    /// That frame.
    Seek(usize),
    /// Repeats without end, or stops doing it.
    ToggleLoop,
}

/// Nanoseconds in a second.
const SECOND: i128 = 1_000_000_000;

/// What a frame has already spent when the time starts to count. With a screen as fast as
/// the scene, each tick then falls in the middle of a frame, and one that is a bit early or
/// late does not change which one it is.
const HALF_FRAME: i128 = SECOND / 2;

/// How far outside of its time a frame may be shown so that the scene moves as many frames
/// as the ticks are worth. A screen is never exactly as fast as the scene, so its ticks end
/// up falling where a frame changes. Without this, the jitter there skips a frame and
/// repeats the next one, again and again.
const SLACK: i128 = SECOND * 2 / 5;

/// The position in a scene. Time drives the frame: frames whose time passed between two
/// ticks are skipped.
pub struct Playback {
    frames: usize,
    fps: u32,
    /// Frames at which each `play` and `wait` starts, ascending.
    cuts: Vec<usize>,
    frame: usize,
    /// Time spent in `frame`, in nanoseconds times `fps`, so that `SECOND` is one frame
    /// and no rounding adds up. It can be up to `SLACK` below 0 or above one frame.
    spent: i128,
    /// What the last two ticks were worth, in the same unit. After a start or a jump, each
    /// one that has not come yet is `None`.
    last_ticks: [Option<i128>; 2],
    is_playing: bool,
    repeats: bool,
    skipped: u64,
}

impl Playback {
    /// Plays from the first frame. `frames` is not 0.
    pub fn new(frames: usize, fps: u32, cuts: Vec<usize>) -> Self {
        Self {
            frames,
            fps,
            cuts,
            frame: 0,
            spent: HALF_FRAME,
            last_ticks: [None; 2],
            is_playing: true,
            repeats: false,
            skipped: 0,
        }
    }

    /// Lets `elapsed` time pass and returns whether the frame changes. Going past the
    /// last frame pauses on it, unless it repeats.
    pub fn tick(&mut self, elapsed: Duration) -> bool {
        if !self.is_playing {
            return false;
        }
        let tick = elapsed.as_nanos() as i128 * i128::from(self.fps);
        self.spent += tick;
        // of three, because after one that is late comes one that is short, and a single late
        // one must not count for the next
        let [last, older] = self.last_ticks.map(|t| t.unwrap_or(tick));
        let mean = (tick + last + older) / 3;
        self.last_ticks = [Some(tick), self.last_ticks[0]];
        let usual = (mean + HALF_FRAME) / SECOND;
        let is_near = (-SLACK..SECOND + SLACK).contains(&(self.spent - usual * SECOND));
        // on a screen that is much faster than the scene, no frame goes before its time
        let steps = if usual > 0 && is_near {
            usual
        } else {
            self.spent / SECOND
        };
        if steps == 0 {
            return false;
        }
        self.spent -= steps * SECOND;
        let steps = steps as u128;
        let before = self.frame;
        let target = before as u128 + steps;
        // how many frames were due, the one shown now included
        let mut due = steps;
        if target < self.frames as u128 {
            self.frame = target as usize;
        } else if self.repeats {
            self.frame = (target % self.frames as u128) as usize;
        } else {
            self.frame = self.last();
            self.is_playing = false;
            due = (self.last() - before) as u128;
        }
        if self.frames > 1 {
            self.skipped += due.saturating_sub(1) as u64;
        }
        self.frame != before
    }

    /// Does what `command` asks for and returns whether the frame changes. Jumps do not
    /// pause or resume; steps pause.
    pub fn apply(&mut self, command: Command) -> bool {
        let before = self.frame;
        match command {
            Command::Toggle => {
                if !self.is_playing && self.frame == self.last() {
                    self.jump(0);
                }
                self.is_playing = !self.is_playing;
                self.restart_time();
            }
            Command::Step(by) => {
                self.is_playing = false;
                self.jump(self.frame.saturating_add_signed(by));
            }
            Command::PreviousCut => self.jump(self.previous_cut()),
            Command::NextCut => {
                let next = self.cuts.iter().find(|&&cut| cut > self.frame);
                self.jump(next.copied().unwrap_or(self.last()));
            }
            Command::Start => self.jump(0),
            Command::End => self.jump(self.last()),
            Command::Seek(frame) => self.jump(frame),
            Command::ToggleLoop => self.repeats = !self.repeats,
        }
        self.frame != before
    }

    /// Makes this be `frame`, or the last one if it is past it, without a jump: the next one
    /// comes when it was due.
    pub fn count_as(&mut self, frame: usize) {
        self.frame = frame.min(self.last());
    }

    /// The frame to show.
    pub fn frame(&self) -> usize {
        self.frame
    }

    /// How many frames the scene has.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The frames at which each `play` and `wait` starts.
    pub fn cuts(&self) -> &[usize] {
        &self.cuts
    }

    /// Whether the time moves it.
    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    /// Whether it starts over after the last frame.
    pub fn repeats(&self) -> bool {
        self.repeats
    }

    /// How many frames were never shown because their time had passed.
    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    fn last(&self) -> usize {
        self.frames - 1
    }

    /// Goes to `frame`, or to the last one if it is past it.
    fn jump(&mut self, frame: usize) {
        self.frame = frame.min(self.last());
        self.restart_time();
    }

    fn restart_time(&mut self) {
        self.spent = HALF_FRAME;
        self.last_ticks = [None; 2];
    }

    /// The start of the current stretch, or the cut before it if there is nothing to go
    /// back to. While playing that takes half a second, so that asking twice in a row
    /// goes back two stretches.
    fn previous_cut(&self) -> usize {
        let mut earlier = self.cuts.iter().rev().filter(|&&cut| cut <= self.frame);
        let Some(&start) = earlier.next() else {
            return 0;
        };
        let into = self.frame - start;
        let is_into_it = if self.is_playing {
            into as u64 * 2 >= u64::from(self.fps)
        } else {
            into > 0
        };
        if is_into_it {
            start
        } else {
            earlier.next().copied().unwrap_or(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Command::*;
    use super::*;

    fn playback() -> Playback {
        Playback::new(100, 60, vec![0, 30, 60])
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// Paused on `frame`.
    fn paused_at(frame: usize) -> Playback {
        let mut p = playback();
        p.apply(Toggle);
        p.apply(Seek(frame));
        p
    }

    #[test]
    fn starts_playing_at_the_first_frame() {
        let p = playback();
        assert_eq!((p.frame(), p.is_playing(), p.repeats()), (0, true, false));
        assert_eq!(p.skipped(), 0);
    }

    #[test]
    fn follows_the_clock_in_small_steps() {
        let mut p = playback();
        let mut changes = 0;
        for _ in 0..71 {
            changes += usize::from(p.tick(ms(7)));
        }
        p.tick(ms(3));
        assert_eq!(p.frame(), 30);
        assert!(changes >= 29, "{changes}");
        assert_eq!(p.skipped(), 0);
    }

    #[test]
    fn a_late_tick_skips_frames() {
        let mut p = playback();
        assert!(p.tick(ms(500)));
        assert_eq!(p.frame(), 30);
        assert_eq!(p.skipped(), 29);
    }

    #[test]
    fn a_short_tick_keeps_the_frame() {
        let mut p = playback();
        assert!(!p.tick(ms(1)));
        assert!(p.tick(ms(8)));
        assert_eq!(p.frame(), 1);
    }

    /// Those of a 60 Hz screen, each up to 7 ms early or late.
    #[test]
    fn uneven_ticks_skip_nothing() {
        let mut p = Playback::new(2000, 60, vec![0]);
        for commands in [&[][..], &[Seek(500)], &[Toggle, Toggle]] {
            for &command in commands {
                p.apply(command);
            }
            let from = p.frame();
            let mut before = Duration::ZERO;
            for k in 1..400 {
                let late = (k * k * 31 % 15) * 1_000_000;
                let now = Duration::from_nanos(k * 16_666_667 + late - 7_000_000);
                p.tick(now - before);
                before = now;
                assert_eq!(p.frame(), from + k as usize, "{commands:?}");
            }
        }
        assert_eq!(p.skipped(), 0);
    }

    /// The times at which a screen of `hertz` shows its frames for two minutes, in seconds.
    /// Each one is up to `jitter` ms early or late.
    fn times(hertz: f64, jitter: f64) -> impl Iterator<Item = f64> {
        let mut seed = 1_u32;
        (1..=(120.0 * hertz) as u32).map(move |k| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let part = f64::from(seed >> 16) / 32768.0 - 1.0;
            f64::from(k) / hertz + part * jitter / 1000.0
        })
    }

    /// How many frames each tick moves, if they come at `times`.
    fn steps(p: &mut Playback, times: impl Iterator<Item = f64>) -> Vec<usize> {
        let mut last = 0.0;
        let steps = times.map(|now| {
            let before = p.frame();
            p.tick(Duration::from_secs_f64(now - last));
            last = now;
            p.frame() - before
        });
        steps.collect()
    }

    fn long(fps: u32) -> Playback {
        Playback::new(100_000, fps, vec![0])
    }

    /// Its ticks go slowly from the middle of a frame to the next one, and have to cross
    /// between them only once.
    #[test]
    fn a_screen_almost_as_fast_skips_only_what_it_cannot_show() {
        for (hertz, skipped, repeated) in [(59.8, 24, 0), (60.0, 0, 0), (60.2, 0, 24)] {
            for jitter in [1.0, 6.0] {
                let mut p = long(60);
                let steps = steps(&mut p, times(hertz, jitter));
                let zeros = steps.iter().filter(|&&s| s == 0).count();
                assert!(p.skipped() <= skipped + 1, "{hertz}: {}", p.skipped());
                assert!(zeros <= repeated + 1, "{hertz}: {zeros}");
            }
        }
    }

    /// Each tick is worth two frames, wherever in a frame the first one falls.
    #[test]
    fn a_screen_half_as_fast_moves_two_frames_each_time() {
        // the second one is 24 frames behind after the two minutes
        for (fps, hertz, others) in [(60, 30.0, 0), (60, 29.9, 24), (120, 60.0, 0)] {
            for phase in 0..10 {
                let mut p = long(fps);
                p.tick(Duration::from_secs_f64(
                    f64::from(phase) / 10.0 / f64::from(fps),
                ));
                let steps = steps(&mut p, times(hertz, 1.0));
                let odd = steps.iter().skip(1).filter(|&&s| s != 2).count();
                assert!(odd <= others + 1, "{fps} fps, {hertz} Hz, {phase}: {odd}");
            }
        }
    }

    /// The late one may skip a frame, wherever in a frame the ticks fall, and those after it
    /// none.
    #[test]
    fn a_late_frame_skips_once() {
        for phase in 0..10 {
            let mut p = long(60);
            p.tick(Duration::from_secs_f64((f64::from(phase) + 0.5) / 600.0));
            // the picture 20 comes one tick late
            let ticks = (1..60).map(|k| f64::from(k + i32::from(k >= 20)) / 60.0);
            let steps = steps(&mut p, ticks);
            assert!(steps[19] <= 2, "{phase}: {steps:?}");
            assert!(steps[20..].iter().all(|&s| s == 1), "{phase}: {steps:?}");
        }
    }

    #[test]
    fn it_is_never_a_frame_away_from_the_clock() {
        for fps in [24, 30, 60, 120] {
            for hertz in [29.9, 59.8, 75.0, 144.0] {
                let mut p = long(fps);
                let mut frame = 0;
                let steps = steps(&mut p, times(hertz, 2.0));
                for (step, now) in steps.into_iter().zip(times(hertz, 2.0)) {
                    frame += step;
                    let due = now * f64::from(fps);
                    let off = frame as f64 - due;
                    assert!(off.abs() < 1.0, "{fps} fps, {hertz} Hz, {now}: {off}");
                }
            }
        }
    }

    /// The half is what the first frame has spent at the start.
    #[test]
    fn a_screen_twice_as_fast_shows_no_frame_early() {
        for (fps, hertz) in [
            (60, 144.0),
            (24, 59.8),
            (24, 75.0),
            (24, 144.0),
            (30, 144.0),
        ] {
            let mut p = long(fps);
            let mut frame = 0;
            let steps = steps(&mut p, times(hertz, 1.0));
            for (step, now) in steps.into_iter().zip(times(hertz, 1.0)) {
                frame += step;
                let due = now * f64::from(fps) + 0.5;
                assert!(frame as f64 <= due + 1e-3, "{fps} fps, {hertz} Hz, {now}");
            }
        }
    }

    #[test]
    fn an_hour_does_not_drift() {
        let mut p = Playback::new(60 * 3600, 60, vec![0]);
        let mut total = 0;
        for k in 0..720_000 {
            let nanos = (k % 7 + 1) * 1_234_567;
            p.tick(Duration::from_nanos(nanos));
            total += nanos;
        }
        // 3555.55 s, and the half frame of the start
        let frames = total as f64 * 60.0 / 1e9 + 0.5;
        assert_eq!(p.frame(), frames as usize);
        assert_eq!(p.skipped(), 0);
    }

    #[test]
    fn time_while_paused_does_nothing() {
        let mut p = paused_at(10);
        assert!(!p.tick(ms(5000)));
        assert_eq!((p.frame(), p.skipped()), (10, 0));
        p.apply(Toggle);
        p.tick(ms(1));
        assert_eq!(p.frame(), 10);
    }

    #[test]
    fn stops_at_the_end_and_starts_again() {
        let mut p = playback();
        p.tick(ms(1650));
        assert_eq!((p.frame(), p.is_playing()), (99, true));
        assert!(!p.tick(ms(1000)));
        assert_eq!((p.frame(), p.is_playing()), (99, false));
        assert!(p.apply(Toggle));
        assert_eq!((p.frame(), p.is_playing()), (0, true));
    }

    #[test]
    fn frames_after_the_end_are_not_skipped() {
        let mut p = playback();
        p.tick(ms(60_000));
        assert_eq!((p.frame(), p.is_playing()), (99, false));
        assert_eq!(p.skipped(), 98);
    }

    #[test]
    fn repeats_from_the_start() {
        let mut p = playback();
        assert!(!p.apply(ToggleLoop));
        assert!(p.repeats());
        // 110 frames
        p.tick(Duration::from_nanos(1_833_333_334));
        assert_eq!((p.frame(), p.is_playing()), (10, true));
        p.apply(ToggleLoop);
        assert!(!p.repeats());
    }

    #[test]
    fn steps_pause_and_stay_inside() {
        let mut p = playback();
        assert!(p.apply(Step(1)));
        assert_eq!((p.frame(), p.is_playing()), (1, false));
        p.apply(Step(-1));
        assert!(!p.apply(Step(-1)));
        assert_eq!(p.frame(), 0);
        p.apply(Toggle);
        p.apply(End);
        assert!(p.is_playing());
        assert!(!p.apply(Step(1)));
        assert_eq!((p.frame(), p.is_playing()), (99, false));
    }

    #[test]
    fn jumps_between_cuts() {
        let mut p = paused_at(45);
        for frame in [30, 0, 0] {
            p.apply(PreviousCut);
            assert_eq!(p.frame(), frame);
        }
        p.apply(Seek(45));
        for frame in [60, 99, 99] {
            p.apply(NextCut);
            assert_eq!(p.frame(), frame);
        }
        assert!(!p.is_playing());
    }

    #[test]
    fn previous_cut_while_playing_needs_half_a_second() {
        for (from, to) in [(35, 0), (59, 0), (60, 30), (89, 30), (90, 60), (5, 0)] {
            let mut p = playback();
            p.apply(Seek(from));
            p.apply(PreviousCut);
            assert_eq!((p.frame(), p.is_playing()), (to, true), "from {from}");
        }
    }

    #[test]
    fn jumps_keep_playing() {
        let mut p = playback();
        for command in [NextCut, Start, Seek(40), End] {
            p.apply(command);
            assert!(p.is_playing(), "{command:?}");
        }
    }

    #[test]
    fn a_jump_starts_its_frame_at_the_middle() {
        let mut p = playback();
        p.tick(ms(16));
        p.apply(Seek(40));
        assert!(!p.tick(ms(1)));
        assert!(p.tick(ms(8)));
        assert_eq!(p.frame(), 41);
    }

    #[test]
    fn seeks_stay_inside() {
        let mut p = playback();
        assert!(p.apply(Seek(1000)));
        assert_eq!(p.frame(), 99);
        assert!(p.apply(Start));
        assert_eq!(p.frame(), 0);
    }

    #[test]
    fn a_frame_that_it_counts_as_is_inside_too() {
        let mut p = playback();
        p.count_as(1000);
        assert_eq!(p.frame(), 99);
        p.tick(ms(50));
        assert_eq!((p.frame(), p.is_playing(), p.skipped()), (99, false, 0));
    }

    #[test]
    fn a_single_frame() {
        let commands = [
            Toggle,
            Step(1),
            Step(-1),
            PreviousCut,
            NextCut,
            Start,
            End,
            Seek(7),
            ToggleLoop,
        ];
        let mut p = Playback::new(1, 60, vec![0]);
        for _ in 0..2 {
            for command in commands {
                assert!(!p.apply(command), "{command:?}");
                assert!(!p.tick(ms(100)));
                assert_eq!(p.frame(), 0);
            }
        }
        assert_eq!(p.skipped(), 0);
    }
}
