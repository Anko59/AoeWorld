use super::{Civilisation, CivilisationRules, NativeEffectCommand, matches_object};
use aoe_core::ResourceKind;
use aoe_simulation::Age;
use aoe_simulation::civilisation::GatherSource;

const BASE: u32 = 10_000;
const FARM_OBJECTS: [i16; 2] = [50, 1187];
const FARM_CLASS: i16 = 49;

/// The native job is paired across villager graphics. Prefer the
/// profession-specific resource when the DAT also sets general food yield.
const SOURCES: [(GatherSource, [i16; 2], &[i16]); 9] = [
    (
        GatherSource::Resource(ResourceKind::Food),
        [120, 354],
        &[296, 190],
    ),
    (
        GatherSource::Resource(ResourceKind::Wood),
        [123, 218],
        &[189],
    ),
    (
        GatherSource::Resource(ResourceKind::Gold),
        [579, 581],
        &[47],
    ),
    (
        GatherSource::Resource(ResourceKind::Stone),
        [124, 220],
        &[79],
    ),
    (GatherSource::Farm, [214, 259], &[190]),
    (GatherSource::Hunt, [122, 216], &[268, 190]),
    (GatherSource::Herd, [592, 590], &[216, 190]),
    (GatherSource::ShoreFish, [56, 57], &[219, 190]),
    (GatherSource::FishingShip, [13, 13], &[219, 190]),
];

pub(super) fn compile(civ: &Civilisation, rules: &mut CivilisationRules) {
    if let Some(rate) =
        work_rate(&civ.passive, FARM_OBJECTS, FARM_CLASS).filter(|&rate| rate != BASE)
    {
        rules.set_farm_production_factor(rate);
    }
    // Imported amounts are against the unscaled base; the simulation
    // scales the stored override by FISH_TRAP_FOOD_PERCENT.
    let standard_trap = f64::from(aoe_simulation::BASE_FISH_TRAP_FOOD);
    let trap = resource_amount(&civ.passive, 88, standard_trap);
    if trap != standard_trap {
        rules.set_fish_trap_food(trap.round() as u16);
    }
    let farm_food = resource_amount(&civ.passive, 69, 1.0);
    if farm_food != 1.0 {
        rules.set_farm_upgrade_food_factor(
            (farm_food * f64::from(BASE))
                .round()
                .clamp(0.0, f64::from(10 * BASE)) as u32,
        );
    }
    for (source, workers, yields) in SOURCES {
        let class = if matches!(source, GatherSource::FishingShip) {
            21
        } else {
            4
        };
        let carry = &civ.passive;
        let worker = profession(carry, workers, |op, attr| op == 4 && attr == 14);
        let capacity = carry
            .iter()
            .filter(|&&(op, id, group, attribute, _)| {
                op == 4 && attribute == 14 && matches_object(worker as u16, class, id, group)
            })
            .map(|&(_, _, _, _, amount)| f64::from(amount))
            .sum::<f64>();
        if capacity != 0.0 {
            rules.set_gather_carry(source, capacity.round().clamp(-1000.0, 1000.0) as i16);
        }

        for (age, commands) in [Age::Feudal, Age::Castle, Age::Imperial]
            .into_iter()
            .zip(&civ.age_passive)
        {
            if let Some(rate) = work_rate(commands, workers, class).filter(|&rate| rate != BASE) {
                rules.set_age_gather_multiplier(age, source, rate);
            }
        }

        for (allied, commands) in [(false, &civ.passive), (true, &civ.team)] {
            let rate = work_rate(commands, workers, class).unwrap_or(BASE);
            let yield_factor = yield_factor(commands, yields);
            let effective = (u64::from(rate) * u64::from(yield_factor))
                .div_ceil(u64::from(BASE))
                .min(u64::from(u32::MAX)) as u32;
            if allied {
                if effective != BASE {
                    rules.set_team_gather_source_multiplier(source, effective);
                }
                if yield_factor != BASE {
                    rules.set_team_gather_yield(source, yield_factor);
                }
            } else {
                if effective != BASE {
                    rules.set_gather_source_multiplier(source, effective);
                }
                if yield_factor != BASE {
                    rules.set_gather_yield(source, yield_factor);
                }
            }
        }
    }
}

fn resource_amount(commands: &[NativeEffectCommand], resource: i16, base: f64) -> f64 {
    commands
        .iter()
        .fold(base, |current, &(op, id, mode, _, value)| {
            if id != resource || !value.is_finite() {
                return current;
            }
            let amount = f64::from(value);
            match (op, mode) {
                (1, 0) => amount,
                (1, 1) => current + amount,
                (6, _) => current * amount,
                _ => current,
            }
        })
}

fn profession(
    commands: &[NativeEffectCommand],
    [primary, alternate]: [i16; 2],
    matches_effect: impl Fn(u8, i16) -> bool,
) -> i16 {
    if commands
        .iter()
        .any(|&(op, id, _, attr, _)| id == primary && matches_effect(op, attr))
    {
        primary
    } else {
        alternate
    }
}

pub(super) fn work_rate(
    commands: &[NativeEffectCommand],
    workers: [i16; 2],
    class: i16,
) -> Option<u32> {
    let applies = |op, attr| matches!(op, 5 | 15) && attr == 13;
    let worker = profession(commands, workers, applies);
    let mut factors = commands
        .iter()
        .filter_map(|&(op, id, group, attr, factor)| {
            (applies(op, attr)
                && matches_object(worker as u16, class, id, group)
                && factor.is_finite()
                && factor >= 0.0)
                .then_some(f64::from(factor))
        });
    let factor = factors.next()? * factors.product::<f64>();
    Some((factor * f64::from(BASE)).round() as u32)
}

fn yield_factor(commands: &[NativeEffectCommand], resources: &[i16]) -> u32 {
    for &resource in resources {
        let factor = commands
            .iter()
            .filter(|&&(op, id, _, _, factor)| {
                matches!(op, 6 | 16) && id == resource && factor.is_finite() && factor > 0.0
            })
            .map(|row| f64::from(row.4))
            .product::<f64>();
        if factor != 1.0 {
            return (factor * f64::from(BASE))
                .round()
                .clamp(f64::from(BASE), f64::from(10 * BASE)) as u32;
        }
    }
    BASE
}
