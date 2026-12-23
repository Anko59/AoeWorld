//! The entry of one id: what is there, or a place to put something.
use super::IdMap;
use aoe_core::EntityId;

pub(crate) struct Entry<'a, V> {
    pub(super) map: &'a mut IdMap<V>,
    pub(super) id: EntityId,
}

impl<'a, V> Entry<'a, V> {
    pub(crate) fn or_insert(self, value: V) -> &'a mut V {
        self.or_insert_with(|| value)
    }

    pub(crate) fn or_insert_with(self, value: impl FnOnce() -> V) -> &'a mut V {
        self.map.place(self.id, value)
    }

    pub(crate) fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with(V::default)
    }
}
