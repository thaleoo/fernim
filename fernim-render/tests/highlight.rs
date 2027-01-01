//! How the highlights are drawn, over items that are fixed, tilted or hidden.

mod common;

use common::*;
use fernim_core::prelude::*;

/// Several flashes: over a disc, over something wide, of a point, and over a tilted square.
#[test]
fn golden_flash() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        look(sc, (30.0, 50.0, 40.0));
        let dot = Circle::new(0.5).fill(BLUE, 1.0).stroke(BLUE, 0.0);
        let dot = sc.add(dot.shift(LEFT * 4.5 + UP * 2.0).fixed());
        let title = Rectangle::new(4.0, 0.7).fill(TEAL, 1.0).stroke(TEAL, 0.0);
        let title = sc.add(title.shift(RIGHT * 3.0 + UP * 2.4).fixed());
        let sq = Square::new(2.0).fill(PURPLE, 1.0).stroke(WHITE, 3.0);
        let sq = sc.add(sq.shift(RIGHT * 1.5));
        sc.play((
            Flash::new(dot).length(0.8).rate(linear),
            Flash::new(title).lines(20).length(0.6).rate(linear),
            Flash::new(sq).length(0.8).color(GREEN).rate(linear),
            Flash::at(LEFT * 3.0).length(0.8).color(RED).rate(linear),
        ));
    });
    check_golden("flash", &render(gpu, &tl, 0.55));
}

/// Half drawn and half erased, on a tilted plane, around a sphere and on the screen.
#[test]
fn golden_circumscribe() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        look(sc, (30.0, 60.0, 40.0));
        let sq = Square::new(2.0).fill(PURPLE, 1.0).stroke(WHITE, 3.0);
        let sq = sc.add(sq.shift(RIGHT * 2.0));
        let ball = sc.add(Sphere::new(1.0).shift(LEFT * 2.5));
        let title = Rectangle::new(4.0, 0.7).fill(TEAL, 1.0).stroke(TEAL, 0.0);
        let title = sc.add(title.shift(UP * 3.0).fixed());
        sc.play((
            Circumscribe::new(sq).buff(0.4).rate(linear),
            Circumscribe::new(ball).circle().color(GREEN).rate(linear),
            Succession::new(vec![
                Wait(0.2).boxed(),
                Circumscribe::new(title).color(RED).rate(linear).boxed(),
            ]),
        ));
    });
    check_golden("circumscribe", &render(gpu, &tl, 0.55));
}

/// The disc closes on an item that is seen tilted, and is still a circle.
#[test]
fn golden_focus_on() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        look(sc, (30.0, 60.0, 40.0));
        let sq = Square::new(1.5).fill(PURPLE, 1.0).stroke(WHITE, 3.0);
        let sq = sc.add(sq.shift(RIGHT * 2.0));
        sc.add(Square::new(1.5).shift(LEFT * 3.0));
        sc.play(FocusOn::new(sq).opacity(0.5));
    });
    check_golden("focus_on", &render(gpu, &tl, 1.2));
}

/// Nothing of a highlight is seen in the frames before and after it.
#[test]
fn highlights_leave_no_pixels() {
    let Some(gpu) = gpu() else { return };
    let play = |highlights: bool| {
        scene(|sc| {
            let sq = sc.add(Square::new(2.0).fill(BLUE, 0.5));
            sc.wait(1.0);
            if highlights {
                let all = (
                    Flash::new(sq),
                    FocusOn::new(sq).duration(1.0),
                    Circumscribe::new(sq),
                    ShowPassingFlash::new(sq),
                );
                sc.play(all);
            } else {
                sc.wait(1.0);
            }
            sc.wait(1.0);
        })
    };
    let (with, without) = (play(true), play(false));
    for (t, same) in [
        (0.9, true),
        (1.0, true),
        (1.5, false),
        (2.0, true),
        (2.5, true),
    ] {
        let (a, b) = (render(gpu, &with, t), render(gpu, &without, t));
        assert_eq!(a.rgba == b.rgba, same, "at {t}");
    }
}
