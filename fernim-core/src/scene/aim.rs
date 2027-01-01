//! Where a [`Camera`] looks while it follows something: what
//! [`follow`](crate::anim::AnimBuilder::follow) leaves in it.
//!
//! What it follows moves, and an animation only knows the state from which it starts. So the
//! camera does not keep a point, but how to find it, and a patch on it does so at each instant.

use super::camera::{blend_point, growth, pace, portion};
use super::{Addable, Camera, Follow, Recorder, Scene, UpdateCx};
use crate::item::Item;
use crate::math::rate::Rate;
use crate::timeline::Handle;
use crate::timeline::track::{Patch, PatchKind};
use glam::Vec3;

/// A point that a camera follows, in an item of its own that is never seen.
#[derive(Clone, Copy)]
pub(crate) struct Followed(Vec3);

impl Item for Followed {}

/// What a [`Followed`] is made from.
struct ToFollow(Follow);

impl Addable for ToFollow {
    type Item = Followed;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Followed> {
        let now = scene.look_now(|cx| cx.at(&self.0));
        scene.quietly(|scene| {
            let h = scene.add_item(Followed(now), visible);
            scene.always(h, move |point, cx| point.0 = cx.at(&self.0));
            h
        })
    }
}

/// How many points one camera can be between. It follows one, or goes from one to another: more
/// than two are only left by rates that do not end at `1`.
const MOST: usize = 4;

/// Where a camera looks: at `fixed` and the sum of the points that it follows, each times its
/// part. The parts add up to `1`, with that of the point that `fixed` is a part of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Aim {
    fixed: Vec3,
    points: [Option<(Handle<Followed>, f32)>; MOST],
}

impl Aim {
    fn at(fixed: Vec3) -> Self {
        Self {
            fixed,
            points: [None; MOST],
        }
    }

    fn points(&self) -> impl Iterator<Item = (Handle<Followed>, f32)> {
        self.points.into_iter().flatten()
    }

    fn times(&self, k: f32) -> Self {
        Self {
            fixed: self.fixed * k,
            points: self.points.map(|p| p.map(|(h, part)| (h, part * k))),
        }
    }

    fn plus(mut self, other: &Self) -> Self {
        self.fixed += other.fixed;
        for (h, part) in other.points() {
            self.add(h, part);
        }
        self
    }

    fn add(&mut self, h: Handle<Followed>, part: f32) {
        let known = |p: &Option<(Handle<Followed>, f32)>| p.is_some_and(|(k, _)| k == h);
        let place = self.points.iter().position(known);
        let place = place.or_else(|| self.points.iter().position(Option::is_none));
        // with too many, the last one takes the place of another
        let place = &mut self.points[place.unwrap_or(MOST - 1)];
        let sum = part + place.map_or(0.0, |(_, part)| part);
        *place = (sum != 0.0).then_some((h, sum));
    }

    /// `t` of the way to `other`, and exactly that at `1`.
    fn lerp(&self, other: &Self, t: f32) -> Self {
        if t == 1.0 {
            *other
        } else {
            self.times(1.0 - t).plus(&other.times(t))
        }
    }

    fn is_fixed(&self) -> bool {
        self.points().next().is_none()
    }

    /// The point, now, or `None` if something that it follows is nowhere.
    fn find(&self, cx: &mut UpdateCx) -> Option<Vec3> {
        let at = self.points().map(|(h, part)| cx.get(h).0 * part);
        let at = at.fold(self.fixed, |sum, p| sum + p);
        at.is_finite().then_some(at)
    }
}

/// The [`Aim`] of a camera that follows something, and the focus that it had when this was
/// written. If it has another one since, somebody has given it a point, and it follows nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Following {
    aim: Aim,
    focus: Vec3,
}

impl Camera {
    /// Where it looks.
    fn aim(&self) -> Aim {
        let following = self.following.filter(|f| f.focus == self.focus);
        following.map_or_else(|| Aim::at(self.focus), |f| f.aim)
    }

    /// Looks there from now on.
    fn set_aim(&mut self, aim: Aim) {
        if aim.is_fixed() {
            (self.focus, self.following) = (aim.fixed, None);
        } else {
            let focus = self.focus;
            self.following = Some(Following { aim, focus });
        }
    }

    /// Changes the point that it looks at with `f`, if it follows nothing.
    fn move_focus(&mut self, f: impl FnOnce(Vec3) -> Vec3) -> bool {
        let is_fixed = self.aim().is_fixed();
        if is_fixed {
            (self.focus, self.following) = (f(self.focus), None);
        }
        is_fixed
    }

    /// Looks where `other` does.
    pub(crate) fn aim_like(&mut self, other: &Self) {
        (self.focus, self.following) = (other.focus, other.following);
    }

    /// Follows what `before` did, if it still looks at the same point.
    #[cfg(feature = "files")]
    pub(crate) fn keep_following(&mut self, before: &Self) {
        self.following = before.following;
    }

    /// Takes the point that it looks at `t` of the way to `p`.
    pub(crate) fn aim_at(&mut self, p: Vec3, t: f32) {
        if !self.move_focus(|focus| blend_point(focus, p, t)) {
            self.set_aim(self.aim().lerp(&Aim::at(p), t));
        }
    }

    /// Takes it `t` of the way to `point`, wherever that goes.
    pub(crate) fn aim_after(&mut self, point: Handle<Followed>, t: f32) {
        let mut to = Aim::at(Vec3::ZERO);
        to.add(point, 1.0);
        self.set_aim(self.aim().lerp(&to, t));
    }

    /// Moves it by `v`. What it follows is as far from the middle from then on.
    pub(crate) fn aim_by(&mut self, v: Vec3) {
        if !self.move_focus(|focus| focus + v) {
            self.set_aim(self.aim().plus(&Aim::at(v)));
        }
    }

    /// Takes it `t` of the way to where `other` looks, while the height goes to that of the
    /// other.
    pub(super) fn aim_between(&mut self, other: &Self, t: f32) {
        let growth = growth(self.height, other.height);
        let part = portion(growth, t);
        let (from, to) = (self.aim(), other.aim());
        if t == 1.0 {
            self.aim_like(other);
        } else if growth == 0.0 && to.is_fixed() {
            self.aim_at(to.fixed, t); // to the last bit
        } else if from.is_fixed() && to.is_fixed() {
            let (a, b) = (from.fixed.as_dvec3(), to.fixed.as_dvec3());
            self.set_aim(Aim::at((a + (b - a) * part).as_vec3()));
        } else if from != to {
            self.set_aim(from.lerp(&to, part as f32));
        }
    }

    /// If the steps of an animation have moved it evenly in time, from `start` until `t`, makes it
    /// go as the height does: see [`portion`].
    pub(crate) fn pace(&mut self, start: &Self, t: f32) {
        let rate = pace(growth(start.height, self.height), t);
        let (from, now) = (start.aim(), self.aim());
        if rate == 1.0 || from == now {
        } else if from.is_fixed() && now.is_fixed() {
            let (from, now) = (from.fixed.as_dvec3(), now.fixed.as_dvec3());
            self.set_aim(Aim::at((from + (now - from) * rate).as_vec3()));
        } else {
            self.set_aim(from.lerp(&now, rate as f32));
        }
    }

    /// Looks at where what it follows is now, and follows nothing. While that is nowhere, it
    /// looks where it did when it was told to.
    fn find(&mut self, cx: &mut UpdateCx) {
        self.focus = self.aim().find(cx).unwrap_or(self.focus);
        self.following = None;
    }
}

impl Recorder<'_> {
    /// Adds a point that the camera of the scene is going to follow, from this animation on.
    pub(crate) fn followed(&mut self, point: Follow) -> Handle<Followed> {
        let h = self.add_hidden(ToFollow(point));
        self.scene.name(h, "what the camera follows");
        if !std::mem::replace(&mut self.scene.camera_follows, true) {
            let (from, camera) = (self.instant(0.0), self.scene.camera());
            let track = self.scene.timeline.typed_track_mut(camera);
            track.push_patch(Patch {
                from,
                until: None,
                rate: Rate::default(),
                kind: PatchKind::Run,
                apply: Box::new(|camera: &mut Camera, cx| camera.find(cx)),
            });
        }
        h
    }
}

impl Scene {
    /// If the camera follows something, gives its state the focus that it has at the cursor, for
    /// what is recorded next. No frame changes.
    pub(super) fn find_focus(&mut self) {
        let h = self.camera();
        let mut camera = *self.state(h);
        let aim = camera.aim();
        if aim.is_fixed() {
            return;
        }
        if let Some(focus) = self.look_now(|cx| aim.find(cx)) {
            camera.focus = focus;
            camera.set_aim(aim);
            // with its updaters it is as it was
            let baked = self.entries[h.id.0 as usize].baked.take();
            self.set_root(h.id, Box::new(camera), None);
            self.entries[h.id.0 as usize].baked = baked;
        }
    }
}
