//! [`Target`]: a reference to an item that the scene resolves when it is used.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Addable, Scene};
use crate::item::{Item, VItem, Visual};
use crate::timeline::Handle;
#[cfg(feature = "files")]
use crate::timeline::ItemId;
use glam::Vec3;

type Lookup<T> = dyn Fn(&mut Scene) -> Result<Handle<T>, String> + Send + Sync;

/// A reference to an item or part that may still have to be looked up.
///
/// It is either a [`Handle`] or a function that finds one, such as
/// [`Handle::part`]. Animations and most [`Scene`] methods take any
/// [`IntoTarget`]: a handle, a `Target`, a reference to either, or an item that is
/// not in the scene yet.
///
/// A target is resolved every time it is used, against the state the scene has
/// then. [`Scene::play`] resolves all the targets of its animation before
/// recording any of it, so inside a [`Succession`](struct@crate::anim::Succession)
/// they all see the scene as it was when the `play` began.
/// [`Scene::resolve`] gives a handle, which stays on the same item and the same
/// positions in its tree. After a [`Transform`](struct@crate::anim::Transform) it
/// refers to whatever is at those positions.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
/// let circle = g.part(&[1]);
/// sc.play(circle.anim().shift(UP));
/// sc.play(FadeOut(&circle));
/// assert_eq!(sc.resolve(circle), sc.resolve(g.part(&[1])));
/// ```
#[derive(Clone)]
#[must_use = "a target does nothing until an animation or the scene uses it"]
pub struct Target<T: Item>(Kind<T>);

#[derive(Clone)]
enum Kind<T: Item> {
    Known(Handle<T>),
    Lookup(Arc<Lookup<T>>, Said),
}

/// How the lookup is written in a file, if it can be.
#[cfg(feature = "files")]
type Said = Option<Arc<(ItemId, &'static str, serde_json::Value)>>;
#[cfg(not(feature = "files"))]
type Said = ();

impl<T: Item> Target<T> {
    /// A target found by calling `f`.
    ///
    /// `f` runs once per use. It should only look things up, with
    /// [`Scene::get`] or [`Scene::try_resolve`] for example. If it
    /// returns `Err(message)`, whatever uses the target panics with
    /// `fernim: message`; only [`Scene::try_resolve`] does not.
    ///
    /// A panic inside `f` is not caught, not even by [`Scene::try_resolve`]. To
    /// report a missing part as an error, resolve it with `try_resolve` inside
    /// `f`, as here:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// let last = Target::new(move |sc| {
    ///     let i = sc.get(g).children.len().saturating_sub(1);
    ///     sc.try_resolve(g.part(&[i])).ok_or("the group is empty".into())
    /// });
    /// assert_eq!(sc.resolve(&last), sc.resolve(g.part(&[1])));
    /// sc.set(g, |v| v.children.clear());
    /// assert_eq!(sc.try_resolve(&last), None);
    /// ```
    ///
    /// # Panics
    ///
    /// This function does not. Using the target panics if `f` plays or waits.
    pub fn new(
        f: impl Fn(&mut Scene) -> Result<Handle<T>, String> + Send + Sync + 'static,
    ) -> Self {
        Self(Kind::Lookup(Arc::new(f), Said::default()))
    }

    /// The handle, if it is one.
    #[cfg(feature = "files")]
    pub(crate) fn known(&self) -> Option<Handle<T>> {
        match self.0 {
            Kind::Known(h) => Some(h),
            Kind::Lookup(..) => None,
        }
    }

    /// The handle, or the message of the failed lookup.
    fn find(self, scene: &mut Scene) -> Result<Handle<T>, String> {
        let h = match self.0 {
            Kind::Known(h) => h,
            Kind::Lookup(f, said) => {
                let cursor = scene.cursor;
                let found = f(scene);
                assert!(
                    scene.cursor == cursor,
                    "fernim: a target's lookup must not play or wait"
                );
                let h = found?;
                #[cfg(feature = "files")]
                scene.said_lookup(h, f, said);
                #[cfg(not(feature = "files"))]
                let () = said;
                h
            }
        };
        scene.timeline.check_handle(h);
        Ok(h)
    }
}

#[cfg(feature = "files")]
impl Target<VItem> {
    /// Tells a file that these are the pieces of `of` that `what` picks in the way `how`: what its
    /// [`Item::pieces`](crate::item::Item::pieces) understands.
    #[doc(hidden)]
    pub fn said<O>(mut self, of: Handle<O>, how: &'static str, what: serde_json::Value) -> Self {
        if let Kind::Lookup(_, said) = &mut self.0 {
            *said = Some(Arc::new((of.id, how, what)));
        }
        self
    }
}

impl<T: Item> fmt::Debug for Target<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Kind::Known(h) => f.debug_tuple("Target").field(h).finish(),
            Kind::Lookup(..) => f.write_str("Target(..)"),
        }
    }
}

/// What animations and [`Scene`] methods accept to refer to an item: a
/// [`Handle`], a [`Target`], a `&` of either, or a new item.
///
/// # New items
///
/// Whatever [`Scene::add`] takes is a new item, if it can be cloned. It is added
/// hidden the first time that it is used, which for an animation is when its
/// [`Scene::play`] begins, and the animation shows it. Items are drawn in the order
/// in which they are added, so here in that of use.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let circle = sc.add(Circle(1.0));
/// sc.play(Create(Square(2.0)));
/// sc.play(Transform(circle, Square(3.0)));
/// ```
///
/// To use it again, end it with [`.on(sc)`](super::OnScene::on), so that the variable is
/// its handle:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = Square(2.0).on(&mut sc);
/// sc.play(Create(square));
/// sc.play(FadeOut(square));
/// ```
///
/// A `Target` made from the item works too: it and its clones are always the same item.
/// A clone of the item itself is another item: after `Create(square.clone())`,
/// `FadeOut(square)` fades a second square and the first one stays.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = Square(2.0).into_target();
/// sc.play(Create(&square));
/// sc.play(FadeOut(&square));
/// ```
///
/// A new item is of no use to a method that does not show it, such as [`Scene::set`],
/// [`Scene::always`] or [`Scene::remove`]: it stays in the scene, hidden.
///
/// # Taking targets
///
/// ```
/// use fernim_core::prelude::*;
///
/// fn blink<T: Visual>(sc: &mut Scene, item: impl IntoTarget<Item = T>) {
///     let item = item.into_target();
///     sc.play(FadeOut(&item));
///     sc.play(FadeIn(&item));
/// }
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
/// blink(&mut sc, g);
/// blink(&mut sc, g.part(&[0]));
/// assert_eq!(sc.time(), 4.0);
/// ```
pub trait IntoTarget {
    /// The type of the item.
    type Item: Item;
    /// Converts `self` into a [`Target`].
    fn into_target(self) -> Target<Self::Item>;
}

impl<T: Item> IntoTarget for Handle<T> {
    type Item = T;
    fn into_target(self) -> Target<T> {
        Target(Kind::Known(self))
    }
}

impl<T: Item> IntoTarget for &Handle<T> {
    type Item = T;
    fn into_target(self) -> Target<T> {
        (*self).into_target()
    }
}

impl<T: Item> IntoTarget for Target<T> {
    type Item = T;
    fn into_target(self) -> Target<T> {
        self
    }
}

impl<T: Item> IntoTarget for &Target<T> {
    type Item = T;
    fn into_target(self) -> Target<T> {
        self.clone()
    }
}

/// Tells apart the new items that are used as targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct NewItem(u64);

impl NewItem {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A new item: see [`IntoTarget`].
impl<A: Addable + Clone + Send + Sync + 'static> IntoTarget for A {
    type Item = A::Item;
    fn into_target(self) -> Target<A::Item> {
        let new = NewItem::next();
        Target::new(move |scene| Ok(scene.add_once(new, &self)))
    }
}

impl Scene {
    /// Remembers how `h` was found, to write it down.
    #[cfg(feature = "files")]
    fn said_lookup<T: Item>(&mut self, h: Handle<T>, find: Arc<Lookup<T>>, said: Said) {
        let Some(said) = said else { return };
        // only the pieces of an item can say how they are found
        let again: Box<dyn std::any::Any> = Box::new(Target(Kind::Lookup(find, None)));
        if let Ok(again) = again.downcast::<Target<VItem>>() {
            let (of, how, what) = (*said).clone();
            let how = (how, what);
            let again = *again;
            self.said_selection(h.id, &crate::file::Selection { of, how, again });
        }
    }

    /// The handle `t` refers to now, or the message of the failed lookup.
    pub(crate) fn find<T: Item>(&mut self, t: Target<T>) -> Result<Handle<T>, String> {
        t.find(self)
    }

    /// The handle of the item `new`, which is added hidden if it was not there.
    fn add_once<A: Addable + Clone>(&mut self, new: NewItem, item: &A) -> Handle<A::Item> {
        if let Some(&id) = self.new_items.get(&new) {
            return Handle::new(id, self.timeline.scene_id());
        }
        let h = self.add_hidden(item.clone());
        self.new_items.insert(new, h.id);
        h
    }

    /// The handle `t` refers to now.
    ///
    /// Needed for [`Scene::get`] and [`UpdateCx::get`](super::UpdateCx::get),
    /// which take handles. It fixes the item and the positions of the parts
    /// that the target finds now, not what is drawn there: after a
    /// [`Transform`](struct@crate::anim::Transform) the handle refers to whatever is
    /// at those positions.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// let circle = sc.resolve(g.part(&[1]));
    /// assert!((sc.get(circle).width() - 2.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If the lookup fails, with its message, if it plays or waits, or if the
    /// handle comes from a different scene.
    #[track_caller]
    pub fn resolve<I: IntoTarget>(&mut self, t: I) -> Handle<I::Item> {
        self.at_line();
        // a new item is written down also while something else is not
        or_panic(self.aloud(|scene| t.into_target().find(scene)))
    }

    /// Like [`Scene::resolve`], but `None` if the lookup fails.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// assert!(sc.try_resolve(g.part(&[1])).is_some());
    /// assert!(sc.try_resolve(g.part(&[2])).is_none());
    /// ```
    ///
    /// # Panics
    ///
    /// If the lookup itself panics (see [`Target::new`]), if it plays or waits,
    /// or if the handle comes from a different scene.
    #[track_caller]
    pub fn try_resolve<I: IntoTarget>(&mut self, t: I) -> Option<Handle<I::Item>> {
        self.at_line();
        self.aloud(|scene| t.into_target().find(scene)).ok()
    }
}

impl<T: Visual> Handle<T> {
    /// The descendant at `path`: child indices, such as `&[1]` or `&[0, 2]`. It is looked up when
    /// it is used, so the path must exist then, and not when this is called.
    ///
    /// Animating it changes only that part, and parts that have nothing in common can be animated
    /// at the same time. Animating a part of a hidden item shows the whole item.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// sc.play(g.part(&[1]).anim().shift(UP));
    /// assert!((sc.get(g).children[1].center() - UP).length() < 1e-4);
    /// assert!(sc.get(g).children[0].center().length() < 1e-4);
    /// ```
    ///
    /// Where a [`Handle`] is needed, as in an updater, [`Scene::resolve`] gives that of the part.
    /// It is the same one every time:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// let circle = sc.resolve(g.part(&[1]));
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.always(dot, move |dot, cx| {
    ///     dot.move_to(cx.get(circle).top());
    /// });
    /// ```
    ///
    /// Parts are evaluated with their item: an updater of a part that reads another part of the
    /// same item, or the item itself, with `cx.get` is reported as a cycle.
    ///
    /// If the item is what [`parts`](Self::parts) gives, the first index picks one of its pieces
    /// and the rest goes down from there, and an empty path is all of it.
    ///
    /// While points of one [kind](crate::item::Kind) turn into another in a
    /// [`Transform`](struct@crate::anim::Transform), their item has two more children
    /// before its own. `path` does not count them, and leads to the same part as
    /// before.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if there is nothing at `path` then, or if the
    /// item comes from a different scene.
    pub fn part(self, path: &[usize]) -> Target<VItem> {
        let path = path.to_vec();
        Target::new(move |sc| sc.try_part(self, &path))
    }

    /// Several descendants that have nothing in common, as one group: the pieces of a formula, or
    /// some dots of many. They are looked up when it is used.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0), Square(1.0)]);
    /// let ends = g.parts(&[&[2], &[0]]);
    /// sc.play(ends.clone().anim().shift(UP));
    /// let v = sc.get(g);
    /// assert!((v.children[0].center() - UP).length() < 1e-4);
    /// assert!(v.children[1].center().length() < 1e-4);
    /// assert!((v.children[2].center() - UP).length() < 1e-4);
    /// sc.play(FadeOut(ends)); // only the circle is left
    /// ```
    ///
    /// It is a [`VItem`] group with no points, whose children are copies of what is at `paths`, in
    /// that order. Writing to it (`play`, `set`, updaters) puts child `i` back at `paths[i]`; the
    /// group's own points and style are not stored anywhere. Everything else works as with
    /// [`part`](Self::part).
    ///
    /// A new state may have a different number of children than there are
    /// paths, e.g. after a [`Transform`](struct@crate::anim::Transform) to a group of
    /// another size. A new state with points but no children (e.g. a
    /// `Transform` to a circle) counts as one child: piece 0 becomes it. With
    /// fewer children than paths, the pieces left over become invisible: zero
    /// opacity, every point collapsed onto the center of the nearest new child.
    /// With more, the extra children are appended to the children of the last
    /// piece, so they stay nested there: repeating the same `Transform` fades
    /// that nested surplus out and back in, rather than round-tripping. Apart
    /// from the group's own points, which are dropped, the item draws like the
    /// new state.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if `paths` is empty, if there is nothing at
    /// one of them then, if one appears twice or is inside another, or if the item comes from a
    /// different scene.
    pub fn parts(self, paths: &[&[usize]]) -> Target<VItem> {
        let paths: Vec<Vec<usize>> = paths.iter().map(|p| p.to_vec()).collect();
        Target::new(move |sc| {
            let paths: Vec<&[usize]> = paths.iter().map(Vec::as_slice).collect();
            sc.try_parts(self, &paths)
        })
    }

    /// The children of the column `i` as one group, looked up when it is used. The one on the
    /// left is the column `0`.
    ///
    /// The columns are seen in where the children are at that moment, not in how they were put
    /// there: those with the center at the same `x` are one, whatever their order. So it is for
    /// [`arrange_in_grid`](VItem::arrange_in_grid), and for anything else that is in columns.
    /// A child with nothing drawn is in none. A matrix or a table knows its own columns, whatever
    /// happens to them.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dots = VItem::group(vec![Dot(ORIGIN).into(); 12]);
    /// let dots = sc.add(dots.arrange_in_grid(4, 0.5));
    /// sc.play(dots.column(0).anim().color(RED));
    /// sc.play(FadeOut(dots.row(2)));
    /// assert_eq!(sc.get(dots).children[4].fill.paint, RED.into());
    /// ```
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if there are not that many columns.
    pub fn column(self, i: usize) -> Target<VItem> {
        Target::new(move |sc| sc.try_line(self, i, "column", |center| center.x))
    }

    /// The children of the row `i` as one group, looked up when it is used. The one at the top
    /// is the row `0`.
    ///
    /// As [`column`](Self::column), for the children with the center at the same `y`.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if there are not that many rows.
    pub fn row(self, i: usize) -> Target<VItem> {
        Target::new(move |sc| sc.try_line(self, i, "row", |center| -center.y))
    }
}

impl Scene {
    /// The children of `h` that are in its line `i`: those with the same `place`, from the
    /// least one. `what` is how the messages call a line.
    fn try_line<T: Visual>(
        &mut self,
        h: Handle<T>,
        i: usize,
        what: &str,
        place: fn(Vec3) -> f32,
    ) -> Result<Handle<VItem>, String> {
        self.timeline.check_handle(h);
        let item = self.get(h);
        let group = item.root();
        // one with cells knows which are in the line
        if let Some((child, columns)) = item.cells() {
            let cells = group.own_children().get(child);
            let count = cells.map_or(0, |cells| cells.own_children().len());
            if columns > 0 && count > 0 && count % columns == 0 {
                let is_row = what == "row";
                let lines = if is_row { count / columns } else { columns };
                if i >= lines {
                    let name = self.timeline.name_of(h.id);
                    let s = if lines == 1 { "" } else { "s" };
                    return Err(format!(
                        "{name} has no {what} {i}: it has {lines} {what}{s}"
                    ));
                }
                let of = |cell: usize| {
                    if is_row {
                        cell / columns
                    } else {
                        cell % columns
                    }
                };
                let paths: Vec<_> = (0..count)
                    .filter(|&c| of(c) == i)
                    .map(|c| [child, c])
                    .collect();
                let paths: Vec<&[usize]> = paths.iter().map(<[usize; 2]>::as_slice).collect();
                return self.try_parts(h, &paths);
            }
        }
        // far less than what separates two lines, and more than what rounding does
        let near = (group.width() + group.height()) * 1e-4;
        let children = group.own_children().iter().enumerate();
        let mut places: Vec<(usize, f32)> = children
            .filter(|(_, child)| child.bounding_box().is_some())
            .map(|(child, item)| (child, place(item.center())))
            .collect();
        places.sort_by(|a, b| a.1.total_cmp(&b.1));
        let lines: Vec<_> = places.chunk_by(|a, b| b.1 - a.1 <= near).collect();
        let Some(line) = lines.get(i) else {
            let (name, count) = (self.timeline.name_of(h.id), lines.len());
            let s = if count == 1 { "" } else { "s" };
            return Err(format!(
                "{name} has no {what} {i}: it has {count} {what}{s}"
            ));
        };
        let mut line: Vec<[usize; 1]> = line.iter().map(|&(child, _)| [child]).collect();
        line.sort_unstable(); // as they are in the group
        let paths: Vec<&[usize]> = line.iter().map(<[usize; 1]>::as_slice).collect();
        self.try_parts(h, &paths)
    }
}

/// The value, or a panic with the `fernim: ` prefix.
pub(crate) fn or_panic<T>(r: Result<T, String>) -> T {
    r.unwrap_or_else(|e| panic!("fernim: {e}"))
}
