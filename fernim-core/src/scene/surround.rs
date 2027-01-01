//! [`Surround`]: what a [`Brace`] or a [`SurroundingRectangle`] goes around, and [`Outline`],
//! where that is.
//!
//! [`Brace`]: struct@crate::item::Brace
//! [`SurroundingRectangle`]: struct@crate::item::SurroundingRectangle

use std::fmt;
use std::sync::Arc;

use super::around::places;
use super::{Around, Camera, Follow, IntoTarget, Scene, Target};
use crate::coords::{CoordPoint, Place};
use crate::item::{IntoItem, Placed, Point, VItem, Visual, members};
use crate::timeline::Handle;
use glam::Vec3;

/// What a [`Brace`](struct@crate::item::Brace) or a
/// [`SurroundingRectangle`](struct@crate::item::SurroundingRectangle) goes around.
///
/// - A `&` of an item or a builder, or a point: `(x, y)` or a [`Vec3`]. It is measured now, so
///   the result is an item as any other.
/// - What is in a scene: a [`Handle`], a [`Target`] such as `g.part(&[1])` or
///   `formula.select("x")`, coordinates such as `axes.at(2.0, 1.0)`, or a [`struct@Follow`]. It
///   is measured when the result is added to the scene.
/// - Several at once, for what goes around all of them: an array or a `Vec` of any of these,
///   or a tuple of 2 to 12, which can be of different kinds. A tuple is measured when the
///   result is added.
///
/// What is kept of it, [`Kept`](Self::Kept), is the handle or the coordinates themselves, and
/// not a function that finds them.
///
/// It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "nothing can go around `{Self}`",
    label = "expected a handle, a part, a `&` of an item, a point, or several of them",
    note = "for an item that is not in the scene, write `&item`",
    note = "for several, use a tuple of 2 to 12, an array or a `Vec`"
)]
pub trait Surround: Sealed {
    /// What is kept: an [`Outline`] if it is measured now, or else where to look.
    type Kept: Clone + fmt::Debug + Send + Sync + 'static;
    /// Measures it, if that can be done without a scene.
    fn keep(self) -> Self::Kept;
}

/// What is looked up in a scene to go around it: see [`Surround::Kept`].
///
/// It cannot be implemented outside this crate.
pub trait InScene: Find {}

/// Where something is, for what goes around it: it is measured and does not change.
#[derive(Clone)]
pub struct Outline {
    places: Arc<[(Vec3, Placed)]>,
    /// The highest of what is measured. A point has none.
    z_index: Option<i32>,
    /// The camera then, if it is in a scene. What is not flat is surrounded as it is seen.
    camera: Option<Camera>,
}

impl Outline {
    fn new(members: &[(VItem, Placed)], camera: Option<Camera>) -> Self {
        Self {
            places: places(members).into(),
            z_index: members.iter().map(|(v, _)| v.z_index).max(),
            camera,
        }
    }

    fn point(p: Vec3, placed: Placed, camera: Option<Camera>) -> Self {
        Self {
            places: p.is_finite().then_some((p, placed)).into_iter().collect(),
            z_index: None,
            camera,
        }
    }

    /// That of all of them.
    fn of_all(all: Vec<Self>) -> Self {
        Self {
            places: all.iter().flat_map(|o| o.places.iter().copied()).collect(),
            z_index: all.iter().filter_map(|o| o.z_index).max(),
            camera: all.iter().find_map(|o| o.camera),
        }
    }

    pub(crate) fn around(&self) -> Option<Around> {
        Around::on_plane_of(&self.places, &self.camera.unwrap_or_default())
    }

    pub(crate) fn z_index(&self) -> i32 {
        self.z_index.unwrap_or(0)
    }
}

impl fmt::Debug for Outline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Outline(..)")
    }
}

mod sealed {
    use super::*;

    /// Keeps [`Surround`] for the types of this module.
    pub trait Sealed {}

    /// Finds where something of a scene is.
    pub trait Find: Clone + fmt::Debug + Send + Sync + 'static {
        #[doc(hidden)]
        fn find(&self, scene: &mut Scene) -> Outline;
    }

    /// What is kept of several that are of the same kind.
    pub trait Together: Sized {
        type All: Clone + fmt::Debug + Send + Sync + 'static;
        fn together(all: Vec<Self>) -> Self::All;
    }
}
use sealed::{Find, Sealed, Together};

// What is measured at once

impl Find for Outline {
    fn find(&self, _: &mut Scene) -> Outline {
        self.clone()
    }
}

impl Together for Outline {
    type All = Outline;
    fn together(all: Vec<Self>) -> Outline {
        Outline::of_all(all)
    }
}

macro_rules! points {
    ($($t:ty),+) => {$(
        impl Sealed for $t {}
        impl Surround for $t {
            type Kept = Outline;
            fn keep(self) -> Outline {
                Outline::point(Point::from(self).0, Placed::World, None)
            }
        }
    )+};
}
points!(Point, Vec3, (f32, f32));

impl<T: IntoItem<Item: Visual> + Clone> Sealed for &T {}
impl<T: IntoItem<Item: Visual> + Clone> Surround for &T {
    type Kept = Outline;
    fn keep(self) -> Outline {
        let item = self.clone().into_item();
        let family = members(item.root(), Placed::World);
        let family: Vec<(VItem, Placed)> = family.into_iter().map(|(v, p)| (bare(v), p)).collect();
        Outline::new(&family, None)
    }
}

/// `v` without its children and its style, which are not measured.
fn bare(v: &VItem) -> VItem {
    VItem {
        kind: v.kind.clone(),
        points: v.points.clone(),
        subpath_starts: v.subpath_starts.clone(),
        z_index: v.z_index,
        ..VItem::empty()
    }
}

// What is looked up in the scene

impl<T: Visual> Find for Handle<T> {
    fn find(&self, scene: &mut Scene) -> Outline {
        scene.timeline.check_handle(*self);
        scene.look_now(|cx| Outline::new(&cx.family(*self), Some(cx.camera())))
    }
}

impl<T: Visual> Find for Target<T> {
    fn find(&self, scene: &mut Scene) -> Outline {
        scene.resolve(self).find(scene)
    }
}

impl Find for CoordPoint {
    fn find(&self, scene: &mut Scene) -> Outline {
        scene.look_now(|cx| {
            let place = Place::from(*self);
            cx.check_place(&place);
            let (p, placed) = cx.place(&place).unwrap_or((Vec3::NAN, Placed::World));
            Outline::point(p, placed, Some(cx.camera()))
        })
    }
}

impl Find for Follow {
    fn find(&self, scene: &mut Scene) -> Outline {
        scene.look_now(|cx| Outline::point(cx.at(self), Placed::World, Some(cx.camera())))
    }
}

/// What is kept as it is, given by itself or as a `&`.
macro_rules! kept {
    ($([$($g:tt)*] $from:ty => $t:ty, $keep:expr;)+) => {$(
        impl<$($g)*> Sealed for $from {}
        impl<$($g)*> Surround for $from {
            type Kept = $t;
            fn keep(self) -> $t {
                $keep(self)
            }
        }
    )+};
}
kept! {
    [T: Visual] Handle<T> => Handle<T>, |h| h;
    [T: Visual] &Handle<T> => Handle<T>, |h: &Handle<T>| *h;
    [T: Visual] Target<T> => Target<T>, |t| t;
    [T: Visual] &Target<T> => Target<T>, |t: &Target<T>| t.into_target();
    [] CoordPoint => CoordPoint, |p| p;
    [] Follow => Follow, |f| f;
    [] &Follow => Follow, |f: &Follow| f.clone();
}

macro_rules! in_scene {
    ($([$($g:tt)*] $t:ty;)+) => {$(
        impl<$($g)*> InScene for $t {}
        impl<$($g)*> Together for $t {
            type All = Vec<Self>;
            fn together(all: Vec<Self>) -> Vec<Self> {
                all
            }
        }
    )+};
}
in_scene! {
    [T: Visual] Handle<T>;
    [T: Visual] Target<T>;
    [] CoordPoint;
    [] Follow;
}

// Several

impl<P: Surround<Kept: Together>, const N: usize> Sealed for [P; N] {}
impl<P: Surround<Kept: Together>, const N: usize> Surround for [P; N] {
    type Kept = <P::Kept as Together>::All;
    fn keep(self) -> Self::Kept {
        Together::together(self.into_iter().map(P::keep).collect())
    }
}

impl<P: Surround<Kept: Together>> Sealed for Vec<P> {}
impl<P: Surround<Kept: Together>> Surround for Vec<P> {
    type Kept = <P::Kept as Together>::All;
    fn keep(self) -> Self::Kept {
        Together::together(self.into_iter().map(P::keep).collect())
    }
}

impl<F: InScene> Find for Vec<F> {
    fn find(&self, scene: &mut Scene) -> Outline {
        Outline::of_all(self.iter().map(|f| f.find(scene)).collect())
    }
}
impl<F: InScene> InScene for Vec<F> {}

macro_rules! surround_all {
    ($($name:ident),+) => {
        impl<$($name: Surround<Kept: Find>),+> Sealed for ($($name,)+) {}

        impl<$($name: Surround<Kept: Find>),+> Surround for ($($name,)+) {
            type Kept = ($($name::Kept,)+);
            fn keep(self) -> Self::Kept {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                ($($name.keep(),)+)
            }
        }

        impl<$($name: Find),+> Find for ($($name,)+) {
            fn find(&self, scene: &mut Scene) -> Outline {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                Outline::of_all(vec![$($name.find(scene)),+])
            }
        }

        impl<$($name: Find),+> InScene for ($($name,)+) {}
    };
}

crate::short::tuples!(surround_all);
