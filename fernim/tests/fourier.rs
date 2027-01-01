//! Epicycles of a letter and of an SVG, with the names of the prelude.
#![cfg(all(feature = "fourier", feature = "text", feature = "svg"))]

use fernim::fourier::*;
use fernim::prelude::*;

/// How far the corners of the longest path of `figure` are from the curve, at most.
fn off(figure: &impl Visual, n: usize) -> f32 {
    let mut sc = Scene::new(SceneConfig::default());
    let arms = sc.add(Epicycles(figure, n).turn(1.0));
    let curve = sc.add(arms.curve());
    let curve = sc.get(curve);
    let family = figure.root().family();
    let paths = family.iter().flat_map(|v| {
        let paths = v.subpath_ranges().into_iter();
        paths.map(|range| v.points[range].to_vec())
    });
    let long = |p: &Vec<Vec3>| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
    let longest = paths.max_by(|a, b| long(a).total_cmp(&long(b))).unwrap();
    let to_curve = |p: &Vec3| {
        let ends = curve.points.iter().map(|q| p.distance(*q));
        ends.fold(f32::INFINITY, f32::min)
    };
    let corners = longest.iter().step_by(4).map(to_curve);
    corners.fold(0.0, f32::max)
}

#[test]
fn a_letter() {
    let mut pi = Text("π");
    pi.root_mut().fit_height(5.0);
    assert_eq!(fourier_series(&pi, 4).terms.len(), 4);
    let (few, many) = (off(&pi, 20), off(&pi, 1000));
    assert!(many < 0.02 && few > 5.0 * many, "{few} {many}");
}

#[test]
fn an_svg() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
        <circle cx="1" cy="1" r="1"/><path d="M2 2 L8 2 L8 8 C5 9 5 5 2 8 Z"/></svg>"#;
    let figure = SvgItem::from_str(svg).unwrap().height(4.0);
    let (few, many) = (off(&figure, 20), off(&figure, 1000));
    assert!(many < 0.02 && few > 5.0 * many, "{few} {many}");
}
