//! Conversion tests for `SvgItem`.

use fernim_core::prelude::*;
use fernim_svg::{SvgError, SvgItem};
use std::error::Error;

const WRAP: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

fn svg(body: &str) -> String {
    format!(r#"<svg {WRAP} viewBox="0 0 100 100" width="100" height="100">{body}</svg>"#)
}

fn leaves(v: &VItem) -> Vec<&VItem> {
    v.family()
        .into_iter()
        .filter(|i| !i.points.is_empty())
        .collect()
}

#[test]
fn rect_becomes_one_leaf_with_fill() {
    let item =
        SvgItem::from_str(&svg(r##"<rect width="100" height="100" fill="#ff0000"/>"##)).unwrap();
    let root = item.root();
    let l = leaves(root);
    assert_eq!(l.len(), 1);
    let f = l[0].fill.paint.color();
    assert!((f.0 - 1.0).abs() < 1e-3 && f.1.abs() < 1e-3 && f.2.abs() < 1e-3);
    assert!((l[0].fill.opacity - 1.0).abs() < 1e-6);
    assert!(!l[0].has_stroke());
    assert!((root.height() - 2.0).abs() < 1e-3);
    assert!(root.center().length() < 1e-3);
}

#[test]
fn y_axis_is_flipped() {
    // Two shapes, one near the top and one near the bottom of the content.
    let item = SvgItem::from_str(&svg(
        r#"<rect id="top" x="40" y="0" width="20" height="10"/>
           <rect id="bot" x="40" y="90" width="20" height="10"/>"#,
    ))
    .unwrap();
    assert!(item.part("top").unwrap().center().y > 0.5);
    assert!(item.part("bot").unwrap().center().y < -0.5);
}

#[test]
fn content_bbox_sets_size_and_center() {
    // A small shape far from the origin inside a large page.
    let s = format!(
        r#"<svg {WRAP} viewBox="0 0 1000 1000"><rect x="900" y="50" width="10" height="10"/></svg>"#
    );
    let item = SvgItem::from_str(&s).unwrap();
    let r = item.root();
    assert!((r.height() - 2.0).abs() < 1e-3);
    assert!((r.width() - 2.0).abs() < 1e-3);
    assert!(r.center().length() < 1e-3);
}

#[test]
fn transforms_use_and_nested_groups() {
    // Reference rect [0,100]x[0,100] fixes the bbox: scale 2/100 = 0.02,
    // center (50, 50) in document units.
    // The used rect is x=0..4, y=0..2 (<use x="1"> shifts it to x=1..5).
    // Inner translate(5,5): x=6..10, y=5..7.
    // Outer translate(50,0) scale(2): x = 2*x + 50 = 62..70, y = 2*y = 10..14.
    // Center in the document: (66, 12); size 8 x 4.
    // World: x = (66-50)*0.02 = 0.32, y = -(12-50)*0.02 = 0.76,
    // width = 8*0.02 = 0.16, height = 4*0.02 = 0.08.
    let item = SvgItem::from_str(&svg(r##"<defs><rect id="r" width="4" height="2"/></defs>
           <rect width="100" height="100"/>
           <g transform="translate(50,0) scale(2)">
             <g transform="translate(5,5)"><use href="#r" x="1"/></g>
           </g>"##))
    .unwrap();
    let l = leaves(item.root());
    assert_eq!(l.len(), 2);
    let c = l[1].center();
    assert!((c.x - 0.32).abs() < 1e-4, "{c}");
    assert!((c.y - 0.76).abs() < 1e-4, "{c}");
    assert!((l[1].width() - 0.16).abs() < 1e-4);
    assert!((l[1].height() - 0.08).abs() < 1e-4);
}

#[test]
fn groups_become_subtrees_and_ids_map_to_paths() {
    let item = SvgItem::from_str(&svg(
        r#"<g id="a"><path id="b" d="M10 10 L50 10 L50 50 Z"/></g>"#,
    ))
    .unwrap();
    assert_eq!(item.ids()["a"], vec![0]);
    assert_eq!(item.ids()["b"], vec![0, 0]);
    let b = item.part("b").unwrap();
    assert!(!b.points.is_empty());
}

#[test]
fn fill_rule_evenodd_is_kept() {
    let item = SvgItem::from_str(&svg(
        r#"<path fill-rule="evenodd" d="M0 0H100V100H0Z M25 25H75V75H25Z"/><path d="M0 0H10V10H0Z"/>"#,
    ))
    .unwrap();
    let l = leaves(item.root());
    assert_eq!(l[0].fill.rule, FillRule::EvenOdd);
    assert_eq!(l[1].fill.rule, FillRule::NonZero);
}

#[test]
fn stroke_width_scales_with_item() {
    let s =
        svg(r##"<path d="M0 0 H100 V100 H0 Z" fill="none" stroke="#00ff00" stroke-width="2"/>"##);
    let item = SvgItem::from_str(&s).unwrap();
    let l = leaves(item.root());
    assert!(
        (l[0].stroke.width - 5.4).abs() < 1e-3,
        "{}",
        l[0].stroke.width
    );
    assert!(!l[0].has_fill());
    let big = SvgItem::from_str(&s).unwrap().height(4.0);
    let l = leaves(big.root());
    assert!((l[0].stroke.width - 10.8).abs() < 1e-3);
}

#[test]
fn width_overrides_height_keeping_aspect() {
    let s = format!(r#"<svg {WRAP} viewBox="0 0 200 100"><rect width="200" height="100"/></svg>"#);
    let item = SvgItem::from_str(&s).unwrap().width(8.0);
    assert!((item.root().width() - 8.0).abs() < 1e-3);
    assert!((item.root().height() - 4.0).abs() < 1e-3);
}

#[test]
fn group_opacity_multiplies_fill_opacity() {
    let item = SvgItem::from_str(&svg(
        r#"<g opacity="0.5"><rect width="10" height="10" fill-opacity="0.5"/></g>"#,
    ))
    .unwrap();
    let l = leaves(item.root());
    assert!((l[0].fill.opacity - 0.25).abs() < 1e-3);
}

#[test]
fn unsupported_features_are_dropped() {
    let s = svg(r##"<defs>
          <radialGradient id="g"><stop offset="0" stop-color="#0000ff"/><stop offset="1" stop-color="#ff0000"/></radialGradient>
          <clipPath id="c"><rect width="10" height="10"/></clipPath>
          <filter id="f"><feGaussianBlur stdDeviation="2"/></filter>
        </defs>
        <rect width="50" height="50" fill="url(#g)"/>
        <rect x="50" width="50" height="50" clip-path="url(#c)" filter="url(#f)"/>
        <image href="data:image/png;base64,AAAA" width="10" height="10"/>
        <text id="t" x="10" y="10" font-family="NoSuchFontXyz">hi</text>"##);
    let item = SvgItem::from_str(&s).unwrap();
    // usvg falls back to any available system font for an unknown family, so
    // the text is drawn if the machine has fonts and dropped (no node, no id)
    // if it has none. Either way it must not panic; leaves are counted
    // outside the text subtree.
    let in_text = item.part("t").map_or(0, |t| leaves(t).len());
    assert_eq!(item.ids().contains_key("t"), item.part("t").is_some());
    let all = leaves(item.root());
    // Exactly the two rects: the image produces no leaf. The clipped and
    // filtered rect is still drawn, with its full, unclipped outline.
    assert_eq!(all.len() - in_text, 2);
    let l: Vec<&VItem> = all.into_iter().take(2).collect();
    let g = l[0].fill.paint.color();
    assert!(
        g.2 > 0.9 && g.0 < 0.1,
        "a radial gradient takes the first stop: {g:?}"
    );
    assert!((l[1].width() - l[0].width()).abs() < 1e-4);
}

/// The ends and stops of the gradient that fills `v`.
fn gradient(v: &VItem) -> (Vec3, Vec3, Vec<(f32, Color)>) {
    match &v.fill.paint {
        Paint::Linear { from, to, stops } => (*from, *to, stops.to_vec()),
        p => panic!("not a gradient: {p:?}"),
    }
}

/// The part with this id of a drawing 100 units tall, where one unit of the
/// document is one of the scene.
fn part(defs: &str, shapes: &str, id: &str) -> VItem {
    // from (-50, 50) to (50, -50)
    let frame = r#"<rect width="100" height="100"/>"#;
    let text = svg(&format!("<defs>{defs}</defs>{frame}{shapes}"));
    let item = SvgItem::from_str(&text).unwrap().height(100.0);
    item.part(id).unwrap().clone()
}

/// The point of the scene where the document has `(x, y)`.
fn doc(x: f32, y: f32) -> Vec3 {
    Vec3::new(x - 50.0, 50.0 - y, 0.0)
}

#[track_caller]
fn assert_near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-2, "{a} is not {b}");
}

const STOPS: &str = r##"<stop offset="0.25" stop-color="#ff0000"/>
    <stop offset="1" stop-color="#0000ff" stop-opacity="0.5"/>"##;

#[test]
fn linear_gradients_are_kept() {
    // in the box of the shape
    let defs = format!(r#"<linearGradient id="g">{STOPS}</linearGradient>"#);
    let rect = r##"<rect id="r" x="20" y="40" width="40" height="10" fill="url(#g)" fill-opacity="0.5"/>"##;
    let v = part(&defs, rect, "r");
    let (from, to, stops) = gradient(&v);
    assert_near(from, doc(20.0, 40.0));
    assert_near(to, doc(60.0, 40.0));
    let blue = Color(0.0, 0.0, 1.0, 0.5);
    assert_eq!(stops, [(0.25, Color(1.0, 0.0, 0.0, 1.0)), (1.0, blue)]);
    assert_eq!(v.fill.opacity, 0.5);

    // in the units of the document, and moved with the shape
    let defs = format!(
        r#"<linearGradient id="g" gradientUnits="userSpaceOnUse"
            x1="10" y1="0" x2="10" y2="20" gradientTransform="translate(0 5)">{STOPS}</linearGradient>"#
    );
    let rect = r##"<g transform="translate(10 0) scale(2)">
        <rect id="r" width="10" height="30" fill="url(#g)"/></g>"##;
    let (from, to, _) = gradient(&part(&defs, rect, "r"));
    assert_near(from, doc(30.0, 10.0));
    assert_near(to, doc(30.0, 50.0));
}

#[test]
fn skewed_gradients_keep_their_stripes() {
    // The box is 4 times as wide as tall, and the gradient goes from corner to
    // corner: the stripes go along the other diagonal.
    let defs = format!(
        r#"<linearGradient id="g" x1="0" y1="0" x2="1" y2="1">{STOPS}</linearGradient>
        <linearGradient id="k" gradientUnits="userSpaceOnUse" x1="0" x2="40"
            gradientTransform="skewX(45)">{STOPS}</linearGradient>"#
    );
    let shapes = r##"<rect id="r" x="10" y="10" width="80" height="20" fill="url(#g)"/>
        <rect id="s" x="10" y="50" width="80" height="20" fill="url(#k)"/>"##;
    let position = |v: &VItem, p: Vec3| {
        let (from, to, _) = gradient(v);
        (p - from).dot(to - from) / (to - from).length_squared()
    };
    let v = part(&defs, shapes, "r");
    for (x, y, t) in [
        (10.0, 10.0, 0.0),
        (90.0, 10.0, 0.5),
        (10.0, 30.0, 0.5),
        (90.0, 30.0, 1.0),
    ] {
        let at = position(&v, doc(x, y));
        assert!((at - t).abs() < 1e-3, "{at} at ({x}, {y}), not {t}");
    }
    // the stripes lean 45 degrees: x - y is the same along them
    let v = part(&defs, shapes, "s");
    for (x, y, t) in [
        (0.0, 0.0, 0.0),
        (50.0, 50.0, 0.0),
        (90.0, 50.0, 1.0),
        (40.0, 20.0, 0.5),
    ] {
        let at = position(&v, doc(x, y));
        assert!((at - t).abs() < 1e-3, "{at} at ({x}, {y}), not {t}");
    }
}

#[test]
fn strokes_have_gradients_too() {
    let defs = format!(r#"<linearGradient id="g">{STOPS}</linearGradient>"#);
    let shape = r##"<g opacity="0.5"><rect id="r" x="20" y="40" width="40" height="10"
        fill="none" stroke="url(#g)" stroke-opacity="0.5"/></g>"##;
    let v = part(&defs, shape, "r");
    let Paint::Linear { from, to, stops } = &v.stroke.paint else {
        panic!("not a gradient: {:?}", v.stroke.paint);
    };
    assert_near(*from, doc(20.0, 40.0));
    assert_near(*to, doc(60.0, 40.0));
    // both opacities go to the stops
    assert_eq!([stops[0].1.3, stops[1].1.3], [0.25, 0.125]);
}

#[test]
fn degenerate_gradients() {
    let paint = |attributes: &str| {
        let defs = format!(r#"<linearGradient id="g" {attributes}>{STOPS}</linearGradient>"#);
        let rect = r##"<rect id="r" width="40" height="10" fill="url(#g)"/>"##;
        part(&defs, rect, "r").fill.paint
    };
    // between two equal points, the last color
    let last = Paint::Solid(Color(0.0, 0.0, 1.0, 0.5));
    assert_eq!(paint(r#"x1="0.5" x2="0.5""#), last);

    // the parser ignores a transform that has no inverse
    let down = r#"x1="0" x2="0" y1="0" y2="1""#;
    for (transform, ends) in [("scale(1 0)", down), ("scale(0)", "")] {
        let got = paint(&format!(r#"gradientTransform="{transform}" {ends}"#));
        assert!(matches!(got, Paint::Linear { .. }), "{transform}: {got:?}");
        assert_eq!(got, paint(ends), "{transform}");
    }
}

#[test]
fn a_backdrop_scales_with_the_item() {
    let mut item = SvgItem::from_str(&svg(r#"<rect width="10" height="10"/>"#)).unwrap();
    item.root_mut().backdrop(WHITE, 8.0);
    let item = item.height(4.0);
    let backdrop = item.root().children[0].backdrop.as_ref().unwrap();
    assert_eq!(backdrop.width, 16.0);
}

#[test]
fn a_backdrop_goes_to_all_the_shapes() {
    let two = r#"<g><rect width="10" height="10"/></g><circle r="3"/>"#;
    let item = SvgItem::from_str(&svg(two)).unwrap().backdrop(WHITE, 8.0);
    let halo = Some(Stroke::new(WHITE, 8.0));
    assert_eq!(leaves(item.root()).len(), 2);
    assert!(leaves(item.root()).iter().all(|v| v.backdrop == halo));
}

#[test]
fn malformed_svg_is_error() {
    assert!(matches!(SvgItem::from_str("<svg"), Err(SvgError::Parse(_))));
}

#[test]
fn missing_file_is_io_error_with_path() {
    let err = SvgItem::from_file("/definitely/not/here.svg").unwrap_err();
    match &err {
        SvgError::Io { path, .. } => assert_eq!(path.to_str(), Some("/definitely/not/here.svg")),
        other => panic!("unexpected {other:?}"),
    }
    assert!(err.source().is_some());
}

#[test]
fn empty_svg_is_ok_and_empty() {
    let item = SvgItem::from_str(&format!(r#"<svg {WRAP} width="10" height="10"/>"#)).unwrap();
    assert!(item.root().family().iter().all(|v| v.points.is_empty()));
    assert!(item.ids().is_empty());
}

#[test]
fn from_file_reads_and_converts() {
    let item = SvgItem::from_file("tests/data/triangle.svg").unwrap();
    assert_eq!(leaves(item.root()).len(), 1);
    let v: VItem = item.into();
    assert_eq!(leaves(&v).len(), 1);
}

#[test]
fn quadratic_curves_become_cubic() {
    // Anchors (10,10), (90,10) with control (50,90). The first curve's
    // handles are P0 + 2/3 (Q - P0) and P2 + 2/3 (Q - P2). The bbox is taken
    // over all points: x 10..90, y 10..63.33 (handle height, 10 + 2/3*80).
    // Scale 2 / (160/3) = 0.0375; center (50, 36.667) in document units.
    let item = SvgItem::from_str(&svg(r#"<path d="M10 10 Q50 90 90 10 Z"/>"#)).unwrap();
    let l = leaves(item.root());
    assert_eq!(l[0].points.len() % 4, 0);
    let s = 0.0375_f32;
    let w = |x: f32, y: f32| glam::Vec3::new((x - 50.0) * s, -(y - 110.0 / 3.0) * s, 0.0);
    let (p0, q, p2) = (w(10.0, 10.0), w(50.0, 90.0), w(90.0, 10.0));
    let h1 = p0 + (q - p0) * (2.0 / 3.0);
    let h2 = p2 + (q - p2) * (2.0 / 3.0);
    let pts = &l[0].points;
    for (got, want) in pts[..4].iter().zip([p0, h1, h2, p2]) {
        assert!((*got - want).length() < 1e-4, "{got} vs {want}");
    }
}

#[test]
fn parse_works_through_from_str_trait() {
    let item: SvgItem = svg(r#"<rect width="10" height="10"/>"#).parse().unwrap();
    assert_eq!(leaves(item.root()).len(), 1);
}

#[test]
fn zero_height_content_keeps_scale_one() {
    // A lone horizontal line has no height to normalize by: it keeps its
    // document size and `.height()` is a no-op.
    let item = SvgItem::from_str(&svg(
        r##"<path d="M10 50 L90 50" fill="none" stroke="#fff"/>"##,
    ))
    .unwrap();
    let w = item.root().width();
    assert!((w - 80.0).abs() < 1e-3, "{w}");
    let item = item.height(5.0);
    assert!((item.root().width() - 80.0).abs() < 1e-3);
}

#[test]
fn height_and_width_measure_the_current_tree() {
    let s = format!(r#"<svg {WRAP} viewBox="0 0 200 100"><rect width="200" height="100"/></svg>"#);
    let scaled = || {
        let mut item = SvgItem::from_str(&s).unwrap();
        item.root_mut().scale_about(2.0, ORIGIN);
        item
    };
    let h = scaled().height(4.0).root().height();
    assert!((h - 4.0).abs() < 1e-3, "{h}");
    let w = scaled().width(3.0).root().width();
    assert!((w - 3.0).abs() < 1e-3, "{w}");
}

/// Runs `f` on a thread with the 2 MB stack that Rust gives to every thread
/// but the main one.
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new().stack_size(2 << 20);
    thread.spawn(f).unwrap().join().unwrap()
}

fn nested(open: &str, close: &str, depth: usize) -> String {
    let body = r#"<rect width="10" height="10"/>"#;
    svg(&format!(
        "{}{body}{}",
        open.repeat(depth),
        close.repeat(depth)
    ))
}

#[test]
fn deep_nesting_is_an_error() {
    // Without a limit this overflows the stack, which aborts the process.
    let r = on_small_stack(|| SvgItem::from_str(&nested("<g>", "</g>", 1000)).map(|_| ()));
    assert!(matches!(r, Err(SvgError::Parse(_))), "{r:?}");
}

#[test]
fn moderate_nesting_is_fine() {
    // `opacity` keeps usvg from merging the groups.
    let open = r#"<g opacity="0.999">"#;
    let n = on_small_stack(move || {
        let item = SvgItem::from_str(&nested(open, "</g>", 200)).unwrap();
        leaves(item.root()).len()
    });
    assert_eq!(n, 1);
}

/// A named pipe tells whether anybody opened it: reading it blocks until a
/// writer shows up.
#[cfg(unix)]
#[test]
fn image_files_are_never_opened() {
    use std::sync::mpsc;
    use std::time::Duration;

    let pipe = std::env::temp_dir().join(format!("fernim-svg-{}.pipe", std::process::id()));
    let _ = std::fs::remove_file(&pipe);
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    // The first parse scans the system fonts; do not count that time.
    SvgItem::from_str(&svg("")).unwrap();

    let s = svg(&format!(
        r#"<rect width="10" height="10"/><image href="{}" width="10" height="10"/>"#,
        pipe.display()
    ));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(SvgItem::from_str(&s).map(|i| leaves(i.root()).len()));
    });
    // On failure the thread is still waiting for a writer; the process does
    // not wait for it.
    let parsed = rx.recv_timeout(Duration::from_secs(10));
    let _ = std::fs::remove_file(&pipe);
    let parsed = parsed.expect("the parser opened the file named in <image href>");
    assert_eq!(parsed.unwrap(), 1);
}
