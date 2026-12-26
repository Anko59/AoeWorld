#[doc(hidden)]
#[macro_export]
macro_rules! define_unit_kinds {
    () => {
        $crate::define_unit_kinds!(@with [$crate::define_unit_kinds] [@kinds]);
    };
    (@with [$($callback:tt)+] [$($arguments:tt)*]) => {
        $crate::unit_roster!(kinds [$($callback)+] [$($arguments)*]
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
            pub const CODES: [Self; 418] = [$(Self::$builtin,)* $(Self::$land,)* $(Self::$naval,)*];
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

            /// The project's class for games without a seat profile.
            pub const fn default_class(self) -> Option<i16> {
                const CLASSES: [Option<i16>; UnitKind::ALL.len()] = $crate::unit_roster!(classes);
                if (self as usize) < CLASSES.len() { CLASSES[self as usize] } else { None }
            }

            pub const fn class(self, dat: Option<i16>) -> $crate::UnitClass {
                match self {
                    Self::LightCavalry | Self::Hussar => $crate::UnitClass::Scout,
                    Self::Abbot => $crate::UnitClass::Monk,
                    _ => match dat {
                        Some(class) => $crate::UnitClass::from_dat(class),
                        None => $crate::UnitClass::Other,
                    },
                }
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

            /// Stable key shared by selection records and browser portraits.
            pub fn actor_key(self) -> String {
                match self {
                    $(Self::$builtin => stringify!($builtin).to_owned(),)*
                    _ => format!("NativeUnit{}", self as u16),
                }
            }

            pub fn from_code(code: u16) -> Option<Self> {
                Self::CODES.get(usize::from(code)).copied()
            }

            pub const fn is_naval(self) -> bool {
                matches!(self.default_class(), Some(2 | 20..=22)) || self.is_imported_naval()
            }

            pub const fn is_imported_naval(self) -> bool {
                self as usize >= Self::ALL.len() + Self::IMPORTED_LAND.len()
            }
        }
    };
}
