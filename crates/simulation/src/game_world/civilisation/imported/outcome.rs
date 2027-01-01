//! Decide whether a paid card changes play before presentation rounds the result.
use super::{Catalogue, NativeUnitEffect, NativeUnitStat, effects};
use crate::civilisation::{CivilisationRules, CreationTarget, NativeDamage, PriceTarget};
use crate::{Tech, UnitCombat, UnitKind};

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
            || self.changes_available_queue(tech)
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
                || self.changes_unit(unit.combat, unit.effects, unit.range_stat, tech)
            {
                return true;
            }
        }
        // The deployed form has no production card of its own.
        let deployed = UnitKind::TrebuchetUnpacked;
        if self.unit_available(UnitKind::Trebuchet)
            && let Some(rows) = self.bonuses.stock_unit_effects.get(&deployed)
            && let Some(combat) = self.unit(deployed)
            && self.changes_unit(combat, rows, NativeUnitStat::Range, tech)
        {
            return true;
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
                || site
                    .attack
                    .is_some_and(|weapon| weapon.project(rows, mask) != weapon)
                || extra_stats(
                    rows,
                    tech,
                    self.building_damage(site.kind),
                    Default::default(),
                    Target::Site(&site),
                )
            {
                return true;
            }
        }
        false
    }

    fn changes_available_queue(&self, tech: Tech) -> bool {
        let catalogue = Catalogue(Some(self));
        let changed = |site, unit| {
            self.personal_queue_factor(site, unit, tech.bit())
                != self.personal_queue_factor(site, unit, 0)
        };
        self.creation_effects.iter().any(|(&target, effects)| {
            if !effects.iter().any(|&(trigger, _)| trigger == Some(tech)) {
                return false;
            }
            match target {
                CreationTarget::Unit(kind) => catalogue.unit(kind).is_some_and(|row| {
                    row.sites.iter().any(|site| {
                        self.building_available(site.building) && changed(site.building, Some(kind))
                    })
                }),
                CreationTarget::Site(site) if self.building_available(site) => {
                    catalogue
                        .queue(site)
                        .any(|unit| changed(site, Some(unit.kind)))
                        || (changed(site, None)
                            && catalogue.technologies().any(|row| {
                                row.tech != tech
                                    && row.building == site
                                    && self.tech_available(row.tech)
                                    && row.seconds > 0
                                    && self.excludes(tech) & row.tech.bit() == 0
                            }))
                }
                _ => false,
            }
        })
    }

    fn changes_unit(
        &self,
        combat: &UnitCombat,
        rows: &[NativeUnitEffect],
        range: NativeUnitStat,
        tech: Tech,
    ) -> bool {
        if !rows.iter().any(|row| row.tech == tech) {
            return false;
        }
        effects::project_combat(*combat, rows, tech.bit(), range) != *combat
            || self
                .imported_unit(combat.kind)
                .is_some_and(|unit| unit.reach(tech.bit()) != unit.reach(0))
            || extra_stats(
                rows,
                tech,
                self.unit_damage(combat.kind),
                self.unit_traits(combat.kind),
                Target::Unit(combat, range),
            )
    }
}

#[derive(Clone, Copy)]
enum Target<'a> {
    Unit(&'a UnitCombat, NativeUnitStat),
    Site(&'a super::BuildingEntry<'a>),
}

// Bonus classes and special attacks are read at impact, outside UnitCombat.
fn extra_stats(
    rows: &[NativeUnitEffect],
    tech: Tech,
    damage: Option<&NativeDamage>,
    traits: crate::civilisation::NativeTraits,
    target: Target<'_>,
) -> bool {
    use NativeUnitStat::*;
    let amount = |values: &[(i16, i16)], class| {
        values
            .iter()
            .find(|row| row.0 == class)
            .map_or(0, |row| i64::from(row.1) * 100)
    };
    rows.iter().filter(|row| row.tech == tech).any(|row| {
        let attack = match target {
            Target::Unit(combat, range) => {
                // Already compared in the projection, including rounding and clamping.
                if effects::display_slot(row.stat, combat.attack_kind, range).is_some()
                    || matches!(row.stat, Range | DisplayedRange | Reload)
                {
                    return false;
                }
                None
            }
            Target::Site(site) => {
                if matches!(row.stat, Reload | Range | MinimumRange | Attack(3))
                    || (site.attack.is_none() && matches!(row.stat, Attack(_) | Projectiles))
                {
                    return false;
                }
                site.attack
            }
        };
        let base = match row.stat {
            Speed => {
                let Target::Unit(c, _) = target else {
                    return false;
                };
                if c.speed_hundredths.is_some() {
                    return false;
                }
                match c.kind {
                    UnitKind::Villager => 100,
                    UnitKind::FishingShip => {
                        i64::from(crate::game_world::combat::FISHING_SHIP_SPEED_HUNDREDTHS)
                    }
                    _ => return false,
                }
            }
            HitPoints | LineOfSight => return false,
            Reload => i64::from(attack.map_or(0, |a| a.period_centiseconds)),
            Range => i64::from(attack.map_or(0, |a| a.range)) * 100,
            MinimumRange => i64::from(attack.map_or(0, |a| a.min_range)) * 100,
            BlastRadius | BlastAttackLevel | BlastDamage => {
                let Some(profile) = damage else {
                    return false;
                };
                let active =
                    |mask| Some(profile.blast.project(rows, mask)).filter(|blast| blast.active());
                return active(0) != active(tech.bit());
            }
            Armour(class) => {
                if let Some(profile) = damage {
                    i64::from(profile.armour(class)) * 100
                } else if let Target::Site(site) = target {
                    let stats = crate::building_combat(site.kind);
                    match class {
                        4 => i64::from(stats.melee_armour) * 100,
                        3 => i64::from(stats.pierce_armour) * 100,
                        _ => 0,
                    }
                } else {
                    return false;
                }
            }
            Attack(class) => {
                if let Target::Unit(combat, _) = target
                    && damage.is_none()
                {
                    return crate::game_world::research::changes_compact_bonus(
                        combat.kind,
                        rows,
                        tech,
                        class,
                    );
                }
                if let Some(weapon) = attack
                    && class == 16
                {
                    i64::from(weapon.attack) * 100
                } else {
                    damage.map_or(0, |d| amount(&d.attacks, class))
                }
            }
            Accuracy => {
                let Target::Unit(combat, _) = target else {
                    return false;
                };
                let chance = |mask| super::super::blast::accuracy(combat.kind, damage, rows, mask);
                return chance(tech.bit()) != chance(0);
            }
            _ => traits.base(row.stat),
        };
        effects::value(rows, row.stat, tech.bit(), base) != base
    })
}
