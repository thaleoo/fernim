//! What a window and the process that watches its code say to each other. Only the command
//! line of fernim uses it: it is not part of the API.
//!
//! The one that watches writes each [`Order`] in a line of the standard input of the window.
//! The window writes each [`Message`] in a line of a file, whose path it gets in
//! [`VARIABLE`]: its standard output belongs to the scene. When its input ends, for any
//! reason, the window closes and removes the file.

use crate::{PlayerError, PreviewOptions};
use fernim_core::timeline::Timeline;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::exit;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

/// The environment variable with the path of the file.
pub const VARIABLE: &str = "FERNIM_PREVIEW_LINK";

/// How the name of that file starts. The window writes in it and removes it, so it takes no
/// other: the variable may have any value.
pub const FILE_PREFIX: &str = "fernim-watch-";

/// How long a window has to close by itself. One that is stuck in a frame of the scene, or
/// in the driver, does not get the event.
const CLOSE_TIME: Duration = Duration::from_secs(2);

/// What a window is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// It answers with [`Message::At`], also while it is hidden.
    Where,
}

impl fmt::Display for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Order::Where => "where",
        })
    }
}

impl FromStr for Order {
    type Err = ();

    fn from_str(line: &str) -> Result<Self, ()> {
        match line {
            "where" => Ok(Order::Where),
            _ => Err(()),
        }
    }
}

/// What passes from a window to the one that replaces it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// In seconds of the scene, if there is no slide.
    pub time: f32,
    /// Whether it is paused.
    pub is_paused: bool,
    /// Whether it starts over after the last frame.
    pub repeats: bool,
    /// Which slide it is in, from 0, or waits before, if it is a presentation. The time is then
    /// since that slide starts.
    pub slide: Option<usize>,
    /// Whether its second window is open.
    pub has_aside: bool,
}

/// What a window says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Message {
    /// The scene is recorded and the window is open, but maybe nobody sees it.
    Opened,
    /// Its first frame is on the window.
    Shown,
    /// Where it is. Before any other line of the file, where it has to start.
    At(State),
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Message::Opened => f.write_str("opened"),
            Message::Shown => f.write_str("shown"),
            Message::At(state) => {
                let pause = if state.is_paused { "paused" } else { "playing" };
                let repeat = if state.repeats { "repeats" } else { "once" };
                let aside = if state.has_aside { "two" } else { "one" };
                write!(f, "at {} {pause} {repeat} {aside}", state.time)?;
                state.slide.map_or(Ok(()), |n| write!(f, " {n}"))
            }
        }
    }
}

impl FromStr for Message {
    type Err = ();

    fn from_str(line: &str) -> Result<Self, ()> {
        let words: Vec<&str> = line.split(' ').collect();
        Ok(match words[..] {
            ["opened"] => Message::Opened,
            ["shown"] => Message::Shown,
            [
                "at",
                time,
                pause @ ("paused" | "playing"),
                repeat @ ("repeats" | "once"),
                aside @ ("one" | "two"),
                ref slide @ ..,
            ] if slide.len() < 2 => Message::At(State {
                time: time.parse().map_err(drop)?,
                is_paused: pause == "paused",
                repeats: repeat == "repeats",
                slide: match slide.first() {
                    Some(n) => Some(n.parse().map_err(drop)?),
                    None => None,
                },
                has_aside: aside == "two",
            }),
            _ => return Err(()),
        })
    }
}

/// What the event loop of the window gets.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Order(Order),
    /// There will be no more: the window has to close.
    End,
}

/// Where the events go once there is an event loop.
type Target = Arc<Mutex<Option<EventLoopProxy<Event>>>>;

fn lock(target: &Target) -> MutexGuard<'_, Option<EventLoopProxy<Event>>> {
    target.lock().unwrap_or_else(|e| e.into_inner())
}

/// The end of the window.
#[derive(Debug)]
pub struct Link {
    file: File,
    start: Option<State>,
    target: Target,
}

impl Link {
    /// Starts to listen, so call it before the scene is recorded: until there is a window,
    /// the end of the input ends the process at once. `path` is the file, which has to be
    /// there and have a name with [`FILE_PREFIX`].
    pub fn connect(path: &Path) -> io::Result<Link> {
        let name = path.file_name().unwrap_or_default().as_encoded_bytes();
        if !name.starts_with(FILE_PREFIX.as_bytes()) {
            let reason = format!("it is not a file of --watch, see {VARIABLE}");
            return Err(io::Error::new(io::ErrorKind::InvalidInput, reason));
        }
        let mut file = OpenOptions::new().read(true).append(true).open(path)?;
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        let start = text.lines().find_map(|line| match line.parse() {
            Ok(Message::At(state)) => Some(state),
            _ => None,
        });
        let target = Target::default();
        let (path, listener) = (path.to_owned(), Arc::clone(&target));
        std::thread::spawn(move || listen(path, listener));
        Ok(Link {
            file,
            start,
            target,
        })
    }

    /// How the window before this one was, if there was one.
    pub fn start(&self) -> Option<State> {
        self.start
    }

    /// Like [`preview`](crate::preview), but starts as the window before this one was, if
    /// there was one.
    pub fn preview(self, timeline: &Timeline, options: PreviewOptions) -> Result<(), PlayerError> {
        let start = self.start.unwrap_or(State {
            time: options.start,
            is_paused: false,
            repeats: false,
            slide: None,
            has_aside: false,
        });
        crate::show(timeline, options, start, Some(self))
    }

    /// Sends the events to `proxy` from now on.
    pub(crate) fn attach(&self, proxy: EventLoopProxy<Event>) {
        *lock(&self.target) = Some(proxy);
    }

    pub(crate) fn say(&mut self, message: Message) {
        // if nobody is there to read it, the input has ended too
        let _ = self.file.write_all(format!("{message}\n").as_bytes());
    }
}

/// Follows the orders of the standard input until it ends.
fn listen(path: PathBuf, target: Target) {
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        if let Ok(order) = line.parse() {
            send(&target, Event::Order(order));
        }
    }
    // whoever made it may be gone
    let _ = std::fs::remove_file(path);
    let window = lock(&target);
    if window.is_none() {
        exit(0);
    }
    drop(window);
    send(&target, Event::End);
    std::thread::sleep(CLOSE_TIME);
    exit(0);
}

fn send(target: &Target, event: Event) {
    if let Some(proxy) = &*lock(target) {
        // it fails if the window is already closing
        let _ = proxy.send_event(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_and_messages_are_read_as_written() {
        assert_eq!(Order::Where.to_string().parse(), Ok(Order::Where));
        let state = State {
            time: 0.1 + 0.2,
            is_paused: true,
            repeats: false,
            slide: None,
            has_aside: false,
        };
        for message in [
            Message::Opened,
            Message::Shown,
            Message::At(state),
            Message::At(State {
                time: 3599.9834,
                is_paused: false,
                repeats: true,
                slide: Some(12),
                has_aside: true,
            }),
        ] {
            assert_eq!(message.to_string().parse(), Ok(message));
        }
        let line = Message::At(state).to_string();
        assert_eq!(line, "at 0.3 paused once one");
    }

    #[test]
    fn other_lines_say_nothing() {
        for line in [
            "",
            "at",
            "at 1",
            "at x paused once",
            "at 1 paused",
            "at 1 paused once",
            "at 1 paused once one x",
            "at 1 paused once one 1 2",
            "shown ",
        ] {
            assert_eq!(line.parse::<Message>(), Err(()), "{line:?}");
        }
        // the end of the input is what closes the window, not a line
        for line in ["", "close", "where "] {
            assert_eq!(line.parse::<Order>(), Err(()), "{line:?}");
        }
    }
}
