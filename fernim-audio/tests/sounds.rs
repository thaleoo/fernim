//! Sounds as they are heard in the soundtrack of a scene.

use fernim_audio::{AddSound, AudioError, SceneAudioExt, Sound};
use fernim_core::prelude::*;
use fernim_core::sound::SAMPLE_RATE;
use fernim_core::timeline::Timeline;
use std::f32::consts::TAU;
use std::process::Command;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The left of `seconds` of the track, from the moment `from`.
fn heard(tl: &Timeline, from: f32, seconds: f32) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    let mut out = vec![[0.0; 2]; (seconds * rate).round() as usize];
    tl.soundtrack().mix((from * rate).round() as u64, &mut out);
    out.iter().map(|x| x[0]).collect()
}

fn loudest(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |max, x| max.max(x.abs()))
}

/// A wave that is always 0.5.
fn flat(seconds: f32) -> Sound {
    Sound::from_fn(seconds, |_| 0.5)
}

#[test]
fn a_sound_starts_at_the_cursor() {
    let mut sc = scene();
    sc.wait(1.0);
    let playing = sc.add_sound(flat(0.5).volume(0.5).delay(0.25));
    assert_eq!(sc.time(), 1.0);
    assert_eq!((playing.start(), playing.end()), (1.25, 1.75));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.soundtrack().length(), 2 * u64::from(SAMPLE_RATE));
    assert_eq!(loudest(&heard(&tl, 0.0, 1.25)), 0.0);
    assert!(heard(&tl, 1.25, 0.5).iter().all(|x| *x == 0.25));
    assert_eq!(loudest(&heard(&tl, 1.75, 1.0)), 0.0);
}

#[test]
fn a_part_with_fades_and_another_speed() {
    let ramp = Sound::from_fn(4.0, |t| t / 10.0);
    let mut sc = scene();
    sc.add_sound(ramp.clone().from(1.0).lasting(2.0).speed(2.0));
    assert_eq!(
        ramp.clone().from(1.0).lasting(2.0).speed(2.0).duration(),
        1.0
    );
    assert_eq!(ramp.clone().from(3.0).lasting(9.0).duration(), 1.0);
    assert_eq!(ramp.from(9.0).duration(), 0.0);
    sc.wait(2.0);
    sc.add_sound(flat(1.0).fade_in(0.5).fade_out(0.25));
    sc.wait(1.0);
    let tl = sc.finish();
    let at = |t: f32| heard(&tl, t, 0.001)[0];
    for (t, want) in [(0.0, 0.1), (0.5, 0.2), (0.999, 0.2998), (1.0, 0.0)] {
        assert!((at(t) - want).abs() < 1e-4, "{t}: {}", at(t));
    }
    for (t, want) in [(2.0, 0.0), (2.25, 0.25), (2.6, 0.5), (2.875, 0.25)] {
        assert!((at(t) - want).abs() < 1e-3, "{t}: {}", at(t));
    }
}

#[test]
fn left_and_right() {
    let mut sc = scene();
    sc.add_sound(Sound::from_fn(1.0, |_| (0.1, 0.2)));
    sc.add_sound(Sound::from_fn(1.0, |_| [0.2, 0.0]));
    sc.wait(1.0);
    let mut out = [[0.0; 2]; 1];
    sc.finish().soundtrack().mix(100, &mut out);
    assert!((out[0][0] - 0.3).abs() < 1e-6 && (out[0][1] - 0.2).abs() < 1e-6);
}

#[test]
fn a_sound_in_its_turn() {
    let mut sc = scene();
    let dot = Dot(ORIGIN).on(&mut sc);
    sc.play(Succession((Create(dot), AddSound(flat(0.1)), Indicate(dot))).duration(4.0));
    assert_eq!(sc.time(), 4.0);
    let tl = sc.finish();
    assert_eq!(tl.soundtrack().cues()[0].start, 2.0);
    assert_eq!(loudest(&heard(&tl, 0.0, 2.0)), 0.0);
    assert_eq!(loudest(&heard(&tl, 2.0, 0.1)), 0.5);
}

/// Each one is as loud as the others, short, and does not start or end with a click.
#[test]
fn short_ones_are_even() {
    let all = [
        Sound::pop(),
        Sound::click(),
        Sound::tick(),
        Sound::ding(),
        Sound::whoosh(),
        Sound::thud(),
        Sound::success(),
        Sound::failure(),
        Sound::note(440.0, 0.5),
    ];
    for (i, sound) in all.into_iter().enumerate() {
        let mut sc = scene();
        assert!(sound.duration() <= 1.7);
        sc.add_sound(sound);
        sc.wait(2.0);
        let wave = heard(&sc.finish(), 0.0, 2.0);
        let top = loudest(&wave);
        assert!((0.4..=0.501).contains(&top), "{i}: {top}");
        let end = wave.iter().rposition(|x| *x != 0.0).unwrap();
        assert!(wave[0].abs() < 0.05 && wave[end].abs() < 0.01, "{i}");
    }
}

#[test]
fn level_and_bands_follow_the_sound() {
    let mut sc = scene();
    sc.wait(1.0);
    // a low note, and then a high one that is half as loud
    let notes = Sound::from_fn(2.0, |t| match t < 1.0 {
        true => 0.8 * (TAU * 70.0 * t).sin(),
        false => 0.4 * (TAU * 5000.0 * t).sin(),
    });
    let playing = sc.add_sound(notes.volume(0.1));
    let level = |t| playing.level(t);
    assert_eq!([level(0.5), level(3.5)], [0.0, 0.0]);
    assert!((level(1.5) - 1.0).abs() < 0.02 && (level(2.5) - 0.5).abs() < 0.02);

    let top = |t| {
        let bands = playing.bands(t, 8);
        assert!(bands.iter().all(|x| (0.0..=1.0).contains(x)));
        (0..8)
            .max_by(|a, b| bands[*a].total_cmp(&bands[*b]))
            .unwrap()
    };
    // from 50 to 14000 there are 8.1 octaves: 70 is in the first one, and 5000 after 6.6
    assert_eq!((top(1.5), top(2.5)), (0, 6));
    assert_eq!(playing.bands(0.2, 5), [0.0; 5]);
    assert!(playing.bands(1.5, 0).is_empty());
    let silence = sc.add_sound(Sound::from_fn(1.0, |_| 0.0));
    assert_eq!(
        (silence.level(1.2), silence.bands(1.2, 2)),
        (0.0, vec![0.0; 2])
    );
}

/// Three phrases of 1 s with half a second between them.
fn voice() -> Sound {
    Sound::from_fn(4.0, |t| match t % 1.5 < 1.0 {
        true => 0.5 * (TAU * 200.0 * t).sin(),
        false => 0.0005,
    })
}

#[test]
fn a_voice_leads_what_is_played() {
    let mut sc = scene();
    sc.wait(1.0);
    let said = sc.narrate(voice().says("One.\nTwo.\nSix."), |sc, voice| {
        let starts = voice.phrases();
        assert_eq!(starts.len(), 3);
        for (start, want) in starts.iter().zip([1.0, 2.5, 4.0]) {
            assert!((start - want).abs() < 0.02, "{start}");
        }
        sc.wait_until(starts[1]);
        sc.play(Create(Circle(1.0)));
        sc.wait_until(starts[0]); // it has passed
        assert!((sc.time() - 3.5).abs() < 0.02);
    });
    assert!((sc.time() - 5.0).abs() < 1e-4);
    assert_eq!(said.spoken().len(), 3);
    let tl = sc.finish();
    let spoken = tl.soundtrack().spoken();
    assert_eq!(spoken, said.spoken());
    for (line, want) in spoken.iter().zip([1.0, 2.5, 4.0]) {
        assert!((line.from - want).abs() < 0.03, "{line:?}");
        assert!((line.to - want - 1.0).abs() < 0.03, "{line:?}");
    }
    let lines = tl.soundtrack().srt();
    assert!(
        lines.starts_with("1\n00:00:01,0") && lines.contains("\nTwo.\n"),
        "{lines}"
    );
}

/// If what is played takes longer than the voice, there is nothing to wait for.
#[test]
fn a_voice_that_ends_before() {
    let mut sc = scene();
    sc.narrate(voice(), |sc, _| sc.wait(6.0));
    assert_eq!(sc.time(), 6.0);
}

#[test]
fn a_file_goes_back_to_what_it_was() {
    let dir = std::env::temp_dir().join(format!("fernim-audio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // names that are not for ffmpeg to understand
    let path = dir.join("-a: 100%.wav");
    let made = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg("sine=frequency=1000:sample_rate=44100:duration=1.5")
        .arg(format!("file:{}", path.display()))
        .status();
    assert!(made.unwrap().success());
    let sound = Sound::open(&path).unwrap();
    assert!((sound.duration() - 1.5).abs() < 0.01);
    let mut sc = scene();
    let playing = sc.add_sound(sound);
    let bands = playing.bands(0.7, 8);
    let top = (0..8).max_by(|a, b| bands[*a].total_cmp(&bands[*b]));
    assert_eq!(top, Some(4)); // 4.3 octaves over 50

    let text = dir.join("text.mp3");
    std::fs::write(&text, "not a sound").unwrap();
    let error = Sound::open(&text).unwrap_err();
    assert!(matches!(error, AudioError::Unreadable { .. }), "{error:?}");
    let error = Sound::open(dir.join("nothing.mp3")).unwrap_err();
    assert!(matches!(error, AudioError::Io { .. }), "{error:?}");
    assert!(error.to_string().contains("nothing.mp3"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wrong_numbers_are_explained() {
    let wrong: [fn() -> Sound; 6] = [
        || flat(1.0).volume(-1.0),
        || flat(1.0).speed(0.0),
        || flat(1.0).delay(f32::NAN),
        || flat(1.0).from(-0.1),
        || flat(-1.0),
        || Sound::note(1.0, 1.0),
    ];
    for f in wrong {
        let error = std::panic::catch_unwind(f).unwrap_err();
        let message = error.downcast_ref::<String>().unwrap();
        assert!(message.starts_with("fernim: "), "{message}");
    }
}
