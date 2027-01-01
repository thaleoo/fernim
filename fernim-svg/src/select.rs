use crate::SvgItem;
use fernim_core::item::VItem;
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;

/// Most ids listed in the panic message of [`SvgHandleExt::select_id`].
const MAX_LISTED: usize = 10;

mod sealed {
    /// Only `Handle<SvgItem>` implements the selection trait.
    pub trait Sealed {}
}

/// Selecting parts of an [`SvgItem`] by SVG `id`, from its handle.
///
/// The target comes from [`Handle::part`](fernim_core::timeline::Handle::part): it
/// is the subtree of that element itself, so animating it moves only it. Two
/// elements that do not contain one another can be animated at the same time.
///
/// A selection is looked up each time it is used, against the state the item
/// has then; one used in a `play` is looked up when the `play` begins (see
/// [`Target`]). [`Scene::resolve`](fernim_core::scene::Scene::resolve) turns
/// it into a handle, which `Scene::get` needs. After
/// [`Scene::set`](fernim_core::scene::Scene::set) replaces the item, a
/// selection goes by the ids of the new one.
///
/// # After a `Transform`
///
/// An id stands for a position in the tree the SVG was converted to. A
/// `Transform` changes the drawing but not the ids, so afterwards an id can
/// give an unrelated element, or none. Calling `Scene::resolve` before the
/// `Transform` does not help: a handle keeps a position, not an element. To
/// follow the elements, use a `ReplacementTransform` and select on the target
/// item.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_svg::{SvgHandleExt, SvgItem};
///
/// let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
///     <g id="a"><rect width="40" height="50"/></g>
///     <g id="b"><rect x="60" width="40" height="50"/></g>
/// </svg>"##;
/// let mut sc = Scene::new(SceneConfig::default());
/// let h = sc.add(SvgItem::from_str(svg)?);
/// sc.play(h.select_id("a").anim().shift(UP));
/// assert!(sc.get(h).part("a").unwrap().center().y > 0.5);
/// assert!(sc.try_resolve(h.select_id("missing")).is_none());
/// # Ok::<(), fernim_svg::SvgError>(())
/// ```
pub trait SvgHandleExt: Copy + sealed::Sealed {
    /// The element with this `id`.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if the item has no
    /// element with that id (the message lists up to 10 known ids), or if the
    /// element is no longer in the tree or is only drawn by an updater.
    fn select_id(self, id: &str) -> Target<VItem>;
}

/// The message for an id that gives no element of `item`, which is what is seen.
fn missing(item: &SvgItem, id: &str) -> String {
    if item.ids().contains_key(id) {
        return format!(
            "the SVG element with id {id:?} is no longer in the item because a Transform \
             changed the drawing; use a ReplacementTransform and select on the target item"
        );
    }
    let mut known: Vec<&str> = item.ids().keys().map(String::as_str).collect();
    known.sort_unstable();
    let total = known.len();
    known.truncate(MAX_LISTED);
    let more = if total > MAX_LISTED {
        format!(", ... ({total} in total)")
    } else {
        String::new()
    };
    format!(
        "SVG has no element with id {id:?}; known ids: [{}{more}]",
        known
            .iter()
            .map(|k| format!("{k:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

impl sealed::Sealed for Handle<SvgItem> {}

/// The piece that a file picks in the way `how`.
#[cfg(feature = "files")]
pub(crate) fn pieces(
    item: &SvgItem,
    how: &str,
    what: &fernim_core::file::Value,
) -> Result<Vec<Vec<usize>>, String> {
    if how != "id" {
        return Err(format!("the pieces of an SVG are not picked with `{how}`"));
    }
    let id: String = fernim_core::file::args(how, what)?;
    item.part(&id).ok_or_else(|| missing(item, &id))?;
    Ok(vec![item.ids()[&id].clone()])
}

impl SvgHandleExt for Handle<SvgItem> {
    fn select_id(self, id: &str) -> Target<VItem> {
        #[cfg(feature = "files")]
        let name = id;
        let id = id.to_string();
        let target = Target::new(move |sc| {
            let item = sc.get(self);
            if item.part(&id).is_none() {
                return Err(missing(item, &id));
            }
            let path = item.ids()[&id].clone();
            // `item` is what is seen, and a part has to be in what is recorded.
            sc.try_resolve(self.part(&path)).ok_or_else(|| {
                format!(
                    "the SVG element with id {id:?} is only drawn by an updater; to select it, \
                     put it in the item with Scene::set"
                )
            })
        });
        #[cfg(feature = "files")]
        let target = target.said(self, "id", name.into());
        target
    }
}
