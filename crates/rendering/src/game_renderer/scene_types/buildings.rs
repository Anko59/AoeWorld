use super::SceneUnitKind;

#[derive(Clone, Copy)]
struct Meta {
    id: i16,
    slot: u8,
    side: u8,
    flags: u8,
}
const EMPTY: Meta = Meta {
    id: -1,
    slot: u8::MAX,
    side: 0,
    flags: 0,
};
const FOUNDATION: u8 = 1;
const RUBBLE: u8 = 2;

// Stable semantic slots; actor tags never enter the building metadata table.
const ROWS: [(SceneUnitKind, i16, u8); 98] = [
    (SceneUnitKind::BuildingTownCenter, 109, 4),
    (SceneUnitKind::House, 70, 2),
    (SceneUnitKind::LumberCamp, 562, 2),
    (SceneUnitKind::MiningCamp, 584, 2),
    (SceneUnitKind::Mill, 68, 2),
    (SceneUnitKind::Farm, 50, 3),
    (SceneUnitKind::Barracks, 12, 3),
    (SceneUnitKind::PalisadeWall, 72, 1),
    (SceneUnitKind::Outpost, 598, 1),
    (SceneUnitKind::ConstructionPalisadeWall, 72, 1),
    (SceneUnitKind::ConstructionHouse, 70, 2),
    (SceneUnitKind::ConstructionBarracks, 12, 3),
    (SceneUnitKind::ConstructionTownCenter, 109, 4),
    (SceneUnitKind::RubbleTownCenter, 109, 4),
    (SceneUnitKind::RubbleHouse, 70, 2),
    (SceneUnitKind::RubbleLumberCamp, 562, 2),
    (SceneUnitKind::RubbleMiningCamp, 584, 2),
    (SceneUnitKind::RubbleMill, 68, 2),
    (SceneUnitKind::RubbleFarm, 50, 3),
    (SceneUnitKind::RubbleBarracks, 12, 3),
    (SceneUnitKind::RubblePalisadeWall, 72, 1),
    (SceneUnitKind::RubbleOutpost, 598, 1),
    (SceneUnitKind::BuilderWork, -1, 1),
    (SceneUnitKind::Dock, 45, 3),
    (SceneUnitKind::FoundationDock, 45, 3),
    (SceneUnitKind::RubbleDock, 45, 3),
    (SceneUnitKind::ArcheryRange, 87, 3),
    (SceneUnitKind::Stable, 101, 3),
    (SceneUnitKind::Blacksmith, 103, 3),
    (SceneUnitKind::Market, 84, 4),
    (SceneUnitKind::WatchTower, 79, 1),
    (SceneUnitKind::PalisadeGate, 796, 4),
    (SceneUnitKind::RubbleArcheryRange, 87, 3),
    (SceneUnitKind::RubbleStable, 101, 3),
    (SceneUnitKind::RubbleBlacksmith, 103, 3),
    (SceneUnitKind::RubbleMarket, 84, 4),
    (SceneUnitKind::RubbleWatchTower, 79, 1),
    (SceneUnitKind::RubblePalisadeGate, 796, 4),
    (SceneUnitKind::FeudalTownCenter, 71, 4),
    (SceneUnitKind::FeudalHouse, 463, 2),
    (SceneUnitKind::FeudalMill, 129, 2),
    (SceneUnitKind::FeudalBarracks, 498, 3),
    (SceneUnitKind::OpenPalisadeGate, 796, 4),
    (SceneUnitKind::GateFoundation, 796, 4),
    (SceneUnitKind::FeudalDock, 133, 3),
    (SceneUnitKind::Castle, 82, 4),
    (SceneUnitKind::Monastery, 104, 3),
    (SceneUnitKind::University, 209, 4),
    (SceneUnitKind::SiegeWorkshop, 49, 4),
    (SceneUnitKind::RubbleCastle, 82, 4),
    (SceneUnitKind::RubbleMonastery, 104, 3),
    (SceneUnitKind::RubbleUniversity, 209, 4),
    (SceneUnitKind::RubbleSiegeWorkshop, 49, 4),
    (SceneUnitKind::CastleTownCenter, 141, 4),
    (SceneUnitKind::CastleHouse, 464, 2),
    (SceneUnitKind::CastleLumberCamp, 564, 2),
    (SceneUnitKind::CastleMiningCamp, 586, 2),
    (SceneUnitKind::CastleMill, 130, 2),
    (SceneUnitKind::CastleBarracks, 132, 3),
    (SceneUnitKind::CastleDock, 47, 3),
    (SceneUnitKind::CastleArcheryRange, 10, 3),
    (SceneUnitKind::CastleStable, 86, 3),
    (SceneUnitKind::CastleBlacksmith, 18, 3),
    (SceneUnitKind::CastleMarket, 116, 4),
    (SceneUnitKind::CastleMonastery, 31, 3),
    (SceneUnitKind::BridgeATop, 605, 1),
    (SceneUnitKind::BridgeAMiddle, 606, 1),
    (SceneUnitKind::BridgeABottom, 607, 1),
    (SceneUnitKind::BridgeBTop, 608, 1),
    (SceneUnitKind::BridgeBMiddle, 609, 1),
    (SceneUnitKind::BridgeBBottom, 610, 1),
    (SceneUnitKind::StoneWall, 117, 1),
    (SceneUnitKind::StoneGate, 490, 4),
    (SceneUnitKind::OpenStoneGate, 490, 4),
    (SceneUnitKind::ImperialTownCenter, 142, 4),
    (SceneUnitKind::ImperialHouse, 465, 2),
    (SceneUnitKind::ImperialLumberCamp, 565, 2),
    (SceneUnitKind::ImperialMiningCamp, 587, 2),
    (SceneUnitKind::ImperialMill, 131, 2),
    (SceneUnitKind::ImperialBarracks, 20, 3),
    (SceneUnitKind::ImperialDock, 51, 3),
    (SceneUnitKind::ImperialArcheryRange, 14, 3),
    (SceneUnitKind::ImperialStable, 153, 3),
    (SceneUnitKind::ImperialBlacksmith, 19, 3),
    (SceneUnitKind::ImperialMarket, 137, 4),
    (SceneUnitKind::ImperialMonastery, 32, 3),
    (SceneUnitKind::ImperialUniversity, 210, 4),
    (SceneUnitKind::ImperialSiegeWorkshop, 150, 4),
    // SceneUnitKind::Wonder 276 (5x5): standing 88, rubble 89, foundation 90.
    (SceneUnitKind::Wonder, 276, 5),
    (SceneUnitKind::RubbleWonder, 276, 5),
    (SceneUnitKind::ConstructionWonder, 276, 5),
    (SceneUnitKind::FishTrap, 199, 2),
    (SceneUnitKind::RubbleFishTrap, 199, 2),
    (SceneUnitKind::ConstructionFishTrap, 199, 2),
    (SceneUnitKind::GuardTower, 234, 1),
    (SceneUnitKind::Keep, 235, 1),
    (SceneUnitKind::RubbleGuardTower, 234, 1),
    (SceneUnitKind::RubbleKeep, 235, 1),
];

// Construction retains the selected DAT age identity.
const FOUNDATIONS: [(SceneUnitKind, i16, u8, u8); 57] = [
    (SceneUnitKind::ConstructionTownCenter, 109, 4, 12),
    (SceneUnitKind::ConstructionHouse, 70, 2, 10),
    (SceneUnitKind::ConstructionLumberCamp, 562, 2, 10),
    (SceneUnitKind::ConstructionMiningCamp, 584, 2, 10),
    (SceneUnitKind::ConstructionMill, 68, 2, 10),
    (SceneUnitKind::ConstructionFarm, 50, 3, 5),
    (SceneUnitKind::ConstructionBarracks, 12, 3, 11),
    (SceneUnitKind::ConstructionPalisadeWall, 72, 1, 9),
    (SceneUnitKind::ConstructionOutpost, 598, 1, 9),
    (SceneUnitKind::ConstructionRange, 87, 3, 11),
    (SceneUnitKind::ConstructionStable, 101, 3, 11),
    (SceneUnitKind::ConstructionBlacksmith, 103, 3, 11),
    (SceneUnitKind::ConstructionMarket, 84, 4, 12),
    (SceneUnitKind::ConstructionTower, 79, 1, 9),
    (SceneUnitKind::ConstructionGate, 796, 4, 43),
    (SceneUnitKind::ConstructionFeudalTownCenter, 71, 4, 12),
    (SceneUnitKind::ConstructionFeudalHouse, 463, 2, 10),
    (SceneUnitKind::ConstructionFeudalMill, 129, 2, 10),
    (SceneUnitKind::ConstructionFeudalLumberCamp, 563, 2, 10),
    (SceneUnitKind::ConstructionFeudalMiningCamp, 585, 2, 10),
    (SceneUnitKind::ConstructionFeudalBarracks, 498, 3, 11),
    (SceneUnitKind::ConstructionFeudalDock, 133, 3, 24),
    (SceneUnitKind::ConstructionCastle, 82, 4, 12),
    (SceneUnitKind::ConstructionMonastery, 104, 3, 11),
    (SceneUnitKind::ConstructionUniversity, 209, 4, 12),
    (SceneUnitKind::ConstructionSiegeWorkshop, 49, 4, 12),
    (SceneUnitKind::FoundationDock, 45, 3, 24),
    (SceneUnitKind::ConstructionCastleTownCenter, 141, 4, 12),
    (SceneUnitKind::ConstructionCastleHouse, 464, 2, 10),
    (SceneUnitKind::ConstructionCastleLumberCamp, 564, 2, 10),
    (SceneUnitKind::ConstructionCastleMiningCamp, 586, 2, 10),
    (SceneUnitKind::ConstructionCastleMill, 130, 2, 10),
    (SceneUnitKind::ConstructionCastleBarracks, 132, 3, 11),
    (SceneUnitKind::ConstructionCastleDock, 47, 3, 24),
    (SceneUnitKind::ConstructionCastleArcheryRange, 10, 3, 11),
    (SceneUnitKind::ConstructionCastleStable, 86, 3, 11),
    (SceneUnitKind::ConstructionCastleBlacksmith, 18, 3, 11),
    (SceneUnitKind::ConstructionCastleMarket, 116, 4, 12),
    (SceneUnitKind::ConstructionCastleMonastery, 31, 3, 11),
    (SceneUnitKind::ConstructionImperialTownCenter, 142, 4, 12),
    (SceneUnitKind::ConstructionImperialHouse, 465, 2, 10),
    (SceneUnitKind::ConstructionImperialLumberCamp, 565, 2, 10),
    (SceneUnitKind::ConstructionImperialMiningCamp, 587, 2, 10),
    (SceneUnitKind::ConstructionImperialMill, 131, 2, 10),
    (SceneUnitKind::ConstructionImperialBarracks, 20, 3, 11),
    (SceneUnitKind::ConstructionImperialDock, 51, 3, 24),
    (SceneUnitKind::ConstructionImperialArcheryRange, 14, 3, 11),
    (SceneUnitKind::ConstructionImperialStable, 153, 3, 11),
    (SceneUnitKind::ConstructionImperialBlacksmith, 19, 3, 11),
    (SceneUnitKind::ConstructionImperialMarket, 137, 4, 12),
    (SceneUnitKind::ConstructionImperialMonastery, 32, 3, 11),
    (SceneUnitKind::ConstructionImperialUniversity, 210, 4, 12),
    (SceneUnitKind::ConstructionImperialSiegeWorkshop, 150, 4, 12),
    (SceneUnitKind::ConstructionWonder, 276, 5, 90),
    (SceneUnitKind::ConstructionFishTrap, 199, 2, 93),
    (SceneUnitKind::ConstructionGuardTower, 234, 1, 9),
    (SceneUnitKind::ConstructionKeep, 235, 1, 9),
];
const META: [Meta; SceneUnitKind::Actor0.0 as usize] = {
    let mut out = [EMPTY; SceneUnitKind::Actor0.0 as usize];
    let mut i = 0;
    while i < ROWS.len() {
        let (kind, id, side) = ROWS[i];
        let tag = kind.0 as usize;
        if tag < out.len() {
            let rubble = (i >= 13 && i <= 21)
                || i == 25
                || (i >= 32 && i <= 37)
                || (i >= 49 && i <= 52)
                || i == 89
                || matches!(
                    kind,
                    SceneUnitKind::RubbleFishTrap
                        | SceneUnitKind::RubbleGuardTower
                        | SceneUnitKind::RubbleKeep
                );
            out[tag] = Meta {
                id,
                slot: i as u8,
                side,
                flags: if i == 43 {
                    FOUNDATION
                } else if rubble {
                    RUBBLE
                } else {
                    0
                },
            };
        }
        i += 1;
    }
    i = 0;
    while i < FOUNDATIONS.len() {
        let (kind, id, side, slot) = FOUNDATIONS[i];
        out[kind.0 as usize] = Meta {
            id,
            slot,
            side,
            flags: FOUNDATION,
        };
        i += 1;
    }
    out[SceneUnitKind::TownCenter.0 as usize] = Meta {
        id: 109,
        slot: u8::MAX,
        side: 4,
        flags: 0,
    };
    out[SceneUnitKind::FeudalLumberCamp.0 as usize] = Meta {
        id: 563,
        slot: 2,
        side: 2,
        flags: 0,
    };
    out[SceneUnitKind::FeudalMiningCamp.0 as usize] = Meta {
        id: 585,
        slot: 3,
        side: 2,
        flags: 0,
    };
    out
};
impl SceneUnitKind {
    fn building_meta(self) -> Meta {
        META.get(self.0 as usize).copied().unwrap_or(EMPTY)
    }
    pub fn bridge(along_x: bool, piece: u8) -> Self {
        Self::building((if along_x { 68 } else { 65 }) + piece.min(2))
    }
    pub fn building(slot: u8) -> Self {
        ROWS[usize::from(slot).min(ROWS.len() - 1)].0
    }
    pub(in crate::game_renderer) fn building_slot(self) -> Option<u8> {
        let slot = self.building_meta().slot;
        (slot != u8::MAX).then_some(slot)
    }
    pub fn foundation(id: i16) -> Self {
        FOUNDATIONS
            .iter()
            .find(|row| row.1 == id)
            .map_or(SceneUnitKind::ConstructionOutpost, |row| row.0)
    }
    pub(in crate::game_renderer) fn is_foundation(self) -> bool {
        self.building_meta().flags & FOUNDATION != 0
    }
    pub(in crate::game_renderer) fn rubble(self) -> bool {
        self.building_meta().flags & RUBBLE != 0
    }
    pub fn building_id(self) -> Option<i32> {
        let id = self.building_meta().id;
        (id >= 0).then_some(i32::from(id))
    }
    /// Gate axes select complete DAT assemblies, including their corner towers.
    /// Bit 4 carries the axis independently of the low construction-stage bits.
    pub fn oriented_building_id(self, facing: u8) -> Option<i32> {
        match self.building_id()? {
            490 if facing & 16 != 0 => Some(487),
            796 if facing & 16 != 0 => Some(792),
            id => Some(id),
        }
    }
    pub(in crate::game_renderer) fn building_side(self) -> Option<f64> {
        let side = self.building_meta().side;
        (side != 0).then_some(f64::from(side))
    }
}
