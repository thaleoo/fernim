//! What is drawn on some axes from a formula, as it is in a file: [`OnAxes`].

use super::graph::{CurveData, PolarCurveData};
use super::redraw::Drawing;
use super::shapes::saved::{
    AreaData, AxisLineData, ComplexAxisLineData, PolarAreaData, PolarRiemannData, PolarSecantData,
    PolarTangentData, RiemannData, SecantData, TangentData,
};
use super::{CoordSystem, Graph};
use crate::file::{SceneObject, value};
use crate::item::functions::{DEFAULT_SAMPLES, MAX_SAMPLES, Sampler};
use crate::scene::{Addable, Live, Scene};
use crate::timeline::{Handle, ItemId};
use serde::de::{DeserializeOwned, Error as _};
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// The parameters of a [`Drawing`], without its axes.
pub(crate) trait DrawnOn: Serialize + DeserializeOwned + 'static {
    /// Its name in a file.
    const NAME: &'static str;
    /// The axes that it is drawn on.
    type On: CoordSystem;
    type Drawing: Drawing + 'static;

    /// Those of `drawing`. `None` if it has a closure, or it is of another name.
    fn of(drawing: &Self::Drawing) -> Option<Self>;
    /// What they draw.
    fn drawing(self) -> Result<Self::Drawing, String>;

    /// How `drawing` is in a file.
    fn saved(drawing: &Self::Drawing) -> Option<Saved> {
        Some(Saved {
            name: Self::NAME,
            // what cannot be written is told as what is drawn from a closure
            params: value(&Self::of(drawing)?).ok()?,
            read: read::<Self>,
        })
    }
}

pub(crate) type Read = fn(&Value) -> Result<(Arc<dyn Drawing>, Value), String>;

fn read<D: DrawnOn>(params: &Value) -> Result<(Arc<dyn Drawing>, Value), String> {
    let data = D::deserialize(params).map_err(|e| e.to_string())?;
    let known = value(&data).map_err(|e| e.to_string())?;
    Ok((Arc::new(data.drawing()?), known))
}

/// A [`Drawing`] as it is in a file, without its axes.
#[derive(Clone)]
pub(crate) struct Saved {
    pub(crate) name: &'static str,
    pub(crate) params: Value,
    /// What draws it from other parameters. It also gives those that it knows, as they are written.
    pub(crate) read: Read,
}

impl Saved {
    /// The same with its axes.
    pub(crate) fn on(&self, axes: ItemId) -> Value {
        let mut all = Map::new();
        all.insert("on".into(), json!(crate::file::mark(axes)));
        all.extend(self.params.as_object().cloned().unwrap_or_default());
        Value::Object(all)
    }
}

/// What a file has: the parameters, and `on`, the axes.
pub(crate) struct OnAxes<D: DrawnOn> {
    on: Handle<D::On>,
    data: D,
}

impl<D: DrawnOn> Serialize for OnAxes<D> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut all = value(&self.data).map_err(S::Error::custom)?;
        all["on"] = value(&self.on).map_err(S::Error::custom)?;
        all.serialize(s)
    }
}

impl<'de, D: DrawnOn> Deserialize<'de> for OnAxes<D> {
    fn deserialize<De: Deserializer<'de>>(d: De) -> Result<Self, De::Error> {
        // by hand, because with `flatten` a field with a wrong name would be ignored
        let mut fields = Map::<String, Value>::deserialize(d)?;
        let on = fields.shift_remove("on");
        let on = on.ok_or_else(|| De::Error::missing_field("on"))?;
        Ok(Self {
            on: Deserialize::deserialize(on).map_err(De::Error::custom)?,
            data: D::deserialize(Value::Object(fields)).map_err(De::Error::custom)?,
        })
    }
}

impl<D: DrawnOn> Addable for OnAxes<D> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        let drawing = self.data.drawing();
        let drawing = drawing.unwrap_or_else(|e| panic!("fernim: {e}"));
        Graph::add_on(Arc::new(drawing), self.on, scene, visible)
    }
}

impl<D: DrawnOn> SceneObject for OnAxes<D> {
    const NAME: &'static str = D::NAME;

    fn live(self) -> Result<Live<Graph>, String> {
        Ok(drawn_again(self.on, &self.data.drawing()?))
    }
}

/// `drawing`, drawn again on `on` at every instant.
#[track_caller]
pub(super) fn drawn_again<S: CoordSystem>(on: Handle<S>, drawing: &dyn Drawing) -> Live<Graph> {
    let Some(saved) = drawing.saved() else {
        panic!(
            "fernim: a formula cannot change what is drawn from a closure: give the function as \
             text too, with `tangent_expr`, `area_expr` and the others"
        );
    };
    Live::on_axes(on, saved)
}

/// The method of what is described on a handle.
macro_rules! live {
    () => {
        crate::coords::on_axes::live!(drawing);
    };
    ($drawing:ident) => {
        /// Makes `what` follow a formula, which is written as text: see
        /// [`ItemExt::live`](crate::item::ItemExt::live).
        ///
        /// `what` is a parameter, with the name that it has in a [file](crate::file), or a step of
        /// [`anim`](crate::timeline::Handle::anim). It is drawn at every instant on the axes as
        /// they are then.
        ///
        /// # Panics
        ///
        /// The same, and if the function is a closure.
        #[track_caller]
        pub fn live(self, what: &str, formula: &str) -> crate::scene::Live<Graph> {
            crate::coords::on_axes::drawn_again(self.on, &self.$drawing).live(what, formula)
        }
    };
}
pub(super) use live;

/// Lets a file have all of them.
pub(crate) fn register(r: &mut crate::file::Registry) {
    r.in_scene::<OnAxes<CurveData>>()
        .in_scene::<OnAxes<PolarCurveData>>()
        .in_scene::<OnAxes<AreaData>>()
        .in_scene::<OnAxes<RiemannData>>()
        .in_scene::<OnAxes<TangentData>>()
        .in_scene::<OnAxes<SecantData>>()
        .in_scene::<OnAxes<AxisLineData>>()
        .in_scene::<OnAxes<PolarAreaData>>()
        .in_scene::<OnAxes<PolarRiemannData>>()
        .in_scene::<OnAxes<PolarTangentData>>()
        .in_scene::<OnAxes<PolarSecantData>>()
        .in_scene::<OnAxes<ComplexAxisLineData>>();
}

// ---- What the parameters have in common ----

/// `value`, if it is not that by default.
pub(super) fn unless<T: PartialEq>(value: T, default: &T) -> Option<T> {
    Some(value).filter(|v| v != default)
}

/// The bounds in order. They can be the same: with a formula, one can go through the other.
pub(super) fn ordered(from: f32, to: f32) -> Result<(f32, f32), String> {
    if from.is_finite() && to.is_finite() {
        return Ok((from.min(to), from.max(to)));
    }
    Err(format!("the bounds have to be finite, got {from} and {to}"))
}

pub(super) fn sampler(
    samples: Option<usize>,
    discontinuities: Vec<f32>,
    smoothing: Option<bool>,
) -> Result<Sampler, String> {
    let n = samples.unwrap_or(DEFAULT_SAMPLES);
    if !(2..=MAX_SAMPLES).contains(&n) {
        return Err(format!(
            "it needs between 2 and {MAX_SAMPLES} samples, got {n}"
        ));
    }
    Ok(Sampler {
        samples: n,
        discontinuities,
        smoothing: smoothing.unwrap_or(true),
    })
}
