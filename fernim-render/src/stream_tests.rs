use crate::draw_list::DrawList;
use crate::error::RenderError;
use crate::gpu::GpuContext;
use crate::nv12::FrameFormat;
use crate::renderer::tests::gpu;
use crate::renderer::{RenderOptions, Renderer};
use crate::stream::{IN_FLIGHT, Stop, is_same, stream};
use crate::video::Progress;
use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const FPS: u32 = 10;

fn scene(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        fps: FPS,
        width: 320,
        height: 180,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

fn renderer(tl: &Timeline, gpu: &GpuContext) -> Renderer {
    Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap()
}

/// Every frame, drawn alone, one after another.
fn one_by_one(tl: &Timeline, gpu: &GpuContext) -> Vec<Vec<u8>> {
    let mut renderer = renderer(tl, gpu);
    let frames = (0..tl.frame_count()).map(|k| {
        let frame = tl.frame_at(tl.frame_time(k)).unwrap();
        let list = DrawList::build(&frame, &renderer.view());
        renderer.nv12(&list, frame.background)
    });
    frames.collect()
}

/// What is written of `tl`, and how many frames were drawn for it.
fn streamed(tl: &Timeline, gpu: &GpuContext, ahead: usize) -> (Vec<Vec<u8>>, usize) {
    let mut renderer = renderer(tl, gpu);
    let mut written = Vec::new();
    let write = |bytes: &[u8]| {
        written.push(bytes.to_vec());
        Ok(())
    };
    let result = stream(tl, &mut renderer, FrameFormat::Nv12, ahead, write, |_| {});
    assert!(result.is_ok());
    (written, renderer.drawn() as usize)
}

/// All the frames of `tl` are written as they are when each one is drawn alone. Returns how
/// many are not like the one before, and how many were drawn.
fn check(tl: &Timeline, gpu: &GpuContext) -> [usize; 2] {
    let want = one_by_one(tl, gpu);
    let changes = want.windows(2).filter(|w| w[0] != w[1]).count();
    let mut counts = Vec::new();
    for ahead in [1, 3, 32] {
        let (got, drawn) = streamed(tl, gpu, ahead);
        assert_eq!(got.len(), tl.frame_count());
        for (k, (got, want)) in got.iter().zip(&want).enumerate() {
            assert!(got == want, "frame {k} is another one, {ahead} ahead");
        }
        counts.push(drawn);
    }
    assert_eq!(counts, [counts[0]; 3]);
    [changes + 1, counts[0]]
}

#[test]
fn repeated_frames_are_sent_again() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 0.8));
        let there = |x| c.anim().shift(RIGHT * x).duration(0.5).rate(linear);
        sc.wait(1.0);
        sc.play(there(2.0));
        sc.wait(2.0);
        // the same place as before is still a change
        sc.play(there(-2.0));
        sc.wait(0.5);
    });
    assert_eq!(tl.frame_count(), 45);
    // the one at rest, 4 on the way, the one there, 4 on the way back and the last
    assert_eq!(check(&tl, gpu), [11, 11]);
}

#[test]
fn an_updater_that_changes_only_the_camera_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        sc.add(Square::new(2.0).fill(RED, 1.0));
        sc.always(sc.camera(), |c, cx| c.focus.x = cx.t());
        sc.wait(1.0);
    });
    assert_eq!(check(&tl, gpu), [10, 10]);
}

/// Only what is seen through the view changes.
#[test]
fn a_view_that_looks_elsewhere_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        sc.add(Sphere::new(1.0).resolution(16, 8));
        let mut view = VItem::view(Camera::default(), 4.0, 3.0);
        view.root_mut().shift(RIGHT * 4.5 + UP * 2.0);
        let h = sc.add(view);
        sc.always(h, |v, cx| {
            if let Kind::View { camera: cam, .. } = &mut v.kind {
                cam.focus.x = cx.t().min(0.45);
            }
        });
        sc.wait(1.0);
    });
    assert_eq!(check(&tl, gpu), [6, 6]);
}

/// The two images have the same size and the same place.
#[test]
fn an_image_that_changes_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let pixels = |color: [u8; 4]| {
        let bytes = color.repeat(64);
        Arc::new(Pixels::from_rgba(8, 8, bytes).unwrap())
    };
    let both = [pixels([200, 10, 10, 255]), pixels([10, 200, 10, 255])];
    let tl = scene(|sc| {
        let h = sc.add(ImageItem::from_pixels(both[0].clone()).width(4.0));
        sc.always(h, move |v, cx| {
            let i = usize::from(cx.t() > 0.45);
            v.kind = Kind::Image(both[i].clone());
        });
        sc.wait(1.0);
    });
    assert_eq!(check(&tl, gpu), [2, 2]);
}

/// NaN is the same as itself, and a zero is not the same as one with the other sign.
#[test]
fn drawings_are_compared_bit_by_bit() {
    let on = |background| (DrawList::default(), background);
    let green = |g| Color(0.0, g, 0.0, 1.0);
    let lit = |ambient| {
        let mut drawing = on(BLACK);
        drawing.0.lights = vec![[ambient, 1.0, 1.0, 1.0]];
        drawing
    };
    for (is_equal, a, b) in [(true, f32::NAN, f32::NAN), (false, 0.0, -0.0)] {
        assert_eq!(is_same(&on(green(a)), &on(green(b))), is_equal);
        assert_eq!(is_same(&lit(a), &lit(b)), is_equal);
    }
    assert!(!is_same(&on(BLUE), &on(RED)));
}

/// A scene of `total` frames, all of them different, that counts in the second value how many
/// were evaluated. `fail` is called with each one, but not while the scene is made.
fn counted(
    total: usize,
    fail: impl Fn(usize) + Send + Sync + 'static,
) -> (Timeline, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let is_made = Arc::new(OnceLock::new());
    let (counter, made) = (count.clone(), is_made.clone());
    let tl = scene(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 0.8));
        sc.always(c, move |c, cx| {
            let k = (cx.t() * FPS as f32).round() as usize;
            counter.fetch_max(k + 1, Ordering::SeqCst);
            if made.get().is_some() {
                fail(k);
            }
            c.shift(RIGHT * cx.t());
        });
        sc.wait(total as f32 / FPS as f32);
    });
    assert_eq!(tl.frame_count(), total);
    let _ = is_made.set(());
    (tl, count)
}

/// Waits until `count` gets to `want`, which it does if nothing is broken.
fn wait_for(count: &AtomicUsize, want: usize) {
    let start = Instant::now();
    while count.load(Ordering::SeqCst) < want {
        let waited = start.elapsed();
        assert!(waited < Duration::from_secs(60), "it never got to {want}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// How many frames can be evaluated when `written` of them have been written and one more is
/// being so.
fn most(written: usize, ahead: usize) -> usize {
    written + 1 + IN_FLIGHT + ahead
}

/// The rest of the work goes on while a frame is written, but only up to a point.
#[test]
fn slow_encoder_does_not_grow_memory() {
    let Some(gpu) = gpu() else { return };
    let ahead = 5;
    let (tl, count) = counted(60, |_| {});
    count.store(0, Ordering::SeqCst);
    let mut written = 0;
    let write = |_: &[u8]| {
        let most = most(written, ahead);
        if most <= 60 {
            wait_for(&count, most);
        }
        if written.is_multiple_of(20) {
            // time for more, if something did not stop
            std::thread::sleep(Duration::from_millis(100));
        }
        let evaluated = count.load(Ordering::SeqCst);
        assert!(evaluated <= most, "{evaluated} with {written} written");
        written += 1;
        Ok(())
    };
    let result = stream(
        &tl,
        &mut renderer(&tl, gpu),
        FrameFormat::Nv12,
        ahead,
        write,
        |_| {},
    );
    assert!(result.is_ok());
    assert_eq!(written, 60);
}

/// The same when nothing is drawn.
#[test]
fn repeated_frames_do_not_go_far_ahead() {
    let Some(gpu) = gpu() else { return };
    let ahead = 5;
    let last = Arc::new(AtomicUsize::new(0));
    let seen = last.clone();
    let tl = scene(|sc| {
        let c = sc.add(Circle::new(1.0));
        sc.always(c, move |_, cx| {
            let k = (cx.t() * FPS as f32).round() as usize;
            seen.fetch_max(k + 1, Ordering::SeqCst);
        });
        sc.wait(6.0);
    });
    last.store(0, Ordering::SeqCst);
    let mut written = 0;
    let write = |_: &[u8]| {
        if written == 20 {
            std::thread::sleep(Duration::from_millis(100));
        }
        let evaluated = last.load(Ordering::SeqCst);
        assert!(evaluated <= most(written, ahead), "{evaluated}");
        written += 1;
        Ok(())
    };
    let result = stream(
        &tl,
        &mut renderer(&tl, gpu),
        FrameFormat::Nv12,
        ahead,
        write,
        |_| {},
    );
    assert!(result.is_ok());
    assert_eq!(written, 60);
}

const TOTAL: usize = 40;
const AHEAD: usize = 4;

/// What happens with a scene of [`TOTAL`] frames when `write` and `progress` are called, all
/// of them with the queues full. Returns how many frames were written.
fn with_full_queues(
    gpu: &GpuContext,
    (tl, count): &(Timeline, Arc<AtomicUsize>),
    // the frame that cannot be evaluated
    broken: usize,
    mut write: impl FnMut(usize) -> io::Result<()>,
    mut progress: impl FnMut(usize),
) -> (std::thread::Result<Result<(), Stop>>, usize) {
    count.store(0, Ordering::SeqCst);
    let mut written = 0;
    let mut renderer = renderer(tl, gpu);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let write = |_: &[u8]| {
            wait_for(count, most(written, AHEAD).min(TOTAL).min(broken + 1));
            write(written)?;
            written += 1;
            Ok(())
        };
        stream(tl, &mut renderer, FrameFormat::Nv12, AHEAD, write, |p| {
            progress(p.done - 1)
        })
    }));
    (result, written)
}

const NONE: usize = usize::MAX - 1;

#[test]
fn a_write_that_fails_stops_everything() {
    let Some(gpu) = gpu() else { return };
    let scene = counted(TOTAL, |_| {});
    for bad in [0, TOTAL / 2, TOTAL - 1] {
        let write = |k| match k {
            _ if k == bad => Err(io::Error::other("no more")),
            _ => Ok(()),
        };
        let (result, written) = with_full_queues(gpu, &scene, NONE, write, |_| {});
        let Ok(Err(Stop::Write(e))) = result else {
            panic!("frame {bad}: it did not fail as it should");
        };
        assert_eq!(e.to_string(), "no more");
        assert_eq!(written, bad);
    }
}

#[test]
fn a_panic_in_progress_stops_everything() {
    let Some(gpu) = gpu() else { return };
    let scene = counted(TOTAL, |_| {});
    for bad in [0, TOTAL / 2, TOTAL - 1] {
        let progress = |k| {
            if k == bad {
                // without a message in the output
                resume_unwind(Box::new(bad));
            }
        };
        let (result, written) = with_full_queues(gpu, &scene, NONE, |_| Ok(()), progress);
        let payload = result.err().expect("it panics");
        assert_eq!(payload.downcast_ref(), Some(&bad));
        assert_eq!(written, bad + 1);
    }
}

/// The frames before it are written, and the panic is that of the scene.
#[test]
fn a_panic_in_the_scene_comes_in_order() {
    let Some(gpu) = gpu() else { return };
    for bad in [0, TOTAL / 2, TOTAL - 1] {
        let scene = counted(TOTAL, move |k| {
            if k >= bad {
                resume_unwind(Box::new(k));
            }
        });
        let (result, written) = with_full_queues(gpu, &scene, bad, |_| Ok(()), |_| {});
        let Ok(Err(Stop::Panic(payload))) = result else {
            panic!("frame {bad}: it did not fail as it should");
        };
        assert_eq!(payload.downcast_ref(), Some(&bad));
        assert_eq!(written, bad);
    }
}

/// What fails first in the video is what is told, although a later frame failed before.
#[test]
fn an_earlier_failure_goes_first() {
    let Some(gpu) = gpu() else { return };
    let bad = 8;
    let scene = counted(TOTAL, move |k| {
        if k >= bad {
            resume_unwind(Box::new(k));
        }
    });
    let write = |k| match k {
        5 => Err(io::Error::other("no more")),
        _ => Ok(()),
    };
    let (result, written) = with_full_queues(gpu, &scene, bad, write, |_| {});
    assert!(matches!(result, Ok(Err(Stop::Write(_)))));
    assert_eq!(written, 5);
}

/// A device whose buffers have at most 1 MB. It is never dropped: see [`GpuContext`].
fn small_gpu() -> Option<&'static GpuContext> {
    static SMALL: OnceLock<Option<GpuContext>> = OnceLock::new();
    let made = SMALL.get_or_init(|| {
        let adapter = gpu()?.adapter.clone();
        let descriptor = wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits {
                max_buffer_size: 1 << 20,
                ..Default::default()
            },
            ..Default::default()
        };
        let made = pollster::block_on(adapter.request_device(&descriptor));
        let (device, queue) = made.unwrap();
        Some(GpuContext {
            adapter,
            device,
            queue,
            window: None,
        })
    });
    made.as_ref()
}

#[test]
fn a_gpu_error_comes_in_order() {
    let Some(gpu) = small_gpu() else { return };
    for bad in [0, TOTAL / 2, TOTAL - 1] {
        let tl = scene(|sc| {
            // 60 bytes each
            let many = Dots::new((0..20_000).map(|_| ORIGIN))
                .fill(BLUE, 1.0)
                .build();
            let few = Dots::new([ORIGIN]).fill(BLUE, 1.0).build();
            let h = sc.add(few.clone());
            sc.always(h, move |v, cx| {
                let k = (cx.t() * FPS as f32).round() as usize;
                *v = if k >= bad { many.clone() } else { few.clone() };
                v.shift(RIGHT * cx.t());
            });
            sc.wait(TOTAL as f32 / FPS as f32);
        });
        let mut done = 0;
        let mut renderer = renderer(&tl, gpu);
        let result = stream(
            &tl,
            &mut renderer,
            FrameFormat::Nv12,
            AHEAD,
            |_| Ok(()),
            |p| done = p.done,
        );
        let Err(Stop::Render(RenderError::Gpu(e))) = result else {
            panic!("frame {bad}: it did not fail as it should");
        };
        assert!(e.contains("byte buffer"), "{e}");
        assert_eq!(done, bad);
    }
}

/// Adds one to a count when it is dropped.
struct OnDrop(Arc<AtomicUsize>);

impl Drop for OnDrop {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// After a stop, the frames that wait for a thread are not evaluated: only those that had
/// one when it came.
#[test]
fn what_is_queued_when_it_stops_is_not_evaluated() {
    let Some(gpu) = gpu() else { return };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1);
    // so there are two threads: one evaluates while the other one draws
    let pool = pool.build().unwrap();
    for fails in ["write", "progress", "scene"] {
        let evaluated = Arc::new(AtomicUsize::new(0));
        let stopped = Arc::new(AtomicUsize::new(0));
        let (count, stop) = (evaluated.clone(), stopped.clone());
        let (tl, _) = counted(TOTAL, move |k| {
            count.fetch_add(1, Ordering::SeqCst);
            if fails == "scene" && k == 1 {
                resume_unwind(Box::new(k));
            }
            if k > 0 {
                wait_for(&stop, 1);
            }
        });
        // `stream` drops `write` when it stops
        let (guard, count) = (OnDrop(stopped), evaluated.clone());
        let write = move |_: &[u8]| {
            let _guard = &guard;
            wait_for(&count, 2);
            match fails {
                "write" => Err(io::Error::other("no more")),
                _ => Ok(()),
            }
        };
        let progress = |_| {
            if fails == "progress" {
                resume_unwind(Box::new(0));
            }
        };
        let mut renderer = renderer(&tl, gpu);
        let run = || {
            stream(
                &tl,
                &mut renderer,
                FrameFormat::Nv12,
                TOTAL,
                write,
                progress,
            )
        };
        let result = catch_unwind(AssertUnwindSafe(|| pool.install(run)));
        assert!(!matches!(result, Ok(Ok(()))), "{fails}: it did not stop");
        // in the last case, each thread can have one more before the stop is known
        let most = if fails == "scene" { 4 } else { 2 };
        let evaluated = evaluated.load(Ordering::SeqCst);
        assert!(evaluated <= most, "{fails}: {evaluated} were evaluated");
    }
}

/// Each video has its own frames when two are made at once with the same context.
#[test]
fn two_at_the_same_time_do_not_mix() {
    let Some(gpu) = gpu() else { return };
    let moving = |color, by| {
        scene(|sc| {
            let c = sc.add(Circle::new(1.0).fill(color, 0.8));
            sc.play(c.anim().shift(by).duration(3.0));
        })
    };
    let scenes = [moving(BLUE, RIGHT * 2.0), moving(RED, UP * 2.0)];
    let alone = scenes.each_ref().map(|tl| streamed(tl, gpu, 4).0);
    let start = std::sync::Barrier::new(2);
    let together = std::thread::scope(|s| {
        let threads = scenes.each_ref().map(|tl| {
            s.spawn(|| {
                start.wait();
                streamed(tl, gpu, 4).0
            })
        });
        threads.map(|t| t.join().unwrap())
    });
    assert!(together == alone);
    assert!(alone[0] != alone[1]);
}

/// Also when the thread that asks for the video is the only one of its pool.
#[test]
fn it_works_inside_a_pool() {
    let Some(gpu) = gpu() else { return };
    // an image that is made smaller, with several threads
    let bytes = (0..512 * 512).flat_map(|i: u32| [i as u8, (i >> 9) as u8, 7, 255]);
    let pixels = Pixels::from_rgba(512, 512, bytes.collect()).unwrap();
    let tl = scene(|sc| {
        let h = sc.add(ImageItem::from_pixels(pixels).width(4.0));
        sc.play(h.anim().shift(RIGHT).duration(1.0));
    });
    let want = one_by_one(&tl, gpu);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1);
    let got = pool.build().unwrap().install(|| streamed(&tl, gpu, 4).0);
    assert!(got == want);
}

#[test]
fn progress_has_every_frame() {
    let Some(gpu) = gpu() else { return };
    let (tl, _) = counted(12, |_| {});
    // calls of both, in order: a frame is told after it is written
    let calls = std::cell::RefCell::new(Vec::new());
    let write = |_: &[u8]| {
        calls.borrow_mut().push(None);
        Ok(())
    };
    let progress = |p: Progress| calls.borrow_mut().push(Some(p));
    assert!(
        stream(
            &tl,
            &mut renderer(&tl, gpu),
            FrameFormat::Nv12,
            3,
            write,
            progress
        )
        .is_ok()
    );
    let want = (1..=12).flat_map(|done| [None, Some(Progress { done, total: 12 })]);
    assert_eq!(calls.into_inner(), want.collect::<Vec<_>>());
}

#[test]
fn a_resized_renderer_makes_the_same_video() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 0.8));
        sc.play(c.anim().shift(RIGHT * 2.0).duration(0.5));
    });
    let mut renderer = Renderer::new(
        gpu,
        RenderOptions {
            width: 128,
            height: 128,
            ..RenderOptions::from(tl.config())
        },
    )
    .unwrap();
    // with the conversion already made for the first size
    let frame = tl.frame_at(0.0).unwrap();
    let list = DrawList::build(&frame, &renderer.view());
    renderer.nv12(&list, frame.background);
    renderer.resize(320, 180).unwrap();
    let mut written = Vec::new();
    let write = |bytes: &[u8]| {
        written.push(bytes.to_vec());
        Ok(())
    };
    assert!(stream(&tl, &mut renderer, FrameFormat::Nv12, 3, write, |_| {}).is_ok());
    assert!(written == one_by_one(&tl, gpu));
    // and an image from the same renderer
    let mut new = self::renderer(&tl, gpu);
    assert_eq!(
        renderer.render(&frame).unwrap(),
        new.render(&frame).unwrap()
    );
}
