//! Videos that are saved with their scene, and opened again.
#![cfg(all(feature = "video", feature = "files"))]

use fernim::core::item::Kind;
use fernim::core::timeline::Timeline;
use fernim::file::{SceneFile, registry};
use fernim::prelude::*;
use std::path::PathBuf;
use std::process::Command;

/// A folder of its own with a video of two seconds, whose sound gets louder.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fernim-videos-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let args = "-nostdin -loglevel error -y -f lavfi -i testsrc=s=64x36:r=30:d=2 \
                -f lavfi -i aevalsrc=t/4|t/4:s=48000:d=2 -c:v libx264rgb -qp 0 -c:a pcm_f32le";
    let args = args.split(' ').filter(|a| !a.is_empty());
    let file = dir.join("clip.mkv");
    let made = Command::new("ffmpeg").args(args).arg(file).status();
    assert!(made.unwrap().success());
    dir
}

/// The pixels of each video that is seen at `t`, and where it is.
fn seen(tl: &Timeline, t: f32) -> Vec<(Vec<u8>, Vec<Vec3>)> {
    let items = tl.frame_at(t).unwrap().items;
    let images = items.iter().filter_map(|v| match &v.kind {
        Kind::Image(pixels) => Some((pixels.rgba().to_vec(), v.points.clone())),
        _ => None,
    });
    images.collect()
}

fn heard(tl: &Timeline) -> Vec<[f32; 2]> {
    let track = tl.soundtrack();
    let mut out = vec![[0.0; 2]; track.length() as usize];
    track.mix(0, &mut out);
    out
}

#[test]
fn a_scene_with_videos_comes_back() {
    let dir = folder("back");
    let file = dir.join("clip.mkv");
    let saved = SceneFile::of(SceneConfig::default(), |sc| {
        let clip = Video(&file).height(3.0).from(0.5).speed(1.5).volume(0.5);
        let clip = clip.shift(LEFT * 3.0).on(sc);
        let behind = Video(&file).width(12.0).opacity(0.5).looped();
        let behind = sc.add(behind.z_index(-1));
        sc.play((behind.start(), FadeIn(clip)));
        sc.play(clip.play().from(0.25).duration(0.5));
        sc.play((clip.anim().shift(UP), behind.stop()));
        sc.set(clip, |clip| {
            clip.shift(DOWN);
        });
        sc.play(clip.play());
        sc.wait(0.2);
    });
    let left_out: Vec<_> = saved.left_out.iter().map(ToString::to_string).collect();
    assert!(left_out.is_empty(), "{left_out:?}");
    let text = saved.file.to_string();
    for step in [
        r#"{"play": [{"StartVideo": {"item": "video_item2"}"#,
        r#"{"PlayVideo": {"item": "video_item", "from": 0.25, "duration": 0.5}"#,
        r#"{"StopVideo": {"item": "video_item2"}"#,
    ] {
        assert!(text.contains(step), "{step}\n{text}");
    }
    let again = SceneFile::parse(&text)
        .unwrap()
        .record(&registry())
        .unwrap();
    assert!(again.missing().is_empty());
    let clip: Option<Handle<fernim::video::Video>> = again.get("video_item");
    assert!(clip.is_some());
    {
        let (a, b) = (saved.scene.finish(), again.scene.finish());
        assert_eq!(a.duration(), b.duration());
        let mut t = 0.0;
        while t < a.duration() {
            assert_eq!(seen(&a, t).len(), 2, "at {t}");
            assert!(seen(&a, t) == seen(&b, t), "at {t}\n{text}");
            t += 0.13;
        }
        let (a, b) = (heard(&a), heard(&b));
        assert!(a == b && a.iter().any(|x| x[0] > 0.2));
    }
    // Windows does not remove a file that is being read, so the scenes are gone by now
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_path_goes_from_the_folder_of_the_file() {
    let dir = folder("path");
    let text = r#"{"fernim": 4, "objects": [
        {"id": "clip", "make": {"VideoItem": {"path": "clip.mkv", "height": 2}}}],
        "steps": [{"show": "clip"}, {"play": {"PlayVideo": {"item": "clip"}}}]}"#;
    let file = SceneFile::parse(text).unwrap();
    let e = file.record(&registry()).err().unwrap().to_string();
    assert!(
        e.starts_with("object `clip`: cannot read clip.mkv: "),
        "{e}"
    );
    let mut known = registry();
    known.folder(&dir);
    let opened = file.record(&known).unwrap();
    assert_eq!(opened.scene.time(), 2.0);
    let wrong = text
        .replace("PlayVideo", "StartVideo")
        .replace("\"item\": \"clip\"", "\"item\": \"clap\"");
    let e = SceneFile::parse(&wrong).unwrap().record(&known);
    let e = e.err().unwrap().to_string();
    assert!(e.contains("there is no object `clap`"), "{e}");
    std::fs::remove_dir_all(dir).unwrap();
}
