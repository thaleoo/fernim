//! The theme of a scene, and what an animation can ask about it while it is recorded.

use fernim_core::prelude::*;
use fernim_core::scene::{Recorder, Theme};
use std::cell::RefCell;
use std::rc::Rc;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[test]
fn the_default_theme() {
    let theme = scene().theme().clone();
    assert_eq!(theme, Theme());
    assert_eq!(theme, Theme::new());
    assert_eq!(theme, Theme::default());
    assert_eq!(theme.font, None);
    assert_eq!(theme.color, WHITE);
    assert_eq!(theme.muted, Color::rgb(0.75, 0.75, 0.75));
    assert_eq!(theme.accent, BLUE);
    let sizes = (theme.title_size, theme.subtitle_size);
    assert_eq!(sizes, (52.0, 36.0));
    assert_eq!((theme.step_size, theme.caption_size), (40.0, 32.0));
    assert_eq!(theme.margin, 0.4);
    assert_eq!(theme.background, None);
}

#[test]
fn each_setting_changes_only_its_own() {
    #[track_caller]
    fn check(theme: Theme, edit: impl FnOnce(&mut Theme)) {
        let mut wanted = Theme::new();
        edit(&mut wanted);
        assert_ne!(wanted, Theme::new());
        assert_eq!(theme, wanted);
    }
    check(Theme().font("Inter"), |t| t.font = Some("Inter".into()));
    check(Theme().color(RED), |t| t.color = RED);
    check(Theme().muted(RED), |t| t.muted = RED);
    check(Theme().accent(RED), |t| t.accent = RED);
    check(Theme().title_size(1.0), |t| t.title_size = 1.0);
    check(Theme().subtitle_size(1.0), |t| t.subtitle_size = 1.0);
    check(Theme().step_size(1.0), |t| t.step_size = 1.0);
    check(Theme().caption_size(1.0), |t| t.caption_size = 1.0);
    check(Theme().margin(1.0), |t| t.margin = 1.0);
    check(Theme().background(RED), |t| t.background = Some(RED));

    let mut sc = scene();
    let theme = Theme().color(BLACK).margin(1.0);
    sc.set_theme(theme.clone());
    assert_eq!(*sc.theme(), theme);
}

#[test]
fn the_background_is_that_of_the_whole_video() {
    let config = SceneConfig {
        background: GREEN,
        fps: 30,
        ..SceneConfig::default()
    };
    let mut sc = Scene::new(config.clone());
    sc.wait(1.0);
    sc.set_theme(Theme().color(BLACK));
    assert_eq!(sc.config().background, GREEN);
    assert_eq!(sc.finish().frame_at(0.0).unwrap().background, GREEN);

    let mut sc = Scene::new(config);
    sc.wait(1.0);
    sc.set_theme(Theme().background(WHITE));
    sc.wait(1.0);
    assert_eq!(sc.config().background, WHITE);
    // a theme that does not say one leaves it
    sc.set_theme(Theme());
    assert_eq!(sc.config().background, WHITE);
    let tl = sc.finish();
    assert_eq!((tl.config().background, tl.config().fps), (WHITE, 30));
    for t in [0.0, 1.0, 2.0] {
        assert_eq!(tl.frame_at(t).unwrap().background, WHITE);
    }
}

/// Notes whether an item is shown where this is recorded.
struct Look<T>(Handle<T>, Rc<RefCell<Vec<bool>>>);

impl<T: Item> Animation for Look<T> {
    fn duration(&self) -> f32 {
        0.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        self.1.borrow_mut().push(rec.is_shown(self.0));
    }
}

/// Whether `h` is shown at the cursor of `sc`.
fn is_shown<T: Item>(sc: &mut Scene, h: Handle<T>) -> bool {
    let seen = Rc::default();
    sc.play(Look(h, Rc::clone(&seen)));
    seen.take()[0]
}

#[test]
fn is_shown_follows_the_recording() {
    let mut sc = scene();
    let h = sc.add_hidden(Square::new(1.0));
    let seen = Rc::default();
    let look = || Look(h, Rc::clone(&seen));
    sc.play(Succession::new((
        look(),
        FadeIn::new(h),
        look(),
        FadeOut::new(h),
        look(),
    )));
    assert_eq!(seen.take(), [false, true, false]);
    sc.show(h);
    assert!(is_shown(&mut sc, h));
    sc.remove(h);
    assert!(!is_shown(&mut sc, h));

    let g = sc.add(vgroup![
        vgroup![Square::new(1.0), Circle::new(1.0)],
        Square::new(1.0)
    ]);
    let (first, inner, last) = (
        sc.resolve(g.part(&[0])),
        sc.resolve(g.part(&[0, 1])),
        sc.resolve(g.part(&[1])),
    );
    let both = sc.resolve(g.parts(&[&[0, 1], &[1]]));
    assert!(is_shown(&mut sc, inner) && is_shown(&mut sc, both));
    // a part goes with what it is in, and several count while one of them is there
    sc.remove(first);
    assert!(!is_shown(&mut sc, first) && !is_shown(&mut sc, inner));
    assert!(is_shown(&mut sc, g) && is_shown(&mut sc, last) && is_shown(&mut sc, both));
    sc.remove(last);
    assert!(!is_shown(&mut sc, both));
    sc.show(first);
    assert!(is_shown(&mut sc, first) && is_shown(&mut sc, inner));
    // and none is there without the item
    sc.remove(g);
    assert!(!is_shown(&mut sc, g) && !is_shown(&mut sc, first));
    sc.show(g);
    assert!(is_shown(&mut sc, first) && !is_shown(&mut sc, last));
}

#[test]
fn a_part_that_is_gone_is_not_shown() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(1.0)]);
    let (first, last) = (sc.resolve(g.part(&[0])), sc.resolve(g.part(&[1])));
    let (both, all) = (sc.resolve(g.parts(&[&[0], &[1]])), sc.resolve(g.part(&[])));
    sc.set(g, |v| v.children.truncate(1));
    assert!(is_shown(&mut sc, first) && !is_shown(&mut sc, last));
    assert!(is_shown(&mut sc, both) && is_shown(&mut sc, all));
    sc.set(g, |v| v.children.clear());
    assert!(!is_shown(&mut sc, first) && !is_shown(&mut sc, both));
    assert!(is_shown(&mut sc, g) && is_shown(&mut sc, all));
}

#[test]
fn is_shown_counts_the_whole_of_what_goes_at_the_same_time() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    let seen = Rc::default();
    let look = || Look(h, Rc::clone(&seen));
    sc.play((look(), FadeOut::new(h), look()));
    assert_eq!(seen.take(), [true, false]);
    let tl = sc.finish();
    assert!(tl.eval_item(h, 0.0).is_some() && tl.eval_item(h, 0.5).is_some());
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn is_shown_of_another_scene_panics() {
    let h = scene().add(Square::new(1.0));
    is_shown(&mut scene(), h);
}
