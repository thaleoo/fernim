use fernim_core::math::color::*;
use fernim_core::math::consts::*;
use fernim_core::math::rate::*;
use fernim_core::math::space_ops::*;
use glam::Vec3;
use std::f32::consts::TAU;

#[test]
fn test_from_hex() {
    assert_eq!(
        Color::from_hex("#ff5733").unwrap().to_array(),
        [1.0, 0.34117648, 0.2, 1.0]
    );
}

#[test]
fn test_alpha_channel() {
    assert_eq!(
        Color::from_hex("#ff573380").unwrap().to_array(),
        [1.0, 0.34117648, 0.2, 0.5019608]
    );
}

#[test]
fn test_new_and_rgb() {
    let c = Color::new(0.5, 0.2, 0.7, 1.0);
    assert_eq!((c.0, c.1, c.2, c.3), (0.5, 0.2, 0.7, 1.0));
    assert_eq!(Color::rgb(0.1, 0.5, 0.9), Color(0.1, 0.5, 0.9, 1.0));
}

#[test]
fn test_from_hex_rgba() {
    let c = Color::from_hex("#11223344").unwrap();
    assert!((c.0 - 0.0667).abs() < 1e-4);
    assert!((c.3 - 0.2667).abs() < 1e-4);
}

#[test]
fn test_from_hsv() {
    let c = Color::from_hsv(200.0, 0.8, 0.7);
    assert!((c.0 - 0.14).abs() < 1e-2);
    assert!((c.1 - 0.513).abs() < 1e-2);
    assert!((c.2 - 0.7).abs() < 1e-2);
    assert_eq!(Color::from_hsv(0.0, 0.0, 1.0), WHITE);
    assert_eq!(Color::from_hsv(0.0, 0.0, 0.0), BLACK);
}

#[test]
fn test_to_array() {
    let c = Color::new(0.2, 0.4, 0.6, 0.8);
    assert_eq!(c.to_array(), [0.2, 0.4, 0.6, 0.8]);
}

#[test]
fn color_is_repr_c_array() {
    assert_eq!(Color(0.1, 0.2, 0.3, 0.4).to_array(), [0.1, 0.2, 0.3, 0.4]);
}

#[test]
fn gradient_endpoints_exact() {
    let g = color_gradient(&[RED, BLUE], 5, false);
    assert_eq!(g.len(), 5);
    assert_eq!(g[0], RED);
    assert_eq!(g[4], BLUE);
}

#[test]
fn gradient_multi_stop_hits_middle() {
    let g = color_gradient(&[RED, GREEN, BLUE], 3, false);
    assert_eq!(g[1], GREEN);
}

#[test]
fn rate_from_fn_and_closure() {
    assert_eq!(Rate::from(linear as fn(f32) -> f32).apply(0.3), 0.3);
    assert!((wiggle(2.0).apply(0.0)).abs() < 1e-6);
}

#[test]
fn smooth_endpoints() {
    assert_eq!(smooth(0.0), 0.0);
    assert_eq!(smooth(1.0), 1.0);
}

#[test]
fn line_intersection_axes() {
    let p = line_intersection(
        (Vec3::new(0.0, 2.0, 0.0), Vec3::new(3.0, 2.0, 0.0)),
        (Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 3.0, 0.0)),
    )
    .unwrap();
    assert!((p - Vec3::new(1.0, 2.0, 0.0)).length() < 1e-5);
}

#[test]
fn winding_number_circle() {
    let n = 64;
    let pts: Vec<Vec3> = (0..=n)
        .map(|i| {
            let a = i as f32 / n as f32 * TAU;
            Vec3::new(a.cos(), a.sin(), 0.0)
        })
        .collect();
    assert!((winding_number(&pts) - 1.0).abs() < 0.01);
}

#[test]
fn rate_default_is_smooth() {
    let r = Rate::default();
    for t in [0.0, 0.2, 0.5, 0.9, 1.0] {
        assert_eq!(r.apply(t), smooth(t));
    }
}

#[test]
fn color_lerp() {
    assert_eq!(BLACK.lerp(WHITE, 0.0), BLACK);
    assert_eq!(BLACK.lerp(WHITE, 1.0), WHITE);
    assert_eq!(BLACK.lerp(WHITE, 0.5), Color(0.5, 0.5, 0.5, 1.0));
}

#[test]
fn from_hsl_fractional_hue_regression() {
    let c = Color::from_hsl(59.5, 1.0, 0.5);
    assert!(c.0 > 0.99 && c.1 > 0.9 && c.2 < 1e-6);
    for h in [0.0, 59.5, 119.9, 180.25, 299.99, 359.99, -0.001, 720.5] {
        let c = Color::from_hsl(h, 0.7, 0.4);
        assert!([c.0, c.1, c.2].iter().all(|v| (0.0..=1.0).contains(v)));
    }
}

#[test]
fn hsl_gradient() {
    let g = color_gradient(&[RED, BLUE], 7, true);
    assert_eq!(g.len(), 7);
    assert!(g.iter().all(|c| c.to_array().iter().all(|v| v.is_finite())));
}

#[test]
fn hex_valid_and_invalid() {
    assert_eq!(Color::from_hex("#f00").unwrap(), Color(1.0, 0.0, 0.0, 1.0));
    assert_eq!(
        Color::from_hex("00ff00").unwrap(),
        Color(0.0, 1.0, 0.0, 1.0)
    );
    assert_eq!(Color::from_hex("#0000ff00").unwrap().3, 0.0);
    for bad in [
        "", "#", "#12", "#12345", "#1234567", "#gggggg", "#ff00ff0", "ñññ",
    ] {
        assert!(Color::from_hex(bad).is_err(), "{bad}");
    }
    assert!(!ColorParseError.to_string().is_empty());
}

type RateFn = fn(f32) -> f32;

const EASES: [[RateFn; 3]; 3] = [
    [ease_in_quint, ease_out_quint, ease_in_out_quint],
    [ease_in_elastic, ease_out_elastic, ease_in_out_elastic],
    [ease_in_bounce, ease_out_bounce, ease_in_out_bounce],
];

#[test]
fn new_eases_have_exact_ends() {
    for f in EASES.into_iter().flatten() {
        for (t, want) in [(-1.0, 0.0), (0.0, 0.0), (1.0, 1.0), (2.0, 1.0)] {
            assert_eq!(f(t), want);
        }
        for i in 0..=1000 {
            assert!(f(i as f32 / 1000.0).is_finite());
        }
    }
}

#[test]
fn new_eases_are_symmetric() {
    for [ease_in, ease_out, both] in EASES {
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            assert!((ease_out(t) - (1.0 - ease_in(1.0 - t))).abs() < 1e-5);
            assert!((both(t) - (1.0 - both(1.0 - t))).abs() < 1e-5);
        }
    }
}

/// Computed apart, in double precision, from the code of easings.net.
#[test]
fn new_eases_are_those_of_easings_net() {
    // at 0.1, 0.25, 0.4, 0.7 and 0.9
    let want = [
        [
            [1e-05, 0.0009766, 0.01024, 0.16807, 0.59049],
            [0.40951, 0.7626953, 0.92224, 0.99757, 0.99999],
            [0.00016, 0.015625, 0.16384, 0.96112, 0.99984],
        ],
        [
            [0.0019531, -0.0055243, 0.015625, 0.125, -0.25],
            [1.25, 0.9116117, 1.03125, 1.0039062, 0.9980469],
            [0.0003392, 0.0119694, -0.1174616, 0.9760611, 0.9996608],
        ],
        [
            [0.011875, 0.0273438, 0.2275, 0.319375, 0.924375],
            [0.075625, 0.4726562, 0.91, 0.930625, 0.988125],
            [0.03, 0.1171875, 0.34875, 0.955, 0.97],
        ],
    ];
    for (kind, (fs, want)) in EASES.into_iter().zip(want).enumerate() {
        for (i, (f, want)) in fs.into_iter().zip(want).enumerate() {
            for (t, want) in [0.1, 0.25, 0.4, 0.7, 0.9].into_iter().zip(want) {
                assert!((f(t) - want).abs() < 2e-6, "{kind} {i} at {t}: {}", f(t));
            }
        }
    }
}

#[test]
fn hues_go_the_short_way() {
    // a rose is from 0 to 360 too
    let (hue, ..) = Color(1.0, 0.0, 0.5, 1.0).to_hsl();
    assert!((hue - 330.0).abs() < 1e-3, "{hue}");
    let blue = Color(0.0, 0.0, 1.0, 1.0);
    for ends in [
        [blue, Color(1.0, 0.0, 0.5, 1.0)],
        [Color(1.0, 0.0, 0.5, 1.0), blue],
    ] {
        let all = color_gradient(&ends, 9, true);
        // it goes through purple, and not through green
        assert!(all.iter().all(|c| c.1 < 1e-3), "{all:?}");
    }
}

#[test]
fn a_squish_in_no_time_jumps() {
    let rate = squish(linear, 0.5, 0.5);
    assert_eq!(
        [0.0, 0.4, 0.6, 1.0].map(|t| rate.apply(t)),
        [0.0, 0.0, 1.0, 1.0]
    );
}
