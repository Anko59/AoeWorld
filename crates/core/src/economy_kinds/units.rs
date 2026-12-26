#[doc(hidden)]
#[macro_export]
macro_rules! define_unit_kinds {
    () => {
        $crate::define_unit_kinds!(@with [$crate::define_unit_kinds] [@kinds]);
    };
    (@with [$($callback:tt)+] [$($arguments:tt)*]) => {
        $crate::unit_roster!(kinds [$($callback)+] [$($arguments)*]
            [
                ImportedLand000,
                ImportedLand001,
                ImportedLand002,
                ImportedLand003,
                ImportedLand004,
                ImportedLand005,
                ImportedLand006,
                ImportedLand007,
                ImportedLand008,
                ImportedLand009,
                ImportedLand010,
                ImportedLand011,
                ImportedLand012,
                ImportedLand013,
                ImportedLand014,
                ImportedLand015,
                ImportedLand016,
                ImportedLand017,
                ImportedLand018,
                ImportedLand019,
                ImportedLand020,
                ImportedLand021,
                ImportedLand022,
                ImportedLand023,
                ImportedLand024,
                ImportedLand025,
                ImportedLand026,
                ImportedLand027,
                ImportedLand028,
                ImportedLand029,
                ImportedLand030,
                ImportedLand031,
                ImportedLand032,
                ImportedLand033,
                ImportedLand034,
                ImportedLand035,
                ImportedLand036,
                ImportedLand037,
                ImportedLand038,
                ImportedLand039,
                ImportedLand040,
                ImportedLand041,
                ImportedLand042,
                ImportedLand043,
                ImportedLand044,
                ImportedLand045,
                ImportedLand046,
                ImportedLand047,
                ImportedLand048,
                ImportedLand049,
                ImportedLand050,
                ImportedLand051,
                ImportedLand052,
                ImportedLand053,
                ImportedLand054,
                ImportedLand055,
                ImportedLand056,
                ImportedLand057,
                ImportedLand058,
                ImportedLand059,
                ImportedLand060,
                ImportedLand061,
                ImportedLand062,
                ImportedLand063,
                ImportedLand064,
                ImportedLand065,
                ImportedLand066,
                ImportedLand067,
                ImportedLand068,
                ImportedLand069,
                ImportedLand070,
                ImportedLand071,
                ImportedLand072,
                ImportedLand073,
                ImportedLand074,
                ImportedLand075,
                ImportedLand076,
                ImportedLand077,
                ImportedLand078,
                ImportedLand079,
                ImportedLand080,
                ImportedLand081,
                ImportedLand082,
                ImportedLand083,
                ImportedLand084,
                ImportedLand085,
                ImportedLand086,
                ImportedLand087,
                ImportedLand088,
                ImportedLand089,
                ImportedLand090,
                ImportedLand091,
                ImportedLand092,
                ImportedLand093,
                ImportedLand094,
                ImportedLand095,
                ImportedLand096,
                ImportedLand097,
                ImportedLand098,
                ImportedLand099,
                ImportedLand100,
                ImportedLand101,
                ImportedLand102,
                ImportedLand103,
                ImportedLand104,
                ImportedLand105,
                ImportedLand106,
                ImportedLand107,
                ImportedLand108,
                ImportedLand109,
                ImportedLand110,
                ImportedLand111,
                ImportedLand112,
                ImportedLand113,
                ImportedLand114,
                ImportedLand115,
                ImportedLand116,
                ImportedLand117,
                ImportedLand118,
                ImportedLand119,
                ImportedLand120,
                ImportedLand121,
                ImportedLand122,
                ImportedLand123,
                ImportedLand124,
                ImportedLand125,
                ImportedLand126,
                ImportedLand127,
                ImportedLand128,
                ImportedLand129,
                ImportedLand130,
                ImportedLand131,
                ImportedLand132,
                ImportedLand133,
                ImportedLand134,
                ImportedLand135,
                ImportedLand136,
                ImportedLand137,
                ImportedLand138,
                ImportedLand139,
                ImportedLand140,
                ImportedLand141,
                ImportedLand142,
                ImportedLand143,
                ImportedLand144,
                ImportedLand145,
                ImportedLand146,
                ImportedLand147,
                ImportedLand148,
                ImportedLand149,
                ImportedLand150,
                ImportedLand151,
                ImportedLand152,
                ImportedLand153,
                ImportedLand154,
                ImportedLand155,
                ImportedLand156,
                ImportedLand157,
                ImportedLand158,
                ImportedLand159,
                ImportedLand160,
                ImportedLand161,
                ImportedLand162,
                ImportedLand163,
                ImportedLand164,
                ImportedLand165,
                ImportedLand166,
                ImportedLand167,
                ImportedLand168,
                ImportedLand169,
                ImportedLand170,
                ImportedLand171,
                ImportedLand172,
                ImportedLand173,
                ImportedLand174,
                ImportedLand175,
                ImportedLand176,
                ImportedLand177,
                ImportedLand178,
                ImportedLand179,
                ImportedLand180,
                ImportedLand181,
                ImportedLand182,
                ImportedLand183,
                ImportedLand184,
                ImportedLand185,
                ImportedLand186,
                ImportedLand187,
                ImportedLand188,
                ImportedLand189,
                ImportedLand190,
                ImportedLand191,
                ImportedLand192,
                ImportedLand193,
                ImportedLand194,
                ImportedLand195,
                ImportedLand196,
                ImportedLand197,
                ImportedLand198,
                ImportedLand199,
                ImportedLand200,
                ImportedLand201,
                ImportedLand202,
                ImportedLand203,
                ImportedLand204,
                ImportedLand205,
                ImportedLand206,
                ImportedLand207,
                ImportedLand208,
                ImportedLand209,
                ImportedLand210,
                ImportedLand211,
                ImportedLand212,
                ImportedLand213,
                ImportedLand214,
                ImportedLand215,
                ImportedLand216,
                ImportedLand217,
                ImportedLand218,
                ImportedLand219,
                ImportedLand220,
                ImportedLand221,
                ImportedLand222,
                ImportedLand223,
                ImportedLand224,
                ImportedLand225,
                ImportedLand226,
                ImportedLand227,
                ImportedLand228,
                ImportedLand229,
                ImportedLand230,
                ImportedLand231,
                ImportedLand232,
                ImportedLand233,
                ImportedLand234,
                ImportedLand235,
                ImportedLand236,
                ImportedLand237,
                ImportedLand238,
                ImportedLand239,
                ImportedLand240,
                ImportedLand241,
                ImportedLand242,
                ImportedLand243,
                ImportedLand244,
                ImportedLand245,
                ImportedLand246,
                ImportedLand247,
                ImportedLand248,
                ImportedLand249,
                ImportedLand250,
                ImportedLand251,
                ImportedLand252,
                ImportedLand253,
                ImportedLand254,
                ImportedLand255,
                ImportedLand256,
                ImportedLand257,
                ImportedLand258,
                ImportedLand259,
                ImportedLand260,
                ImportedLand261,
                ImportedLand262,
                ImportedLand263,
                ImportedLand264,
                ImportedLand265,
                ImportedLand266,
                ImportedLand267,
                ImportedLand268,
                ImportedLand269,
                ImportedLand270,
                ImportedLand271,
                ImportedLand272,
                ImportedLand273,
                ImportedLand274,
                ImportedLand275,
                ImportedLand276,
                ImportedLand277,
                ImportedLand278,
                ImportedLand279,
                ImportedLand280,
                ImportedLand281,
                ImportedLand282,
                ImportedLand283,
                ImportedLand284,
                ImportedLand285,
                ImportedLand286,
                ImportedLand287,
                ImportedLand288,
                ImportedLand289,
                ImportedLand290,
                ImportedLand291,
                ImportedLand292,
                ImportedLand293,
                ImportedLand294,
                ImportedLand295,
                ImportedLand296,
                ImportedLand297,
                ImportedLand298,
                ImportedLand299,
                ImportedLand300,
                ImportedLand301,
                ImportedLand302,
                ImportedLand303,
                ImportedLand304,
                ImportedLand305,
                ImportedLand306,
                ImportedLand307,
                ImportedLand308,
                ImportedLand309,
                ImportedLand310,
                ImportedLand311,
                ImportedLand312,
                ImportedLand313,
                ImportedLand314,
                ImportedLand315,
                ImportedLand316,
                ImportedLand317,
                ImportedLand318,
                ImportedLand319,
            ]
            [
                ImportedNaval000,
                ImportedNaval001,
                ImportedNaval002,
                ImportedNaval003,
                ImportedNaval004,
                ImportedNaval005,
                ImportedNaval006,
                ImportedNaval007,
                ImportedNaval008,
                ImportedNaval009,
                ImportedNaval010,
                ImportedNaval011,
                ImportedNaval012,
                ImportedNaval013,
                ImportedNaval014,
                ImportedNaval015,
                ImportedNaval016,
                ImportedNaval017,
                ImportedNaval018,
                ImportedNaval019,
                ImportedNaval020,
                ImportedNaval021,
                ImportedNaval022,
                ImportedNaval023,
            ]
        );
    };
    (@kinds [$($builtin:ident,)*] [$($land:ident,)*] [$($naval:ident,)*]) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        #[repr(u16)]
        pub enum UnitKind {
            $($builtin,)*
            $($land,)*
            $($naval,)*
        }
        $crate::serialise_economy_kind!(UnitKind: u16; $($builtin,)* $($land,)* $($naval,)*);

        impl UnitKind {
            pub const ALL: [Self; 74] = [$(Self::$builtin,)*];
            const CODES: [Self; 418] = [$(Self::$builtin,)* $(Self::$land,)* $(Self::$naval,)*];
            /// Every unit code, built in or imported; per-kind tables hold this many rows.
            pub const COUNT: usize = Self::CODES.len();
            const IMPORTED_LAND: [Self; 320] = [$(Self::$land,)*];

            /// Food per game minute, from the same base prices as the combat table.
            pub const fn food_upkeep_weight(self) -> u32 {
                const WEIGHTS: [u32; UnitKind::ALL.len()] = $crate::unit_roster!(upkeep);
                if !self.needs_food_upkeep() {
                    return 0;
                }
                WEIGHTS[self.combat_base() as usize]
            }

            /// The class the game data gives a built-in unit. An imported unit's is in its
            /// civilisation's rules.
            pub const fn built_in_class(self) -> Option<i16> {
                const CLASSES: [Option<i16>; UnitKind::ALL.len()] = $crate::unit_roster!(classes);
                if self.is_imported() || self.is_imported_naval() {
                    return None;
                }
                CLASSES[self as usize]
            }

            /// Built-in combat row supplying base stats and training terms.
            pub const fn combat_base(self) -> Self {
                if self.is_imported_naval() {
                    Self::Galley
                } else if self.is_imported() {
                    Self::Militia
                } else {
                    self
                }
            }

            /// Raises foundations and repairs buildings on land. Only a Villager
            /// also gathers; Fishing Ships lay their own Fish Traps.
            pub const fn builds(self) -> bool {
                matches!(self, Self::Villager | Self::Engineer)
            }

            /// Villagers one builder of this kind is worth at a site.
            pub const fn building_hands(self) -> u64 {
                match self {
                    Self::Engineer => 3,
                    _ => 1,
                }
            }

            /// Units supplied at their food weight per game minute, including Scouts,
            /// Monks and Generals. Garrisoning and embarking leave the bill unchanged.
            pub const fn needs_food_upkeep(self) -> bool {
                !matches!(
                    self,
                    Self::Villager
                        | Self::FishingShip
                        | Self::TransportShip
                        | Self::Steward
                        | Self::Governor
                        | Self::Abbot
                        | Self::Ranger
                        | Self::Captain
                        | Self::Merchant
                        | Self::Pioneer
                        | Self::Chancellor
                        | Self::Marshal
                        | Self::Admiral
                        | Self::Spymaster
                        | Self::HighChaplain
                        | Self::MasterOfCoin
                        | Self::Vassal
                        | Self::TradeCart
                        | Self::TradeCog
                )
            }

            /// A council seat (#1973): trained at the Palace, sits inside it, never walks.
            pub const fn is_councillor(self) -> bool {
                matches!(
                    self,
                    Self::Chancellor
                        | Self::Marshal
                        | Self::Admiral
                        | Self::Spymaster
                        | Self::HighChaplain
                        | Self::MasterOfCoin
                )
            }

            pub fn from_imported_land(slot: usize) -> Option<Self> {
                Self::IMPORTED_LAND.get(slot).copied()
            }
            const IMPORTED_NAVAL: [Self; 24] = [$(Self::$naval,)*];

            pub fn from_imported_naval(slot: usize) -> Option<Self> {
                Self::IMPORTED_NAVAL.get(slot).copied()
            }

            pub const fn is_imported(self) -> bool {
                self as usize >= Self::ALL.len()
            }

            pub fn from_code(code: u16) -> Option<Self> {
                Self::CODES.get(usize::from(code)).copied()
            }

            pub const fn is_imported_naval(self) -> bool {
                self as usize >= Self::ALL.len() + Self::IMPORTED_LAND.len()
            }
        }
    };
}
