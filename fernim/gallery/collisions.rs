//! Balls that collide, simulated step by step.
//!
//! cargo run --release -p fernim --example collisions -- -q preview

use fernim::prelude::*;

const RADIUS: f32 = 0.22;
/// Half the sides of the box where the balls are.
const BOX: Vec2 = Vec2::new(5.4, 3.3);

/// Numbers from `0` to `1` that look random and are the same in every run.
fn numbers(mut seed: u64) -> impl FnMut() -> f32 {
    move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// `n` places in the box where no ball touches another.
fn places(n: usize, random: &mut impl FnMut() -> f32) -> Vec<Vec3> {
    let mut places: Vec<Vec3> = Vec::new();
    while places.len() < n {
        let mut at = |half: f32| (random() * 2.0 - 1.0) * (half - RADIUS);
        let p = Vec3::new(at(BOX.x), at(BOX.y), 0.0);
        if places.iter().all(|q| p.distance(*q) > 2.2 * RADIUS) {
            places.push(p);
        }
    }
    places
}

/// One step: the balls move, bounce off each other and off the walls. All of them weigh the
/// same, so two that collide swap their speeds along the line between them.
fn bounce(at: &mut [Vec3], speed: &mut [Vec3], dt: f32) {
    for (p, v) in at.iter_mut().zip(speed.iter()) {
        *p += *v * dt;
    }
    for i in 0..at.len() {
        for j in 0..i {
            let away = at[i] - at[j];
            let distance = away.length();
            if distance >= 2.0 * RADIUS || distance == 0.0 {
                continue;
            }
            let normal = away / distance;
            // how fast they go away from each other; below zero, they are getting closer
            let closing = (speed[i] - speed[j]).dot(normal);
            if closing < 0.0 {
                speed[i] -= normal * closing;
                speed[j] += normal * closing;
            }
            // they are pushed back until they only touch
            let apart = normal * (RADIUS - distance / 2.0);
            at[i] += apart;
            at[j] -= apart;
        }
    }
    // the walls go last, because a ball may have been pushed into one
    let wall = Vec3::new(BOX.x - RADIUS, BOX.y - RADIUS, 0.0);
    for (p, v) in at.iter_mut().zip(speed.iter_mut()) {
        for i in 0..2 {
            if p[i].abs() > wall[i] {
                v[i] = -v[i].abs() * p[i].signum();
                p[i] = wall[i] * p[i].signum();
            }
        }
    }
}

/// From blue to red, for `t` from `0` to `1`.
fn shade(t: f32) -> Color {
    let colors = [BLUE, TEAL, GREEN, YELLOW, ORANGE, RED];
    // where `t` falls between two of the colors, and how far from the first of them
    let at = t.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
    let i = (at as usize).min(colors.len() - 2);
    colors[i].lerp(colors[i + 1], at - i as f32)
}

/// Forty balls in a box, whose colors say how fast they go. The camera follows one.
#[scene]
fn collisions(sc: &mut Scene) {
    let mut random = numbers(7);
    let mut at = places(40, &mut random);
    let mut speed: Vec<Vec3> = at
        .iter()
        .map(|_| Vec3::new(random() - 0.5, random() - 0.5, 0.0) * 6.0)
        .collect();
    let color = |v: Vec3| shade(v.length() / 6.0);

    let walls = Rectangle(2.0 * BOX.x, 2.0 * BOX.y)
        .stroke(WHITE, 4.0)
        .on(sc);
    let balls = at
        .iter()
        .zip(&speed)
        .map(|(p, v)| Dot(*p).radius(RADIUS).color(color(*v)));
    let balls = Group(balls).on(sc);
    sc.play((Create(walls), LaggedStartMap(GrowFromCenter, balls, 0.04)));

    // The closure keeps the places and the speeds, and runs four times per frame. What it does
    // is recorded, so the scene can still be seen at any instant.
    sc.substeps(4);
    sc.simulate(balls, move |balls, _, dt| {
        bounce(&mut at, &mut speed, dt);
        for ((ball, p), v) in balls.children.iter_mut().zip(&at).zip(&speed) {
            ball.move_to(*p).fill(color(*v), 1.0);
        }
    });
    sc.wait(5.0);

    let ball = sc.resolve(balls.part(&[11]));
    sc.add(ball.trace().stroke(WHITE, 6.0).last(1.2));
    let camera = sc.camera();
    // 0 is the middle of the box, and 1 the ball, wherever it is
    let to_ball = sc.add(ValueTracker(0.0));
    sc.always(camera, move |camera, cx| {
        let near = cx.value(to_ball);
        let ball = cx.at(&ball.into());
        camera.focus = camera.focus.lerp(ball, near);
    });
    sc.play((camera.anim().zoom(2.2), to_ball.anim().value(1.0)).duration(1.5));
    sc.wait(5.5);
    sc.play((camera.anim().zoom(1.0 / 2.2), to_ball.anim().value(0.0)).duration(1.5));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
