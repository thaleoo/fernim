//! A [`PolarPlane`] as it is written in a file.

use super::*;
use crate::file::{Description, NotSaved, Object, describe_as, describe_made};
use serde::{Deserialize, Serialize};

/// The parameters of a [`PolarPlane`].
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PolarPlaneData {
    radius: f32,
    /// Between two circles, if it is not the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    step: Option<f32>,
    rays: usize,
    faded_lines: usize,
    /// How wide it is, if a unit of it is not one of the scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<f32>,
    stroke: Stroke,
    grid_stroke: Stroke,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    radii: Option<NumberFn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    angles: Option<NumberFn>,
}

impl PolarPlaneData {
    pub(super) fn of(p: &PolarPlane) -> Result<Self, NotSaved> {
        let changing = || NotSaved::new("it is on the way between two radii");
        let (_, radius, _) = p.span.as_made().ok_or_else(changing)?;
        let o = p.opts.clone();
        Ok(Self {
            radius,
            step: o.step,
            rays: o.rays,
            faded_lines: o.faded,
            size: (o.reach != radius).then_some(2.0 * o.reach),
            stroke: o.style.stroke,
            grid_stroke: o.grid_stroke,
            radii: o.style.numbers,
            angles: o.angles,
        })
    }
}

impl Object for PolarPlaneData {
    const NAME: &'static str = "PolarPlane";
    type Item = PolarPlane;

    /// With the methods of [`PolarPlane`] for what they check.
    fn draw(&self) -> PolarPlane {
        let d = self.clone();
        let mut plane = PolarPlane::new().rays(d.rays).faded_lines(d.faded_lines);
        plane.opts.step = d.step; // for this radius, and not for the usual one
        let plane = plane.radius(d.radius);
        let plane = d.size.into_iter().fold(plane, PolarPlane::size);
        plane.with(|o| {
            (o.style.stroke, o.grid_stroke) = (d.stroke, d.grid_stroke);
            (o.style.numbers, o.angles) = (d.radii, d.angles);
        })
    }
}

/// How it is made. Its points would not be a plane with coordinates, so there is nothing else to
/// save.
pub(super) fn describe(p: &PolarPlane) -> Result<Description, NotSaved> {
    describe_made(p.root()).or_else(|_| describe_as(&PolarPlaneData::of(p)?, p.root()))
}
