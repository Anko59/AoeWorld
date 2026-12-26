#[doc(hidden)]
#[macro_export]
macro_rules! define_building_kinds {
    () => {
        $crate::define_building_kinds!(@with [$crate::define_building_kinds] [@kinds]);
    };
    (@with [$($callback:tt)+] [$($arguments:tt)*]) => {
        $($callback)+!($($arguments)*
            [
                TownCenter,
                House,
                LumberCamp,
                MiningCamp,
                Mill,
                Farm,
                Barracks,
                PalisadeWall,
                Outpost,
                Dock,
                ArcheryRange,
                Stable,
                Blacksmith,
                Market,
                WatchTower,
                PalisadeGate,
                Castle,
                Monastery,
                University,
                SiegeWorkshop,
                Bridge,
                StoneWall,
                StoneGate,
                Road,
                Wonder,
                FishTrap,
                GuardTower,
                Keep,
            ]
            [
                Imported000,
                Imported001,
                Imported002,
                Imported003,
                Imported004,
                Imported005,
                Imported006,
                Imported007,
                Imported008,
                Imported009,
                Imported010,
                Imported011,
                Imported012,
                Imported013,
                Imported014,
                Imported015,
            ]
        );
    };
    (@kinds [$($builtin:ident,)*] [$($imported:ident,)*]) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        #[repr(u8)]
        pub enum BuildingKind {
            $($builtin,)*
            $($imported,)*
        }
        $crate::serialise_economy_kind!(BuildingKind: u8; $($builtin,)* $($imported,)*);

        impl BuildingKind {
            pub const ALL: [Self; 28] = [$(Self::$builtin,)*];
            pub const CODES: [Self; 44] = [$(Self::$builtin,)* $(Self::$imported,)*];
            const IMPORTED_SLOTS: [Self; 16] = [$(Self::$imported,)*];

            pub fn from_imported_slot(slot: usize) -> Option<Self> {
                Self::IMPORTED_SLOTS.get(slot).copied()
            }

            pub const fn is_imported(self) -> bool {
                self as usize >= Self::ALL.len()
            }

            pub fn identity(self) -> Option<(&'static str, Option<u16>)> {
                $crate::unit_roster!(identity self)
            }

            /// Whether a free tile stays between this building and the next of its
            /// sort when nobody chose the site by hand. Farms and roads are walked
            /// over; walls, gates, bridges, docks and traps have to touch.
            pub const fn keeps_street(self) -> bool {
                !matches!(
                    self,
                    Self::Farm
                        | Self::Road
                        | Self::Bridge
                        | Self::PalisadeWall
                        | Self::StoneWall
                        | Self::PalisadeGate
                        | Self::StoneGate
                        | Self::Dock
                        | Self::FishTrap
                )
            }

            /// Stable key shared by selection records and browser portraits.
            pub fn actor_key(self) -> String {
                match self {
                    $(Self::$builtin => stringify!($builtin).to_owned(),)*
                    _ => format!("NativeBuilding{}", self as u16),
                }
            }

            pub fn from_code(code: u8) -> Option<Self> {
                Self::CODES.get(usize::from(code)).copied()
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! define_technology_kinds {
    () => {
        $crate::define_technology_kinds!(@with [$crate::define_technology_kinds] [@kinds]);
    };
    (@with [$($callback:tt)+] [$($arguments:tt)*]) => {
        $($callback)+!($($arguments)*
            [
                Loom,
                TownWatch,
                FeudalAge,
                DoubleBitAxe,
                HorseCollar,
                GoldMining,
                StoneMining,
                Wheelbarrow,
                ManAtArms,
                Forging,
                ScaleMailArmor,
                ScaleBardingArmor,
                Fletching,
                PaddedArcherArmor,
                CastleAge,
                LongSwordsman,
                Pikeman,
                Crossbowman,
                EliteSkirmisher,
                LightCavalry,
                HandCart,
                TownPatrol,
                IronCasting,
                ChainMailArmor,
                ChainBardingArmor,
                BodkinArrow,
                LeatherArcherArmor,
                HeavyPlow,
                BowSaw,
                GoldShaftMining,
                Masonry,
                Ballistics,
                MurderHoles,
                WarGalley,
                ImperialAge,
                TwoHandedSwordsman,
                Champion,
                Halberdier,
                Arbalester,
                Cavalier,
                Paladin,
                Hussar,
                CappedRam,
                SiegeRam,
                Onager,
                BlastFurnace,
                PlateMailArmor,
                PlateBardingArmor,
                Bracer,
                RingArcherArmor,
                CropRotation,
                TwoManSaw,
                StoneShaftMining,
                Squires,
                Arson,
                Gambesons,
                ThumbRing,
                ParthianTactics,
                Bloodlines,
                Husbandry,
                Architecture,
                SiegeEngineers,
                HeatedShot,
                Arrowslits,
                FortifiedWall,
                GuardTower,
                Keep,
                Devotion,
                Faith,
                Fervor,
                Sanctity,
                HerbalMedicine,
                Theocracy,
                Illumination,
                BlockPrinting,
                Atonement,
                Redemption,
                Heresy,
                Conscription,
                Hoardings,
                Sappers,
                Spies,
                Caravan,
                Guilds,
                Banking,
                Coinage,
                TreadmillCrane,
                FishingLines,
                Gillnets,
                Careening,
                DryDock,
                Shipwright,
                ClinkerConstruction,
                CarvelHull,
                Siphons,
                Incendiaries,
                HeavyWarships,
                DemolitionShip,
                HeavyDemolitionShip,
                EliteCannonGalleon,
                Chemistry,
                HeavyCavalryArcher,
                HeavyCamelRider,
                HeavyScorpion,
                SiegeOnager,
            ]
            [
                Imported000,
                Imported001,
                Imported002,
                Imported003,
                Imported004,
                Imported005,
                Imported006,
                Imported007,
                Imported008,
                Imported009,
                Imported010,
                Imported011,
                Imported012,
                Imported013,
                Imported014,
                Imported015,
                Imported016,
                Imported017,
                Imported018,
                Imported019,
                Imported020,
                Imported021,
            ]
        );
    };
    (@kinds [$($builtin:ident,)*] [$($imported:ident,)*]) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        #[repr(u8)]
        pub enum Tech {
            $($builtin,)*
            $($imported,)*
        }
        $crate::serialise_economy_kind!(Tech: u8; $($builtin,)* $($imported,)*);

        impl Tech {
            pub const ALL: [Self; 105] = [$(Self::$builtin,)*];
            /// Every technology code, built in or imported; per-code tables hold this many rows.
            pub const CODE_COUNT: usize = 127;
            const CODES: [Self; Self::CODE_COUNT] =
                [$(Self::$builtin,)* $(Self::$imported,)*];
            const IMPORTED_SLOTS: [Self; 22] = [$(Self::$imported,)*];

            pub fn from_imported_slot(slot: usize) -> Option<Self> {
                Self::IMPORTED_SLOTS.get(slot).copied()
            }

            pub const fn is_imported(self) -> bool {
                self as usize >= Self::ALL.len()
            }

            pub fn from_code(code: u8) -> Option<Self> {
                Self::CODES.get(usize::from(code)).copied()
            }
        }
    };
}
