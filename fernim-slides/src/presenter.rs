//! Where a presentation is, and what each key does.

use fernim_core::timeline::{Slide, SlideEnd, Timeline};
use fernim_player::link::State;
use fernim_player::stage::{Act, Command, Key, NamedKey, Playback, Shot, Show};
use std::time::{Duration, Instant};

/// Where a presentation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// Still, before the slide of that number, from 0. It is also the end of the one before. After
    /// the last one it is how many there are.
    Before(usize),
    /// Somewhere in that slide.
    In(usize),
}

/// What who presents sees.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    /// Which slide is seen, like `2/4 proof`.
    pub(crate) label: String,
    /// Its notes.
    pub(crate) notes: String,
    /// The slide that comes after it, from 0.
    pub(crate) next: Option<usize>,
    /// When the first one started.
    pub(crate) since: Option<Instant>,
}

/// A scene that waits at the end of each slide.
pub(crate) struct Presenter {
    name: String,
    /// There is one at least.
    slides: Vec<Slide>,
    place: Place,
    /// Which frame of the scene it is, or how many it has gone back. It never ends by itself: each
    /// slide says what comes next.
    playback: Playback,
    /// The frame from which it goes backwards, if it does.
    back: Option<usize>,
    /// Whether it goes on at the end of this lap, in a slide that is looped.
    is_leaving: bool,
    /// Whether nothing is seen. The scene waits.
    is_dark: bool,
    /// The number that is being typed.
    typed: String,
    since: Option<Instant>,
    /// Whether the notes have a window. If not, they go to the standard output.
    has_window: bool,
    /// The last slide whose notes were told there.
    told: Option<usize>,
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Next,
    Previous,
    Pause,
    Repeat,
    Reverse,
    Dark,
    Digit(char),
    Go,
    Notes,
    Window(Act),
}

/// More digits than any slide needs.
const DIGITS: usize = 4;

fn action(key: &Key) -> Option<Action> {
    Some(match key.as_ref() {
        Key::Named(NamedKey::ArrowRight | NamedKey::PageDown) => Action::Next,
        Key::Named(NamedKey::ArrowLeft | NamedKey::PageUp) => Action::Previous,
        Key::Named(NamedKey::Space) => Action::Pause,
        Key::Character("r" | "R") => Action::Repeat,
        Key::Character("v" | "V") => Action::Reverse,
        Key::Character("b" | "B") => Action::Dark,
        Key::Named(NamedKey::Enter) => Action::Go,
        Key::Character(text) if text.len() == 1 && text.as_bytes()[0].is_ascii_digit() => {
            Action::Digit(char::from(text.as_bytes()[0]))
        }
        Key::Character("n" | "N") => Action::Notes,
        Key::Character("s" | "S") => Action::Window(Act::Save),
        Key::Character("f" | "F") => Action::Window(Act::Fullscreen),
        Key::Character("m" | "M") => Action::Window(Act::Mute),
        // whoever presents may press it too much
        Key::Named(NamedKey::Escape) => Action::Window(Act::Shrink),
        Key::Character("q" | "Q") => Action::Window(Act::Close),
        _ => return None,
    })
}

impl Presenter {
    /// Still, before the slide of that number, from 0, or the last one. The scene has frames.
    pub(crate) fn new(name: String, timeline: &Timeline, slide: usize, has_window: bool) -> Self {
        let slides = timeline.slides().to_vec();
        let mut playback = Playback::new(usize::MAX, timeline.fps(), Vec::new());
        playback.apply(Command::Toggle);
        Self {
            name,
            place: Place::Before(slide.min(slides.len() - 1)),
            slides,
            playback,
            back: None,
            is_leaving: false,
            is_dark: false,
            typed: String::new(),
            since: None,
            has_window,
            told: None,
        }
    }

    /// Goes where a window before this one was, with the scene as it is now.
    pub(crate) fn restore(&mut self, timeline: &Timeline, state: State) {
        let Some(n) = state.slide else { return };
        let waits = state.is_paused && state.time <= 0.0;
        let Some(slide) = self.slides.get(n).filter(|_| !waits) else {
            return self.wait_before(n.min(self.slides.len()));
        };
        let passed = f64::from(state.time) * f64::from(timeline.fps());
        let frame = slide.frames.start + passed.round() as usize;
        self.start(n);
        self.playback.apply(Command::Seek(frame));
        self.set_playing(!state.is_paused);
        self.settle();
    }

    /// The slide that is seen, whole or in part, and nothing before the first one.
    fn seen(&self) -> Option<usize> {
        match self.place {
            Place::Before(n) => n.checked_sub(1),
            Place::In(n) => Some(n),
        }
    }

    fn set_playing(&mut self, is_playing: bool) {
        if self.playback.is_playing() != is_playing {
            self.playback.apply(Command::Toggle);
        }
    }

    /// The frame that is seen in a slide.
    fn frame(&self) -> usize {
        let passed = self.playback.frame();
        self.back.map_or(passed, |from| from.saturating_sub(passed))
    }

    /// Goes forward from here, if it went backwards.
    fn turn(&mut self) {
        let frame = self.frame();
        if self.back.take().is_some() {
            self.playback.apply(Command::Seek(frame));
        }
    }

    /// The first of the slides that led to `n` by themselves, or `n`.
    fn first_to(&self, n: usize) -> usize {
        let goes_on = |n: usize| self.slides[n].end == SlideEnd::GoOn;
        (1..=n).rev().find(|&n| !goes_on(n - 1)).unwrap_or(0)
    }

    /// Plays the slide `n` from its start, or stays at the end if there is none.
    fn start(&mut self, n: usize) {
        self.is_leaving = false;
        self.back = None;
        if let Some(slide) = self.slides.get(n) {
            self.place = Place::In(n);
            self.playback.apply(Command::Seek(slide.frames.start));
            self.set_playing(true);
            self.since.get_or_insert_with(Instant::now);
        } else {
            self.wait_before(self.slides.len());
        }
    }

    fn wait_before(&mut self, n: usize) {
        self.is_leaving = false;
        self.back = None;
        self.place = Place::Before(n);
        self.set_playing(false);
    }

    fn next(&mut self) {
        self.turn();
        match self.place {
            Place::Before(n) => self.start(n),
            Place::In(n) => match self.slides[n].end {
                SlideEnd::Stop => self.wait_before(n + 1),
                SlideEnd::Loop if !self.is_leaving => {
                    self.is_leaving = true;
                    self.set_playing(true);
                }
                SlideEnd::Loop | SlideEnd::GoOn => self.start(n + 1),
            },
        }
    }

    /// As it was before the slide that is seen, or before the first of those that led to it by
    /// themselves.
    fn previous(&mut self) {
        if let Some(seen) = self.seen() {
            self.wait_before(self.first_to(seen));
        }
    }

    /// Plays the slide that is seen backwards, to where [`previous`](Self::previous) goes, or
    /// forward again if it already does.
    fn reverse(&mut self) {
        let Some(seen) = self.seen() else { return };
        if self.back.is_some() {
            self.turn();
        } else {
            let from = match self.place {
                Place::Before(_) => self.slides[seen].frames.end.saturating_sub(1),
                Place::In(_) => self.playback.frame(),
            };
            self.place = Place::In(seen);
            self.is_leaving = false;
            self.back = Some(from);
            self.playback.apply(Command::Seek(0));
        }
        self.set_playing(true);
    }

    /// Goes to the slide whose number was typed, or the last one. The 0 is the start.
    fn go(&mut self) {
        let number: Option<usize> = std::mem::take(&mut self.typed).parse().ok();
        match number {
            Some(0) => self.wait_before(0),
            Some(number) => self.start(number.min(self.slides.len()) - 1),
            None => {}
        }
    }

    fn pause(&mut self) {
        match self.place {
            Place::Before(n) => self.start(n),
            Place::In(_) => self.set_playing(!self.playback.is_playing()),
        }
    }

    /// Goes to where the time has led, if it is out of the slide.
    fn settle(&mut self) {
        if let (Place::In(n), Some(from)) = (self.place, self.back) {
            let first = self.first_to(n);
            let start = self.slides[first].frames.start;
            if self.playback.frame() > from.saturating_sub(start) {
                self.wait_before(first);
            } else {
                let frame = self.frame();
                let over = self.slides[first..n].iter();
                let over = over.take_while(|slide| slide.frames.end <= frame);
                self.place = Place::In(first + over.count());
            }
            return;
        }
        while let Place::In(n) = self.place {
            let frames = self.slides[n].frames.clone();
            let Some(past) = self.playback.frame().checked_sub(frames.end) else {
                return;
            };
            match self.slides[n].end {
                SlideEnd::Loop if !self.is_leaving => {
                    self.playback.count_as(frames.start + past % frames.len());
                }
                SlideEnd::Loop | SlideEnd::GoOn if n + 1 < self.slides.len() => {
                    // the next one starts in the frame where this one ends
                    self.place = Place::In(n + 1);
                    self.is_leaving = false;
                }
                _ => self.wait_before(n + 1),
            }
        }
    }

    /// The notes of the slide that is seen, if it has some and they have to be told.
    fn untold(&mut self) -> Option<String> {
        if self.has_window {
            return None;
        }
        let seen = self.seen();
        let is_new = seen != self.told;
        self.told = seen;
        let slide = &self.slides[seen.filter(|_| is_new)?];
        let has_notes = !slide.notes.is_empty();
        has_notes.then(|| format!("{}: {}", self.label(), slide.notes))
    }

    /// Like `2/4 proof`, with what is not seen elsewhere.
    fn label(&self) -> String {
        let seen = self.seen();
        let number = seen.map_or(0, |n| n + 1);
        let name = seen.and_then(|n| self.slides[n].name.as_deref());
        let space = if name.is_some() { " " } else { "" };
        let all = self.slides.len();
        let mut label = format!("{number}/{all}{space}{}", name.unwrap_or_default());
        if self.is_dark {
            label.push_str(" · black");
        }
        if !self.typed.is_empty() {
            label.push_str(&format!(" → {}", self.typed));
        }
        label
    }
}

/// Whoever reads stdout may be gone.
fn tell(notes: Option<String>) {
    use std::io::Write;
    if let Some(notes) = notes {
        drop(writeln!(std::io::stdout(), "{notes}"));
    }
}

impl Show for Presenter {
    type Page = Page;

    fn page(&self) -> Page {
        let seen = self.seen();
        let next = seen.map_or(0, |n| n + 1);
        Page {
            label: self.label(),
            notes: seen.map_or_else(String::new, |n| self.slides[n].notes.clone()),
            next: Some(next).filter(|n| *n < self.slides.len()),
            since: self.since,
        }
    }

    fn shot(&self) -> Shot {
        match self.place {
            Place::Before(n) => Shot::Before(match n.checked_sub(1) {
                Some(before) => self.slides[before].times.end,
                None => 0.0,
            }),
            Place::In(_) => Shot::Frame(self.frame()),
        }
    }

    fn is_playing(&self) -> bool {
        self.playback.is_playing() && !self.is_dark
    }

    fn is_heard(&self) -> bool {
        self.is_playing() && self.back.is_none()
    }

    fn is_dark(&self) -> bool {
        self.is_dark
    }

    fn tick(&mut self, elapsed: Duration) -> bool {
        if self.is_dark {
            return false;
        }
        let before = self.shot();
        self.playback.tick(elapsed);
        self.settle();
        let notes = self.untold();
        tell(notes);
        self.shot() != before
    }

    fn skipped(&self) -> u64 {
        self.playback.skipped()
    }

    fn press(&mut self, key: &Key, _: bool, repeats: bool) -> Option<Act> {
        let action = action(key).filter(|_| !repeats)?;
        let was_typing = !self.typed.is_empty();
        if !matches!(action, Action::Digit(_) | Action::Go) {
            self.typed.clear();
        }
        // what goes somewhere is to be seen
        let was_dark = self.is_dark;
        self.is_dark = match action {
            Action::Dark => !was_dark,
            Action::Digit(_) | Action::Notes | Action::Window(_) => was_dark,
            Action::Go => was_dark && !was_typing,
            _ => false,
        };
        match action {
            Action::Next => self.next(),
            Action::Previous => self.previous(),
            // it only comes back, as it was
            Action::Pause if was_dark => {}
            Action::Pause => self.pause(),
            Action::Reverse => self.reverse(),
            Action::Dark => {}
            Action::Digit(digit) if self.typed.len() < DIGITS => self.typed.push(digit),
            Action::Digit(_) => {}
            Action::Go => self.go(),
            // it is for the number
            Action::Window(Act::Shrink) if was_typing => {}
            Action::Repeat => self.start(self.seen().unwrap_or(0)),
            Action::Notes => return self.has_window.then_some(Act::Aside),
            Action::Window(act) => return Some(act),
        }
        let notes = self.untold();
        tell(notes);
        Some(Act::Done)
    }

    fn fall_back(&mut self, shot: Shot) {
        match shot {
            Shot::Frame(frame) => {
                self.back = None;
                let here = self.slides.iter().position(|s| s.frames.contains(&frame));
                self.place = here.map_or(self.place, Place::In);
                self.playback.apply(Command::Seek(frame));
                self.set_playing(false);
            }
            Shot::Before(time) => {
                let over = self.slides.iter().filter(|s| s.times.end <= time);
                self.wait_before(over.count());
            }
        }
    }

    fn state(&self, timeline: &Timeline) -> State {
        let (n, time) = match self.place {
            Place::Before(n) => (n, 0.0),
            Place::In(n) => {
                let time = timeline.frame_time(self.frame()) - self.slides[n].times.start;
                (n, time.max(0.0))
            }
        };
        State {
            time,
            is_paused: !self.is_playing() || self.back.is_some(),
            repeats: false,
            slide: Some(n),
            has_aside: false,
        }
    }

    fn title(&self, _: &Timeline, _: Shot) -> String {
        format!("{} · {}", self.name, self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Place::{Before, In};
    use fernim_core::prelude::{Scene, SceneConfig};

    /// A slide of 1 s for each end, at 60 frames per second.
    fn presenter(ends: &[SlideEnd]) -> Presenter {
        let mut sc = Scene::new(SceneConfig::default());
        for (i, end) in ends.iter().enumerate() {
            let slide = sc.next_slide().notes(format!("notes {i}"));
            match end {
                SlideEnd::Stop => slide,
                SlideEnd::Loop => slide.looped(),
                SlideEnd::GoOn => slide.auto_next(),
            };
            sc.wait(1.0);
        }
        Presenter::new("a".into(), &sc.finish(), 0, false)
    }

    const STOP: SlideEnd = SlideEnd::Stop;
    const LOOP: SlideEnd = SlideEnd::Loop;
    const GO_ON: SlideEnd = SlideEnd::GoOn;

    /// So many frames of a screen as fast as the scene.
    fn pass(p: &mut Presenter, frames: usize) {
        for _ in 0..frames {
            p.tick(Duration::from_nanos(16_666_667));
        }
    }

    fn press(p: &mut Presenter, key: NamedKey) {
        assert_eq!(p.press(&Key::Named(key), false, false), Some(Act::Done));
    }

    fn right(p: &mut Presenter) {
        press(p, NamedKey::ArrowRight);
    }

    fn left(p: &mut Presenter) {
        press(p, NamedKey::ArrowLeft);
    }

    #[test]
    fn it_waits_before_each_slide() {
        let mut p = presenter(&[STOP, STOP]);
        assert_eq!((p.place, p.shot()), (Before(0), Shot::Before(0.0)));
        pass(&mut p, 9);
        assert_eq!(p.place, Before(0));
        right(&mut p);
        assert_eq!((p.shot(), p.is_playing()), (Shot::Frame(0), true));
        pass(&mut p, 59);
        assert_eq!(p.shot(), Shot::Frame(59));
        pass(&mut p, 1);
        assert_eq!((p.place, p.shot()), (Before(1), Shot::Before(1.0)));
        assert!(!p.is_playing());
        right(&mut p);
        pass(&mut p, 200);
        assert_eq!((p.place, p.shot()), (Before(2), Shot::Before(2.0)));
        // after the last one there is nothing
        right(&mut p);
        assert_eq!(p.place, Before(2));
    }

    #[test]
    fn next_ends_the_slide_that_moves() {
        let mut p = presenter(&[STOP, STOP]);
        right(&mut p);
        pass(&mut p, 10);
        right(&mut p);
        assert_eq!((p.place, p.is_playing()), (Before(1), false));
        right(&mut p);
        assert_eq!((p.shot(), p.is_playing()), (Shot::Frame(60), true));
    }

    #[test]
    fn previous_is_how_it_was_before_this_slide() {
        let mut p = presenter(&[STOP, STOP, STOP]);
        left(&mut p);
        assert_eq!(p.place, Before(0));
        right(&mut p);
        right(&mut p);
        right(&mut p);
        pass(&mut p, 10);
        left(&mut p);
        assert_eq!((p.place, p.is_playing()), (Before(1), false));
        left(&mut p);
        assert_eq!(p.place, Before(0));
    }

    #[test]
    fn a_loop_goes_on_until_it_is_told_and_without_a_jump() {
        let mut p = presenter(&[LOOP, STOP]);
        right(&mut p);
        pass(&mut p, 130);
        assert_eq!(p.shot(), Shot::Frame(10));
        right(&mut p);
        assert_eq!((p.place, p.shot()), (In(0), Shot::Frame(10)));
        let mut frames = Vec::new();
        for _ in 0..60 {
            pass(&mut p, 1);
            frames.push(p.playback.frame());
        }
        assert_eq!(frames, (11..71).collect::<Vec<_>>());
        assert_eq!(p.place, In(1));

        // the second one does not wait
        let mut p = presenter(&[LOOP, STOP]);
        right(&mut p);
        pass(&mut p, 10);
        right(&mut p);
        right(&mut p);
        assert_eq!((p.place, p.shot()), (In(1), Shot::Frame(60)));
    }

    #[test]
    fn a_loop_at_the_end_ends_its_lap() {
        let mut p = presenter(&[STOP, LOOP]);
        right(&mut p);
        right(&mut p);
        right(&mut p);
        pass(&mut p, 100);
        assert_eq!(p.place, In(1));
        right(&mut p);
        pass(&mut p, 30);
        assert_eq!((p.place, p.is_playing()), (Before(2), false));
    }

    #[test]
    fn a_slide_that_goes_on_leads_to_the_next() {
        let mut p = presenter(&[STOP, GO_ON, LOOP, STOP]);
        right(&mut p);
        right(&mut p);
        right(&mut p);
        pass(&mut p, 70);
        assert_eq!((p.place, p.shot()), (In(2), Shot::Frame(130)));
        pass(&mut p, 60);
        assert_eq!(p.shot(), Shot::Frame(130));
        // nobody would stop between them
        left(&mut p);
        assert_eq!(p.place, Before(1));
        right(&mut p);
        right(&mut p);
        assert_eq!((p.place, p.is_playing()), (In(2), true));
        let mut p = presenter(&[GO_ON]);
        right(&mut p);
        pass(&mut p, 61);
        assert_eq!((p.place, p.is_playing()), (Before(1), false));
    }

    #[test]
    fn a_late_tick_does_not_go_past_a_stop() {
        let mut p = presenter(&[GO_ON, STOP, STOP]);
        right(&mut p);
        p.tick(Duration::from_secs(60));
        assert_eq!(p.place, Before(2));
        let mut p = presenter(&[LOOP, STOP]);
        right(&mut p);
        p.tick(Duration::from_millis(5500));
        assert_eq!(p.shot(), Shot::Frame(30));
    }

    #[test]
    fn pause_and_repeat() {
        let mut p = presenter(&[STOP, LOOP, STOP]);
        press(&mut p, NamedKey::Space);
        pass(&mut p, 10);
        press(&mut p, NamedKey::Space);
        pass(&mut p, 10);
        assert_eq!((p.shot(), p.is_playing()), (Shot::Frame(10), false));
        press(&mut p, NamedKey::Space);
        pass(&mut p, 1);
        assert_eq!(p.shot(), Shot::Frame(11));
        let r = Key::Character("r".into());
        p.press(&r, false, false);
        assert_eq!((p.shot(), p.is_playing()), (Shot::Frame(0), true));
        right(&mut p);
        assert_eq!(p.place, Before(1));
        p.press(&r, false, false);
        assert_eq!(p.shot(), Shot::Frame(0));
        // one that goes on after a pause moves again
        right(&mut p);
        right(&mut p);
        press(&mut p, NamedKey::Space);
        right(&mut p);
        assert!(p.is_playing() && p.is_leaving);
    }

    #[test]
    fn a_key_that_is_held_counts_once() {
        let mut p = presenter(&[STOP, STOP]);
        let key = Key::Named(NamedKey::PageDown);
        assert_eq!(p.press(&key, false, false), Some(Act::Done));
        assert_eq!(p.press(&key, false, true), None);
        assert_eq!(p.place, In(0));
    }

    #[test]
    fn the_keys_of_the_window() {
        let mut p = presenter(&[STOP]);
        let escape = Key::Named(NamedKey::Escape);
        assert_eq!(p.press(&escape, false, false), Some(Act::Shrink));
        for (key, act) in [
            ("q", Act::Close),
            ("F", Act::Fullscreen),
            ("m", Act::Mute),
            ("s", Act::Save),
        ] {
            assert_eq!(
                p.press(&Key::Character(key.into()), false, false),
                Some(act)
            );
        }
        assert_eq!(p.press(&Key::Character("x".into()), false, false), None);
    }

    #[test]
    fn notes_are_told_once_for_each_slide() {
        let mut p = presenter(&[STOP, STOP]);
        assert_eq!(p.untold(), None);
        p.next();
        assert_eq!(p.untold().unwrap(), "1/2: notes 0");
        p.next();
        assert_eq!(p.untold(), None);
        p.next();
        assert_eq!(p.untold().unwrap(), "2/2: notes 1");
        p.previous();
        assert_eq!(p.untold().unwrap(), "1/2: notes 0");
    }

    fn type_in(p: &mut Presenter, keys: &str) {
        for c in keys.chars() {
            let key = match c {
                '\n' => Key::Named(NamedKey::Enter),
                c => Key::Character(c.to_string().into()),
            };
            assert_eq!(p.press(&key, false, false), Some(Act::Done), "{c:?}");
        }
    }

    #[test]
    fn a_slide_goes_backwards_to_its_start() {
        let mut p = presenter(&[STOP, STOP]);
        type_in(&mut p, "v");
        assert_eq!((p.place, p.is_playing()), (Before(0), false));
        p.start(1);
        pass(&mut p, 30);
        let frame = p.frame();
        type_in(&mut p, "v");
        assert!(p.is_playing() && !p.is_heard());
        assert_eq!((p.place, p.frame()), (In(1), frame));
        pass(&mut p, 10);
        assert!((19..=21).contains(&(p.frame() - 60)), "{}", p.frame());
        assert_eq!(p.shot(), Shot::Frame(p.frame()));
        pass(&mut p, 30);
        assert_eq!((p.place, p.is_playing()), (Before(1), false));
        // from there, the one before
        type_in(&mut p, "v");
        assert_eq!((p.place, p.frame()), (In(0), 59));
        pass(&mut p, 59);
        assert_eq!(p.place, In(0));
        pass(&mut p, 2);
        assert_eq!(p.place, Before(0));
    }

    #[test]
    fn what_goes_backwards_can_turn() {
        let mut p = presenter(&[STOP, LOOP]);
        p.start(0);
        pass(&mut p, 40);
        type_in(&mut p, "v");
        pass(&mut p, 20);
        let frame = p.frame();
        type_in(&mut p, "v");
        assert!(p.is_heard() && p.frame() == frame);
        pass(&mut p, 10);
        assert_eq!(p.frame(), frame + 10);
        for (key, place) in [
            (NamedKey::ArrowRight, Before(1)),
            (NamedKey::ArrowLeft, Before(0)),
        ] {
            p.start(0);
            pass(&mut p, 30);
            type_in(&mut p, "v");
            press(&mut p, key);
            assert_eq!((p.place, p.back), (place, None));
        }
        // a pause does not turn it
        p.start(1);
        pass(&mut p, 30);
        type_in(&mut p, "v");
        press(&mut p, NamedKey::Space);
        let frame = p.frame();
        pass(&mut p, 9);
        assert_eq!(p.frame(), frame);
        press(&mut p, NamedKey::Space);
        pass(&mut p, 9);
        assert!(p.frame() < frame);
        // one that is looped ends its lap forward
        right(&mut p);
        assert!(p.is_leaving && p.is_heard() && p.place == In(1));
        pass(&mut p, 60);
        assert_eq!(p.place, Before(2));
    }

    #[test]
    fn those_that_go_on_go_back_together() {
        let mut p = presenter(&[STOP, GO_ON, GO_ON, STOP]);
        p.start(3);
        pass(&mut p, 30);
        type_in(&mut p, "v");
        for place in [In(2), In(1)] {
            pass(&mut p, 50);
            assert_eq!(p.place, place);
        }
        pass(&mut p, 60);
        assert_eq!(p.place, Before(1));
    }

    #[test]
    fn nothing_passes_in_the_dark() {
        let mut p = presenter(&[STOP, STOP]);
        right(&mut p);
        pass(&mut p, 10);
        let frame = p.frame();
        type_in(&mut p, "b");
        assert!(p.is_dark() && !p.is_playing() && p.label() == "1/2 · black");
        pass(&mut p, 10);
        assert_eq!(p.frame(), frame);
        // what goes nowhere leaves it dark
        for key in ["s", "m", "f", "2"] {
            p.press(&Key::Character(key.into()), false, false);
            assert!(p.is_dark(), "{key}");
        }
        type_in(&mut p, "b");
        assert!(!p.is_dark() && p.is_playing() && p.frame() == frame);
        type_in(&mut p, "b");
        press(&mut p, NamedKey::Space);
        assert!(!p.is_dark() && p.is_playing());
        type_in(&mut p, "b");
        right(&mut p);
        assert_eq!((p.is_dark(), p.place), (false, Before(1)));
        type_in(&mut p, "b1\n");
        assert_eq!((p.is_dark(), p.place), (false, In(0)));
    }

    #[test]
    fn a_number_goes_to_its_slide() {
        let mut p = presenter(&[STOP; 12]);
        for (keys, place) in [
            ("3\n", In(2)),
            ("12\n", In(11)),
            ("99999999\n", In(11)),
            ("0\n", Before(0)),
            ("\n", Before(0)),
        ] {
            type_in(&mut p, keys);
            assert_eq!(p.place, place, "{keys:?}");
        }
        type_in(&mut p, "12");
        assert_eq!(p.label(), "0/12 → 12");
        // Esc forgets it, and only the next one is for the window
        let esc = Key::Named(NamedKey::Escape);
        assert_eq!(p.press(&esc, false, false), Some(Act::Done));
        assert_eq!(p.press(&esc, false, false), Some(Act::Shrink));
        type_in(&mut p, "\n");
        assert_eq!(p.place, Before(0));
        type_in(&mut p, "1");
        right(&mut p);
        type_in(&mut p, "2\n");
        assert_eq!(p.place, In(1));
    }

    #[test]
    fn a_new_window_goes_on_from_the_same_slide() {
        let waits = |n: usize| {
            let mut sc = Scene::new(SceneConfig::default());
            for _ in 0..n {
                sc.next_slide();
                sc.wait(1.0);
            }
            sc.finish()
        };
        let tl = waits(3);
        let new = |tl: &Timeline| Presenter::new("a".into(), tl, 0, true);
        let mut p = new(&tl);
        let again = |p: &Presenter, later: &Timeline| {
            let mut next = new(later);
            next.restore(later, p.state(&tl));
            (next.place, next.is_playing(), next.frame())
        };
        assert_eq!(again(&p, &tl).0, Before(0));
        p.next();
        p.next();
        assert_eq!(again(&p, &tl), (Before(1), false, 0));
        p.next();
        pass(&mut p, 20);
        let here = p.frame();
        assert_eq!(again(&p, &tl), (In(1), true, here));
        // there are fewer now
        assert_eq!(again(&p, &waits(1)).0, Before(1));
        press(&mut p, NamedKey::Space);
        assert_eq!(again(&p, &tl), (In(1), false, here));
        p.wait_before(3);
        assert_eq!(again(&p, &tl).0, Before(3));
        assert_eq!(again(&p, &waits(2)).0, Before(2));
        // what was a preview says no slide
        let mut state = p.state(&tl);
        state.slide = None;
        let mut next = new(&tl);
        next.restore(&tl, state);
        assert_eq!(next.place, Before(0));
    }

    #[test]
    fn the_notes_have_their_window_or_go_to_the_output() {
        let n = Key::Character("n".into());
        let mut p = presenter(&[STOP, STOP]);
        assert_eq!(p.press(&n, false, false), None);
        p.has_window = true;
        assert_eq!(p.press(&n, false, false), Some(Act::Aside));
        let page = p.page();
        assert_eq!((&*page.label, &*page.notes), ("0/2", ""));
        assert_eq!((page.next, page.since), (Some(0), None));
        p.next();
        assert_eq!(p.untold(), None);
        let first = p.page();
        assert_eq!((&*first.label, &*first.notes), ("1/2", "notes 0"));
        assert!(first.next == Some(1) && first.since.is_some());
        // it does not change as the slide moves, nor when it ends
        pass(&mut p, 10);
        p.next();
        assert_eq!(p.page(), first);
        p.next();
        assert_eq!((p.page().next, p.page().since), (None, first.since));
    }

    #[test]
    fn what_cannot_be_drawn_goes_back_and_pauses() {
        let mut p = presenter(&[STOP, STOP]);
        right(&mut p);
        right(&mut p);
        right(&mut p);
        p.fall_back(Shot::Before(1.0));
        assert_eq!((p.place, p.is_playing()), (Before(1), false));
        right(&mut p);
        pass(&mut p, 20);
        p.fall_back(Shot::Frame(70));
        assert_eq!((p.shot(), p.is_playing()), (Shot::Frame(70), false));
        assert_eq!(p.place, In(1));
    }

    #[test]
    fn it_can_start_before_any_slide() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.wait(1.0);
        sc.next_slide().name("proof");
        sc.wait(1.0);
        let tl = sc.finish();
        let p = Presenter::new("a".into(), &tl, 1, false);
        assert_eq!(p.shot(), Shot::Before(1.0));
        assert_eq!(p.title(&tl, p.shot()), "a · 1/2");
        let mut p = Presenter::new("a".into(), &tl, 9, false);
        assert_eq!(p.place, Before(1));
        right(&mut p);
        assert_eq!(p.title(&tl, p.shot()), "a · 2/2 proof");
    }
}
