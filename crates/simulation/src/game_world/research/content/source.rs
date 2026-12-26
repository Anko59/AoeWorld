use super::*;

/// Native asset generation only; keep every balance number in its owning table.
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub fn browser_content() -> Vec<i32> {
    browser_content_for(None)
}

/// Project the active seat's queue rules using the same format as generic content.
pub fn browser_content_for(profile: Option<&crate::civilisation::CivilisationRules>) -> Vec<i32> {
    use crate::{TechEffect, TechRequirement};
    let mut data = vec![
        MAGIC,
        crate::BUILDING_RULES.len() as i32,
        (crate::TECH_RULES.len()
            + profile.map_or(0, |profile| profile.imported_technologies().count())) as i32,
        crate::UNIT_COMBAT.len() as i32,
    ];
    let price = |c: Stockpile| [c.food as i32, c.wood as i32, c.gold as i32, c.stone as i32];
    for r in crate::BUILDING_RULES {
        data.push(r.kind as i32);
        let baseline = profile.and_then(|profile| profile.building(r.kind));
        data.extend(price(baseline.map_or(r.cost, |base| base.cost)));
        let trainable = r
            .trainable
            .iter()
            .filter(|&&kind| profile.is_none_or(|profile| profile.unit_available(kind)))
            .fold(0_u128, |m, k| m | (1 << *k as u8));
        let footprint = baseline.map_or([r.side, r.depth], |base| base.footprint.map(i32::from));
        data.extend([
            footprint[0],
            footprint[1],
            r.age as i32,
            i32::from(
                r.buildable && profile.is_none_or(|profile| profile.building_available(r.kind)),
            ),
            r.requires.map_or(0, |k| k as i32 + 1),
            trainable as i32,
            (trainable >> 32) as i32,
            (trainable >> 64) as i32,
            i32::from(r.blocks),
            i32::from(baseline.map_or(r.max_hp, |base| base.hp)),
            i32::from(r.population_support),
        ]);
    }
    // Built-in and imported technologies share one row format and one loop.
    let built_in = crate::TECH_RULES.iter().map(|r| {
        let capacity = match r.effect {
            TechEffect::VillagerEconomy {
                capacity_permyriad, ..
            } => capacity_permyriad,
            _ => 0,
        };
        let base = (r.cost, r.seconds);
        (r.tech, r.building, r.age, r.requires, base, capacity)
    });
    let imported = profile
        .into_iter()
        .flat_map(|profile| profile.imported_technologies())
        .map(|(tech, row)| {
            let base = (row.baseline.cost, row.baseline.seconds);
            (tech, row.site, row.age, TechRequirement::None, base, 0)
        });
    for (tech, site, age, requires, (cost, seconds), capacity) in built_in.chain(imported) {
        data.extend([tech as i32, site as i32, age as i32]);
        let baseline = profile.and_then(|profile| profile.tech(tech));
        data.extend(price(baseline.map_or(cost, |base| base.cost)));
        let (required, kinds, count) = match requires {
            TechRequirement::Technology(t) => (t as i32 + 1, 0, 0),
            TechRequirement::BuildingKinds { kinds, count } => (
                0,
                kinds.iter().fold(0, |m, k| m | (1 << *k as u8)),
                count as i32,
            ),
            _ => (0, 0, 0),
        };
        let requirement = baseline.and_then(|base| base.requirement);
        let mask = requirement.map_or(0, |req| req.technologies);
        data.extend([
            required,
            kinds,
            count,
            baseline.map_or(seconds, |base| base.seconds) as i32,
            capacity as i32,
            i32::from(profile.is_none_or(|profile| profile.tech_available(tech))),
            requirement.map_or(0, |req| i32::from(req.required)),
            mask as i32,
            (mask >> 32) as i32,
            (mask >> 64) as i32,
            (mask >> 96) as i32,
        ]);
    }
    for r in crate::UNIT_COMBAT {
        let r = profile
            .and_then(|profile| profile.unit(r.kind))
            .copied()
            .unwrap_or(r);
        let training = r.training.unwrap_or(UnitTraining {
            cost: UnitCost::default(),
            seconds: 0,
        });
        let c = training.cost;
        let upgrades = crate::TECH_RULES
            .iter()
            .filter(|t| {
                profile.map_or_else(
                    || r.kind.upgraded(t.tech.bit()),
                    |profile| profile.upgrade_unit(r.kind, t.tech.bit()),
                ) != r.kind
            })
            .fold(0_u128, |m, t| m | t.tech.bit());
        data.extend([
            r.kind as i32,
            i32::from(r.hp),
            i32::from(r.attack),
            r.attack_kind as i32,
            i32::from(r.melee_armour),
            i32::from(r.pierce_armour),
            r.attack_period_centiseconds as i32,
            r.speed_hundredths.map_or(-1, |speed| speed as i32),
            i32::from(r.range),
            i32::from(r.min_range),
            i32::from(r.los),
            c.food as i32,
            c.wood as i32,
            c.gold as i32,
            c.stone as i32,
            training.seconds as i32,
            r.kind.required_age() as i32,
            r.kind.required_tech().map_or(0, |t| t as i32 + 1),
            upgrades as i32,
            (upgrades >> 32) as i32,
            (upgrades >> 64) as i32,
            (upgrades >> 96) as i32,
        ]);
    }
    data
}
