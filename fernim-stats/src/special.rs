//! The functions that the distributions need.

/// The logarithm of Γ(x), for a positive `x`: the approximation of Lanczos.
pub(crate) fn ln_gamma(x: f64) -> f64 {
    const PARTS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        let pi = std::f64::consts::PI;
        return (pi / (pi * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let sum = (PARTS.iter().enumerate().skip(1)).fold(PARTS[0], |s, (i, p)| s + p / (x + i as f64));
    let t = x + 7.5;
    0.5 * std::f64::consts::TAU.ln() + (x + 0.5) * t.ln() - t + sum.ln()
}

/// How small what is left out of a sum is.
const LEAST: f64 = 1e-16;
const MOST: usize = 10_000;

/// The part of Γ(a) that is up to `x`, from 0 to 1.
pub(crate) fn gamma_part(a: f64, x: f64) -> f64 {
    gamma_parts(a, x).0
}

/// The part of Γ(a) that is up to `x`, and what is left. Each one is exact when it is small.
pub(crate) fn gamma_parts(a: f64, x: f64) -> (f64, f64) {
    if x <= 0.0 {
        return (0.0, 1.0);
    }
    if x.is_infinite() {
        return (1.0, 0.0);
    }
    let front = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1.0 {
        let (mut term, mut sum) = (1.0 / a, 1.0 / a);
        for n in 1..MOST {
            term *= x / (a + n as f64);
            sum += term;
            if term < sum * LEAST {
                break;
            }
        }
        let part = (front * sum).min(1.0);
        (part, 1.0 - part)
    } else {
        // what is left, as a continued fraction
        let b = |n: f64| x + 2.0 * n + 1.0 - a;
        let left = fraction(b(0.0), |n| (-n * (n - a), b(n)));
        let left = (front / left).clamp(0.0, 1.0);
        (1.0 - left, left)
    }
}

/// The part of B(a, b) that is up to `x`, from 0 to 1.
pub(crate) fn beta_part(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (-x).ln_1p();
    let front = front.exp();
    let part = |a: f64, b: f64, x: f64| {
        let left = fraction(1.0, |n| {
            let m = (n / 2.0).floor();
            let up = if n % 2.0 == 0.0 {
                m * (b - m) * x / ((a + n - 1.0) * (a + n))
            } else {
                -(a + m) * (a + b + m) * x / ((a + n - 1.0) * (a + n))
            };
            (up, 1.0)
        });
        front / (a * left)
    };
    // the fraction is fast only on one side of the middle
    if x < (a + 1.0) / (a + b + 2.0) {
        part(a, b, x).clamp(0.0, 1.0)
    } else {
        (1.0 - part(b, a, 1.0 - x)).clamp(0.0, 1.0)
    }
}

/// `first + a1 / (b1 + a2 / (b2 + ..))`, by the method of Lentz.
fn fraction(first: f64, parts: impl Fn(f64) -> (f64, f64)) -> f64 {
    let away = |x: f64| if x.abs() < 1e-300 { 1e-300 } else { x };
    let mut value = away(first);
    let (mut c, mut d) = (value, 0.0);
    for n in 1..MOST {
        let (a, b) = parts(n as f64);
        d = 1.0 / away(b + a * d);
        c = away(b + a / c);
        value *= c * d;
        if (c * d - 1.0).abs() < LEAST * 10.0 {
            break;
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-12 * b.abs().max(1.0), "{a} is not {b}");
    }

    #[test]
    fn known_values() {
        near(ln_gamma(5.0), 24.0_f64.ln());
        near(ln_gamma(0.5), std::f64::consts::PI.sqrt().ln());
        near(ln_gamma(0.1), 9.513_507_698_668_732_f64.ln());
        for x in [0.1, 1.0, 1.99, 2.01, 9.0] {
            near(gamma_part(1.0, x), 1.0 - (-x).exp());
            near(gamma_part(2.0, x), 1.0 - (-x).exp() * (1.0 + x));
        }
        for x in [0.05, 0.4, 0.6, 0.95_f64] {
            near(beta_part(1.0, 3.0, x), 1.0 - (1.0 - x).powi(3));
            near(beta_part(2.0, 2.0, x), x * x * (3.0 - 2.0 * x));
            near(beta_part(2.5, 7.0, x), 1.0 - beta_part(7.0, 2.5, 1.0 - x));
        }
    }
}
