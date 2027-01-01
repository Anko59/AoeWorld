#[doc(hidden)]
#[macro_export]
macro_rules! define_building_kinds {
    () => {
        $crate::define_building_kinds!(@with [$crate::define_building_kinds] [@kinds]);
    };
    (@with [$($callback:tt)+] [$($arguments:tt)*]) => {
        $crate::unit_roster!(building_kinds [$($callback)+] [$($arguments)*]);
    };
    (@kinds [$($builtin:ident,)*] [$($imported:ident,)*]) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        #[repr(u8)]
        pub enum BuildingKind {
            $($builtin,)*
            $($imported,)*
        }
        $crate::serialise_economy_kind!(BuildingKind: u8; $($builtin,)* $($imported,)*);

        // A streamed report can write the same actor key without making
        // a temporary String for every unit on the map.
        impl std::fmt::Display for BuildingKind {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match *self {
                    $(Self::$builtin => f.write_str(stringify!($builtin)),)*
                    _ => write!(f, "NativeBuilding{}", *self as u16),
                }
            }
        }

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

            pub const fn is_domain_seat(self) -> bool {
                matches!(self, Self::TownCenter | Self::Castle)
            }

            /// Protocol upper bound when a seat supplies a building's services.
            pub const fn garrison_capacity(self) -> u8 {
                match self {
                    Self::TownCenter => 15,
                    Self::Castle => 20,
                    Self::Wonder => 7,
                    Self::WatchTower | Self::GuardTower | Self::Keep => 5,
                    $(Self::$imported => 20,)*
                    _ => 0,
                }
            }

            pub const fn admits(self, unit: UnitKind) -> bool {
                // Without a seat, accept any class that could use this
                // shelter. Orders always check the actual class.
                self.admits_class(unit, unit.class(unit.default_class()))
                    || (unit.default_class().is_none() && unit.may_lead_company() && self.admits_class(unit, $crate::UnitClass::Infantry))
            }

            pub const fn admits_class(self, unit: UnitKind, class: $crate::UnitClass) -> bool {
                if matches!(unit, UnitKind::King) {
                    return matches!(self, Self::TownCenter | Self::Castle | Self::Wonder);
                }
                if matches!(self, Self::Wonder) || unit.is_councillor() {
                    return matches!(self, Self::Wonder) && unit.is_councillor();
                }
                (!matches!(unit, UnitKind::Steward) || matches!(self, Self::TownCenter))
                    && (!matches!(unit, UnitKind::Governor)
                        || matches!(self, Self::TownCenter | Self::Castle))
                    && !unit.is_naval() && !matches!(unit, UnitKind::TradeCart | UnitKind::TradeCog)
                    && self.garrison_capacity() > 0
                    && (matches!(self, Self::Castle $(| Self::$imported)*)
                        || unit.builds() || matches!(unit, UnitKind::Steward | UnitKind::Governor)
                        || (matches!(class, $crate::UnitClass::Infantry | $crate::UnitClass::Ranged)
                            && !matches!(unit, UnitKind::CavalryArcher | UnitKind::HeavyCavalryArcher | UnitKind::HandCannoneer))
                    )
            }

            /// The wire validates every fixed pair it knows. Other producer
            /// locations are resolved with the authoritative seat catalogue.
            pub fn may_train(self, unit: UnitKind) -> bool {
                self.identity().is_none() ||
                    unit.public_trainers().is_none_or(|places| places.contains(&self))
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
                self.to_string()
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
                Imported022,
                Imported023,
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
            pub const ALL: [Self; 104] = [$(Self::$builtin,)*];
            /// Every technology code, built in or imported; per-code tables hold this many rows.
            pub const CODE_COUNT: usize = u128::BITS as usize;
            const CODES: [Self; Self::CODE_COUNT] =
                [$(Self::$builtin,)* $(Self::$imported,)*];
            const IMPORTED_SLOTS: [Self; 24] = [$(Self::$imported,)*];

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
