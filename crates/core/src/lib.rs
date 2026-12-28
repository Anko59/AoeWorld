//! Configuration-independent values shared by diagnostics and gameplay.
mod alerts;
pub use alerts::governor::{GovernorStop, GovernorStops, GovernorWork, governor_waits};
pub use alerts::{
    ALERT_DEBOUNCE_SECONDS, AlertKind, AlertPlace, AlertRole, AlertUrgency, HierarchyAlert,
    MAX_ALERT_TEXT_BYTES, MAX_HIERARCHY_ALERTS, unseen as unseen_alerts,
};
pub use manager_titles::art::unit_for as manager_art_unit;
mod manager_titles;
pub use manager_titles::{
    CIV_TITLES, GENERIC_TITLES, TITLE_ROLES, civilisation_group, manager_title,
};
mod army;
pub use army::{ArmyLine, ArmyMix, ArmyReport, ArmyReports, ArmyWait, MAX_ARMY_KINDS};
mod camp;
pub use camp::{
    CAMP_REACH, Camp, CampGap, CampOrder, CampPiece, CampRefusal, CampShape, CampSite, Camps,
    MAX_CAMP_NAME_BYTES, MAX_CAMP_SITES, MAX_CAMPS, camp_gaps, camp_orders,
};
mod bridge;
pub use bridge::{BridgeSpan, raster_bridge_line, snap_bridge_start};
mod clamp;
mod colours;
mod combat;
pub use colours::{PLAYER_COLOURS, palette_colour, player_colour, player_index};
mod diplomacy;
pub use diplomacy::{
    DEAL_SECONDS, DealAction, DealClauses, DealOutcome, DealSeat, DealTerms, MAX_LISTED_SEATS,
    MAX_TRUCE_SECONDS, OpenDeal,
};
mod match_chat;
pub use match_chat::{
    MAX_MATCH_CHAT, MAX_MATCH_CHAT_TEXT_BYTES, MatchChatAudience, MatchChatBody, MatchChatEntry,
    MatchChatLog,
};
mod economy_kinds;
pub use diplomacy::{
    ConquestEvent, ConquestKind, CrownState, DiplomacyEntry, DiplomacyLog, DiplomacyMessage,
    DiplomacyNotice, MAX_DIPLOMACY_LOG, ResourceKind,
};
pub use economy_kinds::UnitClass;
mod coordinates;
mod tile_line;
pub use combat::{CombatStance, DiplomaticStance};
mod fields;
pub use fields::{
    FIELD_DELIVERY_SQUARED, field_corners, field_distance, field_places, field_slot, ring_cells,
    ring_distance, ring_margin,
};
mod formation;
pub use formation::{Formation, MAX_FORMATION_MEMBERS};
mod projection;
mod sorting;
pub use sorting::{sort_by_u64, tile_key};

pub use clamp::clamp_f64;
pub use coordinates::*;
pub use projection::{
    Camera, ISO_TILE_HEIGHT, ISO_TILE_WIDTH, MIN_CAMERA_ZOOM, ScreenPoint, inverse_project, project,
};
use serde::{Deserialize, Serialize};
pub use tile_line::{TileLine, gate_follows_y};

pub const CHUNK_SIZE: i32 = 64;
pub const WORLD_LIMIT: i32 = 16_384;
/// DE clamps every Market price (gold per 100 units) to this range; the
/// simulation's trade rules and the protocol's price validation both read it.
pub const MARKET_MIN_PRICE: u16 = 20;
pub const MARKET_MAX_PRICE: u16 = 9999;
/// Player movement destinations retained per unit, including the active one.
pub const MAX_MOVE_DESTINATIONS: usize = 16;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct EntityId(pub u32);

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct PlayerId(pub u16);

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct Tick(pub u64);

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct Seed(pub u64);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: u16,
    pub height: u16,
}

impl Region {
    pub fn valid(self, world_size: i32) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= 512
            && self.height <= 512
            && self.x >= 0
            && self.y >= 0
            && self
                .x
                .checked_add(i32::from(self.width))
                .is_some_and(|v| v <= world_size)
            && self
                .y
                .checked_add(i32::from(self.height))
                .is_some_and(|v| v <= world_size)
    }

    pub fn contains(self, p: Position) -> bool {
        p.x >= self.x
            && p.y >= self.y
            && p.x < self.x + i32::from(self.width)
            && p.y < self.y + i32::from(self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_are_bounded() {
        assert!(
            Region {
                x: 0,
                y: 0,
                width: 512,
                height: 512
            }
            .valid(WORLD_LIMIT)
        );
        assert!(
            !Region {
                x: -1,
                y: 0,
                width: 1,
                height: 1
            }
            .valid(WORLD_LIMIT)
        );
        assert!(
            !Region {
                x: i32::MAX,
                y: 0,
                width: 1,
                height: 1
            }
            .valid(WORLD_LIMIT)
        );
    }
}
