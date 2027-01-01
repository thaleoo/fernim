//! What an item was made with: [`Object`], and what was done to it before it was added.

use super::registry::Held;
use super::shape::{Shape, describe_dots};
use super::within::Parts;
use super::{Description, NotSaved, Seen, TOO_DEEP, within};
use crate::item::ext::Step;
use crate::item::{VItem, Visual};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fmt;
use std::panic::RefUnwindSafe;
use std::sync::Arc;

/// Something that draws an item from its parameters, which a file can keep.
///
/// The parameters are the fields of a type of your own. With [`object!`](crate::object) it is
/// used as any item of the library, and [`Registry::object`](super::Registry::object) lets a
/// file have it:
///
/// ```
/// use fernim_core::file::{Object, Registry, SceneFile};
/// use fernim_core::prelude::*;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Clone, Serialize, Deserialize)]
/// struct Plus {
///     size: f32,
///     color: Color,
/// }
///
/// impl Object for Plus {
///     const NAME: &'static str = "docs/plus";
///     type Item = VItem;
///     fn draw(&self) -> VItem {
///         let s = self.size;
///         let lines = [Line((-s, 0.0), (s, 0.0)), Line((0.0, -s), (0.0, s))];
///         VItem::group(lines.map(|l| l.color(self.color).build()).to_vec())
///     }
/// }
/// fernim_core::object!(Plus);
///
/// let mut file = SceneFile::new();
/// file.add("plus", Plus { size: 0.5, color: RED }.shift(UP))?;
///
/// let mut registry = Registry::new();
/// registry.object::<Plus>();
/// let opened = file.open(&registry)?;
/// assert_eq!(opened.get::<VItem>("plus").unwrap().center(), UP);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// A parameter can be a number, a text, a [`Color`](crate::math::color::Color), a
/// [`Paint`](crate::item::Paint), a [`Stroke`](crate::item::Stroke), a
/// [`Fill`](crate::item::Fill), a [`Point`](crate::item::Point) or a `Vec3`, an
/// [`Expr`](crate::math::expr::Expr), another item as a [`VItem`], the path of a file as a [`FilePath`](super::FilePath), and what
/// serde can write of
/// those, such as a `Vec`. It cannot be a closure.
pub trait Object: Clone + Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Its name in the files. One of your own has a prefix and a `/`, as in `"mine/gear"`: those
    /// without it are of the library.
    const NAME: &'static str;
    /// The item that it draws: a [`VItem`], or something with more in it, such as `Axes`.
    type Item: Visual;
    /// Draws it. It should depend on nothing but the parameters.
    fn draw(&self) -> Self::Item;

    /// Draws it for a file, whose parameters may be wrong. The error goes to whoever opens the
    /// file. By default it is [`draw`](Self::draw), and if that panics the message is the error.
    fn try_draw(&self) -> Result<Self::Item, String> {
        Ok(self.draw())
    }
}

/// The item of `object`, which remembers it.
pub fn made<O: Object>(object: O) -> O::Item {
    let mut item = object.draw();
    remember(item.root_mut(), object);
    item
}

/// [`made`] for what comes from a file.
pub(super) fn try_made<O: Object>(object: O) -> Result<O::Item, String> {
    let mut item = object.try_draw()?;
    remember(item.root_mut(), object);
    Ok(item)
}

/// Lets each [`Object`](crate::file::Object) be used as an item: added to a scene, animated, and
/// placed with `shift` and the like.
#[macro_export]
macro_rules! object {
    ($($t:ty),+ $(,)?) => {$(
        impl $crate::item::IntoItem for $t {
            type Item = <$t as $crate::file::Object>::Item;
            fn into_item(self) -> Self::Item {
                $crate::file::made(self)
            }
        }

        impl From<$t> for $crate::item::VItem {
            fn from(object: $t) -> Self {
                $crate::item::Visual::root(&$crate::file::made(object)).clone()
            }
        }
    )+};
}

/// What draws an item, whatever its type.
trait By: Send + Sync {
    fn name(&self) -> &str;
    /// How it is written, and what that draws when it is read.
    fn write(&self) -> Result<(Description, VItem), NotSaved>;
    /// The parts of its parameters that only a registry can read.
    fn parts(&self) -> Parts {
        Parts::default()
    }
    /// What draws an item with other parameters, if it can.
    fn again(&self) -> Option<Again> {
        None
    }
}

/// What an [`Object`] does with other parameters.
#[derive(Clone, Copy)]
struct Again {
    /// Draws the item.
    draw: fn(&Value) -> Result<Box<dyn Held>, String>,
    /// Those that it knows, as it writes them.
    known: fn(&Value) -> Result<Value, String>,
}

fn again<O: Object>() -> Again {
    fn read<O: Object>(params: &Value) -> Result<O, String> {
        O::deserialize(params).map_err(|e| e.to_string())
    }
    Again {
        draw: |params| Ok(Box::new(try_made(read::<O>(params)?)?)),
        known: |params| to_value(&read::<O>(params)?).map_err(|e| e.to_string()),
    }
}

impl<O: Object> By for O {
    fn name(&self) -> &str {
        O::NAME
    }

    fn write(&self) -> Result<(Description, VItem), NotSaved> {
        within::checking(|| {
            let params = to_value(self)?;
            let read = O::deserialize(&params).map_err(|e| e.to_string());
            let drawn = read.and_then(|read| read.try_draw()).map_err(|e| {
                let name = O::NAME;
                NotSaved::new(format!(
                    "`{name}` cannot be drawn from what is written: {e}"
                ))
            })?;
            let drawn = drawn.root().clone();
            let mut d = Description::new(O::NAME, params);
            if O::NAME.contains('/') {
                d.seen = Seen::of(&drawn);
            }
            Ok((d, drawn))
        })
    }

    fn parts(&self) -> Parts {
        within::parts_of(|| to_value(self))
    }

    fn again(&self) -> Option<Again> {
        Some(again::<O>())
    }
}

/// How an item is made, to make it again with other parameters.
pub(crate) struct Maker {
    again: Again,
    parts: Parts,
    then: Vec<Step>,
}

impl Maker {
    /// How `item` is described, and what makes it again. `None` if it has no parameters.
    pub(crate) fn of<T: Visual>(item: &T) -> (Result<Description, NotSaved>, Option<Self>) {
        let (d, by) = within::describing(|| item.saved());
        let Ok(is) = &d else {
            return (d, None);
        };
        let by = by.filter(|by| Some(by.0.name()) == is.kind());
        let maker = by.and_then(|DrawnBy(by)| {
            Some(Self {
                again: by.again()?,
                parts: by.parts(),
                then: (is.then.iter().map(read_step))
                    .collect::<Result<_, _>>()
                    .ok()?,
            })
        });
        (d, maker)
    }

    /// The parameters that it knows of these, as it writes them.
    pub(crate) fn known(&self, params: &Value) -> Result<Value, String> {
        self.parts.within(|| (self.again.known)(params))
    }

    /// The item with these parameters.
    pub(crate) fn draw<T: Visual>(&self, params: &Value) -> Result<T, String> {
        let mut held = self.parts.within(|| (self.again.draw)(params))?;
        for step in &self.then {
            step.clone().on(held.vitem_mut());
        }
        let item = (*held).as_any().downcast_ref::<T>();
        let root = (held.vitem() as &dyn std::any::Any).downcast_ref::<T>();
        let item = item.or(root).ok_or("it is of another kind")?;
        Ok(item.clone())
    }
}

/// What draws the item that is being described.
pub(super) struct DrawnBy(Arc<dyn By>);

/// An object whose code is not here: it is written as it was read.
pub(super) struct Missing {
    pub(super) name: String,
    pub(super) is: Description,
    pub(super) drawn: VItem,
}

impl By for Missing {
    fn name(&self) -> &str {
        &self.name
    }

    fn write(&self) -> Result<(Description, VItem), NotSaved> {
        Ok((self.is.clone(), self.drawn.clone()))
    }
}

/// `x` as it is in a file. It goes through the text, where an `f32` is `0.1` and not
/// `0.10000000149011612`.
pub(super) fn to_value(x: &impl Serialize) -> Result<Value, NotSaved> {
    let text = serde_json::to_string(x).and_then(|text| serde_json::from_str(&text));
    text.map_err(|e| NotSaved::new(e.to_string()))
}

/// What an item was made with. What was done to it then is in its
/// [`Done`](crate::item::ext::Done).
#[derive(Clone, Default)]
pub(crate) struct Made {
    /// `None` for a group, or if its type tells it better.
    by: Option<Arc<dyn By>>,
}

/// Without this no [`VItem`] could go through a `catch_unwind`, as the compiler does not see
/// what is in a `dyn By`. It has parameters, which nothing here changes: they are only written.
impl RefUnwindSafe for Made {}

impl Made {
    /// Whether something says what drew it.
    pub(super) fn is_drawn(&self) -> bool {
        self.by.is_some()
    }
}

impl fmt::Debug for Made {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let by = self.by.as_ref().map(|by| by.name());
        write!(f, "{by:?}")
    }
}

fn remember_by(root: &mut VItem, by: Arc<dyn By>) {
    root.made = Some(Arc::new(Made { by: Some(by) }));
    root.done = None;
}

/// Makes `root` remember that `object` draws it as it is now.
fn remember<O: Object>(root: &mut VItem, object: O) {
    remember_by(root, Arc::new(object));
}

pub(super) fn remember_missing(root: &mut VItem, missing: Missing) {
    remember_by(root, Arc::new(missing));
}

/// Makes `root` remember `object` as what drew it, before what was done to it since. If
/// something is remembered already, it stays.
#[doc(hidden)]
pub fn remember_before<O: Object>(root: &mut VItem, object: O) {
    let made = Arc::make_mut(root.made.get_or_insert_default());
    made.by.get_or_insert_with(|| Arc::new(object));
}

/// Makes `root` forget what drew it, but not what was done to it since.
#[doc(hidden)]
pub fn forget(root: &mut VItem) {
    if root.made.as_ref().is_some_and(|made| made.by.is_some()) {
        Arc::make_mut(root.made.get_or_insert_default()).by = None;
    }
}

/// Makes `root` forget also what was done to it.
#[doc(hidden)]
pub fn forget_all(root: &mut VItem) {
    root.made = None;
    root.done = None;
}

/// How `root` is made, if it was drawn by an [`Object`] and only moved since.
///
/// That is found by drawing it again from what is written. So whatever else was done to it, or
/// a parameter that is not read as it was, is never lost without notice.
#[doc(hidden)]
pub fn describe_made(root: &VItem) -> Result<Description, NotSaved> {
    let by = root.made.as_ref().and_then(|made| made.by.as_ref());
    let by = by.ok_or_else(|| NotSaved::new("nothing says how it is made"))?;
    let d = describe_by(&**by, root)?;
    within::note_by(|| DrawnBy(by.clone()));
    Ok(d)
}

/// Like [`describe_made`], if `object` is what draws `root`.
#[doc(hidden)]
pub fn describe_as<O: Object>(object: &O, root: &VItem) -> Result<Description, NotSaved> {
    let d = describe_by(object, root)?;
    within::note_by(|| DrawnBy(Arc::new(object.clone())));
    Ok(d)
}

fn describe_by(by: &dyn By, root: &VItem) -> Result<Description, NotSaved> {
    let (mut d, mut drawn) = by.write()?;
    add_steps(&mut d, &mut drawn, root)?;
    if drawn != *root {
        let name = by.name();
        return Err(NotSaved::new(format!(
            "it was changed after `{name}` drew it"
        )));
    }
    Ok(d)
}

/// The step that leaves an item as its points say, whatever drew it.
pub(super) const DRAWN: &str = "drawn";

/// `object`, but with the points of `root`: for an item that was changed by hand and is still of
/// the type that `object` draws.
#[doc(hidden)]
pub fn describe_changed<O: Object>(object: &O, root: &VItem) -> Result<Description, NotSaved> {
    let (mut d, _) = By::write(object)?;
    let shape = describe_shape(root)?;
    let (_, points) = shape
        .made_with()
        .filter(|(name, _)| *name == "shape")
        .ok_or_else(|| NotSaved::new("it is not made of curves"))?;
    d.then = vec![serde_json::json!({ DRAWN: points })];
    Ok(d)
}

fn steps(v: &VItem) -> &[Step] {
    v.done.as_ref().map_or(&[], |done| done.steps())
}

/// Writes what was done to `v`, and does the same to `drawn`.
fn add_steps(d: &mut Description, drawn: &mut VItem, v: &VItem) -> Result<(), NotSaved> {
    for step in steps(v) {
        let step = to_value(step)?;
        read_step(&step).map_err(NotSaved::new)?.apply(drawn);
        d.then.push(step);
    }
    Ok(())
}

pub(super) fn read_step(step: &Value) -> Result<Step, String> {
    use serde::Deserialize;
    Step::deserialize(step).map_err(|e| format!("{step} is nothing to do to an item: {e}"))
}

/// Whether it only holds its children.
fn is_group(v: &VItem) -> bool {
    v.points.is_empty() && !v.children.is_empty()
}

/// How `v` was made and what that draws, which may not be how it is now. What nothing says how
/// to make is taken `as_it_is`, if what is around it did not move it.
fn rebuild(v: &VItem, as_it_is: bool) -> Option<(Description, VItem)> {
    let by = v.made.as_ref().and_then(|made| made.by.as_ref());
    let (mut d, mut drawn) = if let Some(by) = by {
        by.write().ok()?
    } else if is_group(v) {
        let as_it_is = as_it_is && steps(v).is_empty();
        let children = v.children.iter().map(|c| rebuild(c, as_it_is));
        let (children, drawn): (Vec<_>, Vec<_>) =
            children.collect::<Option<Vec<_>>>()?.into_iter().unzip();
        (group(&children).ok()?, VItem::group(drawn))
    } else if as_it_is {
        return Some((describe_shape(v).ok()?, v.clone()));
    } else {
        return None;
    };
    add_steps(&mut d, &mut drawn, v).ok()?;
    Some((d, drawn))
}

fn group(children: &[Description]) -> Result<Description, NotSaved> {
    Ok(Description::new("group", to_value(&children)?))
}

/// How many groups there may be inside each other. Each one is three levels of JSON, and
/// `serde_json` reads 128.
const MOST_GROUPS: usize = 30;

fn is_deeper(v: &VItem, than: usize) -> bool {
    than == 0 || v.children.iter().any(|c| is_deeper(c, than - 1))
}

/// How it is made, or else the group that it is, or else its points.
pub(crate) fn describe_vitem(v: &VItem) -> Result<Description, NotSaved> {
    if is_deeper(v, MOST_GROUPS) {
        return Err(NotSaved::new(TOO_DEEP));
    }
    if let Some((d, drawn)) = rebuild(v, true)
        && drawn == *v
    {
        if let Some(by) = v.made.as_ref().and_then(|made| made.by.clone()) {
            within::note_by(|| DrawnBy(by));
        }
        return Ok(d);
    }
    if is_group(v) && VItem::group(v.children.clone()) == *v {
        let children = v.children.iter().map(describe_vitem);
        return group(&children.collect::<Result<Vec<_>, _>>()?);
    }
    describe_shape(v)
}

/// Its points, one by one.
fn describe_shape(v: &VItem) -> Result<Description, NotSaved> {
    if let Some(dots) = describe_dots(v) {
        return dots;
    }
    let params = to_value(&Shape::of(v)?)?;
    let again = Shape::read(&params).map_err(NotSaved::new)?;
    if again != *v {
        return Err(NotSaved::new("its shape cannot be read back as it is"));
    }
    Ok(Description::new("shape", params))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_and_exact() {
        assert_eq!(to_value(&0.1_f32).unwrap().to_string(), "0.1");
        for x in [
            0.1_f32,
            1.0 / 3.0,
            f32::MIN_POSITIVE,
            f32::MAX,
            -7.3e-9,
            -0.0,
        ] {
            let v = to_value(&x).unwrap();
            assert_eq!(
                serde_json::from_value::<f32>(v).unwrap().to_bits(),
                x.to_bits()
            );
        }
        let x = f64::from(0.1_f32);
        assert_eq!(to_value(&x).unwrap().as_f64(), Some(x));
    }
}
