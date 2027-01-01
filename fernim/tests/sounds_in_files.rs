//! Sounds that are saved with their scene, and opened again.
#![cfg(all(feature = "audio", feature = "files"))]

use fernim::core::sound::{SAMPLE_RATE, Spoken};
use fernim::core::timeline::Timeline;
use fernim::file::{SceneFile, registry};
use fernim::prelude::*;
use std::path::PathBuf;

/// Everything that is heard.
fn heard(tl: &Timeline) -> Vec<[f32; 2]> {
    let track = tl.soundtrack();
    let mut out = vec![[0.0; 2]; track.length() as usize];
    track.mix(0, &mut out);
    out
}

/// A folder of its own with a `.wav` of a second that gets louder.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fernim-sounds-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut sc = Scene::new(SceneConfig::default());
    sc.add_sound(Sound::from_fn(1.0, |t| (0.5 * t, -0.25 * t)));
    sc.wait(1.0);
    let (tl, file) = (sc.finish(), dir.join("ramp.wav"));
    let track = tl.soundtrack();
    let file = std::fs::File::create(file).unwrap();
    track.write_wav(0, track.length(), file).unwrap();
    dir
}

/// Saves `scene`, and gives what is not in the file, its text, and what is heard in it and in the
/// one that is opened from it.
fn there_and_back(scene: impl FnOnce(&mut Scene)) -> (Vec<String>, String, [Timeline; 2]) {
    let saved = SceneFile::of(SceneConfig::default(), scene);
    let left_out = saved.left_out.iter().map(ToString::to_string).collect();
    let text = saved.file.to_string();
    let again = SceneFile::parse(&text).unwrap().record(&registry());
    let again = again.unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(again.missing().is_empty());
    (left_out, text, [saved.scene.finish(), again.scene.finish()])
}

#[test]
fn every_sound_is_heard_the_same() {
    let dir = folder("same");
    let file = dir.join("ramp.wav");
    let (left_out, text, [a, b]) = there_and_back(|sc| {
        let ramp = Sound::open(&file).unwrap();
        sc.add_sound(ramp.clone().volume(0.5).from(0.25).lasting(0.5));
        sc.wait(0.5);
        sc.add_sound(ramp.speed(2.0).fade_in(0.1).fade_out(0.2).delay(0.125));
        let dot = Dot(ORIGIN).on(sc);
        sc.play(Succession((
            FadeIn(dot),
            AddSound(Sound::ding().volume(0.3)),
            (AddSound(Sound::note(330.0, 0.5)), FadeOut(dot)),
        )));
        for short in [Sound::pop(), Sound::click(), Sound::tick(), Sound::thud()] {
            sc.add_sound(short);
            sc.wait(0.3);
        }
        for long in [Sound::whoosh(), Sound::success(), Sound::failure()] {
            sc.add_sound(long.fade_out(0.3));
            sc.wait(1.0);
        }
    });
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(a.soundtrack().cues().len(), 11);
    let (a, b) = (heard(&a), heard(&b));
    assert!(a.iter().any(|x| x[0] > 0.1));
    assert!(a == b, "{text}");
    assert!(
        text.contains(r#"{"sound": {"Sound": {"short": "pop"}}}"#),
        "{text}"
    );
    assert!(
        text.contains(r#"{"AddSound": {"note": [330.0, 0.5]}"#),
        "{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_path_goes_from_the_folder_of_the_file() {
    let dir = folder("path");
    let text = r#"{"fernim": 4, "objects": [], "steps": [
        {"sound": {"Sound": {"file": "ramp.wav", "volume": 0.5}}}, {"wait": 1}]}"#;
    let file = SceneFile::parse(text).unwrap();
    let e = file.record(&registry()).err().unwrap().to_string();
    assert!(
        e.starts_with("step 1: Sound: ") && e.contains("ramp.wav"),
        "{e}"
    );
    let mut known = registry();
    known.folder(&dir);
    let tl = file.record(&known).unwrap().scene.finish();
    let last = heard(&tl)[SAMPLE_RATE as usize - 1];
    assert!((last[0] - 0.25).abs() < 1e-3 && (last[1] + 0.125).abs() < 1e-3);
    // written again, its path is as it was
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_said_comes_back() {
    let line = Spoken {
        from: 0.5,
        to: 0.75,
        text: "a sign".into(),
    };
    let (left_out, _, [a, b]) = there_and_back(|sc| {
        sc.wait(1.0);
        let voice = Sound::note(200.0, 2.0).delay(0.5).says("This is it.");
        let voice = sc.add_sound(voice);
        assert!(voice.spoken()[0].from >= 1.5);
        sc.add_spoken([line.clone()]);
        sc.play(AddSound(Sound::note(200.0, 1.0).says("And this.")));
        sc.wait(3.0);
    });
    assert!(left_out.is_empty(), "{left_out:?}");
    let spoken = a.soundtrack().spoken();
    let texts: Vec<_> = spoken.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["a sign", "And this.", "This is it."]);
    assert_eq!(spoken[0], line);
    assert_eq!(spoken, b.soundtrack().spoken());
}

#[test]
fn a_wave_of_code_is_told() {
    let (left_out, _, [_, b]) = there_and_back(|sc| {
        sc.add_sound(Sound::from_fn(1.0, |_| 0.5));
        sc.play(AddSound(Sound::from_samples(vec![[0.5; 2]; 9])));
        sc.wait(1.0);
    });
    assert_eq!(left_out.len(), 2, "{left_out:?}");
    assert!(left_out[0].contains("sounds_in_files.rs"), "{left_out:?}");
    assert!(left_out.iter().all(|e| e.contains("made by code")));
    assert_eq!(b.duration(), 1.0);
    assert!(b.soundtrack().cues().is_empty());
}

#[test]
fn what_is_wrong_in_a_file_is_told() {
    let error = |sound: &str| {
        let text = format!(r#"{{"fernim": 4, "objects": [], "steps": [{{"sound": {sound}}}]}}"#);
        let opened = SceneFile::parse(&text).unwrap().record(&registry());
        opened.err().map(|e| e.to_string()).unwrap_or_default()
    };
    let e = error(r#"{"Sound": {"short": "boing"}}"#);
    assert_eq!(e, "step 1: Sound: there is no short one `boing`");
    let e = error(r#"{"Sound": {"volume": 1}}"#);
    assert_eq!(
        e,
        "step 1: Sound: it needs one of `file`, `short` and `note`"
    );
    let e = error(r#"{"Sound": {"short": "pop", "volume": -1}}"#);
    assert!(
        e.contains("the volume of a sound has to be 0 or more"),
        "{e}"
    );
    let e = error(r#"{"Sound": {"short": "pop", "loud": 1}}"#);
    assert!(e.contains("unknown field `loud`"), "{e}");
    // one that nothing here makes is missing, and the rest is as it was
    let text =
        r#"{"fernim": 4, "objects": [], "steps": [{"sound": {"me/gong": {}}}, {"wait": 2}]}"#;
    let opened = SceneFile::parse(text).unwrap().record(&registry()).unwrap();
    assert_eq!(
        (opened.missing(), opened.scene.time()),
        (&["me/gong".to_owned()][..], 2.0)
    );
}
