//! Semantic pose groups for the complete spawned military and naval roster.
use super::*;
pub(super) fn military_poses(kind: UnitKind) -> Option<[Pose; 4]> {
    use Pose::*;
    Some(match kind {
        UnitKind::Galley => [Galley, GalleyWalk, GalleyAttack, GalleyDie],
        UnitKind::WarGalley => [WarGalley, WarGalleyWalk, WarGalleyAttack, WarGalleyDie],
        UnitKind::FireShip => [FireShip, FireShipWalk, FireShipAttack, FireShipDie],
        UnitKind::DemolitionShip => [
            DemolitionShip,
            DemolitionShipWalk,
            DemolitionShipAttack,
            DemolitionShipDie,
        ],
        UnitKind::FireGalley => [FireGalley, FireGalleyWalk, FireGalleyAttack, FireGalleyDie],
        UnitKind::FastFireShip => [
            FastFireShip,
            FastFireShipWalk,
            FastFireShipAttack,
            FastFireShipDie,
        ],
        UnitKind::DemolitionRaft => [
            DemolitionRaft,
            DemolitionRaftWalk,
            DemolitionRaftAttack,
            DemolitionRaftDie,
        ],
        UnitKind::HeavyDemolitionShip => [
            HeavyDemolitionShip,
            HeavyDemolitionShipWalk,
            HeavyDemolitionShipAttack,
            HeavyDemolitionShipDie,
        ],
        UnitKind::Galleon => [Galleon, GalleonWalk, GalleonAttack, GalleonDie],
        UnitKind::CannonGalleon => [
            CannonGalleon,
            CannonGalleonWalk,
            CannonGalleonAttack,
            CannonGalleonDie,
        ],
        UnitKind::EliteCannonGalleon => [
            EliteCannonGalleon,
            EliteCannonGalleonWalk,
            EliteCannonGalleonAttack,
            EliteCannonGalleonDie,
        ],
        UnitKind::Hulk => [Hulk, HulkWalk, HulkAttack, HulkDie],
        UnitKind::WarHulk => [WarHulk, WarHulkWalk, WarHulkAttack, WarHulkDie],
        UnitKind::Carrack => [Carrack, CarrackWalk, CarrackAttack, CarrackDie],
        UnitKind::CatapultGalleon => [
            CatapultGalleon,
            CatapultGalleonWalk,
            CatapultGalleonAttack,
            CatapultGalleonDie,
        ],
        UnitKind::TransportShip => [
            TransportShip,
            TransportShipWalk,
            TransportShipAttack,
            TransportShipDie,
        ],
        UnitKind::General => [GeneralStand, GeneralWalk, GeneralAttack, GeneralDie],
        UnitKind::Vassal
        | UnitKind::Steward
        | UnitKind::Governor
        | UnitKind::Captain
        | UnitKind::Merchant
        | UnitKind::Pioneer => [KingStand, KingWalk, KingStand, KingDie],
        UnitKind::Archer => [ArcherStand, ArcherWalk, ArcherAttack, ArcherDie],
        UnitKind::Skirmisher => [
            SkirmisherStand,
            SkirmisherWalk,
            SkirmisherAttack,
            SkirmisherDie,
        ],
        UnitKind::Spearman => [SpearmanStand, SpearmanWalk, SpearmanAttack, SpearmanDie],
        UnitKind::ManAtArms => [ManAtArmsStand, ManAtArmsWalk, ManAtArmsAttack, ManAtArmsDie],
        UnitKind::Scout | UnitKind::Ranger | UnitKind::Spy => {
            [ScoutStand, ScoutWalk, ScoutAttack, ScoutDie]
        }
        UnitKind::LongSwordsman => [
            LongSwordsmanStand,
            LongSwordsmanWalk,
            LongSwordsmanAttack,
            LongSwordsmanDie,
        ],
        UnitKind::Pikeman => [PikemanStand, PikemanWalk, PikemanAttack, PikemanDie],
        UnitKind::Crossbowman => [
            CrossbowmanStand,
            CrossbowmanWalk,
            CrossbowmanAttack,
            CrossbowmanDie,
        ],
        UnitKind::EliteSkirmisher => [
            EliteSkirmisherStand,
            EliteSkirmisherWalk,
            EliteSkirmisherAttack,
            EliteSkirmisherDie,
        ],
        UnitKind::Knight => [KnightStand, KnightWalk, KnightAttack, KnightDie],
        UnitKind::LightCavalry => [
            LightCavalryStand,
            LightCavalryWalk,
            LightCavalryAttack,
            LightCavalryDie,
        ],
        UnitKind::Monk | UnitKind::Abbot => [MonkStand, MonkWalk, MonkAttack, MonkDie],
        UnitKind::Mangonel => [MangonelStand, MangonelWalk, MangonelAttack, MangonelDie],
        UnitKind::BatteringRam => [
            BatteringRamStand,
            BatteringRamWalk,
            BatteringRamAttack,
            BatteringRamDie,
        ],

        UnitKind::TwoHandedSwordsman => [
            TwoHandedSwordsmanStand,
            TwoHandedSwordsmanWalk,
            TwoHandedSwordsmanAttack,
            TwoHandedSwordsmanDie,
        ],
        UnitKind::Champion => [ChampionStand, ChampionWalk, ChampionAttack, ChampionDie],
        UnitKind::Halberdier => [
            HalberdierStand,
            HalberdierWalk,
            HalberdierAttack,
            HalberdierDie,
        ],
        UnitKind::Arbalester => [
            ArbalesterStand,
            ArbalesterWalk,
            ArbalesterAttack,
            ArbalesterDie,
        ],
        UnitKind::Cavalier => [CavalierStand, CavalierWalk, CavalierAttack, CavalierDie],
        UnitKind::Paladin => [PaladinStand, PaladinWalk, PaladinAttack, PaladinDie],
        UnitKind::Hussar => [HussarStand, HussarWalk, HussarAttack, HussarDie],
        UnitKind::CappedRam => [CappedRamStand, CappedRamWalk, CappedRamAttack, CappedRamDie],
        UnitKind::SiegeRam => [SiegeRamStand, SiegeRamWalk, SiegeRamAttack, SiegeRamDie],
        UnitKind::Onager => [OnagerStand, OnagerWalk, OnagerAttack, OnagerDie],
        UnitKind::TradeCart => [TradeCartStand, TradeCartWalk, TradeCartStand, TradeCartDie],
        UnitKind::TradeCog => [TradeCogStand, TradeCogWalk, TradeCogStand, TradeCogDie],
        UnitKind::CavalryArcher => [
            CavalryArcherStand,
            CavalryArcherWalk,
            CavalryArcherAttack,
            CavalryArcherDie,
        ],
        UnitKind::HeavyCavalryArcher => [
            HeavyCavalryArcherStand,
            HeavyCavalryArcherWalk,
            HeavyCavalryArcherAttack,
            HeavyCavalryArcherDie,
        ],
        UnitKind::CamelRider => [
            CamelRiderStand,
            CamelRiderWalk,
            CamelRiderAttack,
            CamelRiderDie,
        ],
        UnitKind::HeavyCamelRider => [
            HeavyCamelRiderStand,
            HeavyCamelRiderWalk,
            HeavyCamelRiderAttack,
            HeavyCamelRiderDie,
        ],
        UnitKind::Scorpion => [ScorpionStand, ScorpionWalk, ScorpionAttack, ScorpionDie],
        UnitKind::HeavyScorpion => [
            HeavyScorpionStand,
            HeavyScorpionWalk,
            HeavyScorpionAttack,
            HeavyScorpionDie,
        ],
        UnitKind::HandCannoneer => [
            HandCannoneerStand,
            HandCannoneerWalk,
            HandCannoneerAttack,
            HandCannoneerDie,
        ],
        UnitKind::BombardCannon => [
            BombardCannonStand,
            BombardCannonWalk,
            BombardCannonAttack,
            BombardCannonDie,
        ],
        UnitKind::Trebuchet => [TrebuchetStand, TrebuchetWalk, TrebuchetAttack, TrebuchetDie],
        UnitKind::TrebuchetUnpacked => [
            TrebuchetUnpackedStand,
            TrebuchetUnpackedWalk,
            TrebuchetUnpackedAttack,
            TrebuchetUnpackedDie,
        ],
        UnitKind::Petard => [PetardStand, PetardWalk, PetardAttack, PetardDie],
        UnitKind::SiegeOnager => [
            SiegeOnagerStand,
            SiegeOnagerWalk,
            SiegeOnagerAttack,
            SiegeOnagerDie,
        ],
        _ => return None,
    })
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
