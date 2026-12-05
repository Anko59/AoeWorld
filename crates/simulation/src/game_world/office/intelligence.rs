use super::*;
use aoe_core::TileRect;
use aoe_map::ResourceKind;
use std::cmp::Reverse;

/// A report identifies a town or an assembly of enemy units seen together.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum IntelContactKind {
    Army,
    Fleet,
    Town,
    Dock,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IntelContact {
    pub kind: IntelContactKind,
    pub player: PlayerId,
    pub at: TileCoord,
    pub size: u32,
    pub seen: u64,
}

impl IntelContact {
    pub(in crate::game_world) fn key(self) -> (IntelContactKind, PlayerId, TileCoord) {
        let tile = match self.kind {
            IntelContactKind::Town | IntelContactKind::Dock => self.at,
            _ => TileCoord::new(self.at.x.div_euclid(16), self.at.y.div_euclid(16)),
        };
        (self.kind, self.player, tile)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum IntelDiscoveryKind {
    Relic(EntityId),
    Resource(ResourceKind),
    Settlement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct IntelDiscovery {
    pub kind: IntelDiscoveryKind,
    pub at: TileCoord,
    pub seen: u64,
}

impl IntelDiscovery {
    fn key(self) -> (u8, u32, TileCoord) {
        match self.kind {
            IntelDiscoveryKind::Relic(id) => (0, id.0, TileCoord::new(0, 0)),
            IntelDiscoveryKind::Resource(kind) => (1, kind as u32, self.at),
            IntelDiscoveryKind::Settlement => (2, 0, self.at),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct IntelReport {
    pub contacts: Vec<IntelContact>,
    pub discoveries: Vec<IntelDiscovery>,
}

impl IntelReport {
    pub(super) fn extend_region(&mut self, source: &Self, area: TileRect, oldest: u64) {
        self.contacts.extend(
            source
                .contacts
                .iter()
                .copied()
                .filter(|contact| contact.seen >= oldest && area.contains(contact.at)),
        );
        self.discoveries.extend(
            source
                .discoveries
                .iter()
                .copied()
                .filter(|discovery| discovery.seen >= oldest && area.contains(discovery.at)),
        );
    }

    pub(in crate::game_world) fn combine_sightings(&mut self) {
        self.contacts.sort_unstable_by_key(|contact| {
            (
                contact.key(),
                Reverse(contact.seen),
                Reverse(contact.size),
                contact.at,
            )
        });
        self.contacts.dedup_by_key(|contact| contact.key());
        self.discoveries.sort_unstable_by_key(|discovery| {
            (discovery.key(), Reverse(discovery.seen), discovery.at)
        });
        self.discoveries.dedup_by_key(|discovery| discovery.key());
    }
}
