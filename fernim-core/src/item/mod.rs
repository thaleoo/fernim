//! Vectorized items: the [`VItem`] data type, geometry builders and grouping.
//!
//! Also defines the [`Item`] / [`Visual`] traits, the [`RenderList`] and the
//! [`Interpolate`] machinery used by the timeline.

use crate::anim::fields::saved_visual;
use crate::coords::CoordChange;
use crate::scene::FrameRect;

pub(crate) mod bend;
pub(crate) mod brace;
pub(crate) mod dots;
pub(crate) mod edit;
pub(crate) mod ext;
pub(crate) mod fading;
pub(crate) mod functions;
pub(crate) mod geometry;
mod glow;
mod grid;
pub(crate) mod group;
pub(crate) mod image;
pub(crate) mod implicit;
pub(crate) mod interpolate;
mod kept;
pub(crate) mod kind;
pub(crate) mod light;
mod logo;
pub(crate) mod matrix;
pub(crate) mod network;
pub(crate) mod offscreen;
pub(crate) mod picture;
pub(crate) mod placement;
pub(crate) mod point;
pub(crate) mod polyhedron;
pub(crate) mod rod;
pub(crate) mod solids;
pub(crate) mod style;
pub(crate) mod surface;
pub(crate) mod surrounding;
pub(crate) mod tracker;
pub(crate) mod vitem;

#[cfg(feature = "files")]
pub(crate) use brace::BraceData;
pub use brace::{Brace, BraceItem, BraceLabel};
pub use dots::Dots;
pub use edit::EditExt;
pub use ext::ItemExt;
pub use fading::Fading;
pub use functions::{FunctionGraph, ParametricFunction};
pub use geometry::*;
pub use glow::GlowDot;
pub use group::{Group, Members};
#[cfg(feature = "images")]
pub use image::Image;
pub use image::{ImageError, ImageItem};
pub use implicit::ImplicitFunction;
#[doc(hidden)]
pub use interpolate::align_in_place;
pub(crate) use interpolate::same_structure;
pub use interpolate::{Interpolate, align_vitems, align_vitems_arc};
#[doc(hidden)]
pub use kept::Kept;
pub use kind::{Kind, MeshError, MeshTopology, Pixels};
pub use light::{AmbientLight, DirectionalLight, Lamp, LampShape, PointLight, SpotLight};
pub use logo::{BannerItem, FernimBanner, FernimLogo, LogoItem};
pub use matrix::IntoMatrix;
pub use network::{Layout, Network, NetworkItem};
pub use offscreen::{Offscreen, Param, Shader};
pub use picture::{Picture, PictureLayer};
#[doc(hidden)]
pub use placement::Placed;
pub use placement::Placement;
pub use point::{HasEdges, Point};
pub use polyhedron::{Dodecahedron, Icosahedron, Octahedron, Polyhedron, Tetrahedron};
pub use rod::{Arrow3D, Dot3D, Line3D};
pub use solids::{Cone, Cube, Cylinder, Torus};
pub(crate) use style::into_colors;
pub use style::{Cap, Fill, FillRule, IntoColor, IntoPaint, Join, Paint, Stroke};
pub use surface::{Sphere, Surface};
pub use surrounding::SurroundingRectangle;
pub use tracker::{ComplexTracker, HasValue, ValueTracker};
pub use vitem::VItem;

/// Applies `f` to `v` and to all of its descendants.
#[doc(hidden)]
pub fn for_family_mut(v: &mut VItem, f: &mut impl FnMut(&mut VItem)) {
    f(v);
    for c in &mut v.children {
        for_family_mut(c, f);
    }
}

/// `v`, which is a child of something placed like `above`, followed by all its descendants,
/// each with the placement that it has.
pub(crate) fn members(v: &VItem, above: Placed) -> Vec<(&VItem, Placed)> {
    fn add<'a>(v: &'a VItem, above: Placed, out: &mut Vec<(&'a VItem, Placed)>) {
        let placed = Placed::of(v, above);
        out.push((v, placed));
        for c in &v.children {
            add(c, placed, out);
        }
    }
    let mut out = Vec::new();
    add(v, above, &mut out);
    out
}

/// Flat list of items to draw, collected by [`Item::render`].
///
/// Final draw order is resolved later by the frame.
///
/// ```
/// use fernim_core::item::RenderList;
/// use fernim_core::prelude::*;
///
/// let mut out = RenderList::default();
/// vgroup![Circle(1.0)].render(&mut out);
/// assert_eq!(out.items().len(), 2); // the group root and the circle
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RenderList {
    items: Vec<VItem>,
}

impl RenderList {
    /// Appends `v` and all its descendants (depth-first), each cloned without children or marks.
    ///
    /// Before them go the [backdrops](VItem#structfield.backdrop) of the whole
    /// family that can be seen, as items that only have a stroke. Only curves
    /// have one.
    ///
    /// Each flattened item keeps its own `z_index`; the frame sorts them globally.
    /// All of them have a [placement](VItem#structfield.placement), their own or the
    /// one they inherit.
    pub fn push(&mut self, v: &VItem) {
        self.push_inside(v, Placed::World);
    }

    /// Like [`push`](Self::push), for a `v` that is a child of something placed like
    /// `above`.
    pub(crate) fn push_inside(&mut self, v: &VItem, above: Placed) {
        let members = members(v, above);
        for (item, placed) in &members {
            let has_backdrop = |_: &&Stroke| item.kind.is_curves();
            let Some(backdrop) = item.backdrop.as_ref().filter(has_backdrop) else {
                continue;
            };
            let mut flat = VItem {
                points: item.points.clone(),
                subpath_starts: item.subpath_starts.clone(),
                stroke: backdrop.clone(),
                z_index: item.z_index,
                fading: item.fading,
                ..VItem::empty()
            };
            if flat.has_stroke() && !flat.points.is_empty() {
                placed.set_on(&mut flat);
                self.items.push(flat);
            }
        }
        for (item, placed) in members {
            // field by field, because a clone has the children too
            let mut flat = VItem {
                kind: item.kind.clone(),
                points: item.points.clone(),
                subpath_starts: item.subpath_starts.clone(),
                stroke: item.stroke.clone(),
                fill: item.fill.clone(),
                backdrop: None,
                z_index: item.z_index,
                marks: Vec::new(),
                placement: None,
                pivot: None,
                fading: item.fading,
                children: Vec::new(),
                stand_in: false,
                pull: 0.0,
                done: None,
                #[cfg(feature = "files")]
                made: None,
            };
            placed.set_on(&mut flat);
            self.items.push(flat);
        }
    }

    /// The collected items, in push order.
    pub fn items(&self) -> &[VItem] {
        &self.items
    }

    /// Leaves only a part of the items from number `first` on: see [`VItem::fade`].
    pub(crate) fn fade_from(&mut self, first: usize, by: Fading) {
        for v in &mut self.items[first..] {
            v.fade(by);
        }
    }

    /// Consumes the list, returning the items in push order.
    pub(crate) fn into_items(self) -> Vec<VItem> {
        self.items
    }
}

/// Anything that can live in a scene and contribute drawables.
#[diagnostic::on_unimplemented(
    note = "a new item is passed by value: `item`, not `&item`",
    note = "to use it more than once, end it with `.on(sc)`: `let item = Circle(1.0).on(sc);`"
)]
pub trait Item: Clone + Send + Sync + 'static {
    /// Pushes what this item draws into `out`. Draws nothing by default.
    fn render(&self, _out: &mut RenderList) {}

    /// Takes it from where it is in a video of 16:9 to where it is in one with this `frame`, if
    /// [`to_edge`](ItemExt::to_edge) or something next to what has it put it there. A scene
    /// calls it with what enters in it, and nobody else has to.
    ///
    /// By default it does nothing. An item with a type of its own that is [`Visual`] leaves it
    /// to its root:
    ///
    /// ```
    /// use fernim_core::item::RenderList;
    /// use fernim_core::prelude::*;
    ///
    /// #[derive(Clone)]
    /// struct Mark(VItem);
    ///
    /// impl Item for Mark {
    ///     fn render(&self, out: &mut RenderList) {
    ///         self.0.render(out);
    ///     }
    ///     fn place_in(&mut self, frame: FrameRect) {
    ///         self.place_root_in(frame);
    ///     }
    /// }
    ///
    /// impl Visual for Mark {
    ///     fn root(&self) -> &VItem {
    ///         &self.0
    ///     }
    ///     fn root_mut(&mut self) -> &mut VItem {
    ///         &mut self.0
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig { width: 1000, height: 1000, ..Default::default() });
    /// let mark = sc.add(Mark(Square(1.0).into()).to_edge(LEFT, 0.0));
    /// assert!((sc.get(mark).root().left().x + 4.0).abs() < 1e-5);
    /// ```
    fn place_in(&mut self, _frame: FrameRect) {}

    /// It on its way to `other`, for [`Restore`](struct@crate::anim::Restore), if its type says how
    /// and not only its drawing.
    #[doc(hidden)]
    fn mixed(&self, _other: &Self, _t: f32) -> Option<Self> {
        None
    }

    /// How it is made, for a [file](crate::file) with the scene that it is in. For an item with a
    /// type of its own, it is that of its root, if that is all that there is to it:
    ///
    /// ```
    /// use fernim_core::file::{Description, NotSaved, SceneFile};
    /// use fernim_core::item::RenderList;
    /// use fernim_core::prelude::*;
    ///
    /// #[derive(Clone)]
    /// struct Mark(VItem);
    ///
    /// impl Item for Mark {
    ///     fn render(&self, out: &mut RenderList) {
    ///         self.0.render(out);
    ///     }
    ///     fn saved(&self) -> Result<Description, NotSaved> {
    ///         self.0.saved()
    ///     }
    /// }
    ///
    /// let saved = SceneFile::of(SceneConfig::default(), |sc| {
    ///     sc.add(Mark(Circle(1.0).into_item()));
    /// });
    /// assert_eq!(saved.file.objects[0].is.kind(), Some("Circle"));
    /// ```
    ///
    /// By default it is not known.
    #[cfg(feature = "files")]
    fn saved(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        let kind = crate::scene::short_type_name::<Self>();
        Err(crate::file::NotSaved::new(format!(
            "a `{kind}` does not say how it is made: see `Item::saved`"
        )))
    }

    /// What is drawn of it, if it is a [`Visual`] that a file knows.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn drawn(&self) -> Option<&VItem> {
        None
    }

    /// Adds to `b` the step `name` of a file, for those that only the builder of this item has.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn step(
        b: crate::anim::AnimBuilder<Self>,
        name: &str,
        _args: &serde_json::Value,
    ) -> Result<crate::anim::AnimBuilder<Self>, String> {
        let _ = b;
        Err(crate::file::no_step(name))
    }

    /// The number that `field` is of it, for a formula: `""` is what the item itself is.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn number(&self, _field: &str) -> Option<f64> {
        None
    }

    /// Where its coordinates are, for a formula, if it is a coordinate system.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn coords(&self) -> Option<crate::coords::CoordMap> {
        None
    }

    /// The tip of `h`, or that of its first `n` parts, for what follows it in a file.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn tip_in_file(
        _h: crate::timeline::Handle<Self>,
        _n: Option<usize>,
    ) -> Option<crate::scene::Follow> {
        None
    }

    /// The animation `name` of a file, for an item that goes on by itself.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn by_itself(
        _h: crate::timeline::Handle<Self>,
        _name: &str,
        _fields: &mut crate::file::Fields,
    ) -> Option<Result<Option<Box<dyn crate::anim::Animation>>, String>> {
        None
    }

    /// The paths of the pieces that `what` picks in the way `how`, for a file.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn pieces(&self, how: &str, _what: &serde_json::Value) -> Result<Vec<Vec<usize>>, String> {
        Err(format!("its pieces are not picked with `{how}`"))
    }
}

/// An [`Item`] or something that becomes one, such as a geometry builder.
///
/// [`Scene::add`](crate::scene::Scene::add) accepts all of them, as they are
/// [`Addable`](crate::scene::Addable).
/// Lets `sc.add(Circle(1.0))` infer its handle type (`Handle<VItem>`).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let c: Handle<VItem> = sc.add(Circle(1.0));
/// let v: Handle<ValueTracker> = sc.add(ValueTracker(1.0));
/// # let _ = (c, v);
/// ```
pub trait IntoItem {
    /// The item type stored in the scene.
    type Item: Item;
    /// Converts `self` into the item.
    fn into_item(self) -> Self::Item;
}

impl<T: Item> IntoItem for T {
    type Item = T;
    fn into_item(self) -> T {
        self
    }
}

/// An [`Item`] backed by a root [`VItem`].
pub trait Visual: Item {
    /// The root vectorized item.
    fn root(&self) -> &VItem;
    /// Mutable access to the root vectorized item.
    fn root_mut(&mut self) -> &mut VItem;

    /// The child of the root that has cells by rows, and how many of them there are in a row, for
    /// [`Handle::row`](crate::timeline::Handle::row) and `column`.
    #[doc(hidden)]
    fn cells(&self) -> Option<(usize, usize)> {
        None
    }

    /// How many of the marks of the root, from the first one on, are the corner of a coordinate
    /// system and the ends of its axes: 0 if it is not one.
    #[doc(hidden)]
    fn coordinate_marks(&self) -> usize {
        0
    }

    /// Does what [`Item::place_in`] says to its root.
    fn place_root_in(&mut self, frame: FrameRect) {
        // an edit of the root may be more than that for an item with a type of its own
        if self.root().is_pulled() {
            let step = ext::Step::PlaceIn(frame);
            if frame == FrameRect::FROM_CONSTS {
                step.apply(self.root_mut()); // it is there already
            } else {
                step.on(self.root_mut());
            }
        }
    }

    /// Leaves of it what there is when [`Create`](struct@crate::anim::Create) has drawn this
    /// `part`, from `0` to `1`, for an item that is not drawn as the rest.
    #[doc(hidden)]
    fn draw_upto(&mut self, part: f32) {
        crate::anim::draw_family(self.root_mut(), part);
    }

    /// How it is made, for a file.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        crate::file::describe_made(self.root())
    }

    /// Moves the item with the coordinate system it is attached to
    /// ([`Scene::attach`](crate::scene::Scene::attach)).
    ///
    /// The default takes every point and mark of the family to where its
    /// coordinates are now. Of a [`Line3D`](struct@Line3D) and an [`Arrow3D`](struct@Arrow3D)
    /// it only takes the ends, so that they are as thick as they were. Override it if the item can
    /// do better than stretching, as a graph that is sampled again for the new range.
    ///
    /// It runs on a copy in every frame where the system is not where it was
    /// when the item was last recorded, so it must depend only on `self` and
    /// `change`. The system may be squashed now, as when
    /// [`GrowFromCenter`](struct@crate::anim::GrowFromCenter) starts, but was not
    /// before: `change.from()` can always be inverted, and `change.to()` not.
    ///
    /// An edit of the shape after the system has changed in the same `play` may
    /// clear the marks of the family, so that nothing is drawn again from them.
    ///
    /// ```
    /// use fernim_core::coords::CoordChange;
    /// use fernim_core::item::RenderList;
    /// use fernim_core::prelude::*;
    ///
    /// /// A bar whose height is measured in the axes, and its width is not.
    /// #[derive(Clone)]
    /// struct Bar(VItem);
    ///
    /// impl Item for Bar {
    ///     fn render(&self, out: &mut RenderList) {
    ///         out.push(&self.0);
    ///     }
    /// }
    ///
    /// impl Visual for Bar {
    ///     fn root(&self) -> &VItem {
    ///         &self.0
    ///     }
    ///     fn root_mut(&mut self) -> &mut VItem {
    ///         &mut self.0
    ///     }
    ///     fn follow(&mut self, change: &CoordChange) {
    ///         let base = self.0.bottom();
    ///         let by = change.apply(base) - base;
    ///         self.0.apply_fn(&|p| {
    ///             let q = change.apply(p);
    ///             Vec3::new(p.x + by.x, q.y, q.z)
    ///         });
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let bar = sc.add(Bar(Square(1.0).into()).attach(axes));
    /// sc.play(axes.anim().scale(2.0));
    /// let bar = sc.get(bar).root();
    /// assert!((bar.width() - 1.0).abs() < 1e-4);
    /// assert!((bar.height() - 2.0).abs() < 1e-4);
    /// ```
    fn follow(&mut self, change: &CoordChange) {
        rod::carry(self.root_mut(), &|p| change.apply(p));
    }

    /// Notes that a [`Transform`](struct@crate::anim::Transform) has put something else in the
    /// root, for what draws it again when something changes.
    #[doc(hidden)]
    fn turned_into_another(&mut self) {}

    /// The image that is seen now, if it changes by itself, as that of a video: it goes on
    /// changing while something turns into it or comes from it.
    #[doc(hidden)]
    fn moving_picture(&self) -> Option<std::sync::Arc<Pixels>> {
        None
    }

    /// Notes that something was done to a [part](crate::timeline::Handle::part) of the root, for
    /// what depends on it.
    #[doc(hidden)]
    fn part_changed(&mut self) {}
}

impl Item for VItem {
    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(self);
    }

    saved_visual!();
}

impl Visual for VItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        crate::file::describe_vitem(self)
    }

    fn root(&self) -> &VItem {
        self
    }
    fn root_mut(&mut self) -> &mut VItem {
        self
    }
}
