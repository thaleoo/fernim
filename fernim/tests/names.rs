//! One `use` brings both a type and its constructor, and a name of yours wins over the
//! type of the prelude without taking the constructor away.
#![deny(warnings)]

mod single_use {
    use fernim::core::anim::FadeIn;
    use fernim::core::item::{Circle, VItem};
    use fernim::core::scene::{Scene, SceneConfig};

    fn fade(sc: &mut Scene, anim: FadeIn<VItem>) {
        sc.play(anim);
    }

    #[test]
    fn brings_the_type_and_the_function() {
        let mut sc = Scene::new(SceneConfig::default());
        let circle: Circle = Circle(1.0);
        fade(&mut sc, FadeIn(circle));
        assert_eq!(sc.time(), 1.0);
    }
}

#[cfg(feature = "text")]
mod single_use_of_text {
    use fernim::core::anim::FadeIn;
    use fernim::core::scene::{Scene, SceneConfig};
    use fernim::text::Tex;

    fn formula(src: &str) -> Tex {
        Tex(src)
    }

    #[test]
    fn brings_the_type_and_the_function() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.play(FadeIn(formula("x")));
        assert_eq!(sc.time(), 1.0);
    }
}

mod through_a_submodule {
    use fernim::core::item::{Circle, ValueTracker};

    #[test]
    fn brings_the_type_and_the_function() {
        let circle: Circle = Circle(1.0);
        let tracker: ValueTracker = ValueTracker(2.0);
        assert_eq!(circle.build(), Circle::new(1.0).build());
        assert_eq!(tracker, ValueTracker::new(2.0));
    }
}

mod next_to_std {
    use fernim::prelude::*;
    use std::io::Write;
    use std::sync::Arc;

    fn put(out: &mut impl Write) {
        out.write_all(b"ok").unwrap();
    }

    #[test]
    fn each_name_is_what_is_expected() {
        let shared: Arc<i32> = Arc::new(1);
        assert_eq!(*shared, 1);
        let mut out = Vec::new();
        put(&mut out);
        assert_eq!(out, b"ok");

        let mut sc = Scene::new(SceneConfig::default());
        sc.play(Write(Circle(1.0)));
        sc.play(Create(Arc(1.0, 0.0, PI))); // the arc of the prelude
        assert_eq!(sc.time(), 2.0);
    }
}
