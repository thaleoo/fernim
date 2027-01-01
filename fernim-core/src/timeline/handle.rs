//! Typed handles to items in a scene.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

/// Index of an item's track in its timeline (add order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ItemId(pub(crate) u32);

/// Unique identifier of a scene, so handles can't be used across scenes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SceneId(pub(crate) u64);

impl SceneId {
    /// A new id from a global counter.
    pub(crate) fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        SceneId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A typed, copyable reference to an item of type `T` in a scene.
///
/// Obtained when adding an item to a scene; it's only valid for that scene.
pub struct Handle<T> {
    pub(crate) id: ItemId,
    pub(crate) scene: SceneId,
    _t: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    pub(crate) fn new(id: ItemId, scene: SceneId) -> Self {
        Self {
            id,
            scene,
            _t: PhantomData,
        }
    }
}

// Manual impls: derive would require bounds on T.
impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.scene == other.scene
    }
}

impl<T> Eq for Handle<T> {}

impl<T> Hash for Handle<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.scene.hash(state);
    }
}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Handle")
            .field("id", &self.id.0)
            .field("scene", &self.scene.0)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    struct NotClone;

    #[test]
    fn handle_traits_without_bounds() {
        let s = SceneId::next();
        assert_ne!(s, SceneId::next());
        let a: Handle<NotClone> = Handle::new(ItemId(3), s);
        let b = a; // Copy
        assert_eq!(a, b);
        assert_ne!(a, Handle::new(ItemId(4), s));
        let set: HashSet<_> = [a, b].into_iter().collect();
        assert_eq!(set.len(), 1);
        assert!(format!("{a:?}").contains("Handle"));
    }
}
