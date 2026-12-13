//! DAT unit traits that only research or a civilisation bonus sets:
//! regeneration (attribute 109, HP per minute), combat ability flags (63),
//! melee damage reflection (118) and bonus damage resistance (24).
//! Values are in hundredths, like a `NativeUnitEffect`.
use super::{CivilisationRules, GameWorld, NativeUnitStat, UnitKind, native_stat_value};
use aoe_core::PlayerId;
use serde::{Deserialize, Serialize};

/// Combat ability flag: the attack ignores melee and pierce armour.
pub(crate) const IGNORE_ARMOUR: i64 = 1;
/// Combat ability flag: armour-ignoring attacks meet this unit's armour.
pub(crate) const RESIST_IGNORE_ARMOUR: i64 = 2;

/// Match-start values of a unit's traits, before research.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct NativeTraits {
    pub regeneration: i32,
    pub ability: i32,
    pub reflection: i32,
    pub bonus_resistance: i32,
}

impl NativeTraits {
    pub(crate) fn valid(self) -> bool {
        (0..=1_000_000).contains(&self.regeneration)
            && (0..=25_500).contains(&self.ability)
            && (0..=10_000).contains(&self.reflection)
            && (-10_000..=10_000).contains(&self.bonus_resistance)
    }

    fn base(self, stat: NativeUnitStat) -> i64 {
        i64::from(match stat {
            NativeUnitStat::Regeneration => self.regeneration,
            NativeUnitStat::CombatAbility => self.ability,
            NativeUnitStat::DamageReflection => self.reflection,
            NativeUnitStat::BonusResistance => self.bonus_resistance,
            _ => 0,
        })
    }
}

impl CivilisationRules {
    pub fn set_unit_traits(&mut self, kind: UnitKind, traits: NativeTraits) {
        if traits == NativeTraits::default() {
            self.unit_traits.remove(&kind);
        } else {
            self.unit_traits.insert(kind, traits);
        }
    }

    pub fn unit_traits(&self, kind: UnitKind) -> NativeTraits {
        self.unit_traits.get(&kind).copied().unwrap_or_default()
    }

    /// Whether researching `tech` changes `stat` on some unit.
    pub(crate) fn grants_trait(&self, tech: super::Tech, stat: NativeUnitStat) -> bool {
        self.imported_units()
            .flat_map(|row| row.stat_effects.iter())
            .chain(self.bonuses.stock_unit_effects.values().flatten())
            .any(|effect| effect.tech == tech && effect.stat == stat)
    }

    /// One bit per trait (`trait_bit`) that some unit of this profile has or
    /// can research.
    pub(crate) fn trait_stats(&self) -> u8 {
        let starting = self.unit_traits.values().fold(0, |bits, row| {
            TRAITS
                .into_iter()
                .filter(|&stat| row.base(stat) != 0)
                .fold(bits, |bits, stat| bits | trait_bit(stat))
        });
        self.imported_units()
            .flat_map(|row| row.stat_effects.iter())
            .chain(self.bonuses.stock_unit_effects.values().flatten())
            .fold(starting, |bits, effect| bits | trait_bit(effect.stat))
    }
}

const TRAITS: [NativeUnitStat; 4] = [
    NativeUnitStat::Regeneration,
    NativeUnitStat::CombatAbility,
    NativeUnitStat::DamageReflection,
    NativeUnitStat::BonusResistance,
];

fn trait_bit(stat: NativeUnitStat) -> u8 {
    TRAITS
        .iter()
        .position(|&row| row == stat)
        .map_or(0, |index| 1 << index)
}

impl GameWorld {
    /// A trait of `kind` for `player`, with that seat's research applied.
    /// A converted unit keeps the traits of the profile that defines it.
    pub(crate) fn unit_trait(&self, player: PlayerId, kind: UnitKind, stat: NativeUnitStat) -> i64 {
        let traits = self
            .civilisation_rules(player)
            .filter(|rules| !kind.is_imported() || rules.imported_unit(kind).is_some())
            .or_else(|| {
                self.economy
                    .civilisations
                    .iter()
                    .flatten()
                    .map(|seat| &seat.rules)
                    .find(|rules| rules.imported_unit(kind).is_some())
            })
            .map_or_else(NativeTraits::default, |rules| rules.unit_traits(kind));
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let (effects, researched, _) = self.damage_effects(player, kind, researched);
        native_stat_value(effects, stat, researched, traits.base(stat))
    }

    /// The combat ability flags of `kind` for `player`.
    pub(crate) fn unit_abilities(&self, player: PlayerId, kind: UnitKind) -> i64 {
        if !self.seat_has_trait(player, NativeUnitStat::CombatAbility) {
            return 0;
        }
        (self.unit_trait(player, kind, NativeUnitStat::CombatAbility) / 100).max(0)
    }

    /// The trait in hundredths, or zero without a lookup when no unit of the
    /// seat has it.
    pub(crate) fn unit_trait_if_any(
        &self,
        player: PlayerId,
        kind: UnitKind,
        stat: NativeUnitStat,
    ) -> i64 {
        if self.seat_has_trait(player, stat) {
            self.unit_trait(player, kind, stat)
        } else {
            0
        }
    }

    /// Whether some unit of the seat's own profile has or can research the
    /// trait. A converted unit gains traits only where its new owner has them.
    pub(crate) fn seat_has_trait(&self, player: PlayerId, stat: NativeUnitStat) -> bool {
        self.economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .is_some_and(|seat| seat.trait_stats & trait_bit(stat) != 0)
    }
}
