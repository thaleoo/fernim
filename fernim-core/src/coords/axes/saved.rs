//! [`Axes`] as they are written in a file.

use super::*;
use crate::file::{Description, NotSaved, Object, describe_as, describe_made};
use serde::{Deserialize, Serialize};
use std::ops::Not;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AxesData {
    x_range: (f32, f32, f32),
    y_range: (f32, f32, f32),
    /// The base, if it is logarithmic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x_log: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y_log: Option<f32>,
    /// Without it, a unit of each axis is one of the scene, as in a `NumberPlane`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<(f32, f32)>,
    stroke: Stroke,
    ticks: bool,
    tick_size: f32,
    tips: bool,
    #[serde(default, skip_serializing_if = "Not::not")]
    numbers_beside_lines: bool,
    grid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grid_stroke: Option<Stroke>,
    faded_lines: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    numbers: Option<NumberFn>,
    /// Those of the y axis, if they are not as those of x.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y_numbers: Option<NumberFn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_x: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_y: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x_label: Option<VItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y_label: Option<VItem>,
}

impl AxesData {
    pub(super) fn of(a: &Axes) -> Result<Self, NotSaved> {
        let changing = || NotSaved::new("they are on the way between two ranges");
        let Options {
            size,
            in_units,
            style,
            y_numbers,
            grid,
            grid_stroke,
            faded,
            exclude: [exclude_x, exclude_y],
            labels: [x_label, y_label],
        } = a.opts.clone();
        Ok(Self {
            x_range: a.ranges.x.as_made().ok_or_else(changing)?,
            y_range: a.ranges.y.as_made().ok_or_else(changing)?,
            x_log: a.ranges.x.scale().base(),
            y_log: a.ranges.y.scale().base(),
            size: in_units.not().then_some(size),
            stroke: style.stroke,
            ticks: style.ticks,
            tick_size: style.tick_size,
            tips: style.tip,
            numbers_beside_lines: style.beside_lines,
            grid,
            grid_stroke,
            faded_lines: faded,
            numbers: style.numbers,
            y_numbers,
            exclude_x,
            exclude_y,
            x_label,
            y_label,
        })
    }
}

impl Object for AxesData {
    const NAME: &'static str = "Axes";
    type Item = Axes;

    /// With the methods of [`Axes`] for what they check.
    fn draw(&self) -> Axes {
        let d = self.clone();
        let ((x0, x1, dx), (y0, y1, dy)) = (d.x_range, d.y_range);
        let axes = Axes::new();
        let axes = d.x_log.into_iter().fold(axes, Axes::x_log_base);
        let axes = d.y_log.into_iter().fold(axes, Axes::y_log_base);
        let axes = axes.x_range(x0..=x1, dx).y_range(y0..=y1, dy);
        let axes = axes.tick_size(d.tick_size).faded_lines(d.faded_lines);
        let axes = match d.size {
            Some((width, height)) => axes.size(width, height),
            None => axes.with(|o| o.in_units = true),
        };
        axes.with(|o| {
            o.style.stroke = d.stroke;
            (o.style.ticks, o.style.tip) = (d.ticks, d.tips);
            o.style.beside_lines = d.numbers_beside_lines;
            (o.grid, o.grid_stroke) = (d.grid, d.grid_stroke);
            (o.style.numbers, o.y_numbers) = (d.numbers, d.y_numbers);
            o.exclude = [d.exclude_x, d.exclude_y];
            o.labels = [d.x_label, d.y_label];
        })
    }
}

/// How they are made. Their points would not be axes, so there is nothing else to save.
pub(super) fn describe(a: &Axes) -> Result<Description, NotSaved> {
    describe_made(a.root()).or_else(|_| describe_as(&AxesData::of(a)?, a.root()))
}
