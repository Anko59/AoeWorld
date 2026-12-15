use crate::{DamageKind, GameUnit, GameWorld, Tech, UnitCombat, UnitKind};
use aoe_core::{EntityId, PlayerId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum NativeUnitStat {
    HitPoints,
    LineOfSight,
    Speed,
    Armour(i16),
    Attack(i16),
    Reload,
    Range,
    DisplayedRange,
    Accuracy,
    BlastRadius,
    BlastAttackLevel,
    BlastDamage,
    /// Extra projectiles loosed with every attack (DAT attribute 102).
    Projectiles,
    /// Hit points healed per minute (DAT attribute 109).
    Regeneration,
    /// Combat ability bit flags (DAT attribute 63), see `traits`.
    CombatAbility,
    /// Share of received melee damage dealt back to the attacker (118).
    DamageReflection,
    /// Share of incoming bonus damage that is ignored (24).
    BonusResistance,
}

impl NativeUnitStat {
    pub(crate) fn changes_blast(self) -> bool {
        matches!(
            self,
            Self::BlastRadius | Self::BlastAttackLevel | Self::BlastDamage
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum NativeStatChange {
    Set(i32),
    Add(i32),
    Multiply(i32),
}

impl NativeStatChange {
    pub(crate) fn apply(self, value: i64) -> i64 {
        match self {
            Self::Set(amount) => i64::from(amount),
            Self::Add(amount) => value + i64::from(amount),
            Self::Multiply(factor) => value * i64::from(factor) / 10_000,
        }
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
    }
}

/// Set and add use hundredths of a stat. Multipliers use parts per 10,000.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct NativeUnitEffect {
    pub tech: Tech,
    pub stat: NativeUnitStat,
    pub change: NativeStatChange,
}

pub(crate) fn value(
    effects: &[NativeUnitEffect],
    stat: NativeUnitStat,
    researched: u128,
    base: i64,
) -> i64 {
    if researched == 0 {
        return base;
    }
    effects
        .iter()
        .filter(|effect| effect.stat == stat && researched & effect.tech.bit() != 0)
        .fold(base, |value, effect| effect.change.apply(value))
}

fn unsigned(value: i64) -> u16 {
    value.clamp(0, i64::from(u16::MAX)) as u16
}

pub(super) fn display_slot(stat: NativeUnitStat, attack_kind: DamageKind) -> Option<usize> {
    use NativeUnitStat::*;
    match stat {
        Attack(3) if attack_kind == DamageKind::Pierce => Some(0),
        Attack(4) if attack_kind == DamageKind::Melee => Some(0),
        Armour(4) => Some(1),
        Armour(3) => Some(2),
        DisplayedRange => Some(3),
        _ => None,
    }
}

pub(super) fn display_values(combat: UnitCombat) -> [i64; 4] {
    [
        i64::from(combat.attack) * 100,
        i64::from(combat.melee_armour) * 100,
        i64::from(combat.pierce_armour) * 100,
        i64::from(combat.range) * 100,
    ]
}

pub(super) fn set_display_values(mut combat: UnitCombat, values: [i64; 4]) -> UnitCombat {
    let [attack, melee, pierce, range] = values.map(|value| value / 100);
    combat.attack = unsigned(attack);
    combat.melee_armour = melee.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16;
    combat.pierce_armour = unsigned(pierce);
    combat.range = range.clamp(0, 64) as u8;
    combat
}

pub(in crate::game_world::civilisation) fn project(
    combat: UnitCombat,
    effects: &[NativeUnitEffect],
    researched: u128,
) -> UnitCombat {
    project_combat(combat, effects, researched, NativeUnitStat::DisplayedRange)
}

pub(in crate::game_world::civilisation) fn project_stock(
    combat: UnitCombat,
    effects: &[NativeUnitEffect],
    researched: u128,
) -> UnitCombat {
    project_combat(combat, effects, researched, NativeUnitStat::Range)
}

fn project_combat(
    combat: UnitCombat,
    effects: &[NativeUnitEffect],
    researched: u128,
    range_stat: NativeUnitStat,
) -> UnitCombat {
    use NativeUnitStat::*;
    if researched == 0 || effects.is_empty() {
        return combat;
    }
    let mut values = display_values(combat);
    for effect in effects
        .iter()
        .filter(|effect| researched & effect.tech.bit() != 0)
    {
        let slot = if effect.stat == range_stat {
            Some(3)
        } else if effect.stat == DisplayedRange {
            None
        } else {
            display_slot(effect.stat, combat.attack_kind)
        };
        if let Some(slot) = slot {
            values[slot] = effect.change.apply(values[slot]);
        }
    }
    let mut combat = set_display_values(combat, values);
    combat.hp = hit_points(combat.hp, effects, researched);
    combat.los = line_of_sight(combat.los, effects, researched);
    combat.speed_hundredths = combat
        .speed_hundredths
        .map(|base| value(effects, Speed, researched, i64::from(base)).max(0) as u32);
    combat.attack_period_centiseconds = value(
        effects,
        Reload,
        researched,
        i64::from(combat.attack_period_centiseconds),
    )
    .max(1) as u32;
    combat
}

pub(super) fn hit_points(base: u16, effects: &[NativeUnitEffect], researched: u128) -> u16 {
    unsigned(
        value(
            effects,
            NativeUnitStat::HitPoints,
            researched,
            i64::from(base) * 100,
        ) / 100,
    )
    .max(1)
}

pub(in crate::game_world::civilisation) fn line_of_sight(
    base: u8,
    effects: &[NativeUnitEffect],
    researched: u128,
) -> u8 {
    (value(
        effects,
        NativeUnitStat::LineOfSight,
        researched,
        i64::from(base) * 100,
    ) / 100)
        .clamp(0, 64) as u8
}

impl GameWorld {
    pub(crate) fn unit_max_hit_points(&self, player: PlayerId, kind: UnitKind) -> u16 {
        let researched = || self.player_economy(player).map_or(0, |p| p.researched);
        if kind.is_imported()
            && let Some((row, researched)) =
                self.imported_unit_with_research(player, kind, researched())
        {
            return hit_points(row.combat.hp, &row.stat_effects, researched);
        }
        let base = self
            .base_unit_stats(player, kind)
            .hp
            .saturating_add(self.researched_hp_bonus(player, kind));
        let effects = self.stock_unit_effects(player, kind);
        if effects.is_empty() {
            return base;
        }
        hit_points(base, effects, researched())
    }

    pub(crate) fn refresh_imported_research(
        &mut self,
        player: PlayerId,
        tech: Tech,
        researched: u128,
        changed: &mut Vec<EntityId>,
    ) {
        let own = self.civilisation_rules(player);
        let profiles = own.into_iter().chain(
            self.economy
                .civilisations
                .iter()
                .flatten()
                .filter(|_| !tech.is_imported())
                .map(|seat| &seat.rules),
        );
        let mut seen = [false; UnitKind::COUNT];
        let mut hp = [0; UnitKind::COUNT];
        let mut sight = [false; UnitKind::COUNT];
        for row in profiles.flat_map(super::super::CivilisationRules::imported_units) {
            let index = row.combat.kind as usize;
            if std::mem::replace(&mut seen[index], true) {
                continue;
            }
            for effect in row.stat_effects.iter().filter(|effect| effect.tech == tech) {
                match effect.stat {
                    NativeUnitStat::HitPoints => {
                        let mask = if own
                            .is_some_and(|rules| rules.imported_unit(row.combat.kind).is_some())
                        {
                            researched
                        } else {
                            researched & super::BUILT_IN_TECHS
                        };
                        hp[index] = hit_points(row.combat.hp, &row.stat_effects, mask)
                    }
                    NativeUnitStat::LineOfSight => sight[index] = true,
                    _ => {}
                }
            }
        }
        if hp.iter().all(|&hp| hp == 0) && !sight.contains(&true) {
            return;
        }
        let update_hp = |unit: &mut GameUnit| {
            let maximum = hp[unit.kind as usize];
            if maximum > 0 && unit.hp > 0 && unit.max_hp != maximum {
                set_unit_max_hp(unit, maximum);
                true
            } else {
                false
            }
        };
        let mut vision = Vec::new();
        let touched = self
            .units
            .matching(player, |unit| unit.hp > 0 && unit.kind.is_imported());
        for at in touched {
            // Only a unit whose health changes is reported.
            let unit = &mut self.units.unreported(at).state;
            let (health, id, kind) = (update_hp(unit), unit.id, unit.kind);
            if health {
                changed.push(id);
                self.units.report(id);
            }
            if sight[kind as usize] {
                vision.push(id);
            }
        }
        if hp.iter().any(|&hp| hp > 0) {
            self.refresh_sheltered_units(player, |unit| {
                if unit.kind.is_imported() {
                    update_hp(unit);
                }
            });
        }
        for id in vision {
            self.update_unit_vision(id);
        }
    }
}

pub(crate) fn set_unit_max_hp(unit: &mut GameUnit, maximum: u16) {
    if unit.hp > 0 {
        let missing = unit.max_hp.saturating_sub(unit.hp);
        unit.hp = maximum.saturating_sub(missing).max(1);
        unit.max_hp = maximum;
    }
}
