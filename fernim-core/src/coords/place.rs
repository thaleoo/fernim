//! References to a coordinate system in a scene: [`CoordPoint`], [`Place`] and
//! [`Anchor`].

use std::any::Any;

use super::{CoordMap, CoordSystem};
use crate::item::Placed;
use crate::scene::update::ItemSource;
use crate::scene::{Edge, Near, Scene};
use crate::timeline::{Handle, ItemId, SceneId};
use glam::Vec3;

/// A coordinate system of a scene, without its type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SystemRef {
    pub(crate) id: ItemId,
    pub(crate) scene: SceneId,
    /// Where the coordinates of a state of the system are.
    pub(crate) map: fn(&dyn Any) -> CoordMap,
    /// The placement of a state of the system.
    pub(crate) placed: fn(&dyn Any) -> Placed,
}

impl SystemRef {
    pub(crate) fn new<S: CoordSystem>(h: Handle<S>) -> Self {
        fn system<S: CoordSystem>(s: &dyn Any) -> &S {
            s.downcast_ref()
                .expect("fernim: handle does not match its item type")
        }
        Self {
            id: h.id,
            scene: h.scene,
            map: |s| system::<S>(s).coord_map(),
            placed: |s| Placed::of(system::<S>(s).root(), Placed::World),
        }
    }

    /// The coordinates of the scene, as if they were those of `h`.
    #[cfg(feature = "files")]
    pub(crate) fn plain(h: Handle<crate::item::VItem>) -> Self {
        Self {
            id: h.id,
            scene: h.scene,
            map: |_| CoordMap::new([Vec3::ZERO, Vec3::X, Vec3::Y], (0.0, 1.0), (0.0, 1.0)),
            placed: |_| Placed::World,
        }
    }

    /// Where the coordinates are for what is linked to the system, at the time
    /// of `src`. It does not copy the system, which may have many ticks and
    /// numbers.
    pub(crate) fn read(self, src: &mut dyn ItemSource) -> Option<CoordMap> {
        src.read_last_seen(self.id).map(self.map)
    }
}

/// Coordinates of a system in a scene, such as `axes.at(2.0, 1.0)`.
///
/// It is not a point of the scene until something uses it: an animation, when
/// it is recorded, or [`Scene::pin`](crate::scene::Scene::pin). See
/// [`Place`] for what an animation does with it.
#[derive(Clone, Copy, Debug)]
pub struct CoordPoint {
    pub(crate) system: SystemRef,
    pub(crate) coords: Vec3,
}

impl CoordPoint {
    /// The coordinates `coords` of `system`. For [`Axes`](struct@super::Axes) and
    /// [`NumberLine`](struct@super::NumberLine), `at` is shorter. This is to offer the
    /// same for a coordinate system of yours:
    ///
    /// ```
    /// use fernim_core::item::RenderList;
    /// use fernim_core::prelude::*;
    ///
    /// /// Axes with a name.
    /// #[derive(Clone)]
    /// struct Board(Axes, &'static str);
    ///
    /// impl Item for Board {
    ///     fn render(&self, out: &mut RenderList) {
    ///         self.0.render(out);
    ///     }
    /// }
    ///
    /// impl Visual for Board {
    ///     fn root(&self) -> &VItem {
    ///         self.0.root()
    ///     }
    ///     fn root_mut(&mut self) -> &mut VItem {
    ///         self.0.root_mut()
    ///     }
    /// }
    ///
    /// impl CoordSystem for Board {
    ///     fn coord_map(&self) -> CoordMap {
    ///         self.0.coord_map()
    ///     }
    /// }
    ///
    /// trait BoardExt {
    ///     fn at(self, x: f32, y: f32) -> CoordPoint;
    /// }
    ///
    /// impl BoardExt for Handle<Board> {
    ///     fn at(self, x: f32, y: f32) -> CoordPoint {
    ///         CoordPoint::new(self, Vec3::new(x, y, 0.0))
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let board = sc.add(Board(Axes(), "left"));
    /// let dot = sc.add(Dot(ORIGIN).pin(board.at(2.0, 1.0)));
    /// sc.play(board.anim().scale(0.5));
    /// let want = sc.get(board).0.c2p(2.0, 1.0);
    /// assert!((sc.get(dot).center() - want).length() < 1e-4);
    /// ```
    pub fn new<S: CoordSystem>(system: Handle<S>, coords: Vec3) -> Self {
        Self {
            system: SystemRef::new(system),
            coords,
        }
    }
}

/// Where an animation takes an item. Whatever an item can go [`Near`] is one:
///
/// - a point of the scene: a `Vec3`, `(x, y)` or `(x, y, z)`;
/// - a [`CoordPoint`], such as `axes.at(2.0, 1.0)`;
/// - an item, for its center where it is when the `play` begins: its handle, a
///   [`Target`](crate::scene::Target) such as `g.part(&[1])`, or a `&` of one that is not in the
///   scene;
/// - or a [`Follow`](struct@crate::scene::Follow), such as `square.edge(UR)`, also where it is
///   when the `play` begins.
///
/// A `CoordPoint` becomes a point when the animation is recorded:
///
/// - If the item is linked to that same system, it ends at those coordinates
///   even if the system moves or changes its range in the same `play`. This
///   holds for items attached to it ([`Scene::attach`]) and their parts, and
///   for `move_to` of a whole pinned item ([`Scene::pin`]), where the point it
///   is pinned by goes to the coordinates. The ends or the parts of a pinned
///   item get there only if the system stays still during that `play`.
/// - If not, it goes to where the coordinates are when it is recorded. Changes
///   of the system that are recorded before it count as finished: those that
///   start earlier, and those that start with it and are written before it.
///
/// [`Scene::attach`]: crate::scene::Scene::attach
/// [`Scene::pin`]: crate::scene::Scene::pin
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.0..=3.0, 1.0));
/// let dot = sc.add(Dot(ORIGIN));
/// sc.play(dot.anim().move_to(axes.at(3.0, 1.0)));
/// assert!((sc.get(dot).center() - (RIGHT * 6.0 + UP)).length() < 1e-4);
/// sc.play(dot.anim().move_to(ORIGIN));
/// assert!(sc.get(dot).center().length() < 1e-4);
///
/// let square = sc.add(Square(2.0).shift(LEFT * 2.0));
/// sc.play(dot.anim().move_to(square));
/// assert!((sc.get(dot).center() - LEFT * 2.0).length() < 1e-4);
/// sc.play(dot.anim().move_to(square.edge(UR)));
/// assert!((sc.get(dot).center() - (LEFT + UP)).length() < 1e-4);
/// ```
#[derive(Clone, Debug)]
pub struct Place(pub(crate) PlaceKind);

#[derive(Clone, Debug)]
pub(crate) enum PlaceKind {
    Point(Vec3),
    Coords(CoordPoint),
    /// Something of the scene, and where it was when it was looked up.
    Found(Edge, Option<Vec3>),
}

impl Place {
    /// Looks up where it is now, if it is something of the scene.
    pub(crate) fn prepare(&mut self, scene: &mut Scene) {
        if let PlaceKind::Found(near, at) = &mut self.0 {
            *at = Some(near.toward(scene, Vec3::ZERO));
        }
    }
}

impl<N: Near> From<N> for Place {
    fn from(near: N) -> Self {
        near.place()
    }
}

/// What an item is pinned to: a [`CoordPoint`], or the handle of a system, for
/// the coordinates where the center of the item is.
///
/// Used by [`Scene::pin`](crate::scene::Scene::pin) and
/// [`ItemExt::pin`](crate::item::ItemExt::pin).
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub(crate) system: SystemRef,
    pub(crate) coords: Option<Vec3>,
}

impl From<CoordPoint> for Anchor {
    fn from(p: CoordPoint) -> Self {
        Self {
            system: p.system,
            coords: Some(p.coords),
        }
    }
}

impl<S: CoordSystem> From<Handle<S>> for Anchor {
    fn from(h: Handle<S>) -> Self {
        Self {
            system: SystemRef::new(h),
            coords: None,
        }
    }
}
