//! What a scene writes down of itself while it is recorded, for
//! [`SceneFile::of`](crate::file::SceneFile::of). Without the feature `files`, nothing.

use super::Scene;
use crate::timeline::Handle;

impl Scene {
    /// Does `f` without writing down what it does to the scene: whoever calls this does.
    #[doc(hidden)]
    pub fn quietly<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.mute(true);
        let out = f(self);
        self.mute(before);
        out
    }

    /// Does `f` writing down what it does, also inside of [`quietly`](Self::quietly).
    pub(crate) fn aloud<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (before, was_inside) = (self.mute(false), self.go_inside(true));
        let out = f(self);
        self.go_inside(was_inside);
        self.mute(before);
        out
    }

    /// Writes down that `h`, which is new, is drawn by a closure from here on.
    pub(crate) fn said_drawn_by_code<T: crate::item::Item>(
        &mut self,
        h: Handle<T>,
        visible: bool,
        what: &str,
    ) {
        self.said_live(h, visible, what);
    }
}

#[cfg(not(feature = "files"))]
mod off {
    use super::Scene;
    use crate::anim::Animation;
    use crate::coords::SystemRef;
    use crate::item::Item;
    use crate::timeline::{Handle, ItemId, SlideMark};
    use glam::Vec3;

    pub(in crate::scene) struct Before;

    impl Scene {
        pub(in crate::scene) fn mute(&mut self, _: bool) -> bool {
            false
        }
        pub(in crate::scene) fn go_inside(&mut self, _: bool) -> bool {
            false
        }
        pub(in crate::scene) fn at_line(&mut self) {}
        pub(in crate::scene) fn said_item<T: Item>(&mut self, _: Handle<T>, _: bool) {}
        pub(in crate::scene) fn said_live<T: Item>(&mut self, _: Handle<T>, _: bool, _: &str) {}
        pub(crate) fn said_code(&mut self, _: &str, _: &str) {}
        pub(crate) fn said_note(&mut self, _: &str, _: &str) {}
        pub(in crate::scene) fn said_sound(&mut self, _: &dyn crate::sound::Audible) {}
        pub(in crate::scene) fn said_spoken(&mut self, _: usize) {}
        pub(in crate::scene) fn said_play(&mut self, _: &dyn Animation) -> Before {
            Before
        }
        pub(in crate::scene) fn said_played(&mut self, _: Before) {}
        pub(in crate::scene) fn said_set<T: Item>(&mut self, _: Handle<T>, _: &str) {}
        pub(in crate::scene) fn said_always<T>(&mut self, _: Handle<T>) {}
        pub(in crate::scene) fn said_cleared<T: Item>(&mut self, _: Handle<T>) {}
        pub(in crate::scene) fn said_show<T>(&mut self, _: Handle<T>) {}
        pub(in crate::scene) fn said_remove<T>(&mut self, _: Handle<T>) {}
        pub(in crate::scene) fn said_detach<T>(&mut self, _: Handle<T>) {}
        pub(in crate::scene) fn said_save<T>(&mut self, _: Handle<T>) {}
        pub(in crate::scene) fn said_wait(&mut self, _: f32) {}
        pub(in crate::scene) fn said_slide(&mut self, _: &SlideMark, _: bool) {}
        pub(in crate::scene) fn said_name(&mut self, _: ItemId, _: &str) {}
        pub(in crate::scene) fn said_link<T>(
            &mut self,
            _: Handle<T>,
            _: SystemRef,
            _: Option<Option<Vec3>>,
        ) {
        }
    }
}

#[cfg(feature = "files")]
mod on {
    use super::super::{Kind, Scene, short_type_name};
    use crate::anim::Animation;
    use crate::coords::SystemRef;
    use crate::file::{
        At, Description, Draft, Journal, LeftOut, Link, NotSaved, Seen, Selection, Step, left_out,
        mark, marked, written_or_code,
    };
    use crate::item::{Item, Point, Visual};
    use crate::timeline::track::Sel;
    use crate::timeline::{Handle, ItemId, SlideMark};
    use glam::Vec3;
    use serde::Serialize;
    use serde_json::{Value, json};
    use std::any::Any;
    use std::panic::Location;

    /// How far the track of each object went, and whether it was seen, before something that is
    /// code.
    pub(in crate::scene) type Before = Option<Vec<(usize, bool)>>;

    /// The state of an item that is in the scene: at least how it is drawn, because what it is
    /// was said when it was added.
    fn state_of<T: Item>(state: &T) -> Result<Description, NotSaved> {
        let as_drawn = |why| state.drawn().ok_or(why).and_then(Visual::describe);
        state.saved().or_else(as_drawn)
    }

    fn save<T: Item>(state: &dyn Any) -> Result<Description, NotSaved> {
        let state = state.downcast_ref::<T>();
        let state = state.expect("fernim: handle does not match its item type");
        state_of(state)
    }

    impl Scene {
        pub(crate) fn start_journal(&mut self) {
            self.journal = Some(Box::default());
        }

        pub(crate) fn end_journal(&mut self) -> Journal {
            *self.journal.take().unwrap_or_default()
        }

        /// Whether nothing is written down from now on. It gives back what it was.
        pub(in crate::scene) fn mute(&mut self, is_muted: bool) -> bool {
            let journal = self.journal.as_mut();
            journal.is_some_and(|j| std::mem::replace(&mut j.is_muted, is_muted))
        }

        /// Whether the line that called stays as it is. It gives back what it was.
        pub(in crate::scene) fn go_inside(&mut self, is_inside: bool) -> bool {
            let journal = self.journal.as_mut();
            journal.is_some_and(|j| std::mem::replace(&mut j.is_inside, is_inside))
        }

        fn journal(&mut self) -> Option<&mut Journal> {
            self.journal.as_deref_mut().filter(|j| !j.is_muted)
        }

        fn is_writing(&self) -> bool {
            self.journal.as_ref().is_some_and(|j| !j.is_muted)
        }

        /// Notes the line of code that called.
        #[track_caller]
        pub(in crate::scene) fn at_line(&mut self) {
            if let Some(journal) = self.journal().filter(|j| !j.is_inside) {
                journal.at = Some(Location::caller());
            }
        }

        /// Writes down a step.
        fn said(&mut self, step: impl FnOnce() -> Step) {
            if let Some(journal) = self.journal() {
                journal.step(step());
            }
        }

        /// Writes down that `h` is new.
        pub(in crate::scene) fn said_item<T: Item>(&mut self, h: Handle<T>, visible: bool) {
            if self.is_writing() {
                let is = self.state(h).saved();
                self.said_new(h, visible, is, None);
            }
        }

        fn said_new<T: Item>(
            &mut self,
            h: Handle<T>,
            visible: bool,
            is: Result<Description, NotSaved>,
            link: Option<Link>,
        ) {
            if let Some(journal) = self.journal() {
                let kind = short_type_name::<T>().to_owned();
                let draft = Draft {
                    id: h.id,
                    is,
                    link,
                    kind,
                    at: journal.at,
                    save: save::<T>,
                };
                journal.add(draft, visible);
            }
        }

        /// Writes down that `h` is new, and that something else is drawing it at every instant.
        pub(in crate::scene) fn said_live<T: Item>(
            &mut self,
            h: Handle<T>,
            visible: bool,
            what: &str,
        ) {
            if !self.is_writing() {
                return;
            }
            self.said_always(h);
            match self.state(h).saved() {
                Ok(is) => {
                    self.said_new(h, visible, Ok(is), None);
                    self.said_code(
                        what,
                        "it changes by itself, and the file has it as it is now",
                    );
                }
                Err(_) => {
                    let why = format!("a file cannot have what `{what}` draws yet");
                    self.said_new(h, visible, Err(NotSaved::new(why)), None);
                }
            }
        }

        /// Writes down that `h`, which is new, is as `is` says, with its formulas.
        pub(in crate::scene) fn said_formulas<T: Item>(
            &mut self,
            h: Handle<T>,
            visible: bool,
            is: Result<Description, NotSaved>,
        ) {
            self.said_new(h, visible, is, None);
            if let Some(journal) = self.journal() {
                journal.live.insert(h.id);
            }
        }

        /// Writes down that the step `what` of `h` follows `formula` from now on.
        pub(in crate::scene) fn said_live_step<T>(
            &mut self,
            h: Handle<T>,
            what: &str,
            formula: Value,
        ) {
            if self.is_writing() {
                let item = self.reference(h.id);
                self.said(|| Step::Live {
                    item,
                    steps: std::iter::once((what.to_owned(), formula)).collect(),
                });
            }
            if let Some(journal) = self.journal() {
                journal.live.insert(h.id);
            }
        }

        /// Notes that a closure changes `h` from now on.
        pub(in crate::scene) fn said_always<T>(&mut self, h: Handle<T>) {
            if let Some(journal) = self.journal() {
                journal.coded.insert(h.id);
            }
        }

        /// Writes down that nothing changes `h` by itself from now on.
        pub(in crate::scene) fn said_cleared<T: Item>(&mut self, h: Handle<T>) {
            let Some(journal) = self.journal() else {
                return;
            };
            let (was_live, was_coded) = (journal.live.remove(&h.id), journal.coded.remove(&h.id));
            if was_live {
                self.said_of(h, Step::ClearUpdaters);
            }
            if was_coded || !was_live {
                self.said_set(h, "clear_updaters");
            }
        }

        /// What reads the state of the item `id`.
        pub(in crate::scene) fn reads(&self, id: ItemId) -> super::super::live::Reads {
            match &self.entries[id.0 as usize].kind {
                Kind::Root { reads, .. } => *reads,
                Kind::Part { .. } => unreachable!("fernim: a part has no name"),
            }
        }

        /// Writes down that `h` is new and needs the scene to be drawn: `name` with `params`.
        #[doc(hidden)]
        pub fn said_object<T: Item>(
            &mut self,
            h: Handle<T>,
            visible: bool,
            name: &str,
            params: &impl Serialize,
        ) {
            if self.is_writing() {
                let mut is = crate::file::describe_bare(name, params);
                if let Ok(is) = &mut is {
                    self.settle(&mut is.make); // it may be of a part
                }
                self.said_new(h, visible, is, None);
            }
        }

        /// Writes down that `h` is new, and follows `system`: see [`Linked`](super::super::Linked).
        pub(in crate::scene) fn said_linked<T: Item>(
            &mut self,
            h: Handle<T>,
            visible: bool,
            is: Result<Description, NotSaved>,
            (system, pin): (SystemRef, Option<Option<Vec3>>),
        ) {
            let link = said_link(system, pin);
            self.said_new(h, visible, is, Some(link));
        }

        /// How `item` is made, if that has to be written down.
        pub(in crate::scene) fn described<T: Item>(
            &self,
            item: &T,
        ) -> Option<Result<Description, NotSaved>> {
            self.is_writing().then(|| item.saved())
        }

        /// Writes down that `h` follows `system` from now on.
        pub(in crate::scene) fn said_link<T>(
            &mut self,
            h: Handle<T>,
            system: SystemRef,
            pin: Option<Option<Vec3>>,
        ) {
            self.said(|| {
                let item = json!(mark(h.id));
                match said_link(system, pin) {
                    Link::Attach(to) => Step::Attach { item, to },
                    Link::Pin(to) => Step::Pin { item, to },
                }
            });
        }

        /// Writes down something that is code, which is left out.
        pub(crate) fn said_code(&mut self, what: &str, why: &str) {
            if let Some(journal) = self.journal() {
                journal.code(what, why);
            }
        }

        /// Tells what the file does not have of something that it has.
        pub(crate) fn said_note(&mut self, what: &str, why: &str) {
            if let Some(journal) = self.journal() {
                journal.leave_out(LeftOut::new(what, why));
            }
        }

        /// Writes down a sound that is heard from now on.
        pub(in crate::scene) fn said_sound(&mut self, sound: &dyn crate::sound::Audible) {
            if !self.is_writing() {
                return;
            }
            match sound.saved() {
                Ok(sound) => self.said(|| Step::Sound(sound)),
                Err(why) => self.said_code("a sound", &why.to_string()),
            }
        }

        /// Writes down what is said, from the line number `first` on.
        pub(in crate::scene) fn said_spoken(&mut self, first: usize) {
            let lines = self.spoken[first..].to_vec();
            if !lines.is_empty() {
                self.said(|| Step::Spoken(lines));
            }
        }

        pub(in crate::scene) fn said_name(&mut self, id: ItemId, name: &str) {
            if let Some(journal) = self.journal() {
                journal.name(id, name);
            }
        }

        /// Also when nothing is written down, because it changes nothing.
        pub(in crate::scene) fn said_selection(&mut self, id: ItemId, selection: &Selection) {
            if let Some(journal) = &mut self.journal {
                journal.selections.insert(id, selection.clone());
            }
        }

        /// How `id` is written: an item, or how its part is found.
        fn reference(&mut self, id: ItemId) -> Value {
            let Some(part) = self.timeline.part(id) else {
                return json!(mark(id));
            };
            let of = mark(part.root);
            let by_place = match &part.sel {
                Sel::One(path) if path.is_empty() => json!(of),
                Sel::One(path) => json!({ "of": of, "part": path }),
                Sel::Many(paths) => json!({ "of": of, "parts": paths }),
            };
            let selection = self.journal.as_ref().and_then(|j| j.selections.get(&id));
            let Some(Selection { of, how, again }) = selection.cloned() else {
                return by_place;
            };
            // the item may be another one by now
            let found = self.quietly(|sc| sc.find(again));
            if found.is_ok_and(|h| h.id == id) {
                return json!({ "of": mark(of), how.0: how.1 });
            }
            by_place
        }

        /// Puts how each part is found where `v` has its mark.
        fn settle(&mut self, v: &mut Value) {
            match v {
                Value::String(text) => {
                    if let Some(id) = marked(text) {
                        *v = self.reference(id);
                    }
                }
                Value::Array(all) => all.iter_mut().for_each(|v| self.settle(v)),
                Value::Object(all) => all.values_mut().for_each(|v| self.settle(v)),
                _ => {}
            }
        }

        pub(in crate::scene) fn said_show<T>(&mut self, h: Handle<T>) {
            self.said_of(h, Step::Show);
        }

        pub(in crate::scene) fn said_remove<T>(&mut self, h: Handle<T>) {
            self.said_of(h, Step::Remove);
        }

        pub(in crate::scene) fn said_detach<T>(&mut self, h: Handle<T>) {
            self.said_of(h, Step::Detach);
        }

        pub(in crate::scene) fn said_save<T>(&mut self, h: Handle<T>) {
            self.said_of(h, Step::Save);
        }

        pub(in crate::scene) fn said_wait(&mut self, seconds: f32) {
            self.said(|| Step::Wait(seconds));
        }

        /// Writes down a slide, or what is said of the last one.
        pub(in crate::scene) fn said_slide(&mut self, mark: &SlideMark, is_new: bool) {
            if let Some(journal) = self.journal() {
                journal.slide(mark.clone(), is_new);
            }
        }

        /// Writes down a step that is only about `h`.
        fn said_of<T>(&mut self, h: Handle<T>, step: fn(Value) -> Step) {
            if self.is_writing() {
                let item = self.reference(h.id);
                self.said(|| step(item));
            }
        }

        /// Writes down the state that something has left `h` in.
        pub(in crate::scene) fn said_set<T: Item>(&mut self, h: Handle<T>, what: &str) {
            if !self.is_writing() {
                return;
            }
            let item = self.reference(h.id);
            match state_of(self.state(h)) {
                Ok(to) => self.said(|| Step::Set { item, to }),
                Err(why) => self.said_code(what, &why.to_string()),
            }
        }

        fn seen_so_far(&self) -> Vec<(usize, bool)> {
            let objects = self.journal.iter().flat_map(|j| &j.objects);
            let far = |id| self.timeline.track(id).map_or(0, |t| t.segment_count());
            objects
                .map(|o| (far(o.id), self.root_entry(o.id).1))
                .collect()
        }

        /// Writes down an animation, which is ready to be recorded.
        pub(in crate::scene) fn said_play(&mut self, anim: &dyn Animation) -> Before {
            self.journal()?;
            let lasts = anim.duration();
            let mut v = written_or_code(anim);
            let left_out = left_out();
            self.settle(&mut v);
            let journal = self.journal()?;
            journal.play(Step::Play(v), lasts);
            let is_code = !left_out.is_empty();
            left_out.into_iter().for_each(|one| journal.leave_out(one));
            is_code.then(|| self.seen_so_far())
        }

        /// After an animation of which something was left out: writes down how it left the items.
        pub(in crate::scene) fn said_played(&mut self, before: Before) {
            let Some(before) = before else { return };
            let now = self.seen_so_far();
            let Some(mut journal) = self.journal.take() else {
                return;
            };
            let mut steps = Vec::new();
            // those that are new since then were hidden
            let before = before.into_iter().chain(std::iter::repeat((1, false)));
            for (o, (old, new)) in journal.objects.iter().zip(before.zip(now)) {
                let item = json!(mark(o.id));
                if old.0 != new.0 {
                    match (o.save)(self.root_state(o.id)) {
                        Ok(to) => steps.push(Step::Set {
                            item: item.clone(),
                            to,
                        }),
                        Err(why) => steps.push(Step::Code(format!("an animation: {why}"))),
                    }
                }
                match (old.1, new.1) {
                    (false, true) => steps.push(Step::Show(item)),
                    (true, false) => steps.push(Step::Remove(item)),
                    _ => {}
                }
            }
            steps.into_iter().for_each(|step| journal.step(step));
            self.journal = Some(journal);
        }

        pub(crate) fn camera_id(&self) -> Option<ItemId> {
            Some(self.camera().id)
        }

        /// The box of `id` as it is now, if it is drawn.
        pub(crate) fn seen_box(&self, id: ItemId) -> Option<Seen> {
            let Kind::Root {
                link, ops, state, ..
            } = &self.entries[id.0 as usize].kind
            else {
                return None;
            };
            let ops = ops.or(link.as_ref().map(|link| link.ops()))?;
            Seen::of((ops.root)(state.as_ref())?)
        }
    }

    fn said_link(system: SystemRef, pin: Option<Option<Vec3>>) -> Link {
        let on = mark(system.id);
        match pin {
            None => Link::Attach(on),
            Some(at) => Link::Pin(At {
                on,
                at: at.map(Point),
            }),
        }
    }
}
