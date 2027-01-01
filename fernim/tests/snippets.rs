//! The snippets of `editors`, as an editor writes them, to see that they compile and
//! run. The last test looks for each one here, so a change there has to be made here too.

#![cfg(all(feature = "auto-register", feature = "files", feature = "text"))]
#![allow(dead_code)]

use fernim::prelude::*;

mod program {
    use fernim::prelude::*;

    #[scene]
    fn intro(sc: &mut Scene) {
        let circle = Circle(1.0).color(BLUE).on(sc);
        sc.play(Create(circle));
    }

    fn main() {
        fernim::run();
    }
}

#[scene]
fn surface(sc: &mut Scene) {
    sc.set_camera(Camera::default().orbit(-40.0 * DEGREES, 70.0 * DEGREES));
    let axes = Axes3D().on(sc);
    let wave = axes.plot_surface(|x, y| x.sin() * y.cos()).on(sc);
    sc.play((Create(axes), Create(wave)));
    sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(4.0));
}

/// An eye, with its pupil.
#[derive(Clone, Visual)]
struct Eye {
    root: VItem,
    radius: f32,
}

#[allow(non_snake_case)] // to write it as those of fernim
fn Eye(radius: f32) -> Eye {
    let root = vgroup![Dot(ORIGIN), Circle(radius)];
    Eye { root, radius }
}

/// Makes an item jump.
struct Jump<T: Visual> {
    item: Target<T>,
}

#[allow(non_snake_case)] // to write it as those of fernim
fn Jump<T: Visual>(item: impl IntoTarget<Item = T>) -> Jump<T> {
    let item = item.into_target();
    Jump { item }
}

impl<T: Visual> Animation for Jump<T> {
    fn duration(&self) -> f32 {
        1.0
    }

    fn prepare(&mut self, sc: &mut Scene) {
        self.item = sc.resolve(&self.item).into_target();
    }

    fn record(self: Box<Self>, rec: &mut fernim::core::scene::Recorder) {
        let item = rec.resolve(&self.item);
        let from = rec.state(item).clone();
        rec.animate(item, 0.0, 1.0, Rate::new(linear), move |t: f32| {
            let mut now = from.clone(); // at t, from 0 to 1
            now.root_mut().shift(UP * 4.0 * t * (1.0 - t));
            now
        });
    }
}

fn redraw(sc: &mut Scene) {
    let x = sc.add(ValueTracker(0.0));
    let dot = Redraw(move |cx| {
        let x = cx.value(x);
        Dot(RIGHT * x)
    });
    let dot = dot.on(sc);
    sc.play(FadeIn(dot));
    sc.play(x.anim().value(2.0).duration(2.0));
}

fn axes(sc: &mut Scene) {
    let axes = Axes()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
        .numbers()
        .labels("x", "y")
        .on(sc);
    let curve = axes.plot(|x| x * x).color(YELLOW).on(sc);
    sc.play(Create(axes));
    sc.play(Create(curve));

    sc.play(sc.camera().anim().frame(curve, 0.5));
    sc.wait(1.0);
    sc.play(sc.camera().anim().reset());
}

fn words(sc: &mut Scene) {
    let title = Text("Hello").to_edge(UP, 0.6).on(sc);
    sc.play(Write(title));

    let formula = Tex("a^2 + b^2 = c^2").on(sc);
    sc.play(Write(formula));
    let next = sc.add_hidden(Tex("c^2 = a^2 + b^2"));
    sc.play(TransformMatchingStrings(formula, next));

    sc.next_slide().notes("What to say");

    let banner = FernimBanner().on(sc);
    sc.play(Create(banner));
    sc.play(banner.anim().expand().duration(1.5));
    sc.wait(1.0);
    sc.play(Uncreate(banner));
}

#[test]
fn they_run() {
    let mut sc = Scene::new(SceneConfig::default());
    for scene in fernim::registered_scenes() {
        (scene.build)(&mut sc);
    }
    assert_eq!(sc.time(), 6.0);
    redraw(&mut sc);
    axes(&mut sc);
    words(&mut sc);

    let eye = Eye(0.5).shift(LEFT).on(&mut sc);
    sc.play(Create(eye));
    let word = Text("up").on(&mut sc);
    sc.play((Jump(eye), Jump(word)));
    let (start, end) = (sc.time() - 1.0, sc.time());
    let tl = sc.finish();
    for (t, y) in [(start, 0.0), (start + 0.5, 1.0), (end, 0.0)] {
        let eye = tl.eval_item(eye, t).unwrap();
        assert!((eye.root.center().y - y).abs() < 1e-4, "at {t}");
        let word = tl.eval_item(word, t).unwrap();
        assert!((word.root().center().y - y).abs() < 1e-3, "at {t}");
    }
}

/// Each extension has its own copy, because it is published with its folder only.
const SNIPPETS: &str = include_str!("../../editors/vscode/snippets/rust.json");

#[test]
fn both_editors_have_the_same() {
    assert_eq!(
        SNIPPETS,
        include_str!("../../editors/zed/snippets/rust.json")
    );
    let license = include_str!("../../LICENSE");
    assert_eq!(license, include_str!("../../editors/vscode/LICENSE"));
    assert_eq!(license, include_str!("../../editors/zed/LICENSE"));
}

/// What an editor leaves if nothing is changed: `${1:name}` is `name`, and so is each `$1`.
fn accepted(body: &str) -> String {
    filled(body, |_, text| text.to_owned())
}

/// The same, if what is in each stop is what `f` makes of its number and its text.
fn filled(body: &str, f: impl Fn(&str, &str) -> String) -> String {
    let mut names = std::collections::HashMap::new();
    let mut out = String::new();
    let mut rest = body;
    while let Some((before, stop)) = rest.split_once('$') {
        out += before;
        let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).count();
        if let Some(stop) = stop.strip_prefix('{') {
            let (number, after) = stop.split_at(digits(stop));
            let (text, after) = after[1..].split_once('}').expect("it is closed");
            let text = f(number, text);
            out += &text;
            let before = names.insert(number, text);
            assert!(before.is_none(), "${number} is told twice");
            rest = after;
        } else {
            let (number, after) = stop.split_at(digits(stop));
            out += match number {
                "0" => "",
                _ => names.get(number).expect("it is told before"),
            };
            rest = after;
        }
    }
    out + rest
}

#[test]
fn they_are_those_of_the_editors() {
    let trimmed = |code: &str| -> String {
        let lines = code.lines().map(str::trim).filter(|l| !l.is_empty());
        lines.map(|l| l.to_owned() + "\n").collect()
    };
    let here = trimmed(include_str!("snippets.rs"));
    let all: fernim::file::Value = SNIPPETS.parse().expect("it is JSON");
    let all = all.as_object().unwrap();
    assert_eq!(all.len(), 11);
    let guides = [
        include_str!("../../editors/README.md"),
        include_str!("../../editors/vscode/README.md"),
        include_str!("../../editors/zed/README.md"),
    ];
    for (name, snippet) in all {
        let body = snippet["body"].as_array().unwrap();
        let lines = body.iter().map(|l| l.as_str().unwrap().to_owned() + "\n");
        let code = trimmed(&accepted(&lines.collect::<String>()));
        assert!(
            here.contains(&code),
            "{name} is not in snippets.rs:\n{code}"
        );
        let prefix = snippet["prefix"].as_str().unwrap();
        for guide in guides {
            assert!(guide.contains(&format!("| `{prefix}` |")), "{prefix}");
        }
    }
}

/// With another name in a stop, the old one is nowhere.
#[test]
fn a_name_can_be_changed() {
    let all: fernim::file::Value = SNIPPETS.parse().expect("it is JSON");
    for (title, snippet) in all.as_object().unwrap() {
        let body = snippet["body"].as_array().unwrap();
        let lines: Vec<&str> = body.iter().map(|l| l.as_str().unwrap()).collect();
        let body = lines.join("\n");
        let names = std::cell::RefCell::new(Vec::new());
        let code = filled(&body, |number, text| {
            let is_name = text.chars().all(|c| c.is_alphanumeric() || c == '_');
            // one that is only there once is not a name that the rest has to follow
            if is_name && body.contains(&format!("${number}")) {
                names.borrow_mut().push(text.to_owned());
                return format!("other_{number}");
            }
            text.to_owned()
        });
        for name in names.into_inner() {
            let mut words = code.split(|c: char| !c.is_alphanumeric() && c != '_');
            assert!(words.all(|w| w != name), "{title}: `{name}` in\n{code}");
        }
    }
}
