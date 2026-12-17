//! Semantic pose groups for the complete spawned military and naval roster.
use super::*;
pub(super) fn military_poses(kind: UnitKind) -> Option<[Pose; 4]> {
    aoe_core::unit_roster!(poses kind)
}

/// Death and corpse poses of the Naval Warfare Overhaul ships.
pub(super) fn naval_decay_pair(pose: Pose) -> Option<(Pose, Pose)> {
    use Pose::*;
    [
        (FireGalleyDie, FireGalleyDecay),
        (FastFireShipDie, FastFireShipDecay),
        (DemolitionRaftDie, DemolitionRaftDecay),
        (HeavyDemolitionShipDie, HeavyDemolitionShipDecay),
        (GalleonDie, GalleonDecay),
        (CannonGalleonDie, CannonGalleonDecay),
        (EliteCannonGalleonDie, EliteCannonGalleonDecay),
        (HulkDie, HulkDecay),
        (WarHulkDie, WarHulkDecay),
        (CarrackDie, CarrackDecay),
        (CatapultGalleonDie, CatapultGalleonDecay),
    ]
    .into_iter()
    .find(|(die, decay)| pose == *die || pose == *decay)
}
/// Each actor's die pose and the corpse it settles into.
pub(super) fn decay_pair(pose: Pose) -> Option<(Pose, Pose)> {
    use Pose::*;
    [
        (FishingShipDie, FishingShipDecay),
        (GalleyDie, GalleyDecay),
        (WarGalleyDie, WarGalleyDecay),
        (FireShipDie, FireShipDecay),
        (DemolitionShipDie, DemolitionShipDecay),
        (TransportShipDie, TransportShipDecay),
        (KingDie, KingDecay),
        (GeneralDie, GeneralDecay),
        (MilitiaDie, MilitiaDecay),
        (ArcherDie, ArcherDecay),
        (SkirmisherDie, SkirmisherDecay),
        (SpearmanDie, SpearmanDecay),
        (ManAtArmsDie, ManAtArmsDecay),
        (LongSwordsmanDie, LongSwordsmanDecay),
        (PikemanDie, PikemanDecay),
        (CrossbowmanDie, CrossbowmanDecay),
        (EliteSkirmisherDie, EliteSkirmisherDecay),
        (KnightDie, KnightDecay),
        (LightCavalryDie, LightCavalryDecay),
        (MonkDie, MonkDecay),
        (MangonelDie, MangonelDecay),
        (BatteringRamDie, BatteringRamDecay),
        (TwoHandedSwordsmanDie, TwoHandedSwordsmanDecay),
        (ChampionDie, ChampionDecay),
        (HalberdierDie, HalberdierDecay),
        (ArbalesterDie, ArbalesterDecay),
        (CavalierDie, CavalierDecay),
        (PaladinDie, PaladinDecay),
        (HussarDie, HussarDecay),
        (CappedRamDie, CappedRamDecay),
        (SiegeRamDie, SiegeRamDecay),
        (OnagerDie, OnagerDecay),
        (CavalryArcherDie, CavalryArcherDecay),
        (HeavyCavalryArcherDie, HeavyCavalryArcherDecay),
        (CamelRiderDie, CamelRiderDecay),
        (HeavyCamelRiderDie, HeavyCamelRiderDecay),
        (ScorpionDie, ScorpionDecay),
        (HeavyScorpionDie, HeavyScorpionDecay),
        (HandCannoneerDie, HandCannoneerDecay),
        (BombardCannonDie, BombardCannonDecay),
        (TrebuchetDie, TrebuchetDecay),
        (TrebuchetUnpackedDie, TrebuchetUnpackedDecay),
        (PetardDie, PetardDecay),
        (SiegeOnagerDie, SiegeOnagerDecay),
        (TradeCartDie, TradeCartDecay),
        (TradeCogDie, TradeCogDecay),
        (VillagerDie, VillagerDecay),
        (SheepDie, SheepDecay),
        (DeerDie, DeerDecay),
        (BoarDie, BoarDecay),
        (WolfDie, WolfDecay),
        (ScoutDie, ScoutDecay),
        (HunterDie, HunterDecay),
        (ShepherdDie, ShepherdDecay),
        (NeutralSheepDie, NeutralSheepDecay),
    ]
    .into_iter()
    .find(|(die, decay)| pose == *die || pose == *decay)
    .or_else(|| naval_decay_pair(pose))
}
