//! A talk: four slides, one of which goes on until you tell it to.
//!
//! cargo run --release -p fernim --example orbit -- --present
//! cargo run --release -p fernim --example orbit

use fernim::prelude::*;
use fernim::recipes::*;

/// A title, a circle with a point, the point going around it and the end.
#[scene]
fn orbit(sc: &mut Scene) {
    let title = Title("One orbit").on(sc);
    sc.play(Write(title));

    sc.next_slide().notes("Why is it a circle?");
    let way = Circle(2.0).on(sc);
    let moon = Dot(RIGHT * 2.0).on(sc);
    sc.play((Create(way), FadeIn(moon)));

    sc.next_slide()
        .looped()
        .notes("Ask how long a turn takes. Go on with the right arrow");
    sc.play(MoveAlongPath(moon, way).duration(4.0).rate(linear));

    sc.next_slide().name("the end");
    sc.play((Clear().keep(title), title.retitle("Thanks")));
}

fn main() {
    fernim::run();
}
