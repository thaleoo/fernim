//! [`Kept`]: what was done to a drawing that is made anew.

use super::ext::{Done, Step};
use super::{Placement, VItem};
use glam::{DMat3, Vec3};

/// The origin and the ends of the unit vectors, where a new drawing has them.
const UNIT: [Vec3; 4] = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];

/// What was done to a drawing, for the one that takes its place when an option changes. So it is
/// the same to choose the options before or after it is moved and painted.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct Kept {
    steps: Vec<Step>,
    placement: Option<Placement>,
    z_index: i32,
}

impl Kept {
    /// Of `root`, whose marks were those of `drawn` when it was. If it was changed by hand, that cannot
    /// be done again: then it is how it was moved, turned and scaled, which `moved` tells from
    /// where the origin and the ends of the unit vectors are now.
    fn new(
        root: &VItem,
        drawn: impl Fn(&[Vec3]) -> bool,
        moved: impl FnOnce() -> [Vec3; 4],
    ) -> Self {
        let steps = Done::all_of(root, drawn).unwrap_or_else(|| {
            let (to, pull) = (moved(), root.center_pull());
            let place = (to != UNIT).then_some(Step::InSpace(to));
            let pull = (pull != 0.0).then_some(Step::Pull(pull));
            place.into_iter().chain(pull).collect()
        });
        Self {
            steps,
            placement: root.placement,
            z_index: root.z_index,
        }
    }

    /// Of `root`, some of whose places were `new` when it was drawn and are `now` where they are.
    /// They are its first marks.
    pub(crate) fn between(root: &VItem, new: [Vec3; 4], now: [Vec3; 4]) -> Self {
        Self::new(root, |m| m.starts_with(&new), || moved(new, now))
    }

    /// The same for what is flat, with three places.
    pub(crate) fn between_flat(root: &VItem, new: [Vec3; 3], now: [Vec3; 3]) -> Self {
        let with_out = |[o, x, y]: [Vec3; 3]| {
            let out = (x - o).cross(y - o);
            [o, x, y, o + out.normalize_or_zero() * out.length().sqrt()]
        };
        let is_new = |marks: &[Vec3]| marks.starts_with(&new);
        Self::new(root, is_new, || moved(with_out(new), with_out(now)))
    }

    /// Does the same to a new drawing.
    pub(crate) fn put(&self, root: &mut VItem) {
        for step in &self.steps {
            step.clone().on(root);
        }
        if root.z_index != self.z_index {
            Step::ZIndex(self.z_index).on(root);
        }
        root.place(self.placement);
    }

    /// The drawing `new`, with what was done to `old` if that was made by this function too. For
    /// that it has four marks more, after its own.
    pub fn redrawn(old: &VItem, mut new: VItem) -> VItem {
        new.marks.extend(UNIT);
        if old.marks.len() == new.marks.len()
            && let Some(to) = old.marks.last_chunk()
        {
            Self::new(old, |m| m.ends_with(&UNIT), || *to).put(&mut new);
        }
        new
    }
}

/// Where the origin and the ends of the unit vectors go with what takes the places `new` to `now`.
fn moved(new: [Vec3; 4], now: [Vec3; 4]) -> [Vec3; 4] {
    if new == now {
        return UNIT;
    }
    let [new, now] = [new, now].map(|p| p.map(Vec3::as_dvec3));
    let sides = |[o, x, y, z]: [glam::DVec3; 4]| DMat3::from_cols(x - o, y - o, z - o);
    let turn = sides(now) * sides(new).inverse();
    let origin = now[0] - turn * new[0];
    let to = [
        origin,
        origin + turn.x_axis,
        origin + turn.y_axis,
        origin + turn.z_axis,
    ];
    if to.iter().all(|p| p.is_finite()) {
        to.map(|p| p.as_vec3())
    } else {
        UNIT
    }
}
