//! The window: keys, mouse and time in, frames of the scene out.

use crate::PlayerError;
use crate::aside::Side;
use crate::bar::Bar;
use crate::link::{Event, Link, Message, Order, State};
use crate::sound::Speaker;
use crate::stage::{Act, Aside, Look, Shot, Show};
use fernim_core::prelude::{BLACK, Scene, SceneConfig};
use fernim_core::timeline::{EvalError, Frame, Timeline};
use fernim_render::{RenderError, RenderOptions, Screen, save_frame};
use std::error::Error;
use std::fmt::Display;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId};

/// How long the bar stays after the mouse stops.
const BAR_TIME: Duration = Duration::from_secs(2);
/// How long to wait before drawing again on a window that could not be drawn to.
const RETRY_TIME: Duration = Duration::from_millis(100);
/// Least time between two titles while playing: numbers that change with each frame cannot
/// be read, and the desktop draws each title.
const TITLE_TIME: Duration = Duration::from_millis(100);
/// If this variable is set, the number of skipped frames goes to stderr at the end. They
/// are those of the video whose time passed while playing and were never on the window,
/// because drawing was late or the window refused them. What passes while it is minimized or
/// covered is left out, except on Wayland, where that is not known.
const STATS: &str = "FERNIM_PREVIEW_STATS";

/// The size of a new window, in pixels: that of the scene, or the largest one with its
/// proportion that fits in three quarters of the screen.
pub(crate) fn window_size(scene: (u32, u32), screen: (u32, u32)) -> (u32, u32) {
    let (width, height) = (f64::from(scene.0), f64::from(scene.1));
    let across = 0.75 * f64::from(screen.0) / width;
    let down = 0.75 * f64::from(screen.1) / height;
    let scale = across.min(down).min(1.0);
    let side = |side: f64| ((side * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// `image` with the number of a frame: `intro.png` gives `intro-312.png`.
fn numbered(image: &Path, frame: usize) -> PathBuf {
    let mut name = image.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("-{frame}.png"));
    image.with_file_name(name)
}

/// Prints `e` and its causes in a line of stderr.
fn print_error(e: &dyn Error) {
    let mut text = format!("error: {e}");
    let mut cause = e.source();
    while let Some(e) = cause {
        text.push_str(&format!(": {e}"));
        cause = e.source();
    }
    eprintln!("{text}");
}

/// An error of winit without its start, which is a place in the code of winit:
/// `os error at /path/mod.rs:788: no display`.
pub(crate) fn window_error(e: impl Display) -> PlayerError {
    let text = e.to_string();
    let after_place = text
        .split_once(".rs:")
        .and_then(|(_, rest)| rest.split_once(": "));
    PlayerError::Window(after_place.map_or(&*text, |(_, reason)| reason).into())
}

/// Shows `timeline` as `show` says until the window is closed.
pub(crate) fn run<S: Show>(
    timeline: &Timeline,
    look: Look,
    show: S,
    aside: Option<Aside<'_, S::Page>>,
    link: Option<Link>,
) -> Result<(), PlayerError> {
    std::thread::scope(|scope| {
        let side = aside.map(|aside| Side::new(aside, scope));
        run_with(timeline, look, show, side, link)
    })
}

fn run_with<S: Show>(
    timeline: &Timeline,
    look: Look,
    show: S,
    side: Option<Side<S::Page>>,
    link: Option<Link>,
) -> Result<(), PlayerError> {
    let mut player = Player::new(timeline, look, show)?;
    player.side = side;
    let event_loop = EventLoop::with_user_event().build().map_err(window_error)?;
    if let Some(link) = &link {
        link.attach(event_loop.create_proxy());
    }
    player.link = link;
    let ended = event_loop.run_app(&mut player);
    if std::env::var_os(STATS).is_some() {
        let (skipped, shown) = (player.skipped, player.shown);
        eprintln!("skipped {skipped} frames, drew {shown} times");
    }
    player.result?;
    ended.map_err(window_error)
}

/// How big the main screen is, in pixels, and its scale.
fn screen_of(event_loop: &ActiveEventLoop) -> ((u32, u32), f64) {
    // Wayland has no primary one
    let monitor = event_loop
        .primary_monitor()
        .or_else(|| event_loop.available_monitors().next());
    monitor.map_or(((1280, 720), 1.0), |m| (m.size().into(), m.scale_factor()))
}

/// The screen of that number, from 1.
fn screen_number(
    event_loop: &ActiveEventLoop,
    number: usize,
) -> Result<MonitorHandle, PlayerError> {
    let screens: Vec<MonitorHandle> = event_loop.available_monitors().collect();
    let found = number.checked_sub(1).and_then(|n| screens.get(n));
    found.cloned().ok_or_else(|| {
        let all = screens.iter().map(|screen| {
            let (width, height) = screen.size().into();
            (screen.name(), width, height)
        });
        PlayerError::Window(no_screen(number, all))
    })
}

/// Says which ones there are.
fn no_screen(number: usize, screens: impl Iterator<Item = (Option<String>, u32, u32)>) -> String {
    let all: Vec<String> = screens
        .enumerate()
        .map(|(i, (name, width, height))| {
            let name = name.map_or_else(String::new, |name| format!("{name}, "));
            format!("{} ({name}{width}x{height})", i + 1)
        })
        .collect();
    format!("there is no screen {number}, only {}", all.join(", "))
}

/// A window that can be drawn to.
struct Open {
    screen: Screen,
    window: Arc<Window>,
    /// In pixels.
    size: (u32, u32),
}

impl Open {
    fn bar(&self) -> Bar {
        Bar::new(self.size, self.window.scale_factor())
    }
}

/// A scene, what is seen of it and its window.
struct Player<'a, S: Show> {
    timeline: &'a Timeline,
    look: Look,
    show: S,
    /// The last picture that could be evaluated.
    frame: (Shot, Frame),
    /// What is seen while it is dark.
    black: Frame,
    /// The last error of a frame, not to print it again.
    eval_error: Option<EvalError>,
    /// `None` until the event loop starts, and after it ends.
    open: Option<Open>,
    /// Until when the time of the scene has passed. `None` if it does not pass, or it
    /// starts when the next frame is seen.
    clock: Option<Instant>,
    /// Whether the desktop says that the window cannot be seen.
    is_covered: bool,
    /// Whether it could not be seen the last time that it had to be drawn.
    was_hidden: bool,
    /// When to draw again after a failed attempt.
    retry_at: Option<Instant>,
    /// Whether the last attempt lost the window, which may come back once.
    has_lost_window: bool,
    titled_at: Option<Instant>,
    /// When to hide the bar, if it is there.
    bar_until: Option<Instant>,
    /// Whether the button was pressed on the bar and is still down. The scene waits.
    is_dragging: bool,
    /// In pixels of the window, once the mouse has been in it.
    cursor: Option<(f64, f64)>,
    has_shift: bool,
    /// How many times it was drawn.
    shown: u64,
    /// Whether the window refused the last frame, which is still to be seen.
    is_refused: bool,
    /// See `STATS`.
    skipped: u64,
    /// The process that watches the code, if there is one.
    link: Option<Link>,
    speaker: Speaker,
    /// The second window, if there can be one.
    side: Option<Side<S::Page>>,
    result: Result<(), PlayerError>,
}

impl<'a, S: Show> Player<'a, S> {
    fn new(timeline: &'a Timeline, look: Look, show: S) -> Result<Self, PlayerError> {
        let first = show.shot();
        let time = first.time(timeline);
        let frame = first
            .evaluate(timeline)
            .map_err(|source| PlayerError::Render(RenderError::Eval { time, source }))?;
        let nothing = Scene::new(SceneConfig {
            background: BLACK,
            ..SceneConfig::default()
        });
        let black = nothing.finish().frame_at(0.0);
        Ok(Self {
            black: black.expect("fernim: there is nothing in it"),
            timeline,
            look,
            show,
            frame: (first, frame),
            eval_error: None,
            open: None,
            clock: None,
            is_covered: false,
            was_hidden: false,
            retry_at: None,
            has_lost_window: false,
            titled_at: None,
            bar_until: None,
            is_dragging: false,
            cursor: None,
            has_shift: false,
            shown: 0,
            is_refused: false,
            skipped: 0,
            link: None,
            speaker: Speaker::new(timeline.soundtrack()),
            side: None,
            result: Ok(()),
        })
    }

    fn render_options(&self) -> RenderOptions {
        RenderOptions {
            msaa: self.look.msaa,
            ..RenderOptions::from(self.timeline.config())
        }
    }

    /// The one that it has to fill, if it was said.
    fn screen(&self, event_loop: &ActiveEventLoop) -> Result<Option<MonitorHandle>, PlayerError> {
        let number = self.look.screen;
        number.map(|n| screen_number(event_loop, n)).transpose()
    }

    fn open(&self, event_loop: &ActiveEventLoop) -> Result<Open, PlayerError> {
        let config = self.timeline.config();
        let (screen, scale) = screen_of(event_loop);
        let (width, height) = window_size((config.width, config.height), screen);
        // the scale of the window is not known until it is there
        let size: LogicalSize<f64> = PhysicalSize::new(width, height).to_logical(scale);
        let attributes = Window::default_attributes()
            .with_title(self.show.title(self.timeline, self.frame.0))
            .with_inner_size(size)
            .with_fullscreen(
                self.screen(event_loop)?
                    .map(|s| Fullscreen::Borderless(Some(s))),
            );
        let window = event_loop.create_window(attributes).map_err(window_error)?;
        let window = Arc::new(window);
        let size = window.inner_size().into();
        let screen = Screen::new(Arc::clone(&window), size, self.render_options())
            .map_err(PlayerError::Render)?;
        Ok(Open {
            screen,
            window,
            size,
        })
    }

    fn redraw(&self) {
        if let Some(open) = &self.open {
            open.window.request_redraw();
        }
    }

    /// Wayland does not say it, so there it is drawn all the same.
    fn is_minimized(&self) -> bool {
        let is_minimized = self.open.as_ref().and_then(|o| o.window.is_minimized());
        is_minimized == Some(true)
    }

    /// Lets `change` do something to what is shown, and draws it if it is another picture.
    fn change<R>(&mut self, change: impl FnOnce(&mut S) -> R) -> R {
        let seen = |show: &S| {
            let shot = show.shot();
            let title = show.title(self.timeline, shot);
            (shot, show.is_playing(), show.is_dark(), title)
        };
        let before = seen(&self.show);
        let out = change(&mut self.show);
        if seen(&self.show) != before {
            self.clock = None;
            self.redraw();
        }
        out
    }

    /// Moves the scene to where it is at `now`.
    fn pass_time(&mut self, now: Instant) {
        let Some(last) = &mut self.clock else { return };
        let elapsed = now - std::mem::replace(last, now);
        let before = self.show.skipped();
        let moves = self.show.tick(elapsed);
        if !self.was_hidden {
            let refused = u64::from(moves && self.is_refused);
            self.skipped += self.show.skipped() - before + refused;
        }
    }

    /// Where the scene is at `now`. A hidden window may not have been drawn for a while.
    fn state(&mut self, now: Instant) -> State {
        self.pass_time(now);
        State {
            has_aside: self.side.as_ref().is_some_and(Side::is_open),
            ..self.show.state(self.timeline)
        }
    }

    fn say(&mut self, message: Message) {
        if let Some(link) = &mut self.link {
            link.say(message);
        }
    }

    /// Evaluates the picture that is due. If it fails, goes back to the last one that did
    /// not, and pauses.
    fn evaluate(&mut self) {
        let due = self.show.shot();
        if due == self.frame.0 {
            return;
        }
        let time = due.time(self.timeline);
        match due.evaluate(self.timeline) {
            Ok(frame) => self.frame = (due, frame),
            Err(source) => {
                self.show.fall_back(self.frame.0);
                if self.eval_error.as_ref() != Some(&source) {
                    self.eval_error = Some(source.clone());
                    print_error(&RenderError::Eval { time, source });
                }
            }
        }
    }

    /// Lets the time pass and shows the frame that is due.
    fn draw(&mut self) -> Result<(), RenderError> {
        let now = Instant::now();
        self.retry_at = None;
        if self.is_covered {
            self.was_hidden = true;
            return Ok(());
        }
        if self.is_minimized() {
            self.was_hidden = true;
            self.retry_at = Some(now + RETRY_TIME);
            return Ok(());
        }
        self.pass_time(now);
        self.was_hidden = false;
        self.evaluate();
        let is_playing = self.show.is_playing() && !self.is_dragging;
        self.clock = self.clock.filter(|_| is_playing);
        let time = f64::from(self.frame.0.time(self.timeline));
        let is_heard = is_playing && self.show.is_heard();
        self.speaker.follow(is_heard.then_some(time), now);

        let Some(open) = &mut self.open else {
            return Ok(());
        };
        let (shot, frame) = &self.frame;
        let has_waited = self.titled_at.is_none_or(|at| now - at >= TITLE_TIME);
        if !is_playing || has_waited {
            let title = self.show.title(self.timeline, *shot);
            open.window.set_title(&title);
            self.titled_at = Some(now);
        }
        let has_bar = self.bar_until.is_some() || self.is_dragging;
        let progress = self.show.progress().filter(|_| has_bar);
        let bar = progress.map_or_else(Vec::new, |progress| open.bar().rects(progress));
        let frame = if self.show.is_dark() {
            &self.black
        } else {
            frame
        };
        let (width, height) = open.size;
        let shown = open.screen.resize(width, height).and_then(|()| {
            // so Wayland asks for the next frame when it is its time, and for none while
            // the window is hidden
            let before_present = || open.window.pre_present_notify();
            open.screen.show(frame, &bar, before_present)
        });
        // it may have waited for up to a second
        let retry_at = Instant::now() + RETRY_TIME;
        let is_shown = match shown {
            Ok(is_shown) => is_shown,
            Err(RenderError::Surface(_)) if !self.has_lost_window => {
                self.has_lost_window = true;
                self.is_refused = true;
                self.retry_at = Some(retry_at);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        self.has_lost_window = false;
        self.is_refused = !is_shown;
        if !is_shown {
            self.retry_at = Some(retry_at);
            return Ok(());
        }
        self.shown += 1;
        if is_playing {
            // the first frame has to be seen before its time counts
            self.clock.get_or_insert_with(Instant::now);
            open.window.request_redraw();
        }
        if self.shown == 1 {
            self.say(Message::Shown);
        }
        Ok(())
    }

    /// Saves the picture that is seen, or that would be if it was not dark, and says it in stdout.
    fn save(&mut self) {
        let Some(open) = &self.open else { return };
        let (shot, frame) = &self.frame;
        let path = numbered(&self.look.image, shot.number(self.timeline));
        match save_frame(frame, open.screen.gpu(), self.render_options(), &path) {
            // whoever reads stdout may be gone
            Ok(()) => drop(writeln!(std::io::stdout(), "wrote {}", path.display())),
            Err(e) => print_error(&e),
        }
        // the scene waits meanwhile
        self.clock = None;
    }

    fn show_bar(&mut self) {
        if self.bar_until.is_none() {
            self.redraw();
        }
        self.bar_until = Some(Instant::now() + BAR_TIME);
    }

    fn move_cursor(&mut self, to: (f64, f64)) {
        // the first one may only say where it was when the window opened
        if self.cursor.replace(to).is_none_or(|from| from == to) {
            return;
        }
        self.show_bar();
        if self.is_dragging
            && let Some(open) = &self.open
        {
            let bar = open.bar();
            let progress = self.show.progress();
            if let Some(frame) = progress.map(|p| bar.frame_along(to.0, p.playback)) {
                self.change(|show| show.seek(frame));
            }
        }
    }

    fn press_button(&mut self) {
        self.show_bar();
        if let (Some(open), Some((x, y))) = (&self.open, self.cursor)
            && let Some(progress) = self.show.progress()
            && let Some(frame) = open.bar().frame_at(x, y, progress.playback)
        {
            self.is_dragging = true;
            self.clock = None;
            self.change(|show| show.seek(frame));
        }
    }

    fn release_button(&mut self) {
        if self.is_dragging {
            self.is_dragging = false;
            self.show_bar();
            self.redraw();
        }
    }

    /// Opens the second window, or closes it.
    fn toggle_side(&mut self, event_loop: &ActiveEventLoop) {
        let page = self.show.page();
        // the one that is filled is not for the notes
        let taken = self.screen(event_loop).ok().flatten();
        let Some(side) = &mut self.side else { return };
        if side.is_open() {
            side.close();
        } else {
            let (_, scale) = screen_of(event_loop);
            if let Err(e) = side.open(event_loop, scale, taken, page) {
                print_error(&e);
            }
            // it takes a while, and the scene waits meanwhile
            self.clock = None;
            self.redraw();
        }
    }

    fn press_key(&mut self, event_loop: &ActiveEventLoop, key: &KeyEvent) {
        let shift = self.has_shift;
        let act = self.change(|show| show.press(&key.logical_key, shift, key.repeat));
        let Some(act) = act else { return };
        match act {
            Act::Done => {}
            Act::Save => self.save(),
            Act::Fullscreen | Act::Shrink => {
                if let Some(Open { window, .. }) = &self.open {
                    let grows = act == Act::Fullscreen && window.fullscreen().is_none();
                    window.set_fullscreen(grows.then_some(Fullscreen::Borderless(None)));
                }
            }
            Act::Aside => self.toggle_side(event_loop),
            Act::Mute => {
                self.speaker.toggle_mute();
                self.redraw();
            }
            Act::Close => event_loop.exit(),
        }
    }
}

impl<S: Show> ApplicationHandler<Event> for Player<'_, S> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.open.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(open) => {
                self.open = Some(open);
                self.say(Message::Opened);
                self.redraw();
                let before = self.link.as_ref().and_then(Link::start);
                let has_room = || event_loop.available_monitors().count() > 1;
                if before.map_or_else(has_room, |state| state.has_aside) {
                    self.toggle_side(event_loop);
                }
            }
            Err(e) => {
                self.result = Err(e);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        match event {
            Event::Order(Order::Where) => {
                let state = self.state(Instant::now());
                self.say(Message::At(state));
            }
            Event::End => event_loop.exit(),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let is_key = matches!(
            event,
            WindowEvent::KeyboardInput { .. } | WindowEvent::ModifiersChanged(_)
        );
        // the keys are the same in both
        if let Some(side) = self.side.as_mut().filter(|side| side.is(id) && !is_key) {
            side.window_event(&event);
            return;
        }
        // one that was just closed may still have something to say
        let is_first = self.open.as_ref().is_some_and(|o| o.window.id() == id);
        if !is_first && !is_key {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    self.result = Err(PlayerError::Render(e));
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(open) = &mut self.open {
                    open.size = size.into();
                }
                self.redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.redraw(),
            WindowEvent::Occluded(is_covered) => {
                self.is_covered = is_covered;
                self.redraw();
            }
            WindowEvent::ModifiersChanged(keys) => self.has_shift = keys.state().shift_key(),
            // the synthetic ones were already down when the window got the focus
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() => self.press_key(event_loop, &event),
            WindowEvent::CursorMoved { position, .. } => self.move_cursor(position.into()),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.press_button(),
                ElementState::Released => self.release_button(),
            },
            // the release may go to another window
            WindowEvent::Focused(false) => self.release_button(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(side) = &mut self.side {
            side.show(self.show.page());
            side.sweep();
        }
        let now = Instant::now();
        if self.retry_at.is_some_and(|at| at <= now) {
            self.retry_at = None;
            self.redraw();
        }
        if !self.is_dragging && self.bar_until.is_some_and(|at| at <= now) {
            self.bar_until = None;
            self.redraw();
        }
        let hide_at = self.bar_until.filter(|_| !self.is_dragging);
        let next = self.retry_at.into_iter().chain(hide_at).min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(side) = &mut self.side {
            side.end();
        }
        self.open = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::{Command, Playback};
    use crate::preview::Preview;
    use crate::stage::{Key, NamedKey};
    use fernim_core::prelude::*;

    #[test]
    fn a_window_takes_three_quarters_of_the_screen_at_most() {
        let screen = (1920, 1080);
        assert_eq!(window_size((1920, 1080), screen), (1440, 810));
        assert_eq!(window_size((3840, 2160), screen), (1440, 810));
        assert_eq!(window_size((1080, 1920), screen), (456, 810));
        assert_eq!(window_size((4000, 100), screen), (1440, 36));
        // it fits as it is
        assert_eq!(window_size((854, 480), screen), (854, 480));
        assert_eq!(window_size((100_000, 1), (100, 100)), (75, 1));
    }

    #[test]
    fn a_screen_that_is_not_there_says_which_ones_are() {
        let screens = [(Some("eDP-1".into()), 1920, 1080), (None, 800, 600)];
        assert_eq!(
            no_screen(3, screens.into_iter()),
            "there is no screen 3, only 1 (eDP-1, 1920x1080), 2 (800x600)"
        );
    }

    #[test]
    fn a_picture_has_the_number_of_its_frame() {
        let path = numbered(Path::new("outputs/intro.png"), 312);
        assert_eq!(path, Path::new("outputs/intro-312.png"));
    }

    #[test]
    fn errors_have_no_place_in_the_code() {
        for (text, reason) in [
            (
                "os error at /a/winit-0.30/src/mod.rs:788: no display: :7",
                "no display: :7",
            ),
            ("exit code 1", "exit code 1"),
        ] {
            let error = window_error(text).to_string();
            assert_eq!(error, format!("cannot use the display: {reason}"));
        }
    }

    /// A scene of 2 s that cannot be evaluated from the second 1 on.
    fn broken() -> Timeline {
        let mut sc = Scene::new(SceneConfig::default());
        let [a, b] = [0, 1].map(|_| sc.add_hidden(Square::new(1.0).build()));
        sc.always(a, move |_, cx| drop(cx.get(b)));
        sc.always(b, move |_, cx| drop(cx.get(a)));
        sc.wait(1.0);
        sc.add(a.trace());
        sc.wait(1.0);
        sc.finish()
    }

    fn player(timeline: &Timeline, start: usize) -> Result<Player<'_, Preview>, PlayerError> {
        let mut playback = Playback::new(120, 60, vec![0, 60]);
        playback.apply(Command::Seek(start));
        let look = Look {
            msaa: 1,
            image: "broken.png".into(),
            screen: None,
        };
        Player::new(
            timeline,
            look,
            Preview::new("broken".into(), timeline, playback),
        )
    }

    #[test]
    fn a_frame_that_fails_pauses_in_the_one_before() {
        let tl = broken();
        let mut player = player(&tl, 50).unwrap();
        for key in [NamedKey::ArrowRight, NamedKey::Space, NamedKey::End] {
            player.show.seek(55);
            player.evaluate();
            assert_eq!(player.frame.0, Shot::Frame(55));
            player.show.seek(65);
            player.show.press(&Key::Named(key), false, false);
            player.evaluate();
            assert_eq!(player.show.shot(), Shot::Frame(55));
            assert!(!player.show.is_playing());
            assert_eq!(player.frame.0, Shot::Frame(55));
            assert!(player.eval_error.is_some());
        }
    }

    /// Nothing draws in this test, as in a window that is covered.
    #[test]
    fn it_says_where_it_is_without_a_draw() {
        let tl = broken();
        let mut player = player(&tl, 30).unwrap();
        let state = |time, is_paused, repeats| State {
            time,
            is_paused,
            repeats,
            slide: None,
            has_aside: false,
        };
        let start = Instant::now();
        assert_eq!(player.state(start), state(0.5, false, false));
        player.clock = Some(start);
        player.show.press(&Key::Character("l".into()), false, false);
        let later = start + Duration::from_millis(250);
        assert_eq!(player.state(later), state(0.75, false, true));
        assert_eq!(player.state(later), state(0.75, false, true));
        let space = Key::Named(NamedKey::Space);
        player.change(|show| show.press(&space, false, false));
        let much_later = start + Duration::from_secs(9);
        assert_eq!(player.state(much_later), state(0.75, true, true));
    }

    #[test]
    fn a_scene_that_cannot_start_is_an_error() {
        let tl = broken();
        let error = player(&tl, 60).map(|_| ()).unwrap_err();
        let PlayerError::Render(RenderError::Eval { time, .. }) = error else {
            panic!("{error:?}");
        };
        assert_eq!(time, 1.0);
    }
}
