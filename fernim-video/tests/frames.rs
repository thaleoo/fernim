//! Which frame is seen and what is heard at each moment. The files are made with `ffmpeg`.

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::sound::SAMPLE_RATE;
use fernim_core::timeline::Timeline;
use fernim_video::{Video, VideoError, VideoHandleExt, VideoItem};
use std::path::PathBuf;
use std::process::Command;

/// A folder that goes away with it.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> Folder {
    let dir = std::env::temp_dir().join(format!("fernim-video-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Folder(dir)
}

/// Makes the file `name` with these arguments of `ffmpeg`.
fn make(dir: &Folder, name: &str, args: &str) -> PathBuf {
    let path = dir.0.join(name);
    let mut command = Command::new("ffmpeg");
    command.args(["-nostdin", "-loglevel", "error", "-y"]);
    let made = command.args(args.split(' ')).arg(&path).status().unwrap();
    assert!(made.success());
    path
}

/// 60 frames at 30 per second, and in each one the red is 4 times its number. It has a sound that
/// is 0.25 in the first second and 0.5 in the other one.
fn counted(dir: &Folder) -> PathBuf {
    make(
        dir,
        "counted.mkv",
        "-f lavfi -i color=c=black:s=32x18:r=30:d=2,format=rgb24,geq=r=4*N:g=0:b=100 \
         -f lavfi -i aevalsrc=0.25+0.25*gte(t\\,1)|0.25+0.25*gte(t\\,1):s=48000:d=2 \
         -c:v libx264rgb -qp 0 -bf 2 -g 12 -c:a pcm_f32le",
    )
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The number of the frame that is seen at `t`, by its red.
fn number(tl: &Timeline, t: f32) -> u32 {
    let frame = tl.frame_at(t).unwrap();
    let image = frame.items.iter().find_map(|v| match &v.kind {
        Kind::Image(pixels) => Some(pixels.rgba()[0]),
        _ => None,
    });
    let red = u32::from(image.expect("there is no video"));
    assert_eq!(red % 4, 0);
    red / 4
}

/// What is heard at `t`.
fn loud(tl: &Timeline, t: f32) -> f32 {
    let mut out = [[0.0; 2]];
    tl.soundtrack()
        .mix((t * SAMPLE_RATE as f32) as u64, &mut out);
    out[0][0]
}

#[test]
fn it_plays_when_it_is_told() {
    let dir = folder("plays");
    let mut sc = scene();
    let clip = Video(counted(&dir)).height(4.0).on(&mut sc);
    assert!((sc.get(clip).root().width() - 4.0 * 16.0 / 9.0).abs() < 1e-4);
    sc.play(FadeIn(clip)); // from 0 to 1
    sc.play(clip.play().duration(0.5)); // to 1.5
    sc.play(clip.anim().shift(RIGHT)); // to 2.5
    sc.play(clip.play()); // what is left, to 4
    assert_eq!(sc.time(), 4.0);
    sc.wait(1.0); // to 5
    sc.play(clip.play()); // from its start again
    assert_eq!(sc.time(), 7.0);
    let tl = sc.finish();
    let seen = [
        (0.0, 0),
        (0.99, 0),
        (1.0, 0),
        (1.2, 6),
        (1.5, 15),
        (2.0, 15),
        (2.5, 15),
        (3.0, 30),
        (3.99, 59),
        (4.5, 59),
        (5.1, 3),
        (7.0, 59),
    ];
    for (t, n) in seen {
        assert_eq!(number(&tl, t), n, "at {t}");
    }
    let heard = [
        (0.9, 0.0),
        (1.2, 0.25),
        (1.6, 0.0),
        (2.6, 0.25),
        (3.1, 0.5),
        (4.1, 0.0),
        (5.1, 0.25),
        (6.5, 0.5),
    ];
    for (t, level) in heard {
        assert!(
            (loud(&tl, t) - level).abs() < 0.01,
            "at {t}: {}",
            loud(&tl, t)
        );
    }
}

#[test]
fn every_frame_in_any_order() {
    let dir = folder("order");
    let mut sc = scene();
    let clip = sc.add(Video(counted(&dir)));
    sc.play(clip.play());
    let tl = sc.finish();
    let check = |k: usize| {
        let n = (k / 2).min(59) as u32;
        assert_eq!(number(&tl, tl.frame_time(k)), n, "frame {k}");
    };
    (0..120).for_each(check);
    [119, 3, 60, 61, 20, 90, 0, 45].into_iter().for_each(check);
    // several threads at once, as when a video is rendered
    std::thread::scope(|s| {
        for part in 0..4 {
            s.spawn(move || (part..120).step_by(4).for_each(check));
        }
    });
}

#[test]
fn it_goes_on_while_other_things_happen() {
    let dir = folder("on");
    let path = counted(&dir);
    let mut sc = scene();
    let clip = Video(&path).on(&mut sc);
    sc.play((clip.start(), FadeIn(clip).duration(0.5)));
    sc.play(clip.anim().shift(LEFT).duration(0.5));
    sc.play((clip.stop(), clip.anim().scale(0.5).duration(0.5)));
    sc.play(clip.start().from(1.5));
    sc.wait(1.0);
    assert_eq!(sc.time(), 2.5);
    let tl = sc.finish();
    for (t, n) in [(0.2, 6), (0.8, 24), (1.2, 30), (1.8, 54), (2.4, 59)] {
        assert_eq!(number(&tl, t), n, "at {t}");
    }
    for (t, level) in [(0.5, 0.25), (1.2, 0.0), (1.7, 0.5), (2.2, 0.0)] {
        assert!((loud(&tl, t) - level).abs() < 0.01, "at {t}");
    }
    // a play in its turn, and one that is hidden from the start
    let mut sc = scene();
    let clip = Video(&path).volume(0.0).on(&mut sc);
    sc.play(Succession((
        Wait(0.5),
        clip.play().duration(0.5),
        FadeIn(clip).duration(0.5),
    )));
    let tl = sc.finish();
    assert_eq!(number(&tl, 1.5), 15);
    assert!(tl.soundtrack().cues().is_empty());
}

#[test]
fn a_part_faster_and_over_again() {
    let dir = folder("part");
    let path = counted(&dir);
    let part = || Video(&path).from(0.5).lasting(1.0).speed(2.0).volume(0.5);
    assert_eq!(part().duration(), 0.5);
    let mut sc = scene();
    let clip = sc.add(part());
    sc.play(clip.play());
    assert_eq!(sc.time(), 0.5);
    sc.wait(0.5);
    let round = sc.add(part().looped());
    sc.remove(clip);
    sc.play(round.play().duration(1.25)); // from 1
    sc.wait(0.5);
    sc.play(round.play()); // the half that is left
    assert_eq!(sc.time(), 3.0);
    let tl = sc.finish();
    let seen = [(0.0, 15), (0.25, 30), (0.49, 44), (0.9, 44)];
    let again = [(1.0, 15), (1.25, 30), (1.5, 15), (1.75, 30), (2.0, 15)];
    let last = [(2.25, 30), (2.6, 30), (2.99, 44), (3.0, 44)];
    for (t, n) in seen.into_iter().chain(again).chain(last) {
        assert_eq!(number(&tl, t), n, "at {t}");
    }
    for (t, level) in [(0.1, 0.125), (0.3, 0.25), (0.6, 0.0), (1.1, 0.125)] {
        assert!((loud(&tl, t) - level).abs() < 0.01, "at {t}");
    }
    for (t, level) in [(1.3, 0.25), (1.6, 0.125), (1.8, 0.25), (2.3, 0.0)] {
        assert!((loud(&tl, t) - level).abs() < 0.01, "at {t}");
    }
}

#[test]
fn files_of_other_kinds() {
    let dir = folder("kinds");
    // on its side, without sound, and with pixels that are not square
    let base = make(
        &dir,
        "base.mp4",
        "-f lavfi -i testsrc=s=64x36:r=25:d=1 -vf setsar=2 -c:v libx264 -pix_fmt yuv420p",
    );
    let turned = dir.0.join("turned.mp4");
    let mut command = Command::new("ffmpeg");
    command.args([
        "-nostdin",
        "-loglevel",
        "error",
        "-display_rotation",
        "90",
        "-i",
    ]);
    command.arg(&base).args(["-c", "copy"]).arg(&turned);
    assert!(command.status().unwrap().success());
    let size = |path: &PathBuf| {
        let mut sc = scene();
        let clip = sc.add(Video(path));
        sc.play(clip.play());
        let tl = sc.finish();
        assert!(tl.soundtrack().cues().is_empty());
        let frame = tl.frame_at(0.5).unwrap();
        let image = frame.items.iter().find_map(|v| match &v.kind {
            Kind::Image(pixels) => Some(pixels.clone()),
            _ => None,
        });
        let pixels = image.unwrap();
        assert_eq!(
            pixels.rgba().len() as u32,
            pixels.width() * pixels.height() * 4
        );
        ((pixels.width(), pixels.height()), tl.duration())
    };
    assert_eq!(size(&base), ((128, 36), 1.0));
    assert_eq!(size(&turned), ((36, 128), 1.0));
    // half of it is transparent
    let clear = make(
        &dir,
        "clear.webm",
        "-f lavfi -i color=c=red:s=32x32:r=10:d=1,format=yuva420p,geq=lum=128:a=255*gte(X\\,16) \
         -c:v libvpx-vp9 -b:v 0 -crf 10",
    );
    let mut sc = scene();
    sc.add(Video(&clear));
    sc.wait(0.1);
    let frame = sc.finish().frame_at(0.0).unwrap();
    let Kind::Image(pixels) = &frame.items[0].kind else {
        panic!("it is not an image");
    };
    let alpha = |x: usize| pixels.rgba()[4 * (16 * 32 + x) + 3];
    assert!(alpha(4) < 10 && alpha(28) > 245);
}

#[test]
fn what_is_wrong_is_explained() {
    let dir = folder("wrong");
    let e = VideoItem::open(dir.0.join("none.mp4")).unwrap_err();
    assert!(matches!(e, VideoError::Io { .. }), "{e:?}");
    let text = dir.0.join("text.mp4");
    std::fs::write(&text, "this is not a video").unwrap();
    let e = VideoItem::open(&text).unwrap_err();
    assert!(matches!(e, VideoError::Unreadable { .. }), "{e:?}");
    let sound = make(&dir, "sound.wav", "-f lavfi -i sine=d=1");
    let e = VideoItem::open(&sound).unwrap_err().to_string();
    assert!(e.ends_with("sound.wav: it has none"), "{e}");

    let path = counted(&dir);
    let panics = |f: &dyn Fn(&mut Scene, Handle<fernim_video::Video>)| {
        let run = std::panic::AssertUnwindSafe(|| {
            let mut sc = scene();
            let clip = sc.add(Video(&path));
            f(&mut sc, clip);
        });
        let e = std::panic::catch_unwind(run).unwrap_err();
        *e.downcast::<String>().unwrap()
    };
    let e = panics(&|sc, clip| sc.play((clip.play(), clip.play())));
    assert!(
        e.contains("there can only be one `play`, `start` or `stop`"),
        "{e}"
    );
    let e = panics(&|sc, clip| sc.play(clip.play().from(-1.0)));
    assert!(e.contains("0 or more, got -1"), "{e}");
    let e = panics(&|_, _| drop(Video(&path).from(2.0)));
    assert!(
        e.contains("a video that lasts 2 s cannot start at 2 s"),
        "{e}"
    );
}

/// How opaque the video is at `t`, or `None` if there is none.
fn opacity(tl: &Timeline, t: f32) -> Option<f32> {
    let frame = tl.frame_at(t).unwrap();
    let mut items = frame.items.iter();
    items
        .find(|v| matches!(v.kind, Kind::Image(_)))
        .map(|v| v.fill.opacity)
}

#[test]
fn it_is_shown_as_with_any_other_animation() {
    let dir = folder("shown");
    let path = counted(&dir);
    let after = |f: &dyn Fn(&mut Scene, Handle<fernim_video::Video>)| {
        let mut sc = scene();
        let clip = Video(&path).on(&mut sc);
        sc.wait(1.0);
        f(&mut sc, clip);
        sc.wait(1.0);
        let tl = sc.finish();
        [0.5, 1.0, 1.5, 1.9, 2.5].map(|t| opacity(&tl, t))
    };
    let plays = after(&|sc, clip| sc.play(clip.play()));
    let starts = after(&|sc, clip| sc.play(clip.start()));
    let all = [None, Some(1.0), Some(1.0), Some(1.0)];
    assert_eq!(plays[..4], all);
    assert_eq!(starts[..4], all);
    // on its own before another one of the same play
    let then = after(&|sc, clip| {
        let shift = clip.anim().shift(RIGHT).duration(0.2);
        sc.play(Succession((clip.play().duration(0.8), shift)));
    });
    assert_eq!(then, [None, Some(1.0), Some(1.0), Some(1.0), Some(1.0)]);
    // what turns into it is seen until it is there, in any order
    for is_first in [true, false] {
        let turned = after(&|sc, clip| {
            let turn = ReplacementTransform(sc.add(Circle(1.0)), clip);
            match is_first {
                true => sc.play((clip.start(), turn)),
                false => sc.play((turn, clip.start())),
            }
        });
        assert_eq!((turned[0], turned[4]), (None, Some(1.0)));
        assert!(turned[2].is_some_and(|half| half < 0.9), "{turned:?}");
    }
    // in any order
    for shown in [
        after(&|sc, clip| sc.play((clip.start(), FadeIn(clip).rate(linear)))),
        after(&|sc, clip| sc.play((FadeIn(clip).rate(linear), clip.start()))),
    ] {
        assert_eq!((shown[0], shown[4]), (None, Some(1.0)));
        assert!(shown[1].unwrap_or(0.0) < 1e-6 && (shown[2].unwrap() - 0.5).abs() < 1e-3);
    }
    for hidden in [
        after(&|sc, clip| {
            sc.show(clip);
            sc.play((clip.start(), FadeOut(clip).rate(linear)));
        }),
        after(&|sc, clip| {
            sc.show(clip);
            sc.play((FadeOut(clip).rate(linear), clip.start()));
        }),
    ] {
        assert_eq!((hidden[1], hidden[4]), (Some(1.0), None));
        assert!((hidden[2].unwrap() - 0.5).abs() < 1e-3);
    }
}

/// A file that says that it is longer than it is stays at its last frame.
#[test]
fn a_file_that_ends_before_its_time() {
    let dir = folder("ends");
    let long = make(
        &dir,
        "long.mkv",
        "-f lavfi -i color=c=black:s=32x18:r=30:d=1,format=rgb24,geq=r=4*N:g=0:b=100 \
         -f lavfi -i sine=d=4 -c:v libx264rgb -qp 0 -c:a pcm_s16le",
    );
    let mut sc = scene();
    let clip = sc.add(Video(&long).volume(0.0));
    sc.play(clip.play());
    let tl = sc.finish();
    if tl.duration() > 1.5 {
        for (t, n) in [(3.9, 29), (0.5, 15), (2.0, 29)] {
            assert_eq!(number(&tl, t), n, "at {t}");
        }
    }
    assert_eq!(number(&tl, tl.duration()), 29);
}

#[test]
fn it_goes_on_while_it_turns_into_something() {
    let dir = folder("turns");
    let path = counted(&dir);
    type Steps<'a> = &'a dyn Fn(&mut Scene, Handle<fernim_video::Video>, Handle<VItem>);
    let play = |f: Steps| {
        let mut sc = scene();
        let clip = Video(&path).on(&mut sc);
        let circle = Circle(1.0).on(&mut sc);
        f(&mut sc, clip, circle);
        sc.finish()
    };
    let goes_on = |tl: &Timeline, what: &str| {
        for (t, n) in [(0.1, 3), (0.3, 9), (0.6, 18), (0.9, 27)] {
            assert_eq!(number(tl, t), n, "{what}, at {t}");
        }
    };
    let away = play(&|sc, clip, circle| {
        sc.play((clip.start(), ReplacementTransform(clip, circle)));
        sc.wait(0.5);
    });
    goes_on(&away, "away");
    assert_eq!(opacity(&away, 1.2), None);
    let changed = play(&|sc, clip, circle| {
        sc.play((clip.start(), Transform(clip, circle)));
        sc.wait(0.5);
    });
    goes_on(&changed, "changed");
    assert_eq!(opacity(&changed, 1.2), None);
    for is_first in [true, false] {
        let into = play(&|sc, clip, circle| {
            sc.show(circle);
            match is_first {
                true => sc.play((clip.start(), ReplacementTransform(circle, clip))),
                false => sc.play((ReplacementTransform(circle, clip), clip.start())),
            }
            sc.wait(0.5);
        });
        goes_on(&into, "into");
        assert_eq!(number(&into, 1.2), 36);
    }
    let copied = play(&|sc, clip, circle| {
        sc.show(circle);
        sc.play((clip.start(), TransformFromCopy(circle, clip)));
    });
    goes_on(&copied, "copied");
    let copy = play(&|sc, clip, circle| {
        sc.show(clip);
        sc.play((clip.start(), TransformFromCopy(clip, circle)));
        sc.remove(clip);
    });
    let frame = copy.frame_at(0.3).unwrap();
    let images = frame.items.iter().filter_map(|v| match &v.kind {
        Kind::Image(pixels) => Some(pixels.rgba()[0] / 4),
        _ => None,
    });
    assert_eq!(images.collect::<Vec<_>>(), [9, 9]);
}
