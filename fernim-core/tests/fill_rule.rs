use fernim_core::prelude::*;

/// Whether the fill of `v` covers `(x, y)`: casts a ray to the right against
/// the flattened contours and applies `v.fill.rule`.
fn filled(v: &VItem, x: f32, y: f32) -> bool {
    const STEPS: usize = 16;
    let mut winding = 0;
    for range in v.subpath_ranges() {
        let mut line = Vec::new();
        for c in v.points[range].chunks_exact(4) {
            line.extend((0..STEPS).map(|i| {
                let t = i as f32 / STEPS as f32;
                let u = 1.0 - t;
                c[0] * (u * u * u)
                    + c[1] * (3.0 * u * u * t)
                    + c[2] * (3.0 * u * t * t)
                    + c[3] * (t * t * t)
            }));
        }
        for (i, a) in line.iter().enumerate() {
            let b = line[(i + 1) % line.len()];
            if (a.y > y) != (b.y > y) && a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y) > x {
                winding += if b.y > a.y { 1 } else { -1 };
            }
        }
    }
    match v.fill.rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}

#[test]
fn default_is_nonzero() {
    assert_eq!(VItem::empty().fill.rule, FillRule::NonZero);
    assert_eq!(FillRule::default(), FillRule::NonZero);
}

#[test]
fn setter_chains() {
    let mut v = VItem::empty();
    v.fill_rule(FillRule::EvenOdd).fill(RED, 1.0);
    assert_eq!(v.fill.rule, FillRule::EvenOdd);
}

#[test]
fn annulus_hole_does_not_need_even_odd() {
    let ring = Annulus::new(1.0, 2.0).build();
    assert_eq!(ring.fill.rule, FillRule::NonZero);
    assert!(!filled(&ring, 0.01, 0.02), "the hole is empty");
    assert!(filled(&ring, 1.5, 0.02), "the ring is filled");
    assert!(!filled(&ring, 2.5, 0.02));
}

#[test]
fn annulus_hole_closes_gradually() {
    // The interpolated item takes the target's rule at once, so the hole must
    // not depend on it.
    let play = |ring_first: bool| {
        let mut sc = Scene::new(SceneConfig::default());
        let ring = VItem::from(Annulus::new(1.0, 2.0).fill(BLUE, 1.0));
        let disc = VItem::from(Circle::new(2.0).fill(BLUE, 1.0));
        let (a, b) = if ring_first {
            (ring, disc)
        } else {
            (disc, ring)
        };
        let a = sc.add(a);
        let b = sc.add_hidden(b);
        sc.play(Transform::new(a, b).rate(linear));
        let tl = sc.finish();
        move |t: f32| filled(&tl.eval_item(a, t).unwrap(), 0.01, 0.02)
    };
    let closing = play(true);
    assert!(!closing(0.0));
    assert!(!closing(0.05), "the hole closed on the first frames");
    assert!(!closing(0.2));
    assert!(closing(1.0));
    let opening = play(false);
    assert!(opening(0.0));
    assert!(!opening(0.95) && !opening(1.0));
}

#[test]
fn interpolate_takes_target_rule_after_start() {
    let a: VItem = Square::new(1.0).into();
    let mut b = a.clone();
    b.fill_rule(FillRule::EvenOdd);
    assert_eq!(a.interpolate(&b, 0.0).fill.rule, FillRule::NonZero);
    assert_eq!(a.interpolate(&b, 0.5).fill.rule, FillRule::EvenOdd);
    assert_eq!(a.interpolate(&b, 1.0).fill.rule, FillRule::EvenOdd);
}
