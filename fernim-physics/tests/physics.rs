//! What moves against the laws that it follows, and the light and the charges against known cases.

use fernim_core::prelude::*;
use fernim_physics::{Balls, Bench, Blocks, Bounce, Charges, Collide, Shine};

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

/// The middles of the balls, as they are drawn.
fn middles(balls: &Balls) -> Vec<Vec3> {
    let drawn = &balls.root().children[1].children;
    drawn.iter().map(VItem::center).collect()
}

#[test]
fn balls_stay_apart_and_inside() {
    for gravity in [0.0, 9.8] {
        let mut sc = Scene::new(SceneConfig::default());
        let balls = Balls(6.0, 4.0).gravity(gravity);
        let balls = balls.many(40, 0.2, 3.0, &mut Random(7)).on(&mut sc);
        let energy = sc.get(balls).energy();
        for _ in 0..40 {
            sc.play(Bounce(balls).duration(0.13));
            let now = sc.get(balls);
            assert!((now.energy() - energy).abs() < 1e-6 * energy.abs().max(1.0));
            let at = middles(now);
            for (i, p) in at.iter().enumerate() {
                assert!(p.x.abs() < 2.801 && p.y.abs() < 1.801, "{p}");
                for q in &at[i + 1..] {
                    assert!(p.distance(*q) > 0.399, "{p} {q}");
                }
            }
        }
    }
}

#[test]
fn a_ball_falls_as_it_should() {
    let mut sc = Scene::new(SceneConfig::default());
    let ball = Balls(4.0, 6.0)
        .gravity(2.0)
        .ball((0.0, 1.5), (0.5, 0.0), 0.5);
    let ball = ball.on(&mut sc);
    // it falls 4, in 2 seconds
    let hits = sc.get(ball).wall_hits(3.0);
    near(hits[0], 2.0, 1e-5);
    sc.play(Bounce(ball).duration(1.0));
    let p = middles(sc.get(ball))[0];
    near(p.x, 0.5, 1e-5);
    near(p.y, 0.5, 1e-5);
    sc.play(Bounce(ball).duration(3.0).times(1.0));
    near(middles(sc.get(ball))[0].y, 1.5, 1e-4);
}

#[test]
fn a_ball_on_the_floor_stays_there() {
    let mut sc = Scene::new(SceneConfig::default());
    let ball = Balls(8.0, 4.0)
        .gravity(9.8)
        .ball((-3.0, -1.5), (2.0, 0.0), 0.5);
    let ball = ball.on(&mut sc);
    assert!(sc.get(ball).wall_hits(3.0).is_empty());
    sc.play(Bounce(ball).duration(3.0));
    let p = middles(sc.get(ball))[0];
    near(p.x, 3.0, 1e-4);
    near(p.y, -1.5, 1e-3);
}

#[test]
fn a_box_is_moved_and_scaled_as_a_whole() {
    let mut sc = Scene::new(SceneConfig::default());
    let balls = Balls(6.0, 4.0).ball((-1.0, 0.0), (1.0, 0.0), 0.5);
    let balls = balls.scale(0.5).shift(RIGHT * 3.0).on(&mut sc);
    sc.play(Bounce(balls).duration(2.0));
    near(middles(sc.get(balls))[0].x, 3.5, 1e-4);
}

#[test]
#[should_panic(expected = "there is no room for a ball")]
fn balls_do_not_overlap() {
    let _ = Balls(6.0, 4.0)
        .ball((0.0, 0.0), (0.0, 0.0), 0.5)
        .ball((0.5, 0.0), (0.0, 0.0), 0.5);
}

#[test]
#[should_panic(expected = "fit in the box")]
fn too_many_balls() {
    let _ = Balls(2.0, 2.0).many(100, 0.4, 1.0, &mut Random(1));
}

#[test]
fn blocks_count_the_digits_of_pi() {
    for (ratio, hits) in [(1.0, 3), (100.0, 31), (1e4, 314), (1e6, 3141), (1e8, 31415)] {
        let mut sc = Scene::new(SceneConfig::default());
        let blocks = Blocks(ratio).on(&mut sc);
        sc.play(Collide(blocks).duration(500.0));
        let end = sc.get(blocks);
        assert_eq!(end.hits(), hits, "{ratio}");
        let [u, v] = end.speeds();
        assert!(
            (u * u + ratio * v * v - ratio * 2.25).abs() < 1e-7 * ratio,
            "{ratio}"
        );
        assert!(0.0 <= u && u <= v, "{ratio}");
    }
}

#[test]
fn blocks_go_on_from_where_they_were() {
    let mut sc = Scene::new(SceneConfig::default());
    let [once, twice] = [Blocks(100.0).on(&mut sc), Blocks(100.0).on(&mut sc)];
    assert_eq!(sc.get(once).hit_times(10.0).len(), 31);
    sc.play(Collide(once).duration(4.0));
    sc.play(Collide(twice).duration(2.5));
    sc.play(Collide(twice).duration(1.5));
    assert_eq!(sc.get(once).hits(), sc.get(twice).hits());
    for i in 1..3 {
        let [a, b] = [once, twice].map(|b| sc.get(b).root().children[i].center());
        assert!(a.distance(b) < 1e-4);
    }
}

/// The angle of the last part of a ray.
fn angle(bench: &Bench, ray: usize) -> f32 {
    let points = bench.ray_points(ray);
    (points[points.len() - 1] - points[points.len() - 2])
        .to_angle()
        .to_degrees()
}

#[test]
fn light_turns_as_snell_says() {
    // into a block whose side is up, at 30 degrees from what is across it
    let slab = [(0.0, -5.0), (50.0, -5.0), (50.0, 5.0), (0.0, 5.0)];
    let bench = Bench().glass(slab, 1.5).reach(1.0);
    let down = 30_f32.to_radians().tan();
    let bench = bench.ray((-1.0, down), (0.0, 0.0));
    let points = bench.ray_points(0);
    let turned = (points[2] - points[1]).to_angle().sin();
    near(turned, -0.5 / 1.5, 1e-5);

    // through both sides of a window it goes on as it came
    let window = [(0.0, -5.0), (1.0, -5.0), (1.0, 5.0), (0.0, 5.0)];
    let bench = Bench().glass(window, 1.5).ray((-1.0, down), (0.0, 0.0));
    near(angle(&bench, 0), -30.0, 1e-3);
    assert_eq!(bench.ray_points(0).len(), 4);
}

#[test]
fn a_prism_turns_light_by_the_least_when_it_goes_straight_through() {
    let height = 3_f32.sqrt();
    let prism = [(-1.0, 0.0), (1.0, 0.0), (0.0, height)];
    // in it, it goes to the right
    let come = (30.0 - 48.590_38_f32).to_radians(); // sin = 1.5 sin 30
    let hit = (-0.5, height / 2.0);
    let from = (hit.0 + come.cos() * -2.0, hit.1 + come.sin() * 2.0);
    let bench = Bench().glass(prism, 1.5).ray(from, hit);
    let points = bench.ray_points(0);
    near(points[1].y, points[2].y, 1e-4);
    near(angle(&bench, 0), come.to_degrees(), 1e-2);
}

#[test]
fn light_that_cannot_get_out_is_reflected() {
    // to the long side of a right triangle, at 45 degrees
    let corner = [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)];
    let bench = Bench().glass(corner, 1.5).ray((-1.0, 0.5), (0.0, 0.5));
    near(angle(&bench, 0), -90.0, 1e-3);
    // that of a lower index lets it go
    let bench = Bench().glass(corner, 1.3).ray((-1.0, 0.5), (0.0, 0.5));
    assert!(angle(&bench, 0).abs() < 60.0);
}

#[test]
fn a_lens_brings_light_together() {
    let bench = Bench()
        .lens((0.0, -2.0), (0.0, 2.0), 3.0)
        .screen((3.0, -3.0), (3.0, 3.0));
    let bench = bench.beam((-4.0, 1.5), (-4.0, -1.5), 5);
    for ray in 0..5 {
        let end = *bench.ray_points(ray).last().unwrap();
        assert!(end.distance(Vec2::new(3.0, 0.0)) < 1e-4, "{end}");
    }
    // from twice as far as the focus to as far on the other side, upside down
    let bench = Bench()
        .lens((0.0, -2.0), (0.0, 2.0), 1.5)
        .screen((3.0, -3.0), (3.0, 3.0));
    let bench = bench.fan((-3.0, 0.5), (0.0, -1.0), (0.0, 1.0), 4);
    for ray in 0..4 {
        let end = *bench.ray_points(ray).last().unwrap();
        assert!(end.distance(Vec2::new(3.0, -0.5)) < 1e-4, "{end}");
    }
    // one that spreads it
    let bench = Bench()
        .lens((0.0, -2.0), (0.0, 2.0), -2.0)
        .ray((-1.0, 1.0), (0.0, 1.0));
    near(angle(&bench, 0), 0.5_f32.atan().to_degrees(), 1e-3);
}

#[test]
fn mirrors_and_screens() {
    let bench = Bench()
        .mirror((0.0, -1.0), (2.0, 1.0))
        .screen((-3.0, 5.0), (3.0, 5.0));
    let bench = bench.ray((-2.0, 0.0), (0.0, 0.0));
    let points = bench.ray_points(0);
    let expected = [(-2.0, 0.0), (1.0, 0.0), (1.0, 5.0)].map(|p| Vec2::new(p.0, p.1));
    assert_eq!(points.len(), 3);
    for (p, q) in points.iter().zip(expected) {
        assert!(p.distance(q) < 1e-5, "{p} {q}");
    }
}

#[test]
fn a_drop_sends_light_back_at_42_degrees() {
    // the most that yellow light comes back turned is what is seen in the sky
    let most = (1..200).map(|i| {
        let y = i as f32 / 200.0;
        let bench = Bench().drop((0.0, 0.0), 1.0).ray((-3.0, y), (0.0, y));
        180.0 - angle(&bench, 0).abs()
    });
    near(most.fold(0.0, f32::max), 42.0, 0.3);
}

#[test]
fn white_light_comes_apart() {
    let prism = [(-1.5, -1.0), (1.5, -1.0), (0.0, 1.6)];
    let bench = Bench().glass(prism, 1.5).white((-6.0, -1.2), (-0.8, 0.2));
    let light = &bench.root().children[1].children;
    // the white part, and one for each color
    assert!(light.len() > 20);
    let ends: Vec<f32> = light[..light.len() - 1]
        .iter()
        .map(|v| v.points.last().unwrap().y)
        .collect();
    // violet, that is first, turns the most
    assert!(ends.windows(2).all(|w| w[0] < w[1]), "{ends:?}");
    let plain = Bench()
        .glass(prism, 1.5)
        .dispersion(0.0)
        .white((-6.0, -1.2), (-0.8, 0.2));
    assert_eq!(plain.root().children[1].children.len(), 1);
}

#[test]
fn light_gets_there_little_by_little() {
    let mut sc = Scene::new(SceneConfig::default());
    let bench = Bench()
        .ray((0.0, 0.0), (1.0, 0.0))
        .reach(10.0)
        .dark()
        .on(&mut sc);
    let end = |sc: &Scene, h: Handle<Bench>| {
        let light = &sc.get(h).root().children[1].children[0];
        light.points.last().map(|p| p.x)
    };
    assert_eq!(end(&sc, bench), None);
    sc.play(Shine(bench).duration(2.0));
    near(end(&sc, bench).unwrap(), 10.0, 1e-4);
    let half = sc.finish().frame_at(1.0).unwrap();
    let light = half.items.iter().filter(|v| !v.points.is_empty());
    let most = light
        .map(|v| v.points.last().unwrap().x)
        .fold(0.0, f32::max);
    near(most, 5.0, 1e-3);
}

#[test]
fn a_bench_is_moved_with_its_light() {
    let mut bench = Bench()
        .ray((0.0, 0.0), (1.0, 0.0))
        .reach(2.0)
        .scale(2.0)
        .shift(UP);
    bench = bench.mirror((1.0, -1.0), (1.0, 1.0));
    let light = &bench.root().children[1].children[0];
    let ys: Vec<f32> = light.points.iter().map(|p| p.y).collect();
    assert!(ys.iter().all(|y| (y - 1.0).abs() < 1e-5), "{ys:?}");
}

#[test]
fn lines_of_a_field_end_where_they_should() {
    let two = Charges([((-2.0, 0.0), 1.0), ((2.0, 0.0), -1.0)]);
    let lines = two.lines(12);
    assert_eq!(lines.children.len(), 12);
    let to = Vec3::new(2.0, 0.0, 0.0);
    let there = lines
        .children
        .iter()
        .filter(|v| v.points.last().unwrap().distance(to) < 0.3);
    assert!(there.count() >= 10);
    // twice as much charge, twice as many lines, and half of them go away
    let more = Charges([((-2.0, 0.0), 2.0), ((2.0, 0.0), -1.0)]).lines(24);
    let there = more
        .children
        .iter()
        .filter(|v| v.points.last().unwrap().distance(to) < 0.3);
    let there = there.count();
    assert!((9..=15).contains(&there), "{there}");
    // with more of the negative one they are drawn from where they come to it
    let less = Charges([((-2.0, 0.0), 1.0), ((2.0, 0.0), -3.0)]).lines(24);
    assert!(
        less.children
            .iter()
            .all(|v| v.points.last().unwrap().distance(to) < 0.3)
    );
    assert!(Charges([((0.0, 0.0), 0.0)]).lines(8).children.is_empty());
}

#[test]
fn field_and_potential() {
    let one = Charges([((1.0, 0.0), 2.0)]);
    let (x, y) = one.field()(3.0, 0.0);
    near(x, 0.5, 1e-6);
    near(y, 0.0, 1e-6);
    near(one.potential()(1.0, 4.0), 0.5, 1e-6);
    // after it is moved
    let one = one.shift(RIGHT);
    near(one.field()(4.0, 0.0).0, 0.5, 1e-6);

    let three = Charges([((-2.0, 0.0), 1.0), ((2.0, 0.0), -1.0), ((0.0, 2.0), 1.0)]);
    let level = three.level_through(-1.0, 0.3);
    let value = three.potential();
    let first = value(-1.0, 0.3);
    for p in level.points.iter().step_by(4) {
        near(value(p.x, p.y), first, 2e-3);
    }
    assert!(level.points[0].distance(*level.points.last().unwrap()) < 1e-4);
}

#[test]
#[should_panic(expected = "two charges at")]
fn charges_are_apart() {
    let _ = Charges([((1.0, 0.0), 2.0), ((1.0, 0.0), 1.0)]);
}

#[test]
fn a_field_outlives_its_charges() {
    let one = || Charges([((0.0, 0.0), 1.0)]);
    let (field, potential) = (one().field(), one().potential());
    near(field(1.0, 0.0).0, 1.0, 1e-5);
    near(potential(1.0, 0.0), potential(0.0, 1.0), 1e-5);
}
