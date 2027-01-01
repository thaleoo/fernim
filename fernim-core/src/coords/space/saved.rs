//! [`Axes3D`] as they are written in a file.

use super::*;
use crate::file::{Description, NotSaved, Object, describe_as, describe_made};
use crate::item::Stroke;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Axes3DData {
    x_range: (f32, f32, f32),
    y_range: (f32, f32, f32),
    z_range: (f32, f32, f32),
    /// The base, if it is logarithmic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x_log: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y_log: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    z_log: Option<f32>,
    size: (f32, f32, f32),
    stroke: Stroke,
    ticks: bool,
    tick_size: f32,
    tips: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    numbers: Option<NumberFn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_x: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_y: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_z: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x_label: Option<VItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y_label: Option<VItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    z_label: Option<VItem>,
}

impl Axes3DData {
    pub(super) fn of(a: &Axes3D) -> Result<Self, NotSaved> {
        let changing = || NotSaved::new("they are on the way between two ranges");
        let range = |i: usize| a.ranges[i].as_made().ok_or_else(changing);
        let Options {
            size,
            style,
            exclude: [exclude_x, exclude_y, exclude_z],
            labels: [x_label, y_label, z_label],
        } = a.opts.clone();
        Ok(Self {
            x_range: range(0)?,
            y_range: range(1)?,
            z_range: range(2)?,
            x_log: a.ranges[0].scale().base(),
            y_log: a.ranges[1].scale().base(),
            z_log: a.ranges[2].scale().base(),
            size: size.into(),
            stroke: style.stroke,
            ticks: style.ticks,
            tick_size: style.tick_size,
            tips: style.tip,
            numbers: style.numbers,
            exclude_x,
            exclude_y,
            exclude_z,
            x_label,
            y_label,
            z_label,
        })
    }
}

impl Object for Axes3DData {
    const NAME: &'static str = "Axes3D";
    type Item = Axes3D;

    /// With the methods of [`Axes3D`] for what they check.
    fn draw(&self) -> Axes3D {
        let d = self.clone();
        let (x, y, z) = (d.x_range, d.y_range, d.z_range);
        let axes = Axes3D::new();
        let axes = d.x_log.into_iter().fold(axes, Axes3D::x_log_base);
        let axes = d.y_log.into_iter().fold(axes, Axes3D::y_log_base);
        let axes = d.z_log.into_iter().fold(axes, Axes3D::z_log_base);
        let axes = axes.x_range(x.0..=x.1, x.2);
        let axes = axes.y_range(y.0..=y.1, y.2).z_range(z.0..=z.1, z.2);
        let axes = axes.size(d.size.0, d.size.1, d.size.2);
        axes.tick_size(d.tick_size).with(|o| {
            o.style.stroke = d.stroke;
            (o.style.ticks, o.style.tip) = (d.ticks, d.tips);
            o.style.numbers = d.numbers;
            o.exclude = [d.exclude_x, d.exclude_y, d.exclude_z];
            o.labels = [d.x_label, d.y_label, d.z_label];
        })
    }
}

/// How they are made. Their points would not be axes, so there is nothing else to save.
pub(super) fn describe(a: &Axes3D) -> Result<Description, NotSaved> {
    describe_made(a.root()).or_else(|_| describe_as(&Axes3DData::of(a)?, a.root()))
}
