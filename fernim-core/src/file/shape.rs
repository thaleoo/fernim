//! What is saved of an item that nothing says how to make: its points.

use super::data::is_default;
use super::made::{describe_as, describe_made};
use super::{Description, NotSaved};
use crate::item::{Dots, Fill, Kind, Placement, Point, Stroke, VItem};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize)]
#[serde(remote = "Placement", rename_all = "snake_case")]
enum PlacementData {
    World,
    Screen,
    Facing,
}

#[derive(Serialize, Deserialize)]
struct Placed(#[serde(with = "PlacementData")] Placement);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Shape {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    points: Vec<Point>,
    /// Where each path starts, if there is more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paths: Option<Vec<usize>>,
    stroke: Stroke,
    fill: Fill,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
    #[serde(default, skip_serializing_if = "is_default")]
    z_index: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    placement: Option<Placed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pivot: Option<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<Shape>,
}

impl Shape {
    pub(super) fn of(v: &VItem) -> Result<Self, NotSaved> {
        if v.kind != Kind::Curves {
            // the reason why what drew it cannot be used, if something did
            if v.made.as_ref().is_some_and(|made| made.is_drawn()) {
                describe_made(v)?;
            }
            return Err(NotSaved::new("it is not made of curves"));
        }
        if !v.points.iter().chain(&v.marks).all(|p| p.is_finite()) {
            return Err(NotSaved::new("it has points that are not finite"));
        }
        Ok(Self {
            points: v.points.iter().map(|p| Point(*p)).collect(),
            paths: (v.subpath_starts != [0]).then(|| v.subpath_starts.clone()),
            stroke: v.stroke.clone(),
            fill: v.fill.clone(),
            backdrop: v.backdrop.clone(),
            z_index: v.z_index,
            marks: v.marks.iter().map(|p| Point(*p)).collect(),
            placement: v.placement.map(Placed),
            pivot: v.pivot.map(Point),
            children: v.children.iter().map(Self::of).collect::<Result<_, _>>()?,
        })
    }

    /// Only the curves of `v`, whatever is drawn with them.
    pub(crate) fn of_curves(v: &VItem) -> Result<Self, NotSaved> {
        let mut v = v.clone();
        v.kind = Kind::Curves;
        Self::of(&v)
    }

    pub(super) fn read(params: &Value) -> Result<VItem, String> {
        Self::deserialize(params).map_err(|e| e.to_string())?.draw()
    }

    pub(crate) fn draw(self) -> Result<VItem, String> {
        let points: Vec<_> = self.points.into_iter().map(|p| p.0).collect();
        let paths = self.paths.unwrap_or_else(|| vec![0]);
        let in_order = paths.windows(2).all(|w| w[0] <= w[1]);
        if !in_order || paths.first() != Some(&0) || paths.iter().any(|i| *i > points.len()) {
            return Err("the paths of a shape do not start where it has points".into());
        }
        let ends = paths.iter().skip(1).copied().chain([points.len()]);
        // one that is not finished has a point more
        let whole = |(start, end): (&usize, usize)| matches!((end - start) % 4, 0 | 1);
        if !paths.iter().zip(ends).all(whole) {
            return Err("the points of a shape go in fours, one for each curve".into());
        }
        Ok(VItem {
            points,
            subpath_starts: paths,
            stroke: self.stroke,
            fill: self.fill,
            backdrop: self.backdrop,
            z_index: self.z_index,
            marks: self.marks.into_iter().map(|p| p.0).collect(),
            placement: self.placement.map(|p| p.0),
            pivot: self.pivot.map(|p| p.0),
            children: (self.children.into_iter())
                .map(Self::draw)
                .collect::<Result<_, _>>()?,
            ..VItem::empty()
        })
    }
}

/// `v` as [`struct@Dots`], if it is. They may be very many, so they are read from the item
/// instead of remembering them twice.
pub(super) fn describe_dots(v: &VItem) -> Option<Result<Description, NotSaved>> {
    let Kind::Dots { radius } = v.kind else {
        return None;
    };
    let dots = Dots::new(v.points.iter().copied()).radius(radius);
    let dots = dots.fill(v.fill.paint.clone(), v.fill.opacity);
    let mut bare = v.clone();
    (bare.made, bare.done) = (None, None); // where they are now is all that counts
    Some(describe_as(&dots, &bare))
}
