//! Images as items: their size, their pixels and what animations do with them.

use fernim_core::item::{ImageError, Kind, align_vitems};
use fernim_core::prelude::*;
use std::sync::Arc as Shared;

const PX: f32 = 8.0 / 1080.0;

fn pixels(width: u32, height: u32) -> Shared<Pixels> {
    let bytes = (0..width * height * 4).map(|i| i as u8);
    Shared::new(Pixels::from_rgba(width, height, bytes.collect()).unwrap())
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

/// The width and the height of an image in frame units.
fn size(v: &VItem) -> Vec3 {
    let (lo, hi) = v.bounding_box().expect("it has corners");
    near(lo + hi, ORIGIN);
    hi - lo
}

#[test]
fn pixels_are_four_bytes_each() {
    let two = Pixels::from_rgba(2, 1, (0..8).collect()).unwrap();
    assert_eq!((two.width(), two.height()), (2, 1));
    assert_eq!(two.rgba(), [0, 1, 2, 3, 4, 5, 6, 7]);
    for (w, h, len) in [
        (0, 1, 0),
        (1, 0, 0),
        (0, 0, 0),
        (2, 2, 15),
        (2, 2, 17),
        (1, 1, 0),
    ] {
        let bad = Pixels::from_rgba(w, h, vec![0; len]);
        assert!(matches!(bad, Err(ImageError::BadSize)), "{w}x{h}, {len}");
    }
    for (w, h) in [(8193, 1), (1, 8193), (u32::MAX, u32::MAX), (1 << 31, 2)] {
        let large = Pixels::from_rgba(w, h, Vec::new()).unwrap_err();
        let ImageError::TooLarge {
            path: None,
            width,
            height,
            max: 8192,
        } = large
        else {
            panic!("{large:?}");
        };
        assert_eq!((width, height), (w, h));
        assert!(large.to_string().contains(&format!("{w}x{h}")), "{large}");
    }
    assert!(Pixels::from_rgba(8192, 1, vec![0; 8192 * 4]).is_ok());
    // a message with thousands of numbers is of no use
    assert!(format!("{:?}", pixels(50, 50)).len() < 100);
}

#[test]
fn an_image_has_the_size_of_its_pixels() {
    let v = ImageItem::from_pixels(pixels(300, 200)).build();
    near(size(&v), Vec3::new(300.0, 200.0, 0.0) * PX);
    // as the rows go: first the upper left corner, and around
    let (x, y) = (150.0 * PX, 100.0 * PX);
    for (p, q) in v.points.iter().zip([(-x, y), (x, y), (x, -y), (-x, -y)]) {
        near(*p, Vec3::new(q.0, q.1, 0.0));
    }
    assert_eq!(v.points.len(), 4);
    assert!(v.has_fill() && !v.has_stroke());
    assert_eq!(v.fill.opacity, 1.0);
    assert!(v.curves().is_empty());
}

#[test]
fn pixels_may_be_shared_or_not() {
    let shared = pixels(3, 2);
    let own = Pixels::clone(&shared);
    let [a, b] = [ImageItem::from_pixels(own), ImageItem::from_pixels(shared)];
    assert_eq!(a.build(), b.build());
}

#[test]
fn an_image_larger_than_the_frame_fits() {
    for (w, h, want) in [
        (1920, 1080, [1920.0, 1080.0]),
        (3840, 2160, [1920.0, 1080.0]),
        (4000, 100, [1920.0, 48.0]),
        (100, 4000, [27.0, 1080.0]),
        (1921, 10, [1920.0, 10.0 * 1920.0 / 1921.0]),
    ] {
        let v = ImageItem::from_pixels(pixels(w, h)).build();
        near(size(&v), Vec3::new(want[0], want[1], 0.0) * PX);
    }
}

#[test]
fn a_side_or_both_can_be_set() {
    let image = ImageItem::from_pixels(pixels(300, 200));
    let of = |i: ImageItem| size(&i.build());
    near(of(image.clone().width(6.0)), Vec3::new(6.0, 4.0, 0.0));
    near(of(image.clone().height(6.0)), Vec3::new(9.0, 6.0, 0.0));
    for both in [
        image.clone().width(1.0).height(3.0),
        image.clone().height(3.0).width(1.0),
    ] {
        near(of(both), Vec3::new(1.0, 3.0, 0.0));
    }
    // what is asked for may be larger than the frame
    near(of(image.clone().width(30.0)), Vec3::new(30.0, 20.0, 0.0));
    assert_eq!(image.opacity(0.25).build().fill.opacity, 0.25);
}

#[test]
fn the_same_pixels_move_and_others_crossfade() {
    let shared = pixels(3, 2);
    let small = ImageItem::from_pixels(shared.clone()).width(1.0).build();
    let mut large = ImageItem::from_pixels(shared).width(3.0).build();
    large.root_mut().shift(RIGHT * 2.0);
    let (from, to) = align_vitems(&small, &large);
    assert_eq!((&from, &to), (&small, &large));
    let half = from.interpolate(&to, 0.5);
    assert!(half.children.is_empty());
    assert_eq!(half.kind, small.kind);
    near(half.center(), RIGHT);
    assert!((half.width() - 2.0).abs() < 1e-5);

    // although they have the same colors
    let other = ImageItem::from_pixels(pixels(3, 2)).width(1.0).build();
    assert_eq!(other, small);
    let (from, to) = align_vitems(&small, &other);
    let half = from.interpolate(&to, 0.5);
    let opacities = half.children.iter().map(|c| c.fill.opacity);
    assert_eq!(opacities.collect::<Vec<_>>(), [0.5, 0.5]);
}

#[test]
fn drawing_animations_fade_an_image() {
    let image = ImageItem::from_pixels(pixels(3, 2)).opacity(0.8).build();
    let quarter = |play: &dyn Fn(&mut Scene, Handle<VItem>)| {
        let mut sc = scene();
        let h = sc.add(image.clone());
        play(&mut sc, h);
        let tl = sc.finish();
        tl.eval_item(h, 0.25).unwrap()
    };
    let shown = [
        quarter(&|sc, h| sc.play(Create::new(h).rate(linear))),
        quarter(&|sc, h| sc.play(Write::new(h).rate(linear))),
        quarter(&|sc, h| sc.play(DrawBorderThenFill::new(h).rate(linear))),
        quarter(&|sc, h| sc.play(FadeIn::new(h).rate(linear))),
    ];
    for v in shown {
        assert_eq!((&v.points, &v.kind), (&image.points, &image.kind));
        assert!((v.fill.opacity - 0.2).abs() < 1e-6);
    }
    let v = quarter(&|sc, h| sc.play(Uncreate::new(h).rate(linear)));
    assert!((v.fill.opacity - 0.6).abs() < 1e-6);
}

#[test]
fn image_to_square_crossfades() {
    let mut sc = scene();
    let image = ImageItem::from_pixels(pixels(30, 20)).width(2.0);
    let mut square = Square::new(1.0).fill(RED, 1.0).build();
    square.root_mut().shift(RIGHT * 4.0);
    let a = sc.add(image);
    let b = sc.add_hidden(square.clone());
    sc.play(Transform::new(a, b).rate(linear));
    let tl = sc.finish();
    let half = tl.eval_item(a, 0.5).unwrap();
    let [gone, coming] = half.children.as_slice() else {
        panic!("{} children", half.children.len());
    };
    assert!(matches!(gone.kind, Kind::Image(_)));
    assert_eq!(coming.kind, Kind::Curves);
    assert_eq!((gone.fill.opacity, coming.fill.opacity), (0.5, 0.5));
    near(gone.center(), RIGHT * 2.0);
    near(coming.center(), RIGHT * 2.0);
    assert_eq!(tl.eval_item(a, 1.0).unwrap(), square);
}

#[test]
fn a_corner_that_is_nowhere_has_no_box() {
    let mut v = ImageItem::from_pixels(pixels(2, 2)).width(2.0).build();
    v.points[0] = Vec3::splat(f32::NAN);
    assert_eq!(size(&v), Vec3::new(2.0, 2.0, 0.0));
}

/// An image that goes from the scene to the screen is seen in the same place.
#[test]
fn an_image_stays_where_it_is_seen() {
    let mut sc = scene();
    let shared = pixels(30, 20);
    let mut tilted = ImageItem::from_pixels(shared.clone()).width(4.0).build();
    tilted.root_mut().rotate_axis(1.0, UP, ORIGIN);
    let a = sc.add(tilted.clone());
    let b = sc.add_hidden(ImageItem::from_pixels(shared).fixed());
    let cam = sc.camera();
    sc.set(cam, |c| (c.phi, c.fov) = (0.5, 0.8));
    sc.play(Transform::new(a, b));
    let frame = sc.finish().frame_at(0.0).unwrap();
    let v = &frame.items[0];
    assert_eq!(v.placement, Some(Placement::Screen));
    for (p, q) in v.points.iter().zip(&tilted.points) {
        // all of it is as near as the rest of the screen
        near(*p, frame.camera.project(*q).unwrap().with_z(0.0));
    }
}

#[cfg(feature = "images")]
mod files {
    use super::*;
    use fernim_core::item::{ImageError, Kind};
    use image::codecs::jpeg::JpegEncoder;
    use image::{DynamicImage, ExtendedColorType, ImageFormat, Rgba, RgbaImage};
    use std::error::Error;
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    /// A file that is removed when it goes out of scope.
    struct File(PathBuf);

    impl File {
        fn new(name: &str, bytes: &[u8]) -> Self {
            let id = std::process::id();
            let path = std::env::temp_dir().join(format!("fernim-image-{id}-{name}"));
            fs::write(&path, bytes).unwrap();
            Self(path)
        }

        #[track_caller]
        fn open(&self) -> Result<Shared<Pixels>, ImageError> {
            let v = ImageItem::open(&self.0)?.build();
            let Kind::Image(pixels) = v.kind else {
                panic!("{:?} is not an image", v.kind);
            };
            Ok(pixels)
        }

        /// The message of the error, which has the path.
        #[track_caller]
        fn error(&self) -> ImageError {
            let error = self.open().expect_err("it is not an image");
            let path = self.0.display().to_string();
            assert!(error.to_string().contains(&path), "{error}");
            error
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    const CORNERS: [[u8; 4]; 4] = [
        [200, 30, 30, 255],
        [30, 60, 200, 255],
        [240, 220, 40, 255],
        [30, 170, 60, 255],
    ];

    /// An image 24 by 16 with a color in each quarter, clockwise from the upper left.
    fn quarters() -> DynamicImage {
        RgbaImage::from_fn(24, 16, |x, y| {
            Rgba(
                CORNERS[match (x < 12, y < 8) {
                    (true, true) => 0,
                    (false, true) => 1,
                    (false, false) => 2,
                    (true, false) => 3,
                }],
            )
        })
        .into()
    }

    /// The colors in the middle of each quarter, in the same order.
    fn seen(p: &Pixels) -> [[u8; 4]; 4] {
        let (w, h) = (p.width() as usize, p.height() as usize);
        let at = |x: usize, y: usize| {
            let i = (y * w + x) * 4;
            [0, 1, 2, 3].map(|c| p.rgba()[i + c])
        };
        let (l, r, t, b) = (w / 4, 3 * w / 4, h / 4, 3 * h / 4);
        [at(l, t), at(r, t), at(r, b), at(l, b)]
    }

    #[track_caller]
    fn alike(a: [[u8; 4]; 4], b: [[u8; 4]; 4], most: u8) {
        let same = |(a, b): (&u8, &u8)| a.abs_diff(*b) <= most;
        let all = a.as_flattened().iter().zip(b.as_flattened()).all(same);
        assert!(all, "{a:?} is not {b:?}");
    }

    fn png(image: &DynamicImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn jpeg(image: &DynamicImage) -> Vec<u8> {
        let mut out = Vec::new();
        let image = DynamicImage::from(image.to_rgb8());
        let encoder = JpegEncoder::new_with_quality(&mut out, 95);
        image.write_with_encoder(encoder).unwrap();
        out
    }

    /// The same with the orientation that a phone would write.
    fn turned(jpeg: &[u8], orientation: u8) -> Vec<u8> {
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
        let mut out = vec![0xff, 0xd8, 0xff, 0xe1, 0, exif.len() as u8 + 2];
        out.extend(exif);
        out.extend(&jpeg[2..]);
        out
    }

    #[test]
    fn files_are_read_by_their_content() {
        for (name, bytes, most) in [
            ("a.png", png(&quarters()), 0),
            ("b.jpg", jpeg(&quarters()), 6),
            // the name says something else
            ("c.jpg", png(&quarters()), 0),
            ("d.txt", jpeg(&quarters()), 6),
            ("e", png(&quarters()), 0),
        ] {
            let pixels = File::new(name, &bytes).open().unwrap();
            assert_eq!((pixels.width(), pixels.height()), (24, 16));
            alike(seen(&pixels), CORNERS, most);
        }
    }

    #[test]
    fn other_colors_are_converted() {
        let mut clear = quarters();
        clear
            .as_mut_rgba8()
            .unwrap()
            .pixels_mut()
            .for_each(|p| p.0[3] = 100);
        let pixels = File::new("clear.png", &png(&clear)).open().unwrap();
        alike(seen(&pixels), CORNERS.map(|[r, g, b, _]| [r, g, b, 100]), 0);

        let deep = DynamicImage::from(quarters().to_rgb16());
        alike(
            seen(&File::new("deep.png", &png(&deep)).open().unwrap()),
            CORNERS,
            0,
        );
        let gray = quarters().to_luma8();
        let levels = [(4, 4), (18, 4), (18, 12), (4, 12)].map(|(x, y)| gray.get_pixel(x, y).0[0]);
        let want = levels.map(|v| [v, v, v, 255]);
        for (name, image, most) in [
            ("gray.png", DynamicImage::from(gray.clone()), 0),
            ("gray16.png", quarters().to_luma16().into(), 1),
        ] {
            alike(
                seen(&File::new(name, &png(&image)).open().unwrap()),
                want,
                most,
            );
        }
        let mut out = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut out, 95);
        encoder
            .encode(&gray, 24, 16, ExtendedColorType::L8)
            .unwrap();
        alike(seen(&File::new("gray.jpg", &out).open().unwrap()), want, 6);

        // two colors of a palette, one bit each: red and a clear blue
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 8, 2);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_palette(vec![255, 0, 0, 0, 0, 255]);
        encoder.set_trns(vec![255, 50]);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[0b0000_1111, 0b1111_0000])
            .unwrap();
        writer.finish().unwrap();
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 50]);
        let pixels = File::new("palette.png", &out).open().unwrap();
        alike(seen(&pixels), [red, blue, red, blue], 0);

        for bytes in [
            &include_bytes!("data/cmyk.jpg")[..],
            include_bytes!("data/progressive.jpg"),
        ] {
            alike(seen(&File::new("jpg", bytes).open().unwrap()), CORNERS, 6);
        }
    }

    #[test]
    fn exif_orientation_is_applied() {
        let [a, b, c, d] = CORNERS;
        // what is seen when the photo is the right way up
        let right = [
            (1, [a, b, c, d]),
            (2, [b, a, d, c]),
            (3, [c, d, a, b]),
            (4, [d, c, b, a]),
            (5, [a, d, c, b]),
            (6, [d, a, b, c]),
            (7, [c, b, a, d]),
            (8, [b, c, d, a]),
            // nothing that is known
            (0, [a, b, c, d]),
            (9, [a, b, c, d]),
        ];
        for (orientation, want) in right {
            let bytes = turned(&jpeg(&quarters()), orientation);
            let pixels = File::new(&format!("{orientation}.jpg"), &bytes)
                .open()
                .unwrap();
            let size = if (5..=8).contains(&orientation) {
                (16, 24)
            } else {
                (24, 16)
            };
            assert_eq!((pixels.width(), pixels.height()), size, "{orientation}");
            alike(seen(&pixels), want, 6);
        }
    }

    #[test]
    fn missing_damaged_and_huge_files_are_errors() {
        let nowhere = File(std::env::temp_dir().join("fernim-there-is-no-such.png"));
        let error = nowhere.error();
        assert!(matches!(error, ImageError::Read { .. }));
        assert!(error.source().is_some());
        assert!(matches!(
            ImageItem::open(std::env::temp_dir()),
            Err(ImageError::Read { .. })
        ));

        for (name, bytes) in [
            ("empty", &b""[..]),
            ("text.png", b"this is not an image"),
            ("a.gif", b"GIF89a\x01\0\x01\0\0\0\0;"),
        ] {
            let error = File::new(name, bytes).error();
            assert!(matches!(error, ImageError::Decode { .. }), "{error:?}");
        }

        // cut anywhere
        let whole = [
            ("cut.png", png(&quarters())),
            ("cut.jpg", jpeg(&quarters())),
            ("cut2.jpg", include_bytes!("data/progressive.jpg").to_vec()),
            ("cut3.jpg", include_bytes!("data/cmyk.jpg").to_vec()),
        ];
        for (name, bytes) in whole {
            // without the last bytes of a PNG nothing is missing of the image
            let end = bytes.len() - if name.ends_with("png") { 13 } else { 1 };
            for n in (0..end).step_by(7).chain([end]) {
                let error = File::new(name, &bytes[..n]).error();
                assert!(matches!(error, ImageError::Decode { .. }), "{n}: {error:?}");
            }
        }

        // the header is enough to know that they are too large
        let mut large = png(&quarters());
        for (w, h) in [(8193, 16), (24, 8193), (0x7fff_ffff, 0x7fff_ffff)] {
            large[16..20].copy_from_slice(&u32::to_be_bytes(w));
            large[20..24].copy_from_slice(&u32::to_be_bytes(h));
            let error = File::new("large.png", &large).error();
            let ImageError::TooLarge { width, height, .. } = error else {
                panic!("{error:?}");
            };
            assert_eq!((width, height), (w, h));
        }
        let mut large = jpeg(&quarters());
        let frame = large.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        large[frame + 5..frame + 9].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        let error = File::new("large.jpg", &large).error();
        assert!(matches!(
            error,
            ImageError::TooLarge {
                width: 65535,
                height: 65535,
                max: 8192,
                ..
            }
        ));
    }

    /// It may be an image or an error, but nothing else.
    #[test]
    fn a_damaged_byte_is_no_disaster() {
        for (name, bytes) in [
            ("byte.png", png(&quarters())),
            ("byte.jpg", turned(&jpeg(&quarters()), 6)),
            ("byte2.jpg", include_bytes!("data/progressive.jpg").to_vec()),
        ] {
            let mut errors = 0;
            for i in 0..bytes.len() {
                for change in [0x01, 0x80, 0xff] {
                    let mut bytes = bytes.clone();
                    bytes[i] ^= change;
                    errors += usize::from(File::new(name, &bytes).open().is_err());
                }
            }
            assert!(errors > 0, "{name}");
        }
    }

    #[test]
    fn bytes_after_the_end_do_not_matter() {
        let mut bytes = jpeg(&quarters());
        bytes.extend(b"what some phones add");
        let pixels = File::new("more.jpg", &bytes).open().unwrap();
        alike(seen(&pixels), CORNERS, 6);
    }
}
