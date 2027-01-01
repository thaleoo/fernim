//! [`Follow`](struct@Follow): a point that may move.

use std::fmt;
use std::sync::Arc;

use super::{Scene, UpdateCx};
use crate::coords::{CoordPoint, Place};
use crate::item::{Placed, Point, Visual};
use crate::math::complex::Complex;
use crate::timeline::{Evaluator, Handle, ItemId};
use glam::Vec3;

type PointFn = dyn Fn(&mut UpdateCx) -> Vec3 + Send + Sync;

/// A point of the scene that may move, for what has to follow it, such as an
/// [`Inset`](struct@super::Inset).
///
/// It is made from
/// - a point that is still: a [`Vec3`], `(x, y)` or a [`Point`];
/// - coordinates such as `axes.at(2.0, 1.0)`, which go with their axes;
/// - a [`Handle`], for the center of an item. For that of a part it takes the handle that
///   [`sc.resolve(g.part(&[1]))`](Scene::resolve) gives, and not `g.part(&[1])`;
/// - [`h.edge(UR)`](Handle::edge), for an edge or a corner of an item;
/// - or a function of the time and of other items, with [`Follow::new`].
///
/// An updater finds it with [`UpdateCx::at`]. With
/// [`next_to`](crate::item::ItemExt::next_to) an item goes next to where it is when the item
/// is added, and does not follow it.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::scene::Follow;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(ORIGIN));
/// let above = Follow(move |cx| cx.get(dot).center() + UP);
/// let cam = sc.camera();
/// sc.always(cam, move |cam, cx| cam.focus = cx.at(&above));
/// sc.play(dot.anim().shift(RIGHT));
/// assert!((sc.get(cam).focus - UR).length() < 1e-4);
/// ```
///
/// # The center of an item
///
/// It is the center of what is seen of it, so it moves while
/// [`Create`](struct@crate::anim::Create) draws the item. While the item has no
/// points, it is where they appear next or, if they do not, where the last ones were; it is
/// the origin if there are none while the item is shown. If the item turns into another
/// one, as in [`ReplacementTransform`](struct@crate::anim::ReplacementTransform), it stays where
/// it went. Of an item that is [fixed](crate::item::Placement::Screen) on the screen, it is the
/// point of the scene that is seen there, at the depth of what the camera looks at. So the camera
/// cannot follow one of those: it is an
/// [`EvalError::Cycle`](crate::timeline::EvalError::Cycle), as following anything that depends on
/// what follows it.
#[derive(Clone)]
#[must_use = "it does nothing until something follows it"]
pub struct Follow {
    from: Source,
}

/// What it follows is only said for files.
#[derive(Clone)]
#[cfg_attr(not(feature = "files"), allow(dead_code))]
pub(crate) enum Source {
    Place(Place),
    /// The center of an item.
    Center(ItemId, Arc<PointFn>),
    /// The tip of an item or, with a number, that of some of its vectors.
    Tip(ItemId, Option<usize>, Arc<PointFn>),
    /// The edge of an item towards a direction.
    Edge(ItemId, Vec3, Arc<PointFn>),
    Function(Arc<PointFn>),
}

impl Follow {
    /// The point that `point` gives at each instant.
    ///
    /// It must depend only on what it reads from its [`UpdateCx`], whose
    /// [`t_local`](UpdateCx::t_local) is the time of the scene. So all that follow the same
    /// point find it in the same place.
    pub fn new(point: impl Fn(&mut UpdateCx) -> Vec3 + Send + Sync + 'static) -> Self {
        Self {
            from: Source::Function(Arc::new(point)),
        }
    }

    /// The tip of `h`, which is at `point`: see [`Source::Tip`].
    #[doc(hidden)]
    pub fn tip<T>(
        h: Handle<T>,
        n: Option<usize>,
        point: impl Fn(&mut UpdateCx) -> Vec3 + Send + Sync + 'static,
    ) -> Self {
        Self {
            from: Source::Tip(h.id, n, Arc::new(point)),
        }
    }

    #[cfg(feature = "files")]
    pub(crate) fn source(&self) -> &Source {
        &self.from
    }
}

impl fmt::Debug for Follow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.from {
            Source::Place(place) => f.debug_tuple("Follow").field(place).finish(),
            Source::Center(..) | Source::Tip(..) | Source::Edge(..) | Source::Function(_) => {
                f.write_str("Follow(..)")
            }
        }
    }
}

/// Points that are still, and coordinates.
macro_rules! places {
    ($($from:ty),*) => {$(
        impl From<$from> for Follow {
            fn from(p: $from) -> Self {
                Self {
                    from: Source::Place(p.into()),
                }
            }
        }
    )*};
}
places!(
    Point,
    Vec3,
    (f32, f32),
    (f32, f32, f32),
    Complex,
    CoordPoint
);

impl<T: Visual> From<Handle<T>> for Follow {
    fn from(h: Handle<T>) -> Self {
        Self {
            from: Source::Center(h.id, Arc::new(move |cx| cx.center(h))),
        }
    }
}

impl<T: Visual> Handle<T> {
    /// The center of the item, wherever it goes: see [`Follow`](struct@Follow#the-center-of-an-item).
    /// The handle itself means the same to what follows a point.
    pub fn center(self) -> Follow {
        self.into()
    }

    /// The point of the box around the item towards `direction`, wherever it goes, as
    /// [`VItem::edge`](crate::item::VItem::edge) gives it: `UP` for the middle of the top, `UR` for
    /// a corner. Of an item with nothing to be seen, it is its [`center`](Self::center).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let square = sc.add(Square(2.0));
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.play(dot.anim().move_to(square.edge(UR)));
    /// assert!((sc.get(dot).center() - UR).length() < 1e-5);
    /// // it follows it
    /// let corner = square.edge(UR);
    /// sc.always(dot, move |dot, cx| {
    ///     dot.move_to(cx.at(&corner));
    /// });
    /// sc.play(square.anim().scale(2.0));
    /// assert!((sc.get(dot).center() - UR * 2.0).length() < 1e-5);
    /// ```
    pub fn edge(self, direction: Vec3) -> Follow {
        let point = move |cx: &mut UpdateCx| {
            let item = cx.last_seen(self);
            let root = item.root();
            if root.bounding_box().is_none() {
                return cx.center(self);
            }
            cx.in_scene(root.edge(direction), Placed::of(root, Placed::World))
        };
        Follow {
            from: Source::Edge(self.id, direction, Arc::new(point)),
        }
    }
}

impl UpdateCx<'_> {
    /// Where `follow` is in the scene at the same time.
    ///
    /// It is not finite if it is at coordinates that are not in the scene.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_core::scene::Follow;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let top = Follow::from(axes.at(0.0, 2.0));
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.always(dot, move |dot, cx| {
    ///     dot.move_to(cx.at(&top));
    /// });
    /// sc.play(axes.anim().shift(RIGHT));
    /// assert!((sc.get(dot).center() - sc.get(axes).c2p(0.0, 2.0)).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If it is of something in another scene.
    #[track_caller]
    pub fn at(&mut self, follow: &Follow) -> Vec3 {
        match &follow.from {
            Source::Place(place) => {
                self.check_place(place);
                let found = self.place(place);
                found.map_or(Vec3::NAN, |(p, placed)| self.in_scene(p, placed))
            }
            Source::Center(_, point) => point(self),
            Source::Tip(_, _, point) | Source::Edge(_, _, point) | Source::Function(point) => {
                point(&mut self.of_the_scene())
            }
        }
    }

    /// The center of `h`: see [`Follow`](struct@Follow).
    fn center<T: Visual>(&mut self, h: Handle<T>) -> Vec3 {
        self.check_handle(h);
        let found = self.known_center(h);
        found.map_or(Vec3::ZERO, |(p, placed)| self.in_scene(p, placed))
    }

    /// The point of the scene that is seen where `p` is, if it is of something `placed`. It
    /// is `p` itself if there is none.
    #[doc(hidden)]
    pub fn in_scene(&mut self, p: Vec3, placed: Placed) -> Vec3 {
        placed.in_scene(p, || self.camera()).unwrap_or(p)
    }
}

impl Scene {
    /// What `f` finds in the scene as it is now.
    pub(crate) fn look_now<R>(&self, f: impl FnOnce(&mut UpdateCx) -> R) -> R {
        let t = self.time();
        let mut now = Evaluator::current(&self.timeline, t, self.current_states());
        f(&mut UpdateCx::new(t, 0.0, 0.0, &mut now))
    }
}

crate::short::short! {
    #[must_use = "it does nothing until something follows it"]
    Follow (point: impl Fn(&mut UpdateCx) -> Vec3 + Send + Sync + 'static) -> Follow;
}
