//! What [`preview`](crate::preview()) shows, and its keys.

use crate::link::State;
use crate::playback::{Command, Playback};
use crate::stage::{Act, Key, NamedKey, Progress, Shot, Show};
use fernim_core::timeline::Timeline;
use std::time::Duration;

/// A scene that is played with the keys of a video.
pub(crate) struct Preview {
    name: String,
    playback: Playback,
    /// The frames where a slide starts.
    slides: Vec<usize>,
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Playback(Command),
    Window(Act),
}

fn action(key: &Key, shift: bool) -> Option<Action> {
    let command = match key.as_ref() {
        Key::Named(NamedKey::Space) => Command::Toggle,
        Key::Named(NamedKey::ArrowLeft) if shift => Command::PreviousCut,
        Key::Named(NamedKey::ArrowRight) if shift => Command::NextCut,
        Key::Named(NamedKey::ArrowLeft) => Command::Step(-1),
        Key::Named(NamedKey::ArrowRight) => Command::Step(1),
        Key::Named(NamedKey::Home) | Key::Character("r" | "R") => Command::Start,
        Key::Named(NamedKey::End) => Command::End,
        Key::Character("l" | "L") => Command::ToggleLoop,
        Key::Character("s" | "S") => return Some(Action::Window(Act::Save)),
        Key::Character("f" | "F") => return Some(Action::Window(Act::Fullscreen)),
        Key::Character("m" | "M") => return Some(Action::Window(Act::Mute)),
        Key::Named(NamedKey::Escape) | Key::Character("q" | "Q") => {
            return Some(Action::Window(Act::Close));
        }
        _ => return None,
    };
    Some(Action::Playback(command))
}

impl Preview {
    pub(crate) fn new(name: String, timeline: &Timeline, playback: Playback) -> Self {
        let slides = timeline.slides().iter().map(|s| s.frames.start);
        Self {
            name,
            playback,
            slides: slides.collect(),
        }
    }
}

impl Show for Preview {
    type Page = ();

    fn page(&self) {}

    fn shot(&self) -> Shot {
        Shot::Frame(self.playback.frame())
    }

    fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    fn tick(&mut self, elapsed: Duration) -> bool {
        self.playback.tick(elapsed)
    }

    fn skipped(&self) -> u64 {
        self.playback.skipped()
    }

    fn press(&mut self, key: &Key, shift: bool, repeats: bool) -> Option<Act> {
        let action = action(key, shift)?;
        let is_arrow = matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight));
        if repeats && !is_arrow {
            return None;
        }
        Some(match action {
            Action::Playback(command) => {
                self.playback.apply(command);
                Act::Done
            }
            Action::Window(act) => act,
        })
    }

    fn fall_back(&mut self, shot: Shot) {
        if let Shot::Frame(frame) = shot {
            self.playback.apply(Command::Seek(frame));
        }
        self.playback.apply(Command::Step(0));
    }

    fn title(&self, timeline: &Timeline, shot: Shot) -> String {
        format!(
            "{} · {:.2} / {:.2} s · {}/{}",
            self.name,
            shot.time(timeline),
            timeline.duration(),
            shot.number(timeline),
            timeline.frame_count()
        )
    }

    fn progress(&self) -> Option<Progress<'_>> {
        Some(Progress {
            playback: &self.playback,
            slides: &self.slides,
        })
    }

    fn seek(&mut self, frame: usize) {
        self.playback.apply(Command::Seek(frame));
    }

    fn state(&self, timeline: &Timeline) -> State {
        State {
            time: self.shot().time(timeline),
            is_paused: !self.is_playing(),
            repeats: self.playback.repeats(),
            slide: None,
            has_aside: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::prelude::*;
    use winit::keyboard::SmolStr;

    fn letter(text: &str) -> Key {
        Key::Character(SmolStr::new(text))
    }

    #[test]
    fn each_key_has_its_action() {
        use Act::{Close, Fullscreen, Mute, Save};
        use Action::{Playback, Window};
        use Command::*;
        let named = [
            (NamedKey::Space, false, Playback(Toggle)),
            (NamedKey::ArrowLeft, false, Playback(Step(-1))),
            (NamedKey::ArrowRight, false, Playback(Step(1))),
            (NamedKey::ArrowLeft, true, Playback(PreviousCut)),
            (NamedKey::ArrowRight, true, Playback(NextCut)),
            (NamedKey::Home, false, Playback(Start)),
            (NamedKey::End, false, Playback(End)),
            (NamedKey::Escape, false, Window(Close)),
        ];
        for (key, shift, expected) in named {
            assert_eq!(action(&Key::Named(key), shift), Some(expected), "{key:?}");
        }
        let letters = [
            ("r", Playback(Start)),
            ("l", Playback(ToggleLoop)),
            ("s", Window(Save)),
            ("f", Window(Fullscreen)),
            ("m", Window(Mute)),
            ("q", Window(Close)),
        ];
        for (key, expected) in letters {
            // a capital with shift or with caps lock
            for (key, shift) in [
                (key.to_string(), false),
                (key.to_uppercase(), true),
                (key.to_uppercase(), false),
            ] {
                assert_eq!(action(&letter(&key), shift), Some(expected), "{key}");
            }
        }
    }

    #[test]
    fn other_keys_do_nothing() {
        for key in [NamedKey::Enter, NamedKey::Shift, NamedKey::ArrowUp] {
            assert_eq!(action(&Key::Named(key), false), None, "{key:?}");
        }
        for key in ["a", "1", "rr", ""] {
            assert_eq!(action(&letter(key), false), None, "{key}");
        }
    }

    #[test]
    fn only_the_arrows_can_be_held() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.wait(1.0);
        let tl = sc.finish();
        let mut show = Preview::new("a".into(), &tl, Playback::new(60, 60, vec![0]));
        let right = Key::Named(NamedKey::ArrowRight);
        assert_eq!(show.press(&right, false, true), Some(Act::Done));
        assert_eq!(show.shot(), Shot::Frame(1));
        assert_eq!(show.press(&letter("f"), false, true), None);
        assert_eq!(
            show.press(&letter("f"), false, false),
            Some(Act::Fullscreen)
        );
    }

    #[test]
    fn the_title_has_the_time_and_the_frame() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.wait(23.8);
        let tl = sc.finish();
        let show = Preview::new("intro".into(), &tl, Playback::new(1428, 60, vec![0]));
        assert_eq!(
            show.title(&tl, Shot::Frame(312)),
            "intro · 5.20 / 23.80 s · 312/1428"
        );
    }
}
