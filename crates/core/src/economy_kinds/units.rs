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

        // A streamed report can write the same actor key without making
        // a temporary String for every unit on the map.
        impl std::fmt::Display for UnitKind {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match *self {
                    $(Self::$builtin => f.write_str(stringify!($builtin)),)*
                    _ => write!(f, "NativeUnit{}", *self as u16),
                }
            }
        }

        impl UnitKind {
            pub const ALL: [Self; 76] = [$(Self::$builtin,)*];
            pub const CODES: [Self; 420] = [$(Self::$builtin,)* $(Self::$land,)* $(Self::$naval,)*];
            /// Every unit code, built in or imported; per-kind tables hold this many rows.
            pub const COUNT: usize = Self::CODES.len();
            const IMPORTED_LAND: [Self; 320] = [$(Self::$land,)*];

            /// Food per game minute, from the same base prices as the combat table.
            pub const fn food_upkeep_weight(self) -> u32 {
                // Upkeep is a public census contract. Materialise the
                // documented rate of each domain once for all peers.
                const WEIGHTS: [u32; UnitKind::COUNT] = {
                    let prices: [u32; UnitKind::ALL.len()] = $crate::unit_roster!(upkeep);
                    let mut rows = [0; UnitKind::COUNT];
                    let mut i = 0;
                    while i < rows.len() {
                        let kind = UnitKind::CODES[i];
                        if kind.needs_food_upkeep() {
                            rows[i] = if i < prices.len() {
                                prices[i]
                            } else if kind.is_naval() {
                                prices[UnitKind::Galley as usize]
                            } else {
                                prices[UnitKind::Militia as usize]
                            };
                        }
                        i += 1;
                    }
                    rows
                };
                WEIGHTS[self as usize]
            }

            /// The project's class for games without a seat profile.
            pub const fn default_class(self) -> Option<i16> {
                const CLASSES: [Option<i16>; UnitKind::ALL.len()] = $crate::unit_roster!(classes);
                if (self as usize) < CLASSES.len() { CLASSES[self as usize] } else { None }
            }

            /// A peer without the seat data checks the domain. The authority
            /// checks the actual class before granting the command.
            pub const fn may_lead_company(self) -> bool {
                match self {
                    $(Self::$land => true,)*
                    _ => self.class(self.default_class()).company().is_some(),
                }
            }

            pub const fn class(self, dat: Option<i16>) -> $crate::UnitClass {
                match self {
                    Self::LightCavalry | Self::Hussar => $crate::UnitClass::Scout,
                    Self::Abbot => $crate::UnitClass::Monk,
                    Self::King | Self::Vassal | Self::General | Self::Captain | Self::Steward | Self::Governor
                    | Self::Ranger | Self::Admiral | Self::Merchant | Self::Pioneer
                    | Self::Spy | Self::Chancellor | Self::Marshal | Self::HighAdmiral
                    | Self::Spymaster | Self::HighChaplain | Self::MasterOfCoin
                    | Self::Engineer => $crate::UnitClass::Officer,
                    _ => match dat {
                        Some(class) => $crate::UnitClass::from_dat(class),
                        None => $crate::UnitClass::Other,
                    },
                }
            }

            pub const fn army_leader(self) -> bool {
                matches!(self, Self::Captain | Self::General)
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
            /// Monks and Captains. Garrisoning and embarking leave the bill unchanged.
            pub const fn needs_food_upkeep(self) -> bool {
                !matches!(
                    self,
                    Self::Villager
                        | Self::FishingShip
                        | Self::TransportShip
                        | Self::Steward
                        | Self::Governor
                        | Self::King
                        | Self::Abbot
                        | Self::Ranger
                        | Self::Admiral
                        | Self::Merchant
                        | Self::Pioneer
                        | Self::Chancellor
                        | Self::Marshal
                        | Self::HighAdmiral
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
                        | Self::HighAdmiral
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
                self.to_string()
            }

            pub fn from_code(code: u16) -> Option<Self> {
                Self::CODES.get(usize::from(code)).copied()
            }

            pub const fn is_naval(self) -> bool {
                matches!(self.default_class(), Some(2 | 20..=22)) || matches!(self, $(Self::$naval)|*)
            }

            /// Known training locations without a seat. A peer can only
            /// reject a producer if both ends have public definitions.
            pub fn public_trainers(self) -> Option<&'static [BuildingKind]> {
                $crate::unit_roster!(trainers self)
            }
        }
    };
}
