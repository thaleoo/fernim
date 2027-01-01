//! [`FrameEffect`](struct@FrameEffect): some items seen through a shader, and
//! [`Mask`](struct@Mask), through others.

use super::{Addable, FrameRect, IntoTarget, Scene, UpdateCx, or_panic};
use crate::anim::{AnimBuilder, step};
#[cfg(feature = "files")]
use crate::file::SceneObject;
use crate::item::{
    Interpolate, Item, Kind, Offscreen, Param, Placement, RenderList, Shader, VItem, Visual,
};
use crate::timeline::{Captured, Handle, ItemId};
use std::fmt;
use std::sync::Arc;

type FindFn = dyn Fn(&mut Scene, bool) -> ItemId + Send + Sync;

/// How to find an item in the scene, and show it if it is asked to and it is hidden.
#[doc(hidden)]
#[derive(Clone)]
pub struct Find(Arc<FindFn>);

/// Items of the scene that are drawn apart, and seen through a [`Shader`].
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = sc.add(Square(2.0).fill(BLUE, 0.5));
/// let glitch = FrameEffect(square, Shader::glitch()).on(&mut sc);
/// sc.play(FadeIn(glitch));
/// sc.play((
///     square.anim().rotate(PI),
///     glitch.anim().param("strength", 0.05),
/// ));
/// sc.play(FadeOut(glitch)); // and now they are seen as they are
/// ```
///
/// It takes a handle, or several in a tuple of 2 to 12, an array or a `Vec`.
/// [`FrameEffect::scene`] takes all that there is.
///
/// While it is shown the items are only drawn in it, and they still move and change as always.
/// It covers the image, wherever they are, so moving it does nothing. Its opacity is how much of
/// it there is: at a half, each pixel is halfway between the items as they are and what the
/// shader makes of them. So [`FadeIn`](struct@crate::anim::FadeIn) and
/// [`FadeOut`](struct@crate::anim::FadeOut) bring it in and out, and
/// [`opacity`](AnimBuilder::opacity) leaves it in between.
///
/// The effect goes over the items of its [`z_index`](VItem#structfield.z_index), which is `0` if
/// it is not changed. Those in it hide each other as in the scene, but between them and the rest
/// nothing is hidden by depth. They are not seen in an [`Inset`](struct@super::Inset), unless it is
/// in the same effect.
///
/// Another effect can take this one. An item in two that do not take each other is drawn in
/// both.
///
/// # Panics
///
/// Adding it panics if one of the items is of another scene, or a part of an item.
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone)]
pub struct FrameEffect {
    of: Option<Vec<Find>>,
    mask: Option<Vec<Find>>,
    shader: Shader,
}

impl FrameEffect {
    /// What `shader` makes of `items`.
    pub fn new(items: impl Affected, shader: Shader) -> Self {
        Self {
            of: Some(items.find()),
            mask: None,
            shader,
        }
    }

    /// What `shader` makes of the whole scene but its background: all the items that are not in
    /// another effect, also those that are added later. Of two like this, the second one takes
    /// the first.
    pub fn scene(shader: Shader) -> Self {
        Self {
            of: None,
            mask: None,
            shader,
        }
    }
}

/// [`FrameEffect::new`] without `::new`: what `shader` makes of `items`.
#[allow(non_snake_case)]
pub fn FrameEffect(items: impl Affected, shader: Shader) -> FrameEffect {
    FrameEffect::new(items, shader)
}

impl fmt::Debug for FrameEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("FrameEffect");
        out.field("shader", &self.shader).finish_non_exhaustive()
    }
}

/// What a [`FrameEffect`](struct@FrameEffect) takes: an item of the scene, or several in a tuple of
/// 2 to 12, an array or a `Vec`.
///
/// It cannot be implemented outside this crate.
pub trait Affected: sealed::Sealed {
    /// How to find each one.
    #[doc(hidden)]
    fn find(self) -> Vec<Find>;
}

mod sealed {
    use super::IntoTarget;

    /// Keeps [`Affected`](super::Affected) for the types of this module.
    pub trait Sealed {}
    impl<X: IntoTarget> Sealed for X {}
    impl<X: IntoTarget> Sealed for Vec<X> {}
    impl<X: IntoTarget, const N: usize> Sealed for [X; N] {}
}

fn one(item: impl IntoTarget) -> Find {
    let target = item.into_target();
    Find(Arc::new(move |scene, show| {
        let h = scene.resolve(&target);
        if show && !scene.is_shown(h) {
            scene.show_at(h, scene.time());
            scene.aloud(|scene| scene.said_show(h));
        }
        h.id
    }))
}

impl<X: IntoTarget> Affected for X {
    fn find(self) -> Vec<Find> {
        vec![one(self)]
    }
}

impl<X: IntoTarget> Affected for Vec<X> {
    fn find(self) -> Vec<Find> {
        self.into_iter().map(one).collect()
    }
}

impl<X: IntoTarget, const N: usize> Affected for [X; N] {
    fn find(self) -> Vec<Find> {
        self.map(one).into()
    }
}

macro_rules! tuple_affected {
    ($($name:ident),+) => {
        impl<$($name: IntoTarget),+> sealed::Sealed for ($($name,)+) {}

        impl<$($name: IntoTarget),+> Affected for ($($name,)+) {
            fn find(self) -> Vec<Find> {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                vec![$(one($name)),+]
            }
        }
    };
}
crate::short::tuples!(tuple_affected);

/// An effect as it is in a file, also that of a [`Mask`](struct@Mask).
#[cfg(feature = "files")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EffectData {
    /// Without them, all that is below it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    items: Option<Vec<AnyItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mask: Option<Vec<AnyItem>>,
    shader: Shader,
}

/// An item of any type.
#[cfg(feature = "files")]
pub(crate) struct AnyItem(pub(crate) ItemId);

#[cfg(feature = "files")]
impl SceneObject for EffectData {
    const NAME: &'static str = "FrameEffect";
}

#[cfg(feature = "files")]
impl Addable for EffectData {
    type Item = EffectView;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<EffectView> {
        fn find(items: Vec<AnyItem>) -> Vec<Find> {
            // a step of the file has shown those that have to be
            let one = |AnyItem(id)| Find(Arc::new(move |_: &mut Scene, _| id));
            items.into_iter().map(one).collect()
        }
        FrameEffect {
            of: self.items.map(find),
            mask: self.mask.map(find),
            shader: self.shader,
        }
        .add_to(scene, visible)
    }
}

impl Addable for FrameEffect {
    type Item = EffectView;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<EffectView> {
        let whole = |scene: &mut Scene, finds: Vec<Find>, show: bool| {
            let ids = finds
                .iter()
                .map(|find| (find.0)(scene, show))
                .collect::<Vec<_>>();
            for id in &ids {
                assert!(
                    scene.timeline.part(*id).is_none(),
                    "fernim: {} is a part; an effect takes whole items",
                    scene.timeline.name_of(*id)
                );
            }
            ids
        };
        let of = match self.of {
            None => Captured::Scene,
            Some(finds) => Captured::Items(whole(scene, finds, false)),
        };
        let mask = self.mask.map(|finds| whole(scene, finds, true));
        #[cfg(feature = "files")]
        let saved = EffectData {
            items: match &of {
                Captured::Scene => None,
                Captured::Items(ids) => Some(ids.iter().map(|id| AnyItem(*id)).collect()),
            },
            mask: (mask.as_ref()).map(|ids| ids.iter().map(|id| AnyItem(*id)).collect()),
            shader: self.shader.clone(),
        };
        let h = scene.quietly(|scene| {
            let mut root = VItem::empty();
            root.fill.opacity = 1.0;
            root.placement = Some(Placement::Screen);
            let has_clock = self.shader.source().contains("time");
            let view = EffectView {
                root,
                shader: self.shader,
                time: 0.0,
            };
            let h = scene.add_item(view, visible);
            scene.timeline.capture(h.id, of);
            if let Some(mask) = mask {
                let now = scene.time();
                scene.timeline.capture_mask(h.id, mask, now);
            }
            // without it, what does not change is not drawn again
            if has_clock {
                scene.always(h, |view: &mut EffectView, cx: &mut UpdateCx| {
                    view.time = cx.t_local();
                });
            }
            h
        });
        #[cfg(feature = "files")]
        scene.said_object(h, visible, <EffectData as SceneObject>::NAME, &saved);
        h
    }
}

/// Items of the scene that are only seen where others are: a mask.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let photo = sc.add(Rectangle(8.0, 4.0).fill(BLUE, 1.0));
/// let hole = Circle(1.0).on(&mut sc);
/// let mask = Mask(photo, hole).feather(0.1).on(&mut sc);
/// sc.play(FadeIn(mask)); // now only a circle of it is seen
/// sc.play(hole.anim().shift(RIGHT).scale(1.5));
/// sc.play(mask.anim().param("invert", 1.0)); // and now all but the circle
/// ```
///
/// Both sides take what a [`FrameEffect`](struct@FrameEffect) does: a handle, or several in a
/// tuple, an array or a `Vec`. [`Mask::scene`] takes the whole scene.
///
/// What counts of the shapes is how opaque they are, not their color, and a shape without fill
/// counts as if it was filled as its outline is. Of several shapes, all of them count: it is
/// their union. For what is common to two, put a mask in another one:
/// `Mask(Mask(text, one).on(sc), other)`.
///
/// Since it is added the shapes are not drawn on their own, and if they were hidden they are
/// shown. They still move, change and fade as always, and what is seen changes with them:
/// without the shapes nothing is seen. To see one too, add another like it.
///
/// It is a [`FrameEffect`](struct@FrameEffect), and what is said there goes for it: its opacity
/// is how much of the mask there is, and without it the items are seen whole. Its parameters are
/// `feather` and `invert`, both numbers.
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
pub struct Mask {
    effect: FrameEffect,
}

impl Mask {
    /// Only what there is of `items` where `shapes` are.
    pub fn new(items: impl Affected, shapes: impl Affected) -> Self {
        Self::of(FrameEffect::new(items, Shader::mask()), shapes)
    }

    /// Only what there is of the whole scene but its background where `shapes` are: see
    /// [`FrameEffect::scene`].
    pub fn scene(shapes: impl Affected) -> Self {
        Self::of(FrameEffect::scene(Shader::mask()), shapes)
    }

    fn of(mut effect: FrameEffect, shapes: impl Affected) -> Self {
        effect.mask = Some(shapes.find());
        Self { effect }
    }

    /// Makes its edge soft, about `width` units of the frame wide (`0` if it is not set). It is
    /// the parameter `feather`.
    pub fn feather(mut self, width: f32) -> Self {
        self.effect.shader = self.effect.shader.param("feather", width);
        self
    }

    /// Shows what is out of the shapes, and not what is in them. It is the parameter `invert`,
    /// which goes from `0` to `1`.
    pub fn invert(mut self) -> Self {
        self.effect.shader = self.effect.shader.param("invert", 1.0);
        self
    }
}

/// [`Mask::new`] without `::new`: only what there is of `items` where `shapes` are.
#[allow(non_snake_case)]
pub fn Mask(items: impl Affected, shapes: impl Affected) -> Mask {
    Mask::new(items, shapes)
}

impl Addable for Mask {
    type Item = EffectView;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<EffectView> {
        self.effect.add_to(scene, visible)
    }
}

/// A [`FrameEffect`](struct@FrameEffect) in a scene, or a [`Mask`](struct@Mask). Its parameters are animated with
/// [`param`](AnimBuilder::param), and the opacity of the fill of its
/// [root](Visual::root) is how much of the effect there is.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectView {
    /// It has no points: only its opacity and its `z_index` count.
    root: VItem,
    shader: Shader,
    /// The seconds since it was added.
    time: f32,
}

impl EffectView {
    /// Its shader, with the values that the parameters have now.
    pub fn shader(&self) -> &Shader {
        &self.shader
    }

    /// Changes a parameter, as in `sc.set(effect, |e| e.set_param("strength", 0.1))`.
    ///
    /// # Panics
    ///
    /// If the shader has no parameter with this name and of the type of `value`.
    #[track_caller]
    pub fn set_param(&mut self, name: &str, value: impl Into<Param>) {
        or_panic(self.shader.set(name, value.into()));
    }
}

impl Item for EffectView {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        let mut root = self.root.clone();
        let offscreen = Offscreen::empty(self.shader.clone(), self.time);
        root.kind = Kind::Offscreen(Arc::new(offscreen));
        out.push(&root);
    }

    crate::anim::fields::saved_visual!();

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        use crate::file::{args as arg, no_step};
        Ok(match name {
            "param" => {
                let (param, value): (String, Param) = arg(name, args)?;
                b.param(&param, value)
            }
            _ => return Err(no_step(name)),
        })
    }
}

impl Visual for EffectView {
    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl Interpolate for EffectView {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            root: self.root.interpolate(&other.root, t),
            shader: self.shader.interpolate(&other.shader, t),
            time: self.time + (other.time - self.time) * t,
        }
    }
}

impl AnimBuilder<EffectView> {
    /// Takes a parameter of the shader to `value`.
    ///
    /// # Panics
    ///
    /// When played, if the shader has no parameter with this name and of the type of `value`.
    pub fn param(self, name: &str, value: impl Into<Param>) -> Self {
        let (name, value) = (name.to_owned(), value.into());
        step!(self, param(name, value), {
            self.op(move |_, a, out| {
                let from = out.shader.get(&name).unwrap_or(value);
                let to = if a == 1.0 {
                    value
                } else {
                    from.interpolate(&value, a)
                };
                or_panic(out.shader.set(&name, to));
            })
        })
    }
}
