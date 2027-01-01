//! Items that are not drawn in the image, but in another one of the scene.

use super::{Frame, ItemId, Moment};
use crate::item::{Kind, VItem};
use std::ops::Range;
use std::sync::Arc;

/// What an item takes.
#[derive(Clone, Debug)]
pub(crate) enum Captured {
    /// These items.
    Items(Vec<ItemId>),
    /// All those that no other one has.
    Scene,
}

/// An item that draws others in it.
pub(crate) struct Capture {
    pub(super) by: ItemId,
    pub(super) of: Captured,
    /// The items that are its mask, and since when they are.
    pub(super) mask: Option<(Vec<ItemId>, f32)>,
}

impl Capture {
    /// Whether `id` is only a mask then.
    fn has_as_mask(&self, id: ItemId, at: Moment) -> bool {
        let mask = self.mask.as_ref();
        mask.is_some_and(|(ids, since)| at.has_reached(*since) && ids.contains(&id))
    }
}

/// A shape without fill counts as if it was filled as its outline is.
fn filled(v: &VItem) -> VItem {
    let mut v = v.clone();
    if v.kind == Kind::Curves && v.fill.opacity <= 0.0 && v.has_stroke() {
        v.fill.paint = v.stroke.paint.clone();
        v.fill.opacity = 1.0;
    }
    v
}

/// Moves the items of `frame` that each of `captures` has to the [`Kind::Offscreen`] in its own.
/// `ends` has each item that is seen, and where those that it draws end in the list.
///
/// The captures are in the order in which they were added, and one of [`Captured::Items`] only
/// has what was there before it.
pub(super) fn take(captures: &[Capture], ends: &[(ItemId, usize)], at: Moment, frame: &mut Frame) {
    let range = |i: usize| -> Range<usize> {
        let start = i.checked_sub(1).map_or(0, |i| ends[i].1);
        start..ends[i].1
    };
    // those that are seen; one that does nothing leaves the items where they were
    let does = |v: &VItem| matches!(v.kind, Kind::Offscreen(_)) && v.fill.opacity > 0.0;
    let mut seen: Vec<(usize, &Captured)> = Vec::new();
    let mut masks: Vec<(usize, Vec<VItem>)> = Vec::new();
    for capture in captures {
        let own = ends.iter().position(|(id, _)| *id == capture.by);
        if let Some(own) = own.filter(|own| frame.items[range(*own)].iter().any(does)) {
            seen.push((own, &capture.of));
            if capture.mask.is_some() {
                let mut shapes: Vec<VItem> = Vec::new();
                for i in (0..ends.len()).filter(|i| capture.has_as_mask(ends[*i].0, at)) {
                    shapes.extend(frame.items[range(i)].iter().map(filled));
                }
                shapes.sort_by_key(|v| v.z_index);
                masks.push((own, shapes));
            }
        }
    }
    let listed = |i: usize| {
        let has = |of: &Captured| matches!(of, Captured::Items(ids) if ids.contains(&ends[i].0));
        seen.iter().any(|(_, of)| has(of))
    };
    // One goes after those that it has. That of the scene has all the others, but not those that
    // have it, nor another one of the scene that was added later.
    let mut first = Vec::new();
    let mut last: Vec<(usize, &Captured)> = Vec::new();
    for (own, of) in &seen {
        let after_scene = match of {
            Captured::Scene => true,
            Captured::Items(ids) => last.iter().any(|(own, _)| ids.contains(&ends[*own].0)),
        };
        if after_scene { &mut last } else { &mut first }.push((*own, *of));
    }
    // a mask is not drawn, even if what is seen through it is not there
    let is_mask = |(id, _): &(ItemId, usize)| {
        let mut captures = captures.iter();
        captures.any(|c| c.has_as_mask(*id, at))
    };
    let mut is_taken: Vec<bool> = ends.iter().map(is_mask).collect();
    for (step, (own, of)) in first.iter().chain(&last).enumerate() {
        let own = *own;
        let to_come = last.get(step.saturating_sub(first.len())..);
        let to_come = to_come.unwrap_or_default();
        let wanted: Vec<usize> = (0..ends.len())
            .filter(|i| match of {
                Captured::Items(ids) => ids.contains(&ends[*i].0),
                // `to_come` has this one too
                Captured::Scene => {
                    !is_taken[*i] && !listed(*i) && to_come.iter().all(|(own, _)| own != i)
                }
            })
            .collect();
        let mut items: Vec<VItem> = Vec::new();
        for i in wanted {
            items.extend_from_slice(&frame.items[range(i)]);
            is_taken[i] = true;
        }
        items.sort_by_key(|v| v.z_index);
        let (time, camera, light) = (frame.time, frame.camera, frame.light);
        let with = |items| Frame {
            items,
            time,
            camera,
            light,
            ..Frame::empty()
        };
        let inside = with(items);
        let mask = masks.iter_mut().find(|(i, _)| *i == own);
        let mask = mask.map(|(_, shapes)| with(std::mem::take(shapes)));
        for v in &mut frame.items[range(own)] {
            if let Kind::Offscreen(offscreen) = &mut v.kind {
                let offscreen = Arc::make_mut(offscreen);
                offscreen.frame = inside.clone();
                offscreen.mask = mask.clone();
            }
        }
    }
    let mut item = 0;
    let mut place = 0;
    frame.items.retain(|_| {
        while ends.get(item).is_some_and(|(_, end)| place >= *end) {
            item += 1;
        }
        place += 1;
        !is_taken.get(item).is_some_and(|taken| *taken)
    });
}
