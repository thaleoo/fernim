//! [`NumberLine`] as it is written in a file.

use super::*;
use crate::file::{Description, NotSaved, Object, describe_as, describe_made};
use crate::item::Stroke;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NumberLineData {
    range: (f32, f32, f32),
    /// The base, if it is logarithmic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    log: Option<f32>,
    length: f32,
    stroke: Stroke,
    ticks: bool,
    tick_size: f32,
    tip: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    numbers: Option<NumberFn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<VItem>,
}

impl NumberLineData {
    pub(super) fn of(l: &NumberLine) -> Result<Self, NotSaved> {
        let range = l.span.as_made();
        let Options {
            length,
            style,
            exclude,
            label,
        } = l.opts.clone();
        Ok(Self {
            range: range.ok_or_else(|| NotSaved::new("it is on the way between two ranges"))?,
            log: l.span.scale().base(),
            length,
            stroke: style.stroke,
            ticks: style.ticks,
            tick_size: style.tick_size,
            tip: style.tip,
            numbers: style.numbers,
            exclude,
            label,
        })
    }
}

impl Object for NumberLineData {
    const NAME: &'static str = "NumberLine";
    type Item = NumberLine;

    /// With the methods of [`NumberLine`] for what they check.
    fn draw(&self) -> NumberLine {
        let d = self.clone();
        let (min, max, step) = d.range;
        let line = NumberLine::new();
        let line = d.log.into_iter().fold(line, NumberLine::log_base);
        let line = line.range(min..=max, step).length(d.length);
        line.tick_size(d.tick_size).with(|o| {
            o.style.stroke = d.stroke;
            (o.style.ticks, o.style.tip) = (d.ticks, d.tip);
            o.style.numbers = d.numbers;
            (o.exclude, o.label) = (d.exclude, d.label);
        })
    }
}

/// How it is made. Its points would not be a line with numbers, so there is nothing else to save.
pub(super) fn describe(l: &NumberLine) -> Result<Description, NotSaved> {
    describe_made(l.root()).or_else(|_| describe_as(&NumberLineData::of(l)?, l.root()))
}
