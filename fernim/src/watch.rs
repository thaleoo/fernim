//! `--watch`: builds the scene again when its code changes, and replaces its window.
//!
//! The window is another process. Whatever ends this one, even a kill, closes the pipes that
//! it holds, and that ends the window and the build. So neither shares its process group:
//! Ctrl-C would end them before they clean up.
//!
//! Only on Unix: the watcher and the window run the file that cargo has to replace.

use crate::cli::WatchError;
use crate::program::Program;
use fernim_player::link::{Message, Order, State};
use std::collections::BTreeMap;
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// How often the dates of the sources are read.
const LOOK_TIME: Duration = Duration::from_millis(500);
/// How long the sources have to stay the same before a build, as an editor may save several.
const SETTLE_TIME: Duration = Duration::from_millis(100);
/// How long to wait for a source that is gone, as some editors delete it to save it.
const GONE_TIME: Duration = Duration::from_secs(1);
/// How long a window has to say where it is.
const ANSWER_TIME: Duration = Duration::from_secs(2);
/// How long a window that is open has to show its first frame. One that is hidden does not.
const HIDDEN_TIME: Duration = Duration::from_secs(2);
/// How long to sleep between two steps, while there is nothing to do and while there is.
const IDLE_STEP: Duration = Duration::from_millis(100);
const BUSY_STEP: Duration = Duration::from_millis(20);

fn say(text: &str) {
    eprintln!("watch: {text}");
}

/// What changes in a file when it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub(crate) modified: SystemTime,
    pub(crate) len: u64,
}

impl Stamp {
    /// `None` if the file is not there.
    pub(crate) fn of(path: &Path) -> Option<Stamp> {
        let data = std::fs::metadata(path).ok()?;
        Some(Stamp {
            modified: data.modified().ok()?,
            len: data.len(),
        })
    }
}

/// The sources at some moment.
#[derive(Clone, Debug)]
pub(crate) struct Sources {
    /// `None` is a file that is not there.
    pub(crate) stamps: BTreeMap<PathBuf, Option<Stamp>>,
    /// Before the first one was read.
    pub(crate) at: SystemTime,
}

impl Sources {
    /// Whether a build of `before` lacks something of these. The list may be another one: a
    /// file that is no longer in it does not count, and a new one only if it was written
    /// since then.
    fn differ_from(&self, before: &Sources) -> bool {
        self.stamps
            .iter()
            .any(|(path, stamp)| match before.stamps.get(path) {
                Some(old) => stamp != old,
                None => stamp.is_some_and(|s| s.modified > before.at),
            })
    }

    /// Whether some file of `before` is not there now.
    fn lost_any_of(&self, before: &Sources) -> bool {
        self.stamps.iter().any(|(path, stamp)| {
            stamp.is_none() && matches!(before.stamps.get(path), Some(Some(_)))
        })
    }
}

/// A build. Dropping it stops it.
pub(crate) trait Build {
    /// `None` while it runs, and then whether it went well.
    fn ended(&mut self) -> Option<bool>;
}

/// A window. Dropping it closes it, and waits until it is closed.
pub(crate) trait Window {
    /// `None` while it is open, and then whether it was closed, and did not fail.
    fn ended(&mut self) -> Option<bool>;
    /// What it has said since the last call.
    fn heard(&mut self) -> Vec<Message>;
    fn order(&mut self, order: Order);
}

/// What the loop looks at and starts.
pub(crate) trait World {
    type Build: Build;
    type Window: Window;
    /// The sources now. If the last build failed, also the files that it may have failed
    /// for and are not in the list yet.
    fn sources(&mut self, has_failed: bool) -> Sources;
    /// The program that the build makes.
    fn program(&self) -> Option<Stamp>;
    fn build(&mut self) -> io::Result<Self::Build>;
    /// Opens a window that starts in `state`, or where the user asked if there is none yet.
    fn open(&mut self, state: Option<State>) -> io::Result<Self::Window>;
}

enum Phase<W: World> {
    /// Nothing has changed.
    Idle,
    /// Something has. Waits until nothing else does.
    Settling {
        first: Instant,
        last: Instant,
        seen: Sources,
    },
    Building(W::Build),
    /// It was built. Waits until the old window says where it is.
    Asking {
        since: Instant,
    },
}

/// A new window that has nothing to show yet.
struct Opening<W: World> {
    window: W::Window,
    program: Option<Stamp>,
    /// When it said that it was open.
    opened: Option<Instant>,
}

/// The loop.
struct Watcher<W: World> {
    world: W,
    /// What the last build was made from.
    built: Sources,
    has_failed: bool,
    look_at: Instant,
    /// The window that is seen, and its program.
    window: Option<(W::Window, Option<Stamp>)>,
    /// The one that replaces it as soon as it has something to show, whatever the code does
    /// meanwhile. Only a newer one takes its place.
    next: Option<Opening<W>>,
    /// Where a window last said that it was.
    state: Option<State>,
    phase: Phase<W>,
}

impl<W: World> Watcher<W> {
    /// Opens the first window.
    fn new(mut world: W, now: Instant) -> Self {
        let built = world.sources(false);
        let mut watcher = Watcher {
            world,
            built,
            has_failed: false,
            look_at: now + LOOK_TIME,
            window: None,
            next: None,
            state: None,
            phase: Phase::Idle,
        };
        watcher.phase = watcher.open();
        watcher
    }

    /// Goes on until the user closes the window.
    fn run(mut self) {
        while self.step(Instant::now()).is_continue() {
            let is_idle = matches!(self.phase, Phase::Idle) && self.next.is_none();
            std::thread::sleep(if is_idle { IDLE_STEP } else { BUSY_STEP });
        }
    }

    /// Does what there is to do at `now`, without waiting for anything but the end of a
    /// window. Breaks if the user has closed the window.
    fn step(&mut self, now: Instant) -> ControlFlow<()> {
        self.check_window()?;
        self.check_next(now)?;
        self.phase = match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => self.change(now).unwrap_or(Phase::Idle),
            Phase::Settling { first, last, seen } => self.settle(now, first, last, seen),
            Phase::Building(mut build) => match build.ended() {
                None => Phase::Building(build),
                Some(is_ok) => {
                    drop(build);
                    self.end_build(now, is_ok)
                }
            },
            Phase::Asking { since } => self.wait_answer(now, since),
        };
        ControlFlow::Continue(())
    }

    /// Breaks if the user has closed the window that is seen.
    fn check_window(&mut self) -> ControlFlow<()> {
        match self.window.as_mut().and_then(|(window, _)| window.ended()) {
            Some(true) => return ControlFlow::Break(()),
            Some(false) => {
                self.window = None;
                self.say_if_idle();
            }
            None => {}
        }
        ControlFlow::Continue(())
    }

    /// Replaces the window that is seen if the next one has something to show. Breaks if the
    /// user has closed the next one.
    fn check_next(&mut self, now: Instant) -> ControlFlow<()> {
        let Some(mut next) = self.next.take() else {
            return ControlFlow::Continue(());
        };
        match next.window.ended() {
            Some(true) => return ControlFlow::Break(()),
            Some(false) => {
                if self.window.is_some() {
                    say("the new scene failed; the window shows the one before");
                }
                self.say_if_idle();
                return ControlFlow::Continue(());
            }
            None => {}
        }
        let heard = next.window.heard();
        if heard.contains(&Message::Opened) {
            next.opened = Some(now);
        }
        let is_shown = heard.contains(&Message::Shown);
        if !is_shown && next.opened.is_none_or(|at| now - at < HIDDEN_TIME) {
            self.next = Some(next);
            return ControlFlow::Continue(());
        }
        if !is_shown {
            say("the new window is open, but it is hidden or covered");
        }
        // closes the old one
        self.window = Some((next.window, next.program));
        if matches!(self.phase, Phase::Asking { .. }) {
            // the question was for the old one
            self.phase = self.ask(now);
        }
        ControlFlow::Continue(())
    }

    /// Says that there is no window, if none is on its way.
    fn say_if_idle(&self) {
        let is_idle = matches!(self.phase, Phase::Idle);
        if is_idle && self.window.is_none() && self.next.is_none() {
            say("no window is open; the next change in the code opens one");
        }
    }

    /// Nothing else to do until the code changes.
    fn rest(&mut self) -> Phase<W> {
        self.phase = Phase::Idle;
        self.say_if_idle();
        Phase::Idle
    }

    /// Looks at the sources when it is time to. The next phase, if they have changed.
    fn change(&mut self, now: Instant) -> Option<Phase<W>> {
        if now < self.look_at {
            return None;
        }
        self.look_at = now + LOOK_TIME;
        let seen = self.world.sources(self.has_failed);
        if !seen.differ_from(&self.built) {
            // there may be new ones, with no change
            self.built.stamps = seen.stamps;
            return None;
        }
        Some(Phase::Settling {
            first: now,
            last: now,
            seen,
        })
    }

    fn settle(&mut self, now: Instant, first: Instant, last: Instant, seen: Sources) -> Phase<W> {
        if now - last < SETTLE_TIME {
            return Phase::Settling { first, last, seen };
        }
        let latest = self.world.sources(self.has_failed);
        let is_settled = latest.stamps == seen.stamps && !latest.lost_any_of(&self.built);
        if !is_settled && now - first < GONE_TIME {
            return Phase::Settling {
                first,
                last: now,
                seen: latest,
            };
        }
        if !latest.differ_from(&self.built) {
            // the last build may have ended while a source was gone
            return if self.has_failed || self.has_window_of_program() {
                self.rest()
            } else {
                self.ask(now)
            };
        }
        self.built = latest;
        match self.world.build() {
            Ok(build) => Phase::Building(build),
            Err(e) => {
                say(&format!("cannot run cargo: {e}"));
                self.has_failed = true;
                self.rest()
            }
        }
    }

    fn end_build(&mut self, now: Instant, is_ok: bool) -> Phase<W> {
        self.has_failed = !is_ok;
        self.look_at = now;
        if let Some(settling) = self.change(now) {
            return settling;
        }
        if !is_ok {
            return self.rest();
        }
        if self.has_window_of_program() {
            say("the program is the same as before, so the window stays");
            return Phase::Idle;
        }
        self.ask(now)
    }

    /// Whether the program as it is now has a window, open or on its way.
    fn has_window_of_program(&self) -> bool {
        let next = self.next.as_ref().map(|next| next.program);
        let last = next.or(self.window.as_ref().map(|(_, program)| *program));
        last == Some(self.world.program())
    }

    /// Asks the window that is seen where it is, to open the new one there.
    fn ask(&mut self, now: Instant) -> Phase<W> {
        let Some((window, _)) = &mut self.window else {
            return self.open();
        };
        // a late answer to another question
        window.heard();
        window.order(Order::Where);
        Phase::Asking { since: now }
    }

    fn wait_answer(&mut self, now: Instant, since: Instant) -> Phase<W> {
        if let Some((window, _)) = &mut self.window {
            let heard = window.heard();
            let answer = heard.into_iter().find_map(|message| match message {
                Message::At(state) => Some(state),
                _ => None,
            });
            if answer.is_none() && now - since < ANSWER_TIME {
                return Phase::Asking { since };
            }
            self.state = answer.or(self.state);
        }
        self.open()
    }

    fn open(&mut self) -> Phase<W> {
        let program = self.world.program();
        // before there is another one, so there are never three
        self.next = None;
        match self.world.open(self.state) {
            Ok(window) => {
                self.next = Some(Opening {
                    window,
                    program,
                    opened: None,
                });
                Phase::Idle
            }
            Err(e) => {
                say(&format!("cannot open the window: {e}"));
                self.rest()
            }
        }
    }
}

/// Runs this program again in windows, and builds it with cargo, until the user closes the
/// window. `features` are those for cargo.
pub(crate) fn run(features: Option<&str>) -> Result<(), WatchError> {
    Watcher::new(Program::this(features)?, Instant::now()).run();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A day and some milliseconds.
    fn date(ms: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(86_400_000 + ms)
    }

    fn stamp(ms: u64) -> Option<Stamp> {
        Some(Stamp {
            modified: date(ms),
            len: 1,
        })
    }

    #[derive(Default)]
    struct FakeWindow {
        state: Option<State>,
        says: Vec<Message>,
        ended: Option<bool>,
        questions: usize,
        is_dropped: bool,
    }

    /// Everything outside of the loop.
    #[derive(Default)]
    struct Fake {
        /// Since `date(0)`, in milliseconds.
        time: u64,
        sources: BTreeMap<PathBuf, Option<Stamp>>,
        /// What is near them, and only counts after an error.
        near: BTreeMap<PathBuf, Option<Stamp>>,
        /// Each build makes another one, unless it `is_fresh`.
        program: u64,
        is_fresh: bool,
        builds: usize,
        build_ended: Option<bool>,
        is_building: bool,
        windows: Vec<FakeWindow>,
    }

    type Shared = Rc<RefCell<Fake>>;

    struct FakeBuild(Shared);

    impl Build for FakeBuild {
        fn ended(&mut self) -> Option<bool> {
            let mut fake = self.0.borrow_mut();
            let ended = fake.build_ended.take();
            if ended == Some(true) && !fake.is_fresh {
                fake.program += 1;
            }
            ended
        }
    }

    impl Drop for FakeBuild {
        fn drop(&mut self) {
            self.0.borrow_mut().is_building = false;
        }
    }

    struct FakeHandle(Shared, usize);

    impl Window for FakeHandle {
        fn ended(&mut self) -> Option<bool> {
            self.0.borrow().windows[self.1].ended
        }

        fn heard(&mut self) -> Vec<Message> {
            std::mem::take(&mut self.0.borrow_mut().windows[self.1].says)
        }

        fn order(&mut self, order: Order) {
            assert_eq!(order, Order::Where);
            self.0.borrow_mut().windows[self.1].questions += 1;
        }
    }

    impl Drop for FakeHandle {
        fn drop(&mut self) {
            self.0.borrow_mut().windows[self.1].is_dropped = true;
        }
    }

    struct FakeWorld(Shared);

    impl World for FakeWorld {
        type Build = FakeBuild;
        type Window = FakeHandle;

        fn sources(&mut self, has_failed: bool) -> Sources {
            let fake = self.0.borrow();
            let mut stamps = fake.sources.clone();
            if has_failed {
                stamps.extend(fake.near.clone());
            }
            Sources {
                stamps,
                at: date(fake.time),
            }
        }

        fn program(&self) -> Option<Stamp> {
            stamp(self.0.borrow().program)
        }

        fn build(&mut self) -> io::Result<FakeBuild> {
            let mut fake = self.0.borrow_mut();
            assert!(!fake.is_building, "two builds at once");
            fake.builds += 1;
            fake.is_building = true;
            Ok(FakeBuild(self.0.clone()))
        }

        fn open(&mut self, state: Option<State>) -> io::Result<FakeHandle> {
            let mut fake = self.0.borrow_mut();
            let alive = fake.windows.iter().filter(|w| !w.is_dropped).count();
            assert!(alive <= 1, "three windows at once");
            fake.windows.push(FakeWindow {
                state,
                ..FakeWindow::default()
            });
            Ok(FakeHandle(self.0.clone(), fake.windows.len() - 1))
        }
    }

    /// A loop whose time only passes when a test says so.
    struct Trial {
        watcher: Option<Watcher<FakeWorld>>,
        fake: Shared,
        start: Instant,
    }

    impl Trial {
        /// The first window is open.
        fn new() -> Trial {
            let mut trial = Trial::opening();
            trial.say(0, Message::Shown);
            trial.pass(20);
            trial
        }

        /// The first window has not said anything.
        fn opening() -> Trial {
            let fake = Shared::default();
            for path in ["a.rs", "b.rs"] {
                fake.borrow_mut().sources.insert(path.into(), stamp(0));
            }
            let start = Instant::now();
            let watcher = Watcher::new(FakeWorld(fake.clone()), start);
            Trial {
                watcher: Some(watcher),
                fake,
                start,
            }
        }

        /// Lets `ms` milliseconds pass, in steps of 20.
        fn pass(&mut self, ms: u64) {
            for _ in 0..ms / 20 {
                self.fake.borrow_mut().time += 20;
                let now = self.start + Duration::from_millis(self.fake.borrow().time);
                if let Some(watcher) = &mut self.watcher
                    && watcher.step(now).is_break()
                {
                    self.watcher = None;
                }
            }
        }

        fn save(&self, path: &str) {
            let mut fake = self.fake.borrow_mut();
            let now = stamp(fake.time + 1);
            fake.sources.insert(path.into(), now);
        }

        fn say(&self, window: usize, message: Message) {
            self.fake.borrow_mut().windows[window].says.push(message);
        }

        fn end_window(&self, window: usize, was_closed: bool) {
            self.fake.borrow_mut().windows[window].ended = Some(was_closed);
        }

        /// The build ends, and the old window answers.
        fn end_build(&mut self, is_ok: bool) {
            assert!(self.fake.borrow().is_building);
            self.fake.borrow_mut().build_ended = Some(is_ok);
            self.pass(20);
        }

        /// The whole change of `a.rs`, up to the new window that shows its first frame.
        fn replace(&mut self, answer: State) {
            let (old, new) = (self.open()[0], self.windows());
            self.save("a.rs");
            self.pass(1000);
            self.end_build(true);
            self.say(old, Message::At(answer));
            self.pass(20);
            self.say(new, Message::Opened);
            self.say(new, Message::Shown);
            self.pass(20);
        }

        fn builds(&self) -> usize {
            self.fake.borrow().builds
        }

        /// How many windows there have been.
        fn windows(&self) -> usize {
            self.fake.borrow().windows.len()
        }

        /// The windows that are open.
        fn open(&self) -> Vec<usize> {
            let fake = self.fake.borrow();
            let open = |w: &FakeWindow| !w.is_dropped && w.ended.is_none();
            let all = fake.windows.iter().enumerate();
            all.filter(|(_, w)| open(w)).map(|(k, _)| k).collect()
        }

        fn has_ended(&self) -> bool {
            self.watcher.is_none()
        }
    }

    fn state(time: f32) -> State {
        State {
            time,
            is_paused: true,
            repeats: true,
            slide: None,
            has_aside: false,
        }
    }

    #[test]
    fn nothing_happens_without_a_change() {
        let mut t = Trial::new();
        t.pass(10_000);
        assert_eq!((t.builds(), t.windows()), (0, 1));
        assert_eq!(t.open(), [0]);
        assert_eq!(t.fake.borrow().windows[0].state, None);
    }

    #[test]
    fn a_change_builds_once_and_replaces_the_window_once() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(700);
        assert_eq!(t.builds(), 1);
        t.pass(5000);
        assert_eq!((t.builds(), t.windows()), (1, 1));
        t.end_build(true);
        assert_eq!(t.fake.borrow().windows[0].questions, 1);
        t.say(0, Message::At(state(2.5)));
        t.pass(20);
        assert_eq!(t.open(), [0, 1], "the old one stays until there is a frame");
        assert_eq!(t.fake.borrow().windows[1].state, Some(state(2.5)));
        t.say(1, Message::Opened);
        t.pass(1000);
        assert_eq!(t.open(), [0, 1]);
        t.say(1, Message::Shown);
        t.pass(20);
        assert_eq!(t.open(), [1]);
        t.pass(5000);
        assert_eq!((t.builds(), t.windows()), (1, 2));
    }

    #[test]
    fn each_change_leaves_one_window_in_the_same_state() {
        let mut t = Trial::new();
        for k in 1..5 {
            t.replace(state(k as f32));
            assert_eq!(t.open(), [k]);
            assert_eq!(t.fake.borrow().windows[k].state, Some(state(k as f32)));
        }
        assert_eq!(t.builds(), 4);
    }

    #[test]
    fn several_files_are_one_change() {
        let mut t = Trial::new();
        t.pass(480);
        // the first ones are seen before the last ones are saved
        for path in ["a.rs", "b.rs", "a.rs"] {
            t.save(path);
            t.pass(60);
        }
        t.pass(1000);
        t.end_build(true);
        t.pass(5000);
        assert_eq!(t.builds(), 1);
    }

    #[test]
    fn a_change_during_the_build_builds_again_and_only_opens_the_last() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        // twice, and it is one more build
        for _ in 0..2 {
            t.save("b.rs");
            t.pass(1000);
        }
        assert_eq!(t.builds(), 1);
        t.end_build(true);
        t.pass(1000);
        assert_eq!((t.builds(), t.windows()), (2, 1));
        t.end_build(true);
        t.say(0, Message::At(state(1.0)));
        t.pass(5000);
        assert_eq!((t.builds(), t.windows()), (2, 2));
    }

    #[test]
    fn a_change_while_the_new_window_opens_replaces_that_one() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.say(0, Message::At(state(1.0)));
        t.pass(20);
        t.save("a.rs");
        t.pass(1000);
        assert_eq!((t.builds(), t.open()), (2, vec![0, 1]));
        t.end_build(true);
        t.say(0, Message::At(state(2.0)));
        t.pass(20);
        assert_eq!(t.open(), [0, 2]);
        t.say(2, Message::Shown);
        t.pass(20);
        assert_eq!(t.open(), [2]);
        assert_eq!(t.fake.borrow().windows[2].state, Some(state(2.0)));
    }

    /// The question of where to start was for the old one.
    #[test]
    fn a_window_that_is_shown_after_the_next_build_is_asked_too() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.say(0, Message::At(state(1.0)));
        t.pass(20);
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.say(1, Message::Shown);
        t.pass(20);
        assert_eq!(t.open(), [1]);
        assert_eq!(t.fake.borrow().windows[1].questions, 1);
        t.say(1, Message::At(state(5.0)));
        t.pass(20);
        assert_eq!(t.open(), [1, 2]);
        assert_eq!(t.fake.borrow().windows[2].state, Some(state(5.0)));
    }

    #[test]
    fn a_build_that_fails_keeps_the_window() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(false);
        t.pass(5000);
        assert_eq!((t.builds(), t.windows()), (1, 1));
        assert_eq!(t.open(), [0]);
        assert_eq!(t.fake.borrow().windows[0].questions, 0);
        t.replace(state(3.0));
        assert_eq!((t.builds(), t.open()), (2, vec![1]));
    }

    /// The error is in a module that no good build has read.
    #[test]
    fn a_module_that_is_not_in_the_list_counts_after_an_error() {
        let mut t = Trial::new();
        let add = |t: &Trial| {
            let mut fake = t.fake.borrow_mut();
            let now = stamp(fake.time + 1);
            fake.near.insert("new.rs".into(), now);
        };
        add(&t);
        t.pass(1000);
        assert_eq!(t.builds(), 0);
        t.save("a.rs");
        t.pass(1000);
        t.end_build(false);
        t.pass(2000);
        assert_eq!(t.builds(), 1);
        add(&t);
        t.pass(1000);
        assert_eq!(t.builds(), 2);
    }

    #[test]
    fn a_window_that_fails_before_its_first_frame_keeps_the_old_one() {
        for has_opened in [false, true] {
            let mut t = Trial::new();
            t.save("a.rs");
            t.pass(1000);
            t.end_build(true);
            t.say(0, Message::At(state(1.0)));
            t.pass(20);
            if has_opened {
                t.say(1, Message::Opened);
                t.pass(20);
            }
            t.end_window(1, false);
            t.pass(5000);
            assert_eq!((t.builds(), t.open()), (1, vec![0]));
            assert!(!t.has_ended());
            t.replace(state(4.0));
            assert_eq!((t.builds(), t.open()), (2, vec![2]));
        }
    }

    #[test]
    fn it_goes_on_without_a_window_if_the_scene_fails() {
        let mut t = Trial::opening();
        t.end_window(0, false);
        t.pass(5000);
        assert!(!t.has_ended());
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        // where the user asked: no window has said where it was
        assert_eq!(t.fake.borrow().windows[1].state, None);
        t.say(1, Message::Shown);
        t.pass(20);
        t.replace(state(3.0));
        // it stops in the middle
        t.end_window(2, false);
        t.pass(5000);
        assert!(!t.has_ended());
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        assert_eq!(t.fake.borrow().windows[3].state, Some(state(3.0)));
    }

    #[test]
    fn closing_the_window_ends_it() {
        let mut t = Trial::new();
        t.end_window(0, true);
        t.pass(20);
        assert!(t.has_ended());

        // also while it builds
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        assert!(t.fake.borrow().is_building);
        t.end_window(0, true);
        t.pass(20);
        assert!(t.has_ended() && !t.fake.borrow().is_building);

        // and while the next one opens
        for closed in [0, 1] {
            let mut t = Trial::new();
            t.save("a.rs");
            t.pass(1000);
            t.end_build(true);
            t.say(0, Message::At(state(1.0)));
            t.pass(20);
            assert_eq!(t.open(), [0, 1]);
            t.end_window(closed, true);
            t.pass(20);
            assert!(t.has_ended());
            assert!(t.open().is_empty());
        }
    }

    #[test]
    fn a_source_that_is_deleted_to_save_it_is_one_change() {
        let mut t = Trial::new();
        t.fake.borrow_mut().sources.insert("a.rs".into(), None);
        t.pass(700);
        assert_eq!(t.builds(), 0);
        t.save("a.rs");
        t.pass(1000);
        assert_eq!(t.builds(), 1);
        t.end_build(true);
        t.pass(5000);
        assert_eq!(t.builds(), 1);
    }

    #[test]
    fn a_source_that_is_gone_for_good_is_one_change() {
        let mut t = Trial::new();
        t.fake.borrow_mut().sources.insert("b.rs".into(), None);
        t.pass(2000);
        assert_eq!(t.builds(), 1);
        // it does not compile, so the list still has the file
        t.end_build(false);
        t.pass(5000);
        assert_eq!(t.builds(), 1);
        t.save("a.rs");
        t.pass(1000);
        t.fake.borrow_mut().sources.remove(Path::new("b.rs"));
        t.end_build(true);
        t.pass(5000);
        assert_eq!(t.builds(), 2);
    }

    #[test]
    fn a_new_list_is_not_a_change() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.fake
            .borrow_mut()
            .sources
            .insert("old.rs".into(), stamp(0));
        t.end_build(true);
        t.pass(5000);
        assert_eq!(t.builds(), 1);

        // but one that was saved during the build is
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.save("new.rs");
        t.end_build(true);
        t.pass(1000);
        assert_eq!((t.builds(), t.windows()), (2, 1));
    }

    #[test]
    fn a_window_that_opens_survives_a_change_that_does_not_compile() {
        let mut t = Trial::opening();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(false);
        t.pass(1000);
        assert_eq!(t.open(), [0]);
        t.say(0, Message::Shown);
        t.pass(20);
        t.replace(state(2.0));
        assert_eq!((t.builds(), t.open()), (2, vec![1]));

        // the same with an old one
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.say(0, Message::At(state(1.0)));
        t.pass(20);
        t.save("a.rs");
        t.pass(1000);
        t.end_build(false);
        t.pass(1000);
        assert_eq!(t.open(), [0, 1]);
        t.say(1, Message::Shown);
        t.pass(20);
        assert_eq!(t.open(), [1]);
    }

    /// Takes a source away for a while, and brings it back with the same date.
    fn blink(t: &mut Trial) {
        let path = PathBuf::from("b.rs");
        t.fake.borrow_mut().sources.insert(path.clone(), None);
        t.pass(700);
        t.fake.borrow_mut().sources.insert(path, stamp(0));
        t.pass(1000);
    }

    #[test]
    fn a_window_that_opens_survives_a_source_that_comes_back() {
        let mut t = Trial::opening();
        blink(&mut t);
        assert_eq!((t.builds(), t.open()), (0, vec![0]));

        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.say(0, Message::At(state(1.0)));
        t.pass(20);
        blink(&mut t);
        t.say(1, Message::Shown);
        t.pass(20);
        assert_eq!((t.builds(), t.open()), (1, vec![1]));
    }

    #[test]
    fn a_source_that_is_gone_when_the_build_ends_does_not_hide_the_program() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        let path = PathBuf::from("b.rs");
        t.fake.borrow_mut().sources.insert(path.clone(), None);
        t.end_build(true);
        t.fake.borrow_mut().sources.insert(path, stamp(0));
        t.pass(1000);
        t.say(0, Message::At(state(1.0)));
        t.pass(20);
        t.say(1, Message::Shown);
        t.pass(20);
        assert_eq!((t.builds(), t.open()), (1, vec![1]));
    }

    #[test]
    fn a_build_that_makes_the_same_program_opens_nothing() {
        let mut t = Trial::new();
        t.fake.borrow_mut().is_fresh = true;
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.pass(5000);
        assert_eq!((t.builds(), t.open()), (1, vec![0]));
        assert_eq!(t.windows(), 1);
    }

    #[test]
    fn a_window_that_does_not_answer_is_replaced_all_the_same() {
        let mut t = Trial::new();
        t.replace(state(1.0));
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.pass(1500);
        assert_eq!(t.windows(), 2);
        t.pass(1000);
        assert_eq!(t.windows(), 3);
        assert_eq!(t.fake.borrow().windows[2].state, Some(state(1.0)));
        // the answer to that question is not one to the next
        t.say(2, Message::Shown);
        t.pass(20);
        t.say(2, Message::At(state(7.0)));
        t.replace(state(8.0));
        assert_eq!(t.fake.borrow().windows[3].state, Some(state(8.0)));
    }

    #[test]
    fn a_new_window_that_is_hidden_replaces_the_old_one() {
        let mut t = Trial::new();
        t.save("a.rs");
        t.pass(1000);
        t.end_build(true);
        t.say(0, Message::At(state(1.0)));
        // however long the scene takes to record
        t.pass(60_000);
        assert_eq!(t.open(), [0, 1]);
        t.say(1, Message::Opened);
        t.pass(1500);
        assert_eq!(t.open(), [0, 1]);
        t.pass(1000);
        assert_eq!(t.open(), [1]);
    }
}
