//! Whose land bodies fill an overfull cell, counted as they come and go. A
//! sweep there reads one count, however many stand on the tile.
use super::{CellBody, CollisionIndex, key};
use aoe_core::{EntityId, PlayerId, TileCoord};

#[derive(Debug, Default)]
pub(super) struct Owners {
    /// By entity number. One nobody told us about shares its cell with nobody.
    of: Vec<Option<PlayerId>>,
    crowds: aoe_map::FastMap<u64, Vec<(Option<PlayerId>, u32)>>,
}

impl Owners {
    fn of(&self, id: EntityId) -> Option<PlayerId> {
        self.of.get(id.0 as usize).copied().flatten()
    }

    fn add(crowd: &mut Vec<(Option<PlayerId>, u32)>, owner: Option<PlayerId>) {
        match crowd.iter_mut().find(|(other, _)| *other == owner) {
            Some((_, count)) => *count += 1,
            None => crowd.push((owner, 1)),
        }
    }

    fn take(crowd: &mut Vec<(Option<PlayerId>, u32)>, owner: Option<PlayerId>) {
        if let Some(at) = crowd.iter().position(|(other, _)| *other == owner) {
            crowd[at].1 -= 1;
            if crowd[at].1 == 0 {
                crowd.swap_remove(at);
            }
        }
    }

    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, vector};
        let crowds = self.crowds.values().map(vector).sum::<usize>();
        vector(&self.of) + hash(&self.crowds) + crowds
    }

    /// `tile` is overfull from now on, with these bodies.
    pub(super) fn filled(&mut self, tile: TileCoord, cell: &[CellBody]) {
        let mut crowd = Vec::new();
        for body in cell {
            Self::add(&mut crowd, self.of(body.id));
        }
        self.crowds.insert(key(tile), crowd);
    }

    pub(super) fn eased(&mut self, tile: TileCoord) {
        self.crowds.remove(&key(tile));
    }

    pub(super) fn entered(&mut self, tile: TileCoord, id: EntityId) {
        let owner = self.of(id);
        if let Some(crowd) = self.crowds.get_mut(&key(tile)) {
            Self::add(crowd, owner);
        }
    }

    pub(super) fn left(&mut self, tile: TileCoord, id: EntityId) {
        let owner = self.of(id);
        if let Some(crowd) = self.crowds.get_mut(&key(tile)) {
            Self::take(crowd, owner);
        }
    }
}

impl CollisionIndex {
    /// The owner of `id`, who stands on `tile` or comes to it next.
    pub(crate) fn observe_owner(&mut self, id: EntityId, player: PlayerId, tile: TileCoord) {
        let at = id.0 as usize;
        let stands = self.sampling_slot(id) != u64::MAX;
        let owners = &mut self.owners;
        if at >= owners.of.len() {
            owners.of.resize(at + 1, None);
        }
        let before = owners.of[at].replace(player);
        if stands && let Some(crowd) = owners.crowds.get_mut(&key(tile)) {
            Owners::take(crowd, before);
            Owners::add(crowd, Some(player));
        }
    }

    /// Whether every land body on the overfull `tile` belongs to `player`.
    pub(crate) fn crowd_of(&self, tile: TileCoord, player: PlayerId) -> bool {
        self.owners
            .crowds
            .get(&key(tile))
            .is_some_and(|crowd| matches!(crowd[..], [(Some(owner), _)] if owner == player))
    }
}
