//! The frames of a file, one by one as they are needed: [`Clip`].

use crate::error::VideoError;
use crate::probe::{Info, input, probe};
use fernim_core::item::Pixels;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::SystemTime;

/// How many frames are kept, besides those that something still has.
const KEPT: usize = 3;
/// How many frames are read before they are asked for.
const AHEAD: usize = 2;
/// How many places of a file are read at a time, for a video that is seen several times at once.
const STREAMS: usize = 4;
/// How far ahead a frame can be, in seconds, for it to be faster to read up to it than to start
/// again from there.
const NEAR: f64 = 2.0;

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A video file.
pub(crate) struct Clip {
    pub info: Info,
    /// The frames have it, and not the clip, because the clip has frames.
    reader: Arc<Mutex<Reader>>,
    frames: Mutex<Frames>,
}

#[derive(Default)]
struct Frames {
    last: VecDeque<Arc<Pixels>>,
    /// Those that something has.
    alive: HashMap<u64, Weak<Pixels>>,
}

/// Which file, as it was when it was opened.
type Which = (PathBuf, Option<SystemTime>, u64);

impl Clip {
    /// That of the file at `path`. While something has it, it is the same one.
    pub fn open(path: &Path) -> Result<Arc<Self>, VideoError> {
        static KNOWN: Mutex<Vec<(Which, Weak<Clip>)>> = Mutex::new(Vec::new());
        let which = std::fs::metadata(path).ok().map(|file| {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
            (path, file.modified().ok(), file.len())
        });
        let mut known = lock(&KNOWN);
        known.retain(|(_, clip)| clip.strong_count() > 0);
        let mut same = known.iter().filter(|(one, _)| Some(one) == which.as_ref());
        if let Some(clip) = same.find_map(|(_, clip)| clip.upgrade()) {
            return Ok(clip);
        }
        let info = probe(path)?;
        // whether it can have that size
        Pixels::later(info.width, info.height, Vec::new).map_err(|e| VideoError::Unreadable {
            path: path.into(),
            message: e.to_string(),
        })?;
        let clip = Arc::new(Self {
            reader: Arc::new(Mutex::new(Reader::new(path, info.clone()))),
            info,
            frames: Mutex::default(),
        });
        known.extend(which.map(|which| (which, Arc::downgrade(&clip))));
        Ok(clip)
    }

    /// Frame number `n`, or the last one. It is not read until its pixels are asked for.
    pub fn frame(&self, n: u64) -> Arc<Pixels> {
        let n = n.min(self.info.count() - 1);
        let mut frames = lock(&self.frames);
        let known = frames.alive.get(&n).and_then(Weak::upgrade);
        let frame = known.unwrap_or_else(|| {
            frames.alive.retain(|_, frame| frame.strong_count() > 0);
            let reader = self.reader.clone();
            let read = move || lock(&reader).frame(n);
            let frame = Pixels::later(self.info.width, self.info.height, read);
            let frame = Arc::new(frame.expect("its size was right when it was opened"));
            frames.alive.insert(n, Arc::downgrade(&frame));
            frame
        });
        if !frames.last.iter().any(|one| Arc::ptr_eq(one, &frame)) {
            frames.last.truncate(KEPT - 1);
            frames.last.push_front(frame.clone());
        }
        frame
    }

    /// Whether `pixels` is one of its frames.
    pub fn has(&self, pixels: &Arc<Pixels>) -> bool {
        let frames = lock(&self.frames);
        let mut alive = frames.alive.values();
        alive.any(|frame| std::ptr::eq(frame.as_ptr(), Arc::as_ptr(pixels)))
    }
}

/// What reads the frames of a file, from a few places of it at a time.
struct Reader {
    path: PathBuf,
    info: Info,
    /// The one that was used last goes first.
    streams: VecDeque<Stream>,
    /// The last frame that the file has, once it is known, with its number: there may be fewer than
    /// it says.
    end: Option<(u64, Vec<u8>)>,
}

impl Reader {
    fn new(path: &Path, info: Info) -> Self {
        Self {
            path: path.into(),
            info,
            streams: VecDeque::new(),
            end: None,
        }
    }

    /// The bytes of the frame `n`.
    ///
    /// Panics if the file has no frame that can be read any more.
    fn frame(&mut self, n: u64) -> Vec<u8> {
        let mut start = n;
        loop {
            if let Some((_, last)) = self.end.as_ref().filter(|(end, _)| *end <= n) {
                return last.clone();
            }
            let mut stream = self.stream(start);
            let mut last = None;
            while stream.next <= n
                && let Ok(frame) = stream.frames.recv()
            {
                last = Some(frame);
                stream.next += 1;
            }
            if stream.next > n
                && let Some(frame) = last
            {
                self.streams.push_front(stream);
                self.streams.truncate(STREAMS);
                return frame;
            }
            // the file ends before it
            if let Some(frame) = last {
                self.end = Some((stream.next - 1, frame));
            } else if start == 0 {
                panic!(
                    "fernim: no frame could be read from {}: {}",
                    self.path.display(),
                    stream.said()
                );
            }
            start = start.saturating_sub((self.info.fps.ceil() as u64).max(start / 8).max(1));
        }
    }

    /// The one that is nearest before the frame `n`, or a new one if they are all far from it.
    ///
    /// The nearest, so that when a video is seen twice at once each one goes on with its own.
    fn stream(&mut self, n: u64) -> Stream {
        let near = (NEAR * self.info.fps) as u64;
        let before = |s: &Stream| n.checked_sub(s.next).filter(|far| *far <= near);
        let known = self.streams.iter().enumerate();
        let known = known.filter_map(|(i, s)| Some((before(s)?, i))).min();
        known
            .and_then(|(_, i)| self.streams.remove(i))
            .unwrap_or_else(|| Stream::new(&self.path, &self.info, n))
    }
}

/// An `ffmpeg` that gives the frames from one on.
struct Stream {
    ffmpeg: Child,
    frames: Receiver<Vec<u8>>,
    /// The number of the next one that it gives.
    next: u64,
}

impl Stream {
    /// One that gives the frame `n` soon.
    fn new(path: &Path, info: &Info, n: u64) -> Self {
        // Those that last longer than the others may start before the place where it is read from,
        // and would not be there.
        let first = n.saturating_sub((info.fps / 2.0).ceil() as u64);
        let mut command = Command::new("ffmpeg");
        command.args(["-nostdin", "-loglevel", "fatal", "-threads", "4"]);
        if let Some(decoder) = info.decoder {
            command.args(["-c:v", decoder]);
        }
        // Each frame goes a tenth of its time after its place, also from the start of the file, so
        // that none falls in another place by a rounding.
        let fps = info.fps;
        let mut filters = String::new();
        if first > 0 {
            let from = (first as f64 - 0.1) / fps;
            command.args(["-ss", &format!("{from:.6}")]);
        } else {
            filters = format!("setpts=PTS+{:.6}/TB,", 0.1 / fps);
        }
        let matrix = if info.is_hd_untold { "bt709" } else { "auto" };
        filters += &format!(
            "fps={fps:.6}:start_time=0,scale={}:{}:in_color_matrix={matrix}:\
             flags=bicubic+accurate_rnd+full_chroma_int,setsar=1",
            info.width, info.height
        );
        command.arg("-i").arg(input(path));
        command.args(["-map", "0:v:0", "-vf", &filters]);
        command.args(["-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"]);
        command.stdin(Stdio::null()).stdout(Stdio::piped());
        let mut ffmpeg = command
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("fernim: ffmpeg could not be started: {e}"));

        let (give, frames) = sync_channel(AHEAD);
        let size = info.width as usize * info.height as usize * 4;
        if let Some(mut pipe) = ffmpeg.stdout.take() {
            // it ends when the pipe does, or when nobody wants more
            std::thread::spawn(move || {
                while let Some(frame) = one_frame(&mut pipe, size) {
                    if give.send(frame).is_err() {
                        return;
                    }
                }
            });
        }
        Self {
            ffmpeg,
            frames,
            next: first,
        }
    }

    /// What `ffmpeg` said, after its last frame.
    fn said(&mut self) -> String {
        let mut said = String::new();
        if let Some(mut pipe) = self.ffmpeg.stderr.take() {
            let _ = pipe.read_to_string(&mut said);
        }
        match said.trim() {
            "" => "it has none".into(),
            said => said.into(),
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // it may have ended already
        let _ = self.ffmpeg.kill();
        let _ = self.ffmpeg.wait();
    }
}

/// The next `size` bytes, or `None` if there are not as many.
fn one_frame(pipe: &mut ChildStdout, size: usize) -> Option<Vec<u8>> {
    let mut frame = Vec::with_capacity(size);
    let read = pipe.by_ref().take(size as u64).read_to_end(&mut frame);
    (read.ok()? == size).then_some(frame)
}
