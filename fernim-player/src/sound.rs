//! What is heard while a scene plays: `ffplay` in a process of its own, which reads the sound as it
//! is mixed.

use fernim_core::sound::{SAMPLE_RATE, Soundtrack};
use std::ffi::{OsStr, OsString};
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What `ffplay` takes to start, more or less: the sound that it gets starts this much later.
const START_TIME: f64 = 0.1;
/// If the scene is further than this from what is heard, in seconds, the sound starts again.
const SLACK: f64 = 0.25;
/// If the scene takes longer than this to start again, it has been still.
const NEVER: Duration = Duration::from_secs(3600);

/// The process that is heard, which ends when this is dropped.
struct Voice {
    child: Child,
    /// The time of the scene when it started, and when that was.
    from: f64,
    at: Instant,
}

impl Drop for Voice {
    fn drop(&mut self) {
        // it may have ended by itself
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Follows a scene with its sound.
pub(crate) struct Speaker {
    /// `None` if nothing is heard in the scene, or it cannot be.
    track: Option<Arc<Soundtrack>>,
    program: OsString,
    voice: Option<Voice>,
    is_muted: bool,
}

impl Speaker {
    pub(crate) fn new(track: &Soundtrack) -> Self {
        let has_sound = !track.cues().is_empty();
        Self {
            track: has_sound.then(|| Arc::new(track.clone())),
            program: "ffplay".into(),
            voice: None,
            is_muted: false,
        }
    }

    pub(crate) fn toggle_mute(&mut self) {
        self.is_muted = !self.is_muted;
        self.voice = None;
    }

    /// Makes what is heard at `now` be that of the second `playing` of the scene, or nothing.
    pub(crate) fn follow(&mut self, playing: Option<f64>, now: Instant) {
        let Some(track) = &self.track else { return };
        let Some(time) = playing.filter(|_| !self.is_muted) else {
            self.voice = None;
            return;
        };
        let is_with_it = self.voice.as_ref().is_some_and(|voice| {
            let heard = now.checked_duration_since(voice.at).unwrap_or(NEVER);
            (voice.from + heard.as_secs_f64() - time).abs() <= SLACK
        });
        if is_with_it {
            return;
        }
        self.voice = None; // so that two are never heard at once
        match speak(&self.program, track, time) {
            Ok(child) => {
                self.voice = Some(Voice {
                    child,
                    from: time,
                    at: now,
                })
            }
            Err(e) => {
                let program = self.program.display();
                eprintln!("error: {program} cannot be used, so nothing is heard: {e}");
                self.track = None;
            }
        }
    }
}

/// Starts `program` with the sound from the second `time` on.
fn speak(program: &OsStr, track: &Arc<Soundtrack>, time: f64) -> io::Result<Child> {
    let mut child = Command::new(program)
        .args(["-nodisp", "-autoexit", "-loglevel", "quiet"])
        .args(["-f", "wav", "-i", "pipe:0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let first = ((time + START_TIME).max(0.0) * f64::from(SAMPLE_RATE)) as u64;
    if let Some(stdin) = child.stdin.take() {
        let track = Arc::clone(track);
        // it reads as it plays, and writing fails when the process ends
        std::thread::spawn(move || track.write_wav(first, track.length(), stdin));
    }
    Ok(child)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use fernim_core::prelude::*;
    use fernim_core::sound::Audible;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    struct Flat;

    impl Audible for Flat {
        fn duration(&self) -> f64 {
            2.0
        }

        fn add_to(&self, _: u64, out: &mut [[f32; 2]]) {
            out.iter_mut().flatten().for_each(|x| *x += 0.5);
        }
    }

    /// A program that does not sound: it writes what it gets in a file, one for each time.
    struct Fake(PathBuf);

    impl Fake {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("fernim-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let program = dir.join("play");
            let script = format!("#!/bin/sh\ncat > {}/$$.part\n", dir.display());
            let script = script + &format!("mv {0}/$$.part {0}/$$.wav\n", dir.display());
            fs::write(&program, script).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            Self(dir)
        }

        fn speaker(&self, seconds: f32) -> Speaker {
            let mut sc = Scene::new(SceneConfig::default());
            sc.add_audible(Arc::new(Flat));
            sc.wait(seconds);
            let mut speaker = Speaker::new(sc.finish().soundtrack());
            speaker.program = self.0.join("play").into();
            speaker
        }

        /// The sizes of what it got, once there are `n`.
        fn sizes(&self, n: usize) -> Vec<u64> {
            let is_wav = |p: &Path| p.extension().is_some_and(|e| e == "wav");
            for _ in 0..500 {
                let files = fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().path());
                let files: Vec<_> = files.filter(|p| is_wav(p)).collect();
                if files.len() == n {
                    return files
                        .iter()
                        .map(|p| fs::metadata(p).unwrap().len())
                        .collect();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("it was not played {n} times");
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_is_heard_starts_where_the_scene_is() {
        let fake = Fake::new("heard");
        let mut speaker = fake.speaker(1.0);
        let start = Instant::now();
        speaker.follow(Some(0.5), start);
        let [size] = fake.sizes(1)[..] else { panic!() };
        assert_eq!((size - 58) / 8, 48_000 * 4 / 10); // without what passes as it starts
        // the scene goes on, and so does the sound
        speaker.follow(Some(0.7), start + Duration::from_millis(210));
        speaker.follow(Some(0.9), start + Duration::from_millis(390));
        assert_eq!(speaker.voice.as_ref().unwrap().from, 0.5);
    }

    #[test]
    fn it_starts_again_after_a_jump() {
        let fake = Fake::new("jump");
        let mut speaker = fake.speaker(1.0);
        let start = Instant::now();
        speaker.follow(Some(0.0), start);
        fake.sizes(1);
        speaker.follow(Some(0.8), start + Duration::from_millis(100));
        assert_eq!(speaker.voice.as_ref().unwrap().from, 0.8);
        fake.sizes(2);
        speaker.follow(None, start);
        assert!(speaker.voice.is_none());
        speaker.toggle_mute();
        speaker.follow(Some(0.2), start);
        assert!(speaker.voice.is_none());
        speaker.toggle_mute();
        speaker.follow(Some(0.2), start);
        fake.sizes(3);
    }

    #[test]
    fn without_the_program_the_scene_goes_on() {
        let mut speaker = Fake::new("none").speaker(1.0);
        speaker.program = "there-is-no-such-program".into();
        speaker.follow(Some(0.0), Instant::now());
        speaker.follow(Some(0.1), Instant::now());
        assert!(speaker.voice.is_none() && speaker.track.is_none());
    }

    #[test]
    fn a_scene_without_sounds_starts_nothing() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.wait(1.0);
        let mut speaker = Speaker::new(sc.finish().soundtrack());
        speaker.program = "there-is-no-such-program".into();
        speaker.follow(Some(0.0), Instant::now());
        assert!(speaker.voice.is_none());
    }
}
