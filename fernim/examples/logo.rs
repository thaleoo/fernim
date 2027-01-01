//! The logo of fernim and its banner, to put them in your own videos.
//!
//! cargo run -p fernim --example logo -- banner

use fernim::prelude::*;
use fernim::recipes::Theme;

/// The f is written, and then the name comes out.
#[scene]
fn banner(sc: &mut Scene) {
    let banner = FernimBanner().scale(1.3).on(sc);
    sc.play(Create(banner).duration(1.5));
    sc.play(banner.anim().expand().duration(1.5));
    sc.wait(1.0);
    sc.play(Uncreate(banner).duration(1.5));
}

/// The logo alone is an item like any other: here it ends in a corner of the video.
#[scene]
fn logo(sc: &mut Scene) {
    let logo = FernimLogo().scale(2.5).on(sc);
    sc.play(Create(logo).duration(1.5));
    sc.wait(0.3);
    sc.play(logo.anim().scale(0.2).to_edge(DR, 0.5).duration(1.2));

    let title = Text("Made with fernim").font_size(64.0).on(sc);
    sc.play(Write(title));
    sc.play(Indicate(logo));
    sc.wait(0.5);
}

/// With the colors for a light background, and with the name from the start.
#[scene]
fn on_light(sc: &mut Scene) {
    sc.set_theme(Theme().background("#FBF3EC"));
    let banner = FernimBanner().light_background().expanded().on(sc);
    sc.play(Create(banner).duration(2.5));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
