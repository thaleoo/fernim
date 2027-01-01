//! The shapes that explain a curve, as they are in a file.

use super::{Chord, MAX_RECTANGLES, Rectangles, Region, RiemannSide, ToAxis};
use crate::coords::graph::CurveFn;
use crate::coords::on_axes::{DrawnOn, ordered, sampler, unless};
use crate::coords::{ComplexPlane, PolarPlane};
use crate::item::functions::DEFAULT_SAMPLES;
use crate::item::{Fill, Paint, Stroke};
use crate::math::expr::Expr;
use serde::{Deserialize, Serialize};
use std::ops::Not;

/// An [`Area`](super::Area).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AreaData {
    expr: Expr,
    /// The other curve, in the place of the axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    other: Option<Expr>,
    from: f32,
    to: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    samples: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    discontinuities: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    smoothing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

impl DrawnOn for AreaData {
    const NAME: &'static str = "Area";
    type On = crate::coords::Axes;
    type Drawing = Region;

    fn of(area: &Region) -> Option<Self> {
        let default = Region::new(area.top.clone(), None, area.bounds);
        let other = match &area.bottom {
            Some(f) => Some(f.expr.clone()?),
            None => None,
        };
        Some(Self {
            expr: area.top.expr.clone()?,
            other,
            from: area.bounds.0,
            to: area.bounds.1,
            samples: unless(area.sampler.samples, &DEFAULT_SAMPLES),
            discontinuities: area.sampler.discontinuities.clone(),
            smoothing: unless(area.sampler.smoothing, &true),
            stroke: unless(area.stroke.clone(), &default.stroke),
            fill: unless(area.fill.clone(), &default.fill),
            backdrop: area.backdrop.clone(),
        })
    }

    fn drawing(self) -> Result<Region, String> {
        let (top, other) = (
            CurveFn::of_expr(self.expr),
            self.other.map(CurveFn::of_expr),
        );
        let area = Region::new(top, other, ordered(self.from, self.to)?);
        Ok(Region {
            sampler: sampler(self.samples, self.discontinuities, self.smoothing)?,
            stroke: self.stroke.unwrap_or(area.stroke),
            fill: self.fill.unwrap_or(area.fill),
            backdrop: self.backdrop,
            ..area
        })
    }
}

/// The rectangles of [`Riemann`](super::Riemann).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RiemannData {
    expr: Expr,
    from: f32,
    to: f32,
    count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    side: Option<RiemannSide>,
    /// The paint of the first one and that of the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paints: Option<[Paint; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

impl DrawnOn for RiemannData {
    const NAME: &'static str = "Riemann";
    type On = crate::coords::Axes;
    type Drawing = Rectangles;

    fn of(all: &Rectangles) -> Option<Self> {
        let default = Rectangles::new(all.func.clone(), all.bounds, all.count);
        Some(Self {
            expr: all.func.expr.clone()?,
            from: all.bounds.0,
            to: all.bounds.1,
            count: all.count,
            side: unless(all.side, &default.side),
            paints: unless(all.paints.clone(), &default.paints),
            opacity: unless(all.opacity, &default.opacity),
            stroke: unless(all.stroke.clone(), &default.stroke),
            backdrop: all.backdrop.clone(),
        })
    }

    fn drawing(self) -> Result<Rectangles, String> {
        let count = self.count;
        if !(1..=MAX_RECTANGLES).contains(&count) {
            return Err(format!(
                "there have to be between 1 and {MAX_RECTANGLES} rectangles, got {count}"
            ));
        }
        let func = CurveFn::of_expr(self.expr);
        let all = Rectangles::new(func, ordered(self.from, self.to)?, count);
        Ok(Rectangles {
            side: self.side.unwrap_or(all.side),
            paints: self.paints.unwrap_or(all.paints),
            opacity: self.opacity.unwrap_or(all.opacity),
            stroke: self.stroke.unwrap_or(all.stroke),
            backdrop: self.backdrop,
            ..all
        })
    }
}

/// How a [`SlopeLine`](super::SlopeLine) is, but for where it touches the curve.
type Style = (Option<f32>, Option<Stroke>, Option<Stroke>);

fn style(line: &Chord) -> Style {
    let default = Chord::new(line.func.clone(), line.x, None);
    let stroke = unless(line.stroke.clone(), &default.stroke);
    (line.length, stroke, line.backdrop.clone())
}

fn chord(
    expr: Expr,
    x: (f32, Option<f32>),
    (length, stroke, backdrop): Style,
) -> Result<Chord, String> {
    if let Some(length) = length.filter(|l| !(l.is_finite() && *l > 0.0)) {
        return Err(format!(
            "the length of a line must be positive and finite, got {length}"
        ));
    }
    let line = Chord::new(CurveFn::of_expr(expr), x.0, x.1);
    Ok(Chord {
        length,
        stroke: stroke.unwrap_or(line.stroke),
        backdrop,
        ..line
    })
}

/// A [`SlopeLine`](super::SlopeLine) that is a tangent.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TangentData {
    expr: Expr,
    x: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    length: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

impl DrawnOn for TangentData {
    const NAME: &'static str = "Tangent";
    type On = crate::coords::Axes;
    type Drawing = Chord;

    fn of(line: &Chord) -> Option<Self> {
        let (length, stroke, backdrop) = style(line);
        Some(Self {
            expr: line.func.expr.clone()?,
            x: line.x,
            length,
            stroke,
            backdrop,
        })
    }

    fn drawing(self) -> Result<Chord, String> {
        let style = (self.length, self.stroke, self.backdrop);
        chord(self.expr, (self.x, None), style)
    }
}

/// A [`SlopeLine`](super::SlopeLine) that is a secant.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SecantData {
    expr: Expr,
    x1: f32,
    x2: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    length: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

impl DrawnOn for SecantData {
    const NAME: &'static str = "Secant";
    type On = crate::coords::Axes;
    type Drawing = Chord;

    fn of(line: &Chord) -> Option<Self> {
        let (length, stroke, backdrop) = style(line);
        Some(Self {
            expr: line.func.expr.clone()?,
            x1: line.x,
            x2: line.other?,
            length,
            stroke,
            backdrop,
        })
    }

    fn drawing(self) -> Result<Chord, String> {
        let style = (self.length, self.stroke, self.backdrop);
        chord(self.expr, (self.x1, Some(self.x2)), style)
    }
}

/// An [`AxisLine`](super::AxisLine).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AxisLineData {
    x: f32,
    y: f32,
    /// Whether it goes to the x axis, and not to the other one.
    vertical: bool,
    #[serde(default, skip_serializing_if = "Not::not")]
    dashed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

impl DrawnOn for AxisLineData {
    const NAME: &'static str = "AxisLine";
    type On = crate::coords::Axes;
    type Drawing = ToAxis;

    fn of(line: &ToAxis) -> Option<Self> {
        let default = ToAxis::new(line.point.x, line.point.y, line.vertical);
        Some(Self {
            x: line.point.x,
            y: line.point.y,
            vertical: line.vertical,
            dashed: line.dashed,
            stroke: unless(line.stroke.clone(), &default.stroke),
            backdrop: line.backdrop.clone(),
        })
    }

    fn drawing(self) -> Result<ToAxis, String> {
        let line = ToAxis::new(self.x, self.y, self.vertical);
        Ok(ToAxis {
            dashed: self.dashed,
            stroke: self.stroke.unwrap_or(line.stroke),
            backdrop: self.backdrop,
            ..line
        })
    }
}

/// The same parameters in a [`PolarPlane`], whose formulas give `r` for the angle `x`.
macro_rules! polar {
    ($($name:literal: $data:ident from $flat:ident, $drawing:ident, $f:ident $(, $g:ident)?;)+) => {$(
        #[derive(Serialize, Deserialize)]
        #[serde(transparent)]
        pub(crate) struct $data($flat);

        impl DrawnOn for $data {
            const NAME: &'static str = $name;
            type On = PolarPlane;
            type Drawing = $drawing;

            fn of(drawing: &$drawing) -> Option<Self> {
                $flat::of(drawing).map(Self)
            }

            fn drawing(self) -> Result<$drawing, String> {
                let mut drawing = self.0.drawing()?;
                as_polar(&mut drawing.$f);
                $(drawing.$g.iter_mut().for_each(as_polar);)?
                Ok(drawing)
            }
        }
    )+};
}

fn as_polar(f: &mut CurveFn) {
    if let Some(expr) = f.expr.take() {
        *f = CurveFn::of_polar_expr(expr);
    }
}

polar! {
    "PolarArea": PolarAreaData from AreaData, Region, top, bottom;
    "PolarRiemann": PolarRiemannData from RiemannData, Rectangles, func;
    "PolarTangent": PolarTangentData from TangentData, Chord, func;
    "PolarSecant": PolarSecantData from SecantData, Chord, func;
}

/// An [`AxisLine`](super::AxisLine) from a number of a [`ComplexPlane`].
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ComplexAxisLineData(AxisLineData);

impl DrawnOn for ComplexAxisLineData {
    const NAME: &'static str = "ComplexAxisLine";
    type On = ComplexPlane;
    type Drawing = ToAxis;

    fn of(line: &ToAxis) -> Option<Self> {
        AxisLineData::of(line).map(Self)
    }

    fn drawing(self) -> Result<ToAxis, String> {
        let line = self.0.drawing()?;
        Ok(ToAxis {
            complex: true,
            ..line
        })
    }
}
