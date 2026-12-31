//! Decide whether a paid card changes play before presentation rounds the result.
use super::{Catalogue, NativeUnitEffect, NativeUnitStat, effects};
use crate::Tech;
use crate::civilisation::{CivilisationRules, NativeDamage, PriceTarget};

impl CivilisationRules {
    pub(crate) fn has_permanent_effect(&self, tech: Tech) -> bool {
        let mask = tech.bit();
        if tech.advances_to().is_some()
            || self.outcomes(mask).next().is_some()
            || self.replacements().any(|step| {
                step.requirement.technologies & mask != 0 && self.unit_available(step.upgrade.to)
            })
            || self
                .building_upgrades()
                .iter()
                .any(|step| step.tech == tech)
            || (0..Tech::CODE_COUNT)
                .filter_map(|i| Tech::from_code(i as u8))
                .any(|other| {
                    other != tech
                        && self.tech_available(other)
                        && self
                            .tech(other)
                            .and_then(|row| row.requirement)
                            .is_some_and(|need| need.technologies & mask != 0)
                })
            || self.creation_effects.keys().any(|&target| {
                self.personal_creation_factor(target, mask)
                    != self.personal_creation_factor(target, 0)
            })
        {
            return true;
        }
        let catalogue = Catalogue(Some(self));
        let price = |target, base| self.prices().price(target, mask, base) != base;
        for unit in catalogue.units() {
            if !unit.sites.is_empty()
                && (unit.required == Some(tech)
                    || unit.sites.iter().any(|site| site.required == Some(tech))
                    || unit
                        .counted
                        .is_some_and(|need| need.technologies & mask != 0))
                || unit.combat.training.is_some_and(|training| {
                    price(PriceTarget::Unit(unit.kind), training.cost.into())
                })
                || (unit.effects.iter().any(|e| e.tech == tech)
                    && unit.combat_at(mask) != *unit.combat)
                || extra_stats(
                    unit.effects,
                    tech,
                    self.unit_damage(unit.kind),
                    self.unit_traits(unit.kind),
                    None,
                )
            {
                return true;
            }
        }
        for site in catalogue
            .buildings()
            .filter(|site| self.building_available(site.kind))
        {
            let rows = self.building_durability(site.kind);
            let hp = i64::from(site.hp);
            let los = self
                .building(site.kind)
                .map_or(site.kind.rules().los, |row| row.los);
            if site.required == Some(tech)
                || price(PriceTarget::Building(site.kind), site.cost)
                || ((effects::value(rows, NativeUnitStat::HitPoints, mask, hp * 100) + 50) / 100)
                    .clamp(1, i64::from(u16::MAX))
                    != hp
                || effects::line_of_sight(los, rows, mask) != los
                || extra_stats(
                    rows,
                    tech,
                    self.building_damage(site.kind),
                    Default::default(),
                    site.attack,
                )
            {
                return true;
            }
        }
        false
    }
}

// Bonus classes and special attacks are read at impact, outside UnitCombat.
fn extra_stats(
    rows: &[NativeUnitEffect],
    tech: Tech,
    damage: Option<&NativeDamage>,
    traits: crate::civilisation::NativeTraits,
    attack: Option<crate::BuildingAttack>,
) -> bool {
    use NativeUnitStat::*;
    let amount = |values: &[(i16, i16)], class| {
        values
            .iter()
            .find(|row| row.0 == class)
            .map_or(0, |row| i64::from(row.1) * 100)
    };
    rows.iter().filter(|row| row.tech == tech).any(|row| {
        let base = match row.stat {
            HitPoints | LineOfSight | Speed => return false,
            Reload => {
                if let Some(a) = attack {
                    i64::from(a.period_centiseconds)
                } else {
                    return false;
                }
            }
            Range => i64::from(attack.map_or(0, |a| a.range)) * 100,
            MinimumRange => i64::from(attack.map_or(0, |a| a.min_range)) * 100,
            BlastRadius => damage.map_or(0, |d| i64::from(d.blast.radius_hundredths)),
            BlastAttackLevel => damage.map_or(300, |d| i64::from(d.blast.attack_level) * 100),
            BlastDamage => damage.map_or(0, |d| i64::from(d.blast.damage_hundredths)),
            Armour(class) => damage.map_or(0, |d| amount(&d.armours, class)),
            Attack(class) => damage.map_or(0, |d| amount(&d.attacks, class)),
            Accuracy => i64::from(damage.and_then(|d| d.accuracy).unwrap_or(100)) * 100,
            _ => traits.base(row.stat),
        };
        effects::value(rows, row.stat, tech.bit(), base) != base
    })
}
