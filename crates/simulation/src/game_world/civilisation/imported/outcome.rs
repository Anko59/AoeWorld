//! Decide whether a paid card changes play before presentation rounds the result.
use super::{Catalogue, NativeUnitEffect, NativeUnitStat, effects};
use crate::civilisation::roster::Search;
use crate::civilisation::{CivilisationRules, CreationTarget, NativeDamage, PriceTarget};
use crate::{Tech, UnitCombat, UnitKind};

impl CivilisationRules {
    // A counted choice does not guarantee any one of its alternatives.
    pub(in crate::game_world::civilisation) fn mandatory_research(&self, tech: Tech) -> u128 {
        let mut pending = tech.bit();
        let mut seen = 0;
        while pending != 0 {
            let code = pending.trailing_zeros() as u8;
            pending &= pending - 1;
            seen |= 1_u128 << code;
            let Some(card) = Tech::from_code(code).and_then(|t| self.card(t)) else {
                continue;
            };
            if let Some(need) = self.tech(card.tech).and_then(|row| row.requirement)
                && u32::from(need.required) == need.technologies.count_ones()
            {
                pending |= need.technologies & !seen;
            }
            for advance in [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
                .into_iter()
                .take(card.age as usize)
            {
                pending |= advance.bit() & !seen;
            }
        }
        seen & !tech.bit()
    }

    fn changes_economy(&self, tech: Tech, before: u128) -> bool {
        let Some(crate::TechEffect::VillagerEconomy {
            rates,
            food,
            fishing,
            fish_carry,
            ..
        }) = self.outcomes(tech.bit()).next()
        else {
            return false;
        };
        let after = before | tech.bit();
        use crate::civilisation::GatherSource::{Farm, Herd, Hunt, Resource, ShoreFish};
        use aoe_map::ResourceKind::{Food, Gold, Stone, Wood};
        let jobs = [
            Resource(Food),
            Resource(Wood),
            Resource(Stone),
            Resource(Gold),
            Farm,
            Hunt,
            Herd,
            ShoreFish,
        ];
        rates != [10_000; 8]
            || food != 0
            || fishing != 10_000
            || fish_carry != 0
            || self.construction_rate(before) != self.construction_rate(after)
            || self.market_rules(before).commission_permyriad
                != self.market_rules(after).commission_permyriad
            || self.tribute_rate(before) != self.tribute_rate(after)
            || jobs.into_iter().any(|source| {
                let base = self.source_capacity(source);
                let farmer = matches!(source, Farm);
                self.carry_capacity(before, base, farmer)
                    != self.carry_capacity(after, base, farmer)
            })
    }

    /// Lines for which this card can complete a reachable promotion.
    pub fn upgraded_sources(&self, tech: Tech) -> impl Iterator<Item = UnitKind> + '_ {
        self.upgrades_after(tech, self.mandatory_research(tech), Search::default())
    }

    fn upgrades_after<'a>(
        &'a self,
        tech: Tech,
        before: u128,
        search: impl std::borrow::Borrow<Search> + 'a,
    ) -> impl Iterator<Item = UnitKind> + 'a {
        let mask = tech.bit();
        self.replacements()
            .filter(move |step| {
                self.contributes(
                    tech,
                    step.requirement,
                    before,
                    search.borrow(),
                    |complete| {
                        let source = step.upgrade.from;
                        self.resolve_rank(source, complete & !mask)
                            != self.resolve_rank(source, complete)
                    },
                )
            })
            .map(|step| step.upgrade.from)
    }

    pub(crate) fn has_permanent_effect(&self, tech: Tech) -> bool {
        self.effect_after(&Search::default(), tech, self.mandatory_research(tech))
    }

    /// Re-evaluate the remaining paths after the seat chooses a rival.
    pub fn purchase_blocked(&self, tech: Tech, chosen: u128) -> bool {
        self.excludes(tech) & chosen != 0
            || (chosen != 0
                && self.tech(tech).is_some_and(|row| !row.is_automatic())
                && chosen & tech.bit() == 0
                && self.ability(tech, tech.bit()).is_none()
                && !self.effect_after(
                    &Search::default(),
                    tech,
                    self.mandatory_research(tech) | chosen,
                ))
    }

    pub(crate) fn prerequisite_only(&self, tech: Tech) -> bool {
        self.tech_available(tech)
            && self.ability(tech, tech.bit()).is_none()
            && !self.direct_effect(
                &Search::default(),
                tech,
                self.mandatory_research(tech),
                false,
            )
    }

    pub(in crate::game_world::civilisation) fn effect_after(
        &self,
        search: &Search,
        tech: Tech,
        before: u128,
    ) -> bool {
        self.direct_effect(search, tech, before, true)
            || (0..Tech::CODE_COUNT)
                .filter_map(|i| Tech::from_code(i as u8))
                .any(|other| {
                    other != tech
                        && before & other.bit() == 0
                        && self.tech_available(other)
                        && self.excludes(tech) & other.bit() == 0
                        && self
                            .tech(other)
                            .and_then(|row| row.requirement)
                            .is_some_and(|need| {
                                self.contributes(tech, need, before | other.bit(), search, |done| {
                                    self.ability(other, other.bit()).is_some()
                                        || self.effect_after(
                                            search,
                                            other,
                                            (done & !other.bit()) | self.mandatory_research(other),
                                        )
                                })
                            })
                })
    }

    fn direct_effect(
        &self,
        search: &Search,
        tech: Tech,
        before: u128,
        include_gates: bool,
    ) -> bool {
        let mask = tech.bit();
        let after = before | mask;
        if tech.advances_to().is_some()
            || self.changes_economy(tech, before)
            || (include_gates && self.upgrades_after(tech, before, search).next().is_some())
            || self.building_upgrades().iter().any(|step| {
                step.tech == tech
                    && self.current_building(step.from, before)
                        != self.current_building(step.from, after)
            })
            || self.changes_available_queue(tech, before)
        {
            return true;
        }
        let catalogue = Catalogue(Some(self));
        let price = |target, base| {
            self.prices().price(target, after, base) != self.prices().price(target, before, base)
        };
        for unit in catalogue.units() {
            if ((include_gates
                || unit.required == Some(tech)
                || unit.sites.iter().any(|s| s.required == Some(tech)))
                && self.unlocks_unit(search, &unit, tech, before))
                || unit.combat.training.is_some_and(|training| {
                    price(PriceTarget::Unit(unit.kind), training.cost.into())
                })
                || self.changes_unit(unit.combat, unit.effects, unit.range_stat, tech, before)
            {
                return true;
            }
        }
        // The deployed form has no production card of its own.
        let deployed = UnitKind::TrebuchetUnpacked;
        if self.unit_available(UnitKind::Trebuchet)
            && let Some(rows) = self.bonuses.stock_unit_effects.get(&deployed)
            && let Some(combat) = self.unit(deployed)
            && self.changes_unit(combat, rows, NativeUnitStat::Range, tech, before)
        {
            return true;
        }
        for site in catalogue
            .buildings()
            .filter(|site| self.building_available(site.kind))
        {
            let rows = self.building_durability(site.kind);
            let hp = |mask| {
                ((effects::value(
                    rows,
                    NativeUnitStat::HitPoints,
                    mask,
                    i64::from(site.hp) * 100,
                ) + 50)
                    / 100)
                    .clamp(1, i64::from(u16::MAX))
            };
            let los = self
                .building(site.kind)
                .map_or(site.kind.rules().los, |row| row.los);
            if site.required == Some(tech)
                || price(PriceTarget::Building(site.kind), site.cost)
                || hp(before) != hp(after)
                || effects::line_of_sight(los, rows, before)
                    != effects::line_of_sight(los, rows, after)
                || site.attack.is_some_and(|weapon| {
                    weapon.project(rows, before) != weapon.project(rows, after)
                })
                || extra_stats(
                    rows,
                    tech,
                    before,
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

    fn changes_available_queue(&self, tech: Tech, before: u128) -> bool {
        let catalogue = Catalogue(Some(self));
        let changed = |site, unit| {
            self.personal_queue_factor(site, unit, before | tech.bit())
                != self.personal_queue_factor(site, unit, before)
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
        before: u128,
    ) -> bool {
        if !rows.iter().any(|row| row.tech == tech) {
            return false;
        }
        effects::project_combat(*combat, rows, before | tech.bit(), range)
            != effects::project_combat(*combat, rows, before, range)
            || self
                .imported_unit(combat.kind)
                .is_some_and(|unit| unit.reach(before | tech.bit()) != unit.reach(before))
            || extra_stats(
                rows,
                tech,
                before,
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
    before: u128,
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
                return active(before) != active(before | tech.bit());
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
                        before,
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
                return chance(before | tech.bit()) != chance(before);
            }
            _ => traits.base(row.stat),
        };
        effects::value(rows, row.stat, before | tech.bit(), base)
            != effects::value(rows, row.stat, before, base)
    })
}
