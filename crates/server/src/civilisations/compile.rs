//! Compile each DAT object once. Project rules supply defaults for missing
//! attributes and explicit service choices, including non-attacking units.
use super::{NativeCombat, NativeObject};
use aoe_simulation::{
    BuildingAttack, BuildingKind, DamageKind, Stockpile, UnitCombat, UnitCost, UnitKind,
    UnitTraining,
    civilisation::{BuildingBaseline, CivilisationRules, NativeDamage},
};

pub(super) fn unit(
    rules: &mut CivilisationRules,
    kind: UnitKind,
    row: &NativeObject,
    training: Option<u32>,
    hp: u16,
) -> UnitCombat {
    let mut stat = *aoe_simulation::unit_combat(kind);
    let unbound = stat.hp == 0;
    stat.hp = hp;
    stat.los = tiles(row.los_hundredths);
    stat.speed_hundredths = row.speed_hundredths.and_then(|v| u32::try_from(v).ok());
    if unbound {
        stat.range = 1;
        stat.attack_period_centiseconds = 1;
    }
    if let Some(combat) = &row.combat {
        rules.set_unit_damage(kind, damage(combat));
        if unbound || stat.attack > 0 {
            let (damage, amount) = primary_attack(combat);
            if unbound {
                stat.attack_kind = damage;
                stat.attack = amount;
            } else {
                let class = if stat.attack_kind == DamageKind::Melee {
                    4
                } else {
                    3
                };
                stat.attack = nonnegative(class_amount(&combat.attacks, class));
            }
            stat.range = tiles(combat.range_hundredths).max(1);
            stat.min_range = tiles(combat.min_range_hundredths);
            stat.attack_period_centiseconds = combat.reload_centiseconds.max(1) as u32;
        }
        stat.melee_armour = class_amount(&combat.armours, 4);
        stat.pierce_armour = nonnegative(class_amount(&combat.armours, 3));
    }
    if let Some(seconds) = training {
        stat.training = Some(UnitTraining {
            cost: unit_price(row.cost),
            seconds,
        });
    }
    stat
}

pub(super) fn building(
    rules: &mut CivilisationRules,
    kind: BuildingKind,
    row: &NativeObject,
    construction: Option<&NativeObject>,
    hp: u16,
) -> BuildingBaseline {
    let base = kind.rules();
    let armour = aoe_simulation::building_combat(kind);
    let native = row.combat.as_ref();
    if let Some(combat) = native {
        rules.set_building_damage(kind, damage(combat));
    }
    let footprint = std::array::from_fn(|axis| {
        let value = tiles(row.footprint_hundredths[axis]);
        if kind.is_imported() {
            value.clamp(1, 8)
        } else if (1..=8).contains(&value) {
            value
        } else {
            [base.side, base.depth][axis] as u8
        }
    });
    BuildingBaseline {
        cost: construction.map_or(base.cost, |source| source.cost),
        seconds: construction
            .and_then(|source| source.locations.iter().find(|l| l.seconds > 0))
            .map_or(base.build_seconds.max(1), |l| l.seconds as u32),
        hp,
        los: tiles(row.los_hundredths),
        footprint,
        melee_armour: native.map_or(armour.melee_armour, |c| class_amount(&c.armours, 4)),
        pierce_armour: native.map_or(armour.pierce_armour, |c| {
            nonnegative(class_amount(&c.armours, 3))
        }),
        attack: native
            .filter(|_| {
                kind.is_imported() || armour.attack.is_some() || kind == BuildingKind::TownCenter
            })
            .and_then(building_attack),
    }
}

fn primary_attack(native: &NativeCombat) -> (DamageKind, u16) {
    let melee = nonnegative(class_amount(&native.attacks, 4));
    let pierce = nonnegative(class_amount(&native.attacks, 3));
    if pierce > melee {
        (DamageKind::Pierce, pierce)
    } else {
        (DamageKind::Melee, melee)
    }
}

pub(super) fn damage(combat: &NativeCombat) -> NativeDamage {
    NativeDamage {
        base_armour: combat.base_armour,
        attacks: combat.attacks.clone(),
        armours: combat.armours.clone(),
        blast: combat.blast,
        accuracy: Some(combat.accuracy),
    }
}

pub(super) fn building_attack(combat: &NativeCombat) -> Option<BuildingAttack> {
    let attack = nonnegative(class_amount(&combat.attacks, 3));
    (attack > 0).then_some(BuildingAttack {
        attack,
        kind: DamageKind::Pierce,
        min_range: tiles(combat.min_range_hundredths),
        range: tiles(combat.range_hundredths),
        period_centiseconds: combat.reload_centiseconds.max(1) as u32,
    })
}

fn class_amount(classes: &[(i16, i16)], kind: i16) -> i16 {
    classes
        .iter()
        .find_map(|&(id, value)| (kind == id).then_some(value))
        .unwrap_or(0)
}

fn nonnegative(value: i16) -> u16 {
    u16::try_from(value).unwrap_or(0)
}

pub(super) fn tiles(hundredths: i32) -> u8 {
    ((hundredths.saturating_add(50)) / 100).clamp(0, 64) as u8
}

pub(super) fn unit_price(cost: Stockpile) -> UnitCost {
    let Stockpile {
        food,
        wood,
        gold,
        stone,
    } = cost;
    UnitCost {
        food,
        wood,
        gold,
        stone,
    }
}
