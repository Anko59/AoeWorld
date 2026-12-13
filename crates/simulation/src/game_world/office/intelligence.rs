use super::*;
use crate::BuildingKind;
use aoe_core::TileRect;
use std::cmp::Reverse;

const SIGHTING_SECONDS: u64 = 120;

/// A navy report identifies an assembly of enemy ships or a dock seen together.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum IntelContactKind {
    Fleet,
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
            IntelContactKind::Dock => self.at,
            IntelContactKind::Fleet => {
                TileCoord::new(self.at.x.div_euclid(16), self.at.y.div_euclid(16))
            }
        };
        (self.kind, self.player, tile)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct IntelReport {
    pub contacts: Vec<IntelContact>,
}

impl IntelReport {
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
    }
}

/// The five civic columns of the game score, now always zero. Only the main session may edit
/// the protected harness files that read them; delete this type with those columns.
#[derive(Clone, Copy, Debug, Default)]
pub struct CivicOutcomes {
    pub expansion_towns: u64,
    pub church_relics: u64,
    pub church_chaplains: u64,
    pub intelligence_watches: u64,
    pub intelligence_contacts: u64,
}

impl GameWorld {
    pub fn civic_outcomes(&self) -> CivicOutcomes {
        CivicOutcomes::default()
    }

    /// The ruler's map carries only what its own ships saw.
    pub fn naval_sightings(&self, player: PlayerId, area: TileRect) -> IntelReport {
        let offices = &self.economy.offices;
        let oldest = self
            .tick
            .0
            .saturating_sub(u64::from(self.config.tick_hz) * SIGHTING_SECONDS);
        let mut report = IntelReport::default();
        for captain in self
            .player_buildings_of(player, BuildingKind::Dock)
            .flat_map(|dock| offices.children(OfficeId::new(dock.id, OfficeRank::Admiral)))
            .flat_map(|flotilla| offices.children(flotilla))
        {
            if let Some(survey) = self
                .office(captain)
                .and_then(|office| office.last_report.as_ref())
                .and_then(OfficeReport::intelligence)
            {
                report.contacts.extend(
                    survey
                        .contacts
                        .iter()
                        .copied()
                        .filter(|contact| contact.seen >= oldest && area.contains(contact.at)),
                );
            }
        }
        report.combine_sightings();
        report
    }
}
