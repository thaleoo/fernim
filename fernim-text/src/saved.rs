//! [`Tex`], [`Text`] and [`DecimalNumber`] as they are written in a file.

use crate::axes::{ANGLES, IMAGINARY, NUMBERS, angle, imaginary, number};
use crate::compile::{Align, Mode, Options};
use crate::decimal::DecimalNumber;
use crate::item::{Tex, Text};
use fernim_core::file::{
    Description, NotSaved, Object, Registry, describe_as, describe_changed, describe_made,
    direction,
};
use fernim_core::item::{Stroke, Visual};
use fernim_core::math::color::Color;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::ops::Not;

/// Lets a file have [`Tex`], [`Text`], [`DecimalNumber`] and the numbers of axes.
///
/// `fernim::file::registry` has it done.
///
/// ```
/// use fernim_core::file::{Registry, SceneFile};
/// use fernim_core::prelude::*;
/// use fernim_text::Tex;
///
/// let mut file = SceneFile::new();
/// file.add("euler", Tex("e^(i pi) + 1 = 0").color(YELLOW).shift(UP))?;
///
/// let mut registry = Registry::new();
/// fernim_text::register(&mut registry);
/// let euler: Tex = file.open(&registry)?.get("euler").unwrap();
/// assert_eq!(euler.source(), "e^(i pi) + 1 = 0");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn register(registry: &mut Registry) {
    registry.object::<TexData>().object::<TextData>();
    registry.object::<NumberData>().object::<crate::Code>();
    registry
        .object::<crate::Matrix>()
        .object::<crate::Table>()
        .object::<crate::BarChart>();
    crate::anim::register(registry);
    crate::code::register(registry);
    registry.numbers(NUMBERS, |font_size| Box::new(number(font_size)));
    registry.numbers(IMAGINARY, |font_size| Box::new(imaginary(font_size)));
    registry.numbers(ANGLES, |font_size| Box::new(angle(font_size)));
}

/// How `item` is made, if `data` is what draws it or it was drawn by something else that says so.
/// One that was changed by hand is saved with its points too.
pub(crate) fn describe<O: Object>(data: &O, item: &impl Visual) -> Result<Description, NotSaved> {
    let root = item.root();
    let made = describe_made(root).or_else(|_| describe_as(data, root));
    made.or_else(|_| describe_changed(data, root))
}

/// What a formula and a text have in common.
#[derive(Clone)]
pub(crate) struct Common<'a> {
    pub(crate) opts: &'a Options,
    pub(crate) t2c: &'a [(String, Color)],
    pub(crate) backdrop: &'a Option<Stroke>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TexData {
    source: String,
    #[serde(default, skip_serializing_if = "Not::not")]
    inline: bool,
    font_size: f32,
    color: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    t2c: Vec<(String, Color)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

impl TexData {
    pub(crate) fn of(c: &Common) -> Self {
        Self {
            source: c.opts.src.clone(),
            inline: c.opts.mode == Mode::Inline,
            font_size: c.opts.font_size(),
            color: c.opts.color(),
            font: c.opts.family.clone(),
            t2c: c.t2c.to_vec(),
            backdrop: c.backdrop.clone(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TextData {
    source: String,
    font_size: f32,
    color: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<f32>,
    #[serde(with = "AlignData")]
    align: Align,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    t2c: Vec<(String, Color)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Align", rename_all = "snake_case")]
enum AlignData {
    Left,
    Center,
    Right,
}

impl TextData {
    pub(crate) fn of(c: &Common) -> Self {
        Self {
            source: c.opts.src.clone(),
            font_size: c.opts.font_size(),
            color: c.opts.color(),
            font: c.opts.family.clone(),
            width: c.opts.width(),
            align: c.opts.align,
            t2c: c.t2c.to_vec(),
            backdrop: c.backdrop.clone(),
        }
    }
}

/// `$t` with what [`TexData`] and [`TextData`] have in common.
macro_rules! dressed {
    ($t:expr, $data:expr) => {{
        let (mut t, d) = ($t.font_size($data.font_size).color($data.color), $data);
        if let Some(font) = &d.font {
            t = t.font(font);
        }
        if let Some(b) = &d.backdrop {
            t = t.backdrop(b.paint.clone(), b.width);
        }
        t.t2c(
            d.t2c
                .iter()
                .map(|(pattern, color)| (pattern.as_str(), *color)),
        )
    }};
}

impl Object for TexData {
    const NAME: &'static str = "Tex";
    type Item = Tex;
    fn draw(&self) -> Tex {
        let new = if self.inline { Tex::inline } else { Tex::new };
        dressed!(new(self.source.clone()), self)
    }
    fn try_draw(&self) -> Result<Tex, String> {
        self.draw().try_build().map_err(|e| e.to_string())
    }
}

impl Object for TextData {
    const NAME: &'static str = "Text";
    type Item = Text;
    fn draw(&self) -> Text {
        let t = Text::new(self.source.clone()).align(self.align);
        let t = match self.width {
            Some(width) => t.wrap(width),
            None => t,
        };
        dressed!(t, self)
    }
    fn try_draw(&self) -> Result<Text, String> {
        self.draw().try_build().map_err(|e| e.to_string())
    }
}

/// A [`DecimalNumber`].
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NumberData {
    pub(crate) value: f64,
    pub(crate) decimals: usize,
    #[serde(default, skip_serializing_if = "Not::not")]
    pub(crate) include_sign: bool,
    pub(crate) group_with_commas: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) unit: String,
    pub(crate) font_size: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) font: Option<String>,
    pub(crate) color: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) backdrop: Option<Stroke>,
    #[serde(with = "direction")]
    pub(crate) anchor: Vec3,
}

impl Object for NumberData {
    const NAME: &'static str = "DecimalNumber";
    type Item = DecimalNumber;
    fn draw(&self) -> DecimalNumber {
        let n = DecimalNumber::new(self.value)
            .decimals(self.decimals)
            .group_with_commas(self.group_with_commas)
            .unit(&self.unit)
            .font_size(self.font_size)
            .color(self.color)
            .anchor(self.anchor);
        let n = if self.include_sign {
            n.include_sign()
        } else {
            n
        };
        let n = match &self.font {
            Some(font) => n.font(font),
            None => n,
        };
        match &self.backdrop {
            Some(b) => n.backdrop(b.paint.clone(), b.width),
            None => n,
        }
    }
    fn try_draw(&self) -> Result<DecimalNumber, String> {
        self.draw().try_build().map_err(|e| e.to_string())
    }
}
