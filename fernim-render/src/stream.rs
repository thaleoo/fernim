//! From a timeline to the frames of a video, in order.
//!
//! Three things go on at the same time: the frames are evaluated and tessellated on the
//! threads of a pool, one of these sends them to the GPU, and the thread that asked for the
//! video waits for each one and writes it. A step never waits for one that comes after it to
//! end, only for room, so when any of them stops the rest do too.

use crate::draw_list::DrawList;
use crate::error::RenderError;
use crate::nv12::{FrameFormat, Submitted};
use crate::renderer::Renderer;
use crate::video::Progress;
use crate::view::View;
use fernim_core::math::color::Color;
use fernim_core::timeline::Timeline;
use rayon::{Scope, ThreadPool, ThreadPoolBuilder};
use std::any::Any;
use std::collections::VecDeque;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Weak};

/// Frames that are on the GPU, or wait there to be written, at the same time. In 4K each one
/// takes 12 MB.
pub(crate) const IN_FLIGHT: usize = 2;

/// Why [`stream`] stopped early.
pub(crate) enum Stop {
    /// Evaluating or rendering a frame failed.
    Render(RenderError),
    /// Writing a frame failed.
    Write(io::Error),
    /// The scene or the renderer panicked, with this.
    Panic(Box<dyn Any + Send>),
}

/// What there is to write next.
enum Step {
    Drawn(Submitted),
    /// The same as the last time.
    Again,
}

/// The triangles of a frame and its background: all that it is drawn from.
type Drawing = (DrawList, Color);

/// Calls `write` with every frame of `timeline`, as these `pixels`, and then `progress`. Both are called on this thread. A frame that would be drawn as the one
/// before is not drawn, and the bytes of that one are written again.
///
/// Whatever fails, the frames before it are written first, so what is returned is what is
/// wrong with the first frame that could not be written. Nothing goes on when it returns, and
/// of the frames after it only those that were already in evaluation are finished.
///
/// At most `ahead` frames, which is not 0, are evaluated or in evaluation until they are
/// drawn. Then there are [`IN_FLIGHT`] on the GPU and one that is written. The triangles of
/// the last one that was drawn are kept too, to compare the next one.
pub(crate) fn stream(
    timeline: &Timeline,
    renderer: &mut Renderer,
    pixels: FrameFormat,
    ahead: usize,
    mut write: impl FnMut(&[u8]) -> io::Result<()>,
    mut progress: impl FnMut(Progress),
) -> Result<(), Stop> {
    let total = timeline.frame_count();
    let (give_back, buffers) = mpsc::channel();
    for _ in 0..IN_FLIGHT {
        // the receiver is right here
        let _ = give_back.send(match pixels {
            FrameFormat::Nv12 => renderer.nv12_buffer(),
            FrameFormat::Rgba | FrameFormat::Rgbx => renderer.rgba_buffer(),
        });
    }
    let (steps, to_write) = mpsc::sync_channel(IN_FLIGHT);

    let run = |pool: &ThreadPool| {
        // the ends of the channels go into each closure, so that when one of them ends, also
        // by a panic, the other one does not wait for it
        pool.in_place_scope(move |scope| {
            // it lasts as long as this closure: after it, no frame has to be evaluated
            let wanted = Arc::new(());
            let is_wanted = Arc::downgrade(&wanted);
            scope.spawn(move |scope| {
                let draw = || {
                    draw(
                        scope, timeline, renderer, pixels, ahead, &is_wanted, &buffers, &steps,
                    )
                };
                if let Err(stop) = caught(draw) {
                    let _ = steps.send(Err(stop));
                }
            });
            let mut frame = Vec::new();
            for done in 1..=total {
                let lost = |_| Err(Stop::Render(RenderError::Gpu("a frame was lost".into())));
                if let Step::Drawn(submitted) = to_write.recv().unwrap_or_else(lost)? {
                    let buffer = submitted.read(&mut frame).map_err(Stop::Render)?;
                    // if nothing more is drawn, nobody wants it
                    let _ = give_back.send(buffer);
                }
                write(&frame).map_err(Stop::Write)?;
                progress(Progress { done, total });
            }
            Ok(())
        })
    };
    // Not the pool that there is: this thread may be one of its own, and while it waits
    // nobody would evaluate. There is one thread more, for the one that draws.
    let threads = rayon::current_num_threads() + 1;
    let pool = ThreadPoolBuilder::new().num_threads(threads);
    pool.build_scoped(|thread| thread.run(), run)
        .unwrap_or_else(|e| Err(Stop::Render(RenderError::Threads(e.to_string()))))
}

/// Sends every frame to the GPU in order, each one with one of the `buffers`, and then to
/// `steps`. Ends early, without an error, if nobody receives them. What is still to be
/// evaluated when `is_wanted` has no owner is not.
#[allow(clippy::too_many_arguments)] // the ends of the channels are apart, to be dropped
fn draw<'scope>(
    scope: &Scope<'scope>,
    timeline: &'scope Timeline,
    renderer: &mut Renderer,
    pixels: FrameFormat,
    ahead: usize,
    is_wanted: &Weak<()>,
    buffers: &Receiver<wgpu::Buffer>,
    steps: &SyncSender<Result<Step, Stop>>,
) -> Result<(), Stop> {
    let view = renderer.view();
    let mut frames = 0..timeline.frame_count();
    let mut evaluated = VecDeque::new();
    let mut last: Option<Drawing> = None;
    loop {
        for k in frames.by_ref().take(ahead - evaluated.len()) {
            let (tx, rx) = mpsc::sync_channel(1);
            let is_wanted = is_wanted.clone();
            scope.spawn(move |_| {
                if is_wanted.strong_count() > 0 {
                    let _ = tx.send(evaluate(timeline, &view, k));
                }
            });
            evaluated.push_back(rx);
        }
        let Some(Ok(drawing)) = evaluated.pop_front().map(|rx| rx.recv()) else {
            return Ok(());
        };
        let drawing = drawing?;
        let step = if last.as_ref().is_some_and(|last| is_same(last, &drawing)) {
            Step::Again
        } else {
            let Ok(buffer) = buffers.recv() else {
                return Ok(());
            };
            let (list, background) = &drawing;
            let submitted = match pixels {
                FrameFormat::Nv12 => renderer.submit_nv12(list, *background, buffer),
                _ => renderer.submit_rgba(list, *background, buffer, pixels == FrameFormat::Rgbx),
            };
            last = Some(drawing);
            Step::Drawn(submitted.map_err(Stop::Render)?)
        };
        if steps.send(Ok(step)).is_err() {
            return Ok(());
        }
    }
}

fn evaluate(timeline: &Timeline, view: &View, k: usize) -> Result<Drawing, Stop> {
    let time = timeline.frame_time(k);
    caught(|| {
        let frame = timeline
            .frame_at(time)
            .map_err(|source| Stop::Render(RenderError::Eval { time, source }))?;
        Ok((DrawList::build(&frame, view), frame.background))
    })
}

/// Whether both are drawn the same.
pub(crate) fn is_same((list, background): &Drawing, (other, other_background): &Drawing) -> bool {
    let bits = |c: &Color| c.to_array().map(f32::to_bits);
    bits(background) == bits(other_background) && list.is_same(other)
}

/// What `f` returns, or its panic. Nothing that `f` was changing is used after one.
fn caught<T>(f: impl FnOnce() -> Result<T, Stop>) -> Result<T, Stop> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|payload| Err(Stop::Panic(payload)))
}
