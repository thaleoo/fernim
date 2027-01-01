//! An image as a paint.

use fernim_core::item::{Kind, MeshError, MeshTopology};
use fernim_core::prelude::*;

/// An image of these pixels in a row.
fn image(colors: &[[u8; 4]]) -> ImageItem {
    let pixels = Pixels::from_rgba(colors.len() as u32, 1, colors.concat()).unwrap();
    ImageItem::from_pixels(pixels)
}

const RED_PIXEL: [u8; 4] = [255, 0, 0, 255];
const BLUE_PIXEL: [u8; 4] = [0, 0, 255, 255];
const PURPLE: Color = Color(0.5, 0.0, 0.5, 1.0);

fn topology(v: &VItem) -> &MeshTopology {
    match &v.kind {
        Kind::Mesh(topology) => topology,
        kind => panic!("{kind:?} is not a mesh"),
    }
}

/// The parts of a paint that is made of images: how much of the whole each one is, its opacity,
/// and how much is color.
fn parts(paint: &Paint) -> (Vec<(f32, f32)>, f32) {
    let Paint::Image(picture) = paint else {
        panic!("{paint:?} has no image");
    };
    let layers = picture.layers().iter().map(|l| (l.part, l.alpha));
    (layers.collect(), picture.color().map_or(0.0, |c| c.1))
}

#[test]
fn it_goes_where_a_paint_does() {
    let red = image(&[RED_PIXEL, BLUE_PIXEL]);
    let paint = Paint::from(red.clone());
    assert_eq!(paint.color(), PURPLE);
    assert!(paint.is_visible());
    assert!(!Paint::from(red.clone().opacity(0.0)).is_visible());
    assert!(!Paint::from(image(&[[9, 9, 9, 0]]).opacity(0.0)).is_visible());
    let ball = Sphere(1.0).fill(red.clone(), 0.5).build();
    assert_eq!((&ball.fill.paint, ball.fill.opacity), (&paint, 0.5));
    // the mean color does not count what is not seen
    let mean = Paint::from(image(&[RED_PIXEL, [0, 255, 0, 0]])).color();
    assert_eq!(mean, Color(1.0, 0.0, 0.0, 0.5));
    let mut half = paint.clone();
    half.scale_alpha(0.5);
    assert_eq!(half, red.opacity(0.5).into());
}

#[test]
fn each_vertex_has_a_place() {
    let ball = Sphere(1.0).resolution(4, 2).build();
    let places: Vec<_> = (0..15)
        .map(|i| topology(&ball).image_place(i).unwrap())
        .collect();
    assert_eq!(places[..2], [(0.0, 1.0), (0.25, 1.0)]);
    assert_eq!((places[7], places[14]), ((0.5, 0.5), (1.0, 0.0)));
    // the north is at `OUT`
    assert!(ball.points[14].distance(OUT) < 1e-6);
    // a chessboard has them twice
    let board = Sphere(1.0)
        .resolution(4, 2)
        .checkerboard([RED, BLUE])
        .build();
    assert_eq!(topology(&board).image_place(15 + 7), Some((0.5, 0.5)));
    // the caps have what is at the edge
    let can = Cylinder(1.0, 2.0).resolution(4, 8).build();
    let row = |j: usize| topology(&can).image_place(5 * j).unwrap().1;
    let rows: Vec<f32> = (0..9).map(row).collect();
    assert_eq!(rows, [1.0, 1.0, 1.0, 0.75, 0.5, 0.25, 0.0, 0.0, 0.0]);
    // whatever cells its surface gets later
    for n in 1..4 {
        let few = Cylinder(1.0, 2.0).surface().resolution(3, n).build();
        assert!((0..4 * (n + 1)).all(|i| topology(&few).image_place(i).is_some()));
    }
    assert!(!topology(&Arrow3D(ORIGIN, OUT).build()).has_image_places());
}

#[test]
fn a_mesh_of_ones_own_says_its_places() {
    let triangle = MeshTopology::new(3, vec![[0, 1, 2]]).unwrap();
    assert_eq!(triangle.image_place(0), None);
    let error = triangle.clone().with_image_places(vec![(0.0, 0.0)]);
    let error = error.unwrap_err();
    assert!(matches!(
        error,
        MeshError::WrongPlaces {
            places: 1,
            vertices: 3
        }
    ));
    let places = vec![(0.0, 1.0), (1.0, 1.0), (0.5, 0.0)];
    let triangle = triangle.with_image_places(places).unwrap();
    assert_eq!(triangle.image_place(2), Some((0.5, 0.0)));
}

#[test]
fn one_turns_into_another() {
    let (a, b) = (image(&[RED_PIXEL]), image(&[BLUE_PIXEL]));
    let [from, to] = [&a, &b].map(|image| Paint::from(image.clone()));
    assert_eq!(from.lerp(&to, 0.0), from);
    assert_eq!(from.lerp(&to, 1.0), to);
    let some = from.lerp(&to, 0.25);
    assert_eq!(parts(&some), (vec![(0.75, 1.0), (0.25, 1.0)], 0.0));
    assert_eq!(some.color(), Color(0.75, 0.0, 0.25, 1.0));
    // the same one only changes its opacity
    let faint = Paint::from(a.clone().opacity(0.5));
    assert_eq!(from.lerp(&faint, 0.5), a.opacity(0.75).into());
    // with a color, from either side
    let color = Paint::from(BLUE);
    assert_eq!(parts(&from.lerp(&color, 0.25)), (vec![(0.75, 1.0)], 0.25));
    assert_eq!(parts(&color.lerp(&from, 0.25)), (vec![(0.25, 1.0)], 0.75));
    // from halfway to something else, without a jump
    let third = Paint::from(image(&[[0, 255, 0, 255]]));
    let start = some.lerp(&third, 1e-6);
    let (parts, _) = parts(&start);
    assert_eq!(parts.len(), 2);
    assert!((parts[0].0 - 0.75).abs() < 1e-4, "{parts:?}");
    let end = some.lerp(&third, 0.999).color();
    assert!(end.1 > 0.95, "{end:?}");
}

#[test]
fn a_gradient_on_the_way_moves_with_the_item() {
    let from = Paint::from(image(&[RED_PIXEL]));
    let gradient = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    let v = Sphere(1.0).fill(from.lerp(&gradient, 0.5), 1.0).shift(UP);
    let Paint::Image(picture) = &v.fill.paint else {
        panic!("it has an image");
    };
    let moved = Paint::gradient(UL, UR, [RED, BLUE]);
    assert_eq!(picture.color(), Some((&moved, 0.5)));
}

#[test]
fn what_is_shown_goes_on() {
    let mut sc = Scene::new(SceneConfig::default());
    let paint = Paint::from(image(&[RED_PIXEL, BLUE_PIXEL]));
    let ball = sc.add_hidden(Sphere(1.0).fill(paint.clone(), 1.0));
    sc.play(Create(ball));
    sc.play(Indicate(ball));
    sc.play(ball.anim().opacity(0.5));
    sc.play(ball.anim().fill(RED, 1.0));
    let tl = sc.finish();
    let at = |t: f32| tl.frame_at(t).unwrap().items[0].clone();
    assert_eq!(at(0.5).fill.paint, paint);
    // it goes to yellow and comes back, as opaque as it was
    let bright = at(1.5).fill.paint;
    assert_eq!(bright.color().3, 1.0);
    assert!(bright.color().1 > 0.5, "{bright:?}");
    assert_eq!(at(2.0).fill.paint, paint);
    assert_eq!(at(3.0).fill.opacity, 0.5);
    assert_eq!(at(4.0).fill.paint, RED.into());
}

#[test]
fn dots_have_the_colors_of_their_places() {
    let colors = image(&[RED_PIXEL, BLUE_PIXEL]);
    let sheet = Surface(|u, v| Vec3::new(u, v, 0.0)).resolution(2, 1);
    let dots = sheet.fill(colors, 1.0).dots();
    let [red, blue] = [Color::rgb(1.0, 0.0, 0.0), Color::rgb(0.0, 0.0, 1.0)];
    let row = [red, PURPLE, blue];
    assert_eq!(dots.fill.paint, Paint::per_point([row, row].concat()));
}
