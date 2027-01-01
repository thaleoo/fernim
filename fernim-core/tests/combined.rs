//! `Union`, `Intersection`, `Difference` and `Exclusion`.

use fernim_core::prelude::*;

/// The area that the outlines go around, with holes counted out.
fn area(v: &VItem) -> f64 {
    // the integral of x dy, a polynomial of degree 5 on each curve, for which 3 places are enough
    let places = [
        (0.5 - 0.15f64.sqrt(), 5.0 / 18.0),
        (0.5, 8.0 / 18.0),
        (0.5 + 0.15f64.sqrt(), 5.0 / 18.0),
    ];
    let of_curve = |c: &[Vec3]| -> f64 {
        let x = |i: usize| f64::from(c[i].x);
        let dy = |i: usize| f64::from(c[i + 1].y) - f64::from(c[i].y);
        let part = |(t, weight): (f64, f64)| {
            let s = 1.0 - t;
            let at = s * s * s * x(0)
                + 3.0 * s * s * t * x(1)
                + 3.0 * s * t * t * x(2)
                + t * t * t * x(3);
            let up = 3.0 * (s * s * dy(0) + 2.0 * s * t * dy(1) + t * t * dy(2));
            weight * at * up
        };
        places.into_iter().map(part).sum()
    };
    v.curves().chunks_exact(4).map(of_curve).sum::<f64>().abs()
}

/// Every outline is closed, in one piece and finite.
#[track_caller]
fn sound(v: &VItem) {
    assert!(v.points.iter().all(|p| p.is_finite()));
    for range in v.subpath_ranges() {
        let points = &v.points[range];
        assert_eq!(points[0], points[points.len() - 1], "it is open");
        for (a, b) in points.chunks_exact(4).zip(points.chunks_exact(4).skip(1)) {
            assert_eq!(a[3], b[0], "it is broken");
        }
    }
}

/// The four of them, whose areas have to agree with those of `a` and `b`.
#[track_caller]
fn agree(a: &VItem, b: &VItem, near: f64) -> [f64; 4] {
    let all = [
        Union(a.clone(), b.clone()),
        Intersection(a.clone(), b.clone()),
        Difference(a.clone(), b.clone()),
        Exclusion(a.clone(), b.clone()),
    ];
    let all = all.map(|c| c.build());
    all.iter().for_each(sound);
    let areas = [0, 1, 2, 3].map(|i| area(&all[i]));
    let [union, both, only_a, one] = areas;
    let (a, b) = (area(a), area(b));
    let same = |x: f64, y: f64, what: &str| {
        assert!(
            (x - y).abs() < near,
            "{what}: {x} and {y}, of {a} and {b}: {areas:?}"
        );
    };
    same(union + both, a + b, "union and intersection");
    same(only_a + both, a, "difference");
    same(one, union - both, "exclusion");
    areas
}

#[test]
fn two_squares() {
    let (a, b) = (Square(2.0).build(), Square(2.0).shift(UR));
    let [union, both, only_a, one] = agree(&a, &b, 1e-4);
    assert!((union - 7.0).abs() < 1e-4 && (both - 1.0).abs() < 1e-4);
    assert!((only_a - 3.0).abs() < 1e-4 && (one - 6.0).abs() < 1e-4);
    // a corner is a corner, and nothing else
    assert_eq!(Union(a.clone(), b.clone()).build().points.len(), 8 * 4);
    assert_eq!(
        Intersection(a.clone(), b.clone()).build().points.len(),
        4 * 4
    );
    assert_eq!(Difference(a, b).build().points.len(), 6 * 4);
}

#[test]
fn curves_stay_curves() {
    let (a, b) = (Circle(1.0).build(), Circle(1.0).shift(RIGHT));
    let [_, both, ..] = agree(&a, &b, 1e-3);
    let lens = 2.0 * std::f64::consts::FRAC_PI_3 - 0.75f64.sqrt();
    assert!((both - lens).abs() < 1e-3, "{both} and {lens}");
    let lens = Intersection(a, b).build();
    assert!(lens.points.len() <= 12 * 4, "{} points", lens.points.len());
}

#[test]
fn edges_in_the_same_place() {
    // side by side, the edge between them goes away
    let (a, b) = (Square(2.0).build(), Square(2.0).shift(RIGHT * 2.0));
    let [union, both, ..] = agree(&a, &b, 1e-4);
    assert!((union - 8.0).abs() < 1e-4 && both < 1e-4);
    assert_eq!(Union(a.clone(), b).build().points.len(), 4 * 4);
    // the same one
    let [union, both, only_a, one] = agree(&a, &a, 1e-4);
    assert!((union - 4.0).abs() < 1e-4 && (both - 4.0).abs() < 1e-4);
    assert!(only_a < 1e-4 && one < 1e-4);
    assert!(Difference(a.clone(), a.clone()).build().points.is_empty());
    // one that shares a side and a half
    let part = Rectangle(1.0, 1.0).shift((LEFT + UP) * 0.5);
    assert_eq!(Difference(a, part).build().points.len(), 6 * 4);
    // a circle and one that was turned
    let circle = Circle(1.3).build();
    for turns in 1..12 {
        let turned = Circle(1.3).rotate(turns as f32 * 0.7);
        agree(&circle, &turned, 1e-3);
    }
    // away from the origin, with what `f32` rounds there
    for i in 0..20 {
        let far = RIGHT * (5.1 + i as f32 * 0.37) + UP * 3.3;
        let (a, b) = (Square(0.7).shift(far), Square(0.7).shift(far + RIGHT * 0.7));
        let joined = Union(a, b).build();
        assert_eq!(joined.subpath_ranges().len(), 1);
        assert!(joined.points.len() <= 6 * 4, "{}", joined.points.len());
    }
}

#[test]
fn those_that_touch_or_do_not() {
    // a point in common
    let (a, b) = (Circle(1.0).build(), Circle(1.0).shift(RIGHT * 2.0));
    agree(&a, &b, 1e-3);
    // nothing in common
    let far = Circle(1.0).shift(RIGHT * 5.0);
    let [_, both, ..] = agree(&a, &far, 1e-3);
    assert_eq!(both, 0.0);
    assert_eq!(Union(a.clone(), far).build().subpath_ranges().len(), 2);
    // one inside of the other
    let small = Circle(0.5).build();
    let [union, both, only_a, _] = agree(&a, &small, 1e-3);
    assert!((union - area(&a)).abs() < 1e-3 && (both - area(&small)).abs() < 1e-3);
    assert!((only_a - area(&a) + area(&small)).abs() < 1e-3);
}

#[test]
fn a_shape_with_nothing() {
    let (circle, nothing) = (Circle(1.0).build(), VItem::empty());
    let [union, both, only_a, _] = agree(&circle, &nothing, 1e-3);
    assert!((union - only_a).abs() < 1e-6 && both == 0.0);
    assert!(Union(nothing.clone(), nothing).build().points.is_empty());
    // a line has no inside
    let line = Line(LEFT * 3.0, RIGHT * 3.0).build();
    let cut = Difference(circle.clone(), line).build();
    assert!((area(&cut) - area(&circle)).abs() < 1e-3);
}

#[test]
fn a_group_is_all_of_its_members() {
    let two = vgroup![Square(1.0), Square(1.0).shift(RIGHT * 0.5)];
    let joined = Union(two, VItem::empty()).build();
    assert_eq!(joined.points.len(), 4 * 4);
    // one of them drawn the other way round fills as much
    let mirrored = Polygon([(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)]);
    let two = vgroup![Square(1.0), mirrored.shift(RIGHT * 0.5)];
    let joined = Union(two, VItem::empty()).build();
    assert!((area(&joined) - 1.5).abs() < 1e-4, "{}", area(&joined));
}

#[test]
fn holes_and_rules_count() {
    let ring = Annulus(1.0, 2.0).build();
    let bite = Rectangle(6.0, 0.5).build();
    agree(&ring, &bite, 1e-3);
    let cut = Difference(ring, bite).build();
    assert_eq!(cut.subpath_ranges().len(), 2);
    // a pentagram has a hole or not as its rule says
    let star = |i: usize| {
        let angle = PI / 2.0 + i as f32 * 2.0 * TAU / 5.0;
        (angle.cos(), angle.sin())
    };
    let star = Polygon((0..5).map(star)).build();
    let whole = Union(star.clone(), VItem::empty()).build();
    let mut holed = star;
    holed.fill_rule(FillRule::EvenOdd);
    let holed = Union(holed, VItem::empty()).build();
    assert_eq!(whole.points.len(), 10 * 4);
    assert!((area(&whole) - area(&Star(5, 1.0).build())).abs() < 1e-4);
    assert!(area(&holed) < area(&whole) - 0.3);
}

#[test]
fn they_go_inside_each_other() {
    let disk = Difference(Circle(2.0), Union(Rectangle(1.0, 5.0), Rectangle(5.0, 1.0)));
    let disk = disk.fill(BLUE, 1.0).stroke(WHITE, 2.0).build();
    assert_eq!(disk.subpath_ranges().len(), 4);
    assert_eq!(disk.fill.opacity, 1.0);
}

/// Numbers that look like chance, and are always the same.
struct Chance(u64);

impl Chance {
    fn next(&mut self, from: f32, to: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        from + (to - from) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
    }

    fn shape(&mut self) -> VItem {
        let size = self.next(0.3, 2.0);
        let shape = match self.next(0.0, 6.0) as usize {
            0 => Circle(size).build(),
            1 => Rectangle(size, self.next(0.3, 2.0)).build(),
            2 => Star(3 + self.next(0.0, 7.0) as usize, size).build(),
            3 => Ellipse(size, self.next(0.3, 2.0)).build(),
            4 => RoundedRectangle(size + 0.5, 1.0, 0.2).build(),
            _ => Annulus(size * 0.4, size).build(),
        };
        // half of them go by steps, so that edges and corners meet
        let step = self.next(0.0, 1.0) < 0.5;
        let round = |x: f32| if step { (x * 4.0).round() / 4.0 } else { x };
        let turn = self.next(0.0, 4.0);
        let turn = if step { turn.floor() * PI / 2.0 } else { turn };
        let to = Vec3::new(
            round(self.next(-1.5, 1.5)),
            round(self.next(-1.5, 1.5)),
            0.0,
        );
        shape.rotate(turn).shift(to)
    }
}

#[test]
fn any_two_shapes() {
    let mut chance = Chance(0x9E37_79B9_7F4A_7C15);
    for _ in 0..1500 {
        let (a, b) = (chance.shape(), chance.shape());
        agree(&a, &b, 1e-4);
    }
}

#[test]
fn what_is_far_from_the_other_does_not_move() {
    let circle = Circle(1.979).shift(Vec3::new(-0.25, -0.25, 0.0));
    let joined = Union(circle.clone(), Square(1.0).shift(UR * 1.4)).build();
    let same = |c: &[Vec3]| {
        let near = |d: &[Vec3]| c.iter().zip(d).all(|(p, q)| p.distance(*q) < 1e-5);
        circle.points.chunks_exact(4).any(near)
    };
    let kept = joined.points.chunks_exact(4).filter(|c| same(c)).count();
    assert_eq!(kept, 3);
}

#[test]
fn one_that_follows_them() {
    let mut sc = Scene::new(SceneConfig::default());
    let a = Circle(1.0).shift(LEFT * 3.0).on(&mut sc);
    let b = Square(2.0).on(&mut sc);
    let common = Redraw(move |cx| Intersection(cx.get(a).clone(), cx.get(b).clone()));
    let common = common.on(&mut sc);
    assert!(sc.get(common).points.is_empty());
    sc.play(a.anim().move_to(ORIGIN));
    assert!((sc.get(common).width() - 2.0).abs() < 1e-3);
}
