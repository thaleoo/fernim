//! [`Near`]: what an item can be placed next to; [`Edge`], where that is; and [`Beside`],
//! the item until it is added if that is in a scene.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use super::{Addable, Follow, IntoTarget, Scene, Target};
use crate::coords::{CoordPoint, Place, PlaceKind};
#[cfg(doc)]
use crate::item::ItemExt;
use crate::item::ext::{Step, edited};
use crate::item::{IntoItem, Point, Visual};
use crate::math::complex::Complex;
use crate::timeline::Handle;
use glam::Vec3;

/// What [`ItemExt::next_to`] places an item next to, [`ItemExt::align_to`] aligns it with and
/// [`ItemExt::move_to`] takes it to, by its center.
///
/// - A point, `(x, y)`, `(x, y, z)`, a [`Vec3`], a [`Complex`] or a [`Point`], or a `&` of an item
///   or a builder. It gives the item, already in its place.
/// - What is in a scene: a [`Handle`], a [`Target`] such as `g.part(&[1])`, a `&` of
///   either, a [`CoordPoint`] such as `axes.at(2.0, 1.0)`, or a [`struct@Follow`] or a `&` of
///   one. It gives a [`Beside`], which is placed when it is added.
///
/// It cannot be implemented outside this crate.
pub trait Near: Sealed {
    /// What becomes of an `I` that is placed next to it.
    type Out<I: IntoItem<Item: Visual>>;
    /// Places `item`.
    #[doc(hidden)]
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Self::Out<I>;
    /// Its edges, to be found later: see [`Edge`].
    fn edges(self) -> Edge;
    /// Its center, for an animation.
    #[doc(hidden)]
    fn place(self) -> Place
    where
        Self: Sized,
    {
        Place(PlaceKind::Found(self.edges(), None))
    }
}

/// Where an item goes with respect to another thing.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Side {
    /// On its side towards a direction, at a distance.
    Next(Vec3, f32),
    /// With the edges of both towards a direction in a line.
    Aligned(Vec3),
    /// With the center of both in the same place.
    Center,
}

impl Side {
    fn direction(self) -> Vec3 {
        match self {
            Self::Next(direction, _) | Self::Aligned(direction) => direction,
            Self::Center => Vec3::ZERO,
        }
    }

    /// What takes an item there, if the edge of the other thing is `p`.
    fn step(self, p: Vec3) -> Step {
        match self {
            Self::Next(direction, buff) => Step::NextTo(p, direction, buff),
            Self::Aligned(direction) => Step::AlignTo(p, direction),
            Self::Center => Step::MoveTo(p),
        }
    }
}

mod sealed {
    use super::*;

    /// Keeps [`Near`] for the types of this module.
    pub trait Sealed {}

    impl Sealed for Point {}
    impl Sealed for Vec3 {}
    impl Sealed for (f32, f32) {}
    impl Sealed for (f32, f32, f32) {}
    impl Sealed for Complex {}
    impl<T: IntoItem<Item: Visual> + Clone> Sealed for &T {}
    impl<T: Visual> Sealed for Target<T> {}
    impl<T: Visual> Sealed for &Target<T> {}
    impl<T: Visual> Sealed for Handle<T> {}
    impl<T: Visual> Sealed for &Handle<T> {}
    impl Sealed for CoordPoint {}
    impl Sealed for Follow {}
    impl Sealed for &Follow {}
}
use sealed::Sealed;

impl Near for Point {
    type Out<I: IntoItem<Item: Visual>> = I::Item;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> I::Item {
        edited(item, side.step(self.0))
    }
    fn edges(self) -> Edge {
        Edge::new(move |_, _| self.0).is(self)
    }
    fn place(self) -> Place {
        Place(PlaceKind::Point(self.0))
    }
}

/// What is a point in another way.
macro_rules! near_points {
    ($($t:ty),+) => {$(
        impl Near for $t {
            type Out<I: IntoItem<Item: Visual>> = I::Item;
            fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> I::Item {
                Point::from(self).put(item, side)
            }
            fn edges(self) -> Edge {
                Point::from(self).edges()
            }
            fn place(self) -> Place {
                Point::from(self).place()
            }
        }
    )+};
}
near_points!(Vec3, (f32, f32), (f32, f32, f32), Complex);

impl<T: IntoItem<Item: Visual> + Clone> Near for &T {
    type Out<I: IntoItem<Item: Visual>> = I::Item;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> I::Item {
        let near = self.clone().into_item();
        // the same as next to the item itself, which the step could not name
        let direction = side.direction();
        let edge = near.root().edge(direction);
        let pull = near.root().edge_pull(direction);
        let mut item = edited(item, side.step(edge));
        // what is aligned by its height stays where it was from side to side
        let goes = matches!(side, Side::Next(..)) || direction.x != 0.0;
        if pull != 0.0 && goes {
            Step::Pull(pull).on(item.root_mut());
        }
        item
    }
    fn edges(self) -> Edge {
        let near = self.clone().into_item();
        Edge::new(move |scene, direction| {
            let mut near = near.clone();
            near.place_root_in(scene.frame());
            near.root().edge(direction)
        })
    }
}

/// The item that a [`Target`] was the last time.
struct Found<T>(Arc<Mutex<Option<Handle<T>>>>);

#[cfg(feature = "files")]
impl<T> serde::Serialize for Found<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let found = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        found.serialize(s)
    }
}

impl<T: Visual> Near for Target<T> {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        Beside {
            item,
            near: self.edges(),
            side,
        }
    }
    fn edges(self) -> Edge {
        let found = Found(Arc::new(Mutex::new(None)));
        let here = Found(found.0.clone());
        Edge::new(move |sc, direction| {
            let h = sc.resolve(&self);
            *found.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(h);
            sc.get(h).root().edge(direction)
        })
        .is(here)
    }
}

impl<T: Visual> Near for &Target<T> {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        self.into_target().put(item, side)
    }
    fn edges(self) -> Edge {
        self.into_target().edges()
    }
}

impl<T: Visual> Near for Handle<T> {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        self.into_target().put(item, side)
    }
    fn edges(self) -> Edge {
        self.into_target().edges()
    }
}

impl<T: Visual> Near for &Handle<T> {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        self.into_target().put(item, side)
    }
    fn edges(self) -> Edge {
        self.into_target().edges()
    }
}

impl Near for CoordPoint {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        Beside {
            item,
            near: self.edges(),
            side,
        }
    }
    fn edges(self) -> Edge {
        Edge::new(move |sc, _| sc.map_at(self.system, sc.time()).point_of(self.coords)).is(self)
    }
    fn place(self) -> Place {
        Place(PlaceKind::Coords(self))
    }
}

impl Near for Follow {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        Beside {
            item,
            near: self.edges(),
            side,
        }
    }
    fn edges(self) -> Edge {
        let here = self.clone();
        Edge::new(move |sc, _| sc.look_now(|cx| cx.at(&self))).is(here)
    }
}

impl Near for &Follow {
    type Out<I: IntoItem<Item: Visual>> = Beside<I>;
    fn put<I: IntoItem<Item: Visual>>(self, item: I, side: Side) -> Beside<I> {
        self.clone().put(item, side)
    }
    fn edges(self) -> Edge {
        self.clone().edges()
    }
}

/// The edges of something that an item can go next to, found in the scene when they are
/// asked for. [`Near::edges`] gives it.
///
/// [`ItemExt::next_to`] needs the item to be ready. This is for one that is only known when
/// it is added, such as a text that goes by the [theme](struct@super::Theme) of the scene:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::scene::{Edge, Near};
///
/// /// A line under something, as far from it as the margin of the theme.
/// #[derive(Clone)]
/// struct Underline(Edge);
///
/// impl Addable for Underline {
///     type Item = VItem;
///     fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
///         let (from, to) = (self.0.toward(scene, DL), self.0.toward(scene, DR));
///         let line = Line(from, to).shift(DOWN * scene.theme().margin);
///         line.add_to(scene, visible)
///     }
/// }
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = sc.add(Square(2.0));
/// let line = Underline(square.edges());
/// sc.play(square.anim().shift(RIGHT));
/// let line = sc.add(line);
/// assert!((sc.get(line).center() - Vec3::new(1.0, -1.4, 0.0)).length() < 1e-5);
/// ```
#[derive(Clone)]
#[must_use = "it does nothing until it is asked for a point"]
pub struct Edge {
    find: Arc<EdgeFn>,
    /// What it is in a file, once it has been found.
    #[cfg(feature = "files")]
    said: Option<Arc<SaidFn>>,
}

#[cfg(feature = "files")]
type SaidFn = dyn Fn() -> crate::file::Written + Send + Sync;

/// Finds the point of an [`Edge`] towards a direction.
type EdgeFn = dyn Fn(&mut Scene, Vec3) -> Vec3 + Send + Sync;

impl Edge {
    fn new(f: impl Fn(&mut Scene, Vec3) -> Vec3 + Send + Sync + 'static) -> Self {
        Self {
            find: Arc::new(f),
            #[cfg(feature = "files")]
            said: None,
        }
    }

    /// The same, which in a file is `x`.
    #[cfg(feature = "files")]
    fn is(mut self, x: impl serde::Serialize + Send + Sync + 'static) -> Self {
        self.said = Some(Arc::new(move || crate::file::value(&x)));
        self
    }

    /// The same.
    #[cfg(not(feature = "files"))]
    fn is<X>(self, _: X) -> Self {
        self
    }

    /// How it is in a file, if it can be.
    #[cfg(feature = "files")]
    pub(crate) fn written(&self) -> Option<crate::file::Written> {
        self.said.as_ref().map(|said| said())
    }

    /// The point, if it is only one.
    #[cfg(feature = "files")]
    pub(crate) fn point(&self) -> Option<Vec3> {
        let written = self.written()?.ok()?;
        let point: Point = crate::file::args("", &written).ok()?;
        Some(point.0)
    }

    /// The point towards `direction`, as `scene` is now: that of the box around an item, as
    /// [`VItem::edge`](crate::item::VItem::edge) gives it, or the point itself,
    /// whatever the direction, if it is one or the coordinates of one.
    ///
    /// The `Edge` of a [`Target`] made from a [new item](IntoTarget#new-items) adds that
    /// item to `scene`, hidden, if it was not there.
    ///
    /// # Panics
    ///
    /// If it is of something in another scene, or that cannot be resolved (see
    /// [`Scene::resolve`]).
    #[track_caller]
    pub fn toward(&self, scene: &mut Scene, direction: Vec3) -> Vec3 {
        (self.find)(scene, direction)
    }
}

impl fmt::Debug for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Edge(..)")
    }
}

/// An item that will be placed next to something of a scene, or on it, when it is added; see
/// [`ItemExt::next_to`], [`ItemExt::align_to`] and [`ItemExt::move_to`].
///
/// It goes next to what [`Scene::get`] gives then. An animation that takes it adds it when
/// its [`Scene::play`] begins, wherever the animation is in it.
///
/// It can only be added, so whatever else is done to the item goes before those.
///
/// The camera does not count. Next to an item of the scene, a
/// [fixed](crate::item::ItemExt::fixed) one goes to the same coordinates of the frame,
/// which is not where the other is seen if the camera has moved.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let label = Square(0.4).next_to(axes.at(2.0, 1.0), UP, 0.1);
/// sc.play(axes.anim().x_range(0.0..=4.0, 1.0));
/// let label = sc.add(label);
/// let gap = sc.get(label).bottom() - sc.get(axes).c2p(2.0, 1.0);
/// assert!((gap - UP * 0.1).length() < 1e-5);
/// ```
///
/// # Panics
///
/// Adding it panics if what it goes next to is of another scene or cannot be resolved (see
/// [`Scene::resolve`]).
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Beside<I> {
    item: I,
    /// What the item goes next to.
    near: Edge,
    side: Side,
}

impl<I: fmt::Debug> fmt::Debug for Beside<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("Beside");
        out.field("item", &self.item);
        match self.side {
            Side::Next(direction, buff) => {
                out.field("direction", &direction).field("buff", &buff);
            }
            Side::Aligned(direction) => {
                out.field("aligned", &direction);
            }
            Side::Center => {}
        }
        out.finish_non_exhaustive()
    }
}

impl<I: IntoItem<Item: Visual>> Addable for Beside<I> {
    type Item = I::Item;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<I::Item> {
        let p = self.near.toward(scene, self.side.direction());
        scene.add_item(edited(self.item, self.side.step(p)), visible)
    }
}
