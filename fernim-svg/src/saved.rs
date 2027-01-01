//! [`SvgItem`] as it is written in a file.

use crate::SvgItem;
use fernim_core::file::{
    Description, FilePath, NotSaved, Object, Registry, describe_as, describe_made,
};
use fernim_core::item::{Paint, VItem, Visual};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// Lets a file have [`SvgItem`]: where the SVG is, or its source if it was not in a file.
///
/// `fernim::file::registry` has it done.
pub fn register(registry: &mut Registry) {
    registry.object::<SvgData>();
}

/// How the item is made. One that was changed by hand is saved as its points.
pub(crate) fn describe(data: &SvgData, root: &VItem) -> Result<Description, NotSaved> {
    let made = describe_made(root).or_else(|_| describe_as(data, root));
    made.or_else(|_| root.describe())
}

/// One of `path` and `source`, and what the methods of [`SvgItem`] did then.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SvgData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<FilePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    changes: Vec<Change>,
}

/// In order, because each one acts on what the others left.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Change {
    Height(f32),
    Width(f32),
    Backdrop(Paint, f32),
}

impl SvgData {
    pub(crate) fn of_text(source: &str) -> Self {
        Self {
            source: Some(source.to_owned()),
            ..Self::default()
        }
    }

    pub(crate) fn of_file(path: &Path) -> Self {
        Self {
            path: Some(FilePath::new(path)),
            ..Self::default()
        }
    }

    pub(crate) fn then(&mut self, change: Change) {
        self.changes.push(change);
    }
}

impl Object for SvgData {
    const NAME: &'static str = "SvgItem";
    type Item = SvgItem;

    fn draw(&self) -> SvgItem {
        self.try_draw().unwrap_or_else(|e| panic!("fernim: {e}"))
    }

    fn try_draw(&self) -> Result<SvgItem, String> {
        let item = match (&self.path, &self.source) {
            (Some(path), None) => SvgItem::from_file(path.real()),
            (None, Some(source)) => SvgItem::from_str(source),
            _ => return Err("an SVG has either a `path` or a `source`".into()),
        };
        let item = item.map_err(|e| e.to_string())?;
        let mut item = self.changes.iter().fold(item, |item, change| match change {
            Change::Height(height) => item.height(*height),
            Change::Width(width) => item.width(*width),
            Change::Backdrop(paint, width) => item.backdrop(paint.clone(), *width),
        });
        // with the path as it is written
        item.data = Arc::new(self.clone());
        Ok(item)
    }
}
