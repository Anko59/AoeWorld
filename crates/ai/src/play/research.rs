//! Age advances and research from the public technology tree.
use std::collections::BTreeSet;

use aoe_sdk::rules::Technology;
use aoe_sdk::{Age, BuildingKind, EntityId, Order, Tech, UnitKind};

use super::buildorder::{self, Stage, stat};
use super::management::funding_reserve;
use crate::context::{Context, Lines, OrderBudgetExhausted};
use crate::roster::age_rank;
use crate::view::{Building, Economy};

type Done<T = ()> = Result<T, OrderBudgetExhausted>;

const AGE_TECHS: [Tech; 4] = [
    Tech::Loom,
    Tech::FeudalAge,
    Tech::CastleAge,
    Tech::ImperialAge,
];
const ARMS_RESEARCH: [BuildingKind; 2] = [BuildingKind::Blacksmith, BuildingKind::University];

/// The finished buildings free to research, by kind in order of first sight.
type Sites = Vec<(BuildingKind, Vec<Building>)>;

fn available(sites: &mut Sites, kind: BuildingKind) -> Option<&mut Vec<Building>> {
    sites.iter_mut().find(|(k, _)| *k == kind).map(|(_, b)| b)
}

fn has_site(sites: &Sites, kind: BuildingKind) -> bool {
    sites.iter().any(|(k, _)| *k == kind)
}

pub fn step(ctx: &mut Context<'_>) -> Done {
    let (Some(eco), Some(center)) = (ctx.economy.clone(), ctx.center.clone()) else {
        return Ok(());
    };
    let stage = buildorder::stage(ctx);
    if stage == Stage::ImperialAdvance && center.queued_technologies.is_empty() {
        // Everything for the age stands: hold villagers and soldiers until it
        // is bought, then resume while it researches.
        ctx.saving_castle = true;
        ctx.hold_military_training = true;
        ctx.hold_town_center = true;
        if !research(ctx, Tech::ImperialAge, &center)? {
            ctx.reserve(ctx.research_price(Tech::ImperialAge));
        }
        return Ok(());
    }
    if stage == Stage::CastleAdvance {
        ctx.saving_castle = true;
        ctx.hold_town_center = true;
        research(ctx, Tech::CastleAge, &center)?;
        return Ok(());
    }
    if buildorder::wants_castle_food(ctx) {
        // The Feudal army may keep growing, but villagers and optional
        // upgrades must not consume the age's food reserve meanwhile.
        ctx.hold_town_center = true;
        if ctx.config.castle_first {
            ctx.saving_castle = true; // no soldiers until the age is bought
        }
        return Ok(());
    }
    if stage == Stage::Advance {
        // Everything for the age is standing. Villagers keep training until
        // the food is within reach of the price: then the town saves for it.
        research(ctx, Tech::FeudalAge, &center)?;
    } else if !eco.has_researched(Tech::Loom) && buildorder::wants_loom(ctx) {
        research(ctx, Tech::Loom, &center)?;
    }
    if ctx.feudal() {
        upgrades(ctx)?;
    }
    Ok(())
}

fn research(ctx: &mut Context<'_>, tech: Tech, building: &Building) -> Done<bool> {
    if ctx.civilisation().is_some()
        && !ctx
            .technologies()
            .iter()
            .any(|row| row.tech == tech && ctx.meets_technology_prerequisite(row))
    {
        return Ok(false);
    }
    let key = format!("research:{tech:?}");
    let conflicts = |queued: &[Tech]| {
        queued.contains(&tech)
            || ctx
                .civilisation()
                .is_some_and(|civ| civ.conflicts_with_queue(tech, queued))
    };
    if ctx.buildings.iter().any(|b|!b.queued_technologies.is_empty() && conflicts(&b.queued_technologies))
        || ctx.board.tracked.values().any(|entry|matches!(&entry.order,Order::Research{tech:pending,..} if conflicts(std::slice::from_ref(pending))))
        || !building.queued_technologies.is_empty()
        || ctx.board.cooling(&key, ctx.tick)
    {
        return Ok(false);
    }
    let cost = ctx.research_price(tech);
    if ctx.can_afford(cost) {
        if building.queue_length == 0 {
            ctx.spend(cost)?;
            let order = Order::Research {
                building: EntityId(building.id),
                tech,
            };
            ctx.order_or_stop("research", order)?;
            ctx.draining.insert(building.id);
            let wait = 3 * ctx.hz();
            ctx.board.cool(&key, ctx.tick, wait);
            return Ok(true);
        }
        // Affordable but the queue is busy: stop feeding it so it drains.
        if building.kind == BuildingKind::TownCenter {
            ctx.hold_town_center = true;
        }
    } else if tech == Tech::FeudalAge {
        // Offices spend each 50 food on villagers. Reserve food immediately (#2413).
        ctx.hold_town_center = true;
        ctx.reserve(cost);
    }
    Ok(false)
}

fn upgrades(ctx: &mut Context<'_>) -> Done {
    let Some(eco) = ctx.economy.clone() else {
        return Ok(());
    };
    let researched = &eco.researched;
    let mut active: Vec<Tech> = ctx
        .buildings
        .iter()
        .flat_map(|b| b.queued_technologies.iter().copied())
        .collect();
    let mut pending_buildings = BTreeSet::new();
    for tracked in ctx.board.tracked.values() {
        if let Order::Research { building, tech } = &tracked.order {
            active.push(*tech);
            pending_buildings.insert(building.0);
        }
    }
    // Most buildings are houses, farms and walls, which research nothing: only
    // the kinds a technology is researched at are kept as sites.
    let mut schools: Vec<BuildingKind> = Vec::new();
    for row in ctx.technologies() {
        if !schools.contains(&row.building) {
            schools.push(row.building);
        }
    }
    let mut sites: Sites = Vec::new();
    let mut complete: Vec<BuildingKind> = Vec::new();
    let mut researching_kinds: Vec<BuildingKind> = Vec::new();
    for building in ctx.buildings.iter().filter(|b| b.complete) {
        if !complete.contains(&building.kind) {
            complete.push(building.kind);
        }
        if building.queued_technologies.is_empty() && !pending_buildings.contains(&building.id) {
            if !schools.contains(&building.kind) {
                continue;
            }
            match available(&mut sites, building.kind) {
                Some(list) => list.push(building.clone()),
                None => sites.push((building.kind, vec![building.clone()])),
            }
        } else if !researching_kinds.contains(&building.kind) {
            researching_kinds.push(building.kind);
        }
    }
    let candidates: Vec<&Technology> = ctx
        .technologies()
        .iter()
        .filter(|row| {
            !AGE_TECHS.contains(&row.tech)
                && !researched.contains(&row.tech)
                && !active.contains(&row.tech)
                && !ctx
                    .civilisation()
                    .is_some_and(|civ| civ.conflicts_with_queue(row.tech, &active))
                && has_site(&sites, row.building)
                && age_rank(row.age) <= age_rank(eco.age)
                && ctx.meets_technology_prerequisite(row)
                && row
                    .building_kinds
                    .iter()
                    .filter(|k| complete.contains(k))
                    .count()
                    >= row.building_count
                && !ctx
                    .board
                    .cooling(&format!("research:{:?}", row.tech), ctx.tick)
        })
        .collect();
    if candidates.is_empty() {
        return Ok(());
    }
    let fielded = ctx.combat_lines().clone();
    let castle_opening = ctx.castle() && !ctx.imperial() && stat(ctx, "castle_units_peak") == 0;
    if castle_opening {
        let started: Vec<Tech> = active.iter().chain(researched).copied().collect();
        if first_castle_upgrade(ctx, &candidates, &started, &sites, &fielded)? {
            return Ok(());
        }
    }

    let reserve = funding_reserve(ctx);
    let food_float = ctx.config.optional_research_food_float;
    let wood_float =
        ctx.config.optional_research_wood_float + buildorder::castle_prerequisite_wood(ctx);
    let mut gold_goal = 0;
    let mut ranked: Vec<_> = candidates
        .iter()
        .map(|row| {
            let opens_production = opens_unique_training(ctx, row, &complete);
            (priority(ctx, row, &fielded, opens_production), *row)
        })
        .collect();
    ranked.sort_by_key(|(priority, _)| *priority);
    for (priority, row) in ranked {
        if ctx
            .civilisation()
            .is_some_and(|civ| civ.conflicts_with_queue(row.tech, &active))
        {
            continue;
        }
        let free_count = available(&mut sites, row.building).map_or(0, |list| list.len());
        let producer = ctx.land_producer(row.building);
        if free_count == 0
            || ((producer || row.building == BuildingKind::Dock)
                && researching_kinds.contains(&row.building))
        {
            continue;
        }
        if row.building == BuildingKind::TownCenter
            && ctx.castle()
            && ctx.villagers.len() < ctx.config.imperial_villagers as usize
            && free_count == 1
        {
            continue;
        }
        if !ctx.imperial() && producer && !row.civilisation_specific {
            let affects_army = row.upgrades.iter().any(|line| fielded.get(*line) > 0)
                || row
                    .improves
                    .iter()
                    .any(|unit| fielded.get(ctx.unit_profile(*unit).line) > 0);
            if castle_opening || !affects_army {
                continue;
            }
        }
        let cost = ctx.research_price(row.tech);
        let arms = !row.upgrades.is_empty()
            || !row.unlocks.is_empty()
            || !row.improves.is_empty()
            || ARMS_RESEARCH.contains(&row.building);
        // Fielded lines and new unlocks earn their actual price first in
        // Imperial. The first management units still precede optional tech.
        let needs_management_budget = !(ctx.imperial() && priority.0 <= 1);
        let mut needed = cost;
        if needs_management_budget {
            needed = std::array::from_fn(|i| cost[i] + reserve[i]);
        }
        if !arms || !ctx.castle() {
            needed[0] += food_float;
            needed[1] += wood_float;
        }
        if !ctx.can_afford(needed) {
            if arms
                && ctx.imperial()
                && within_reach(&eco, cost)
                && gold_goal == 0
                && ctx.can_afford([needed[0], needed[1], 0, needed[3]])
            {
                // Hold the gold now, so cheaper rows later in this pass cannot
                // spend what the higher-priority upgrade waits for.
                gold_goal = cost[2];
                let free = eco.gold.saturating_sub(ctx.spent[2]);
                ctx.spent[2] += free.min(gold_goal);
            }
            continue;
        }
        let Some(list) = available(&mut sites, row.building) else {
            continue;
        };
        let Some(building) = least_queued(list).cloned() else {
            continue;
        };
        claim(ctx, row, &building)?;
        active.push(row.tech);
        if !ctx.imperial() {
            return Ok(());
        }
        if producer || row.building == BuildingKind::Dock || !building.idle {
            list.clear(); // keep sibling military producers training
        } else {
            list.retain(|b| b.id != building.id);
        }
    }
    Ok(())
}

/// The building with the shortest queue; the lowest id among equals.
fn least_queued(list: &[Building]) -> Option<&Building> {
    list.iter().min_by_key(|b| (b.queue_length, b.id))
}

/// Fund the opening Castle upgrade before spending the next food delivery.
fn first_castle_upgrade(
    ctx: &mut Context<'_>,
    candidates: &[&Technology],
    started: &[Tech],
    sites: &Sites,
    fielded: &Lines,
) -> Done<bool> {
    if ctx.technologies().iter().any(|row| {
        row.age == Age::Castle && !row.upgrades.is_empty() && started.contains(&row.tech)
    }) {
        return Ok(false);
    }
    let upgrades: Vec<&Technology> = candidates
        .iter()
        .copied()
        .filter(|row| {
            row.age == Age::Castle && !row.upgrades.is_empty() && ctx.land_producer(row.building)
        })
        .collect();
    let order = |row: &&Technology| {
        ctx.civilisation()
            .map_or((0, 0, 0), |_| priority(ctx, row, fielded, false))
    };
    let mut chosen = upgrades
        .iter()
        .copied()
        .filter(|row| row.upgrades.iter().any(|line| fielded.get(*line) > 0))
        .min_by_key(order);
    if chosen.is_none() && ctx.army.len() + ctx.led.len() >= ctx.config.castle_army_min as usize {
        let core: Vec<UnitKind> = ctx.config.army_mix.iter().map(|(kind, _)| *kind).collect();
        chosen = upgrades
            .iter()
            .copied()
            .filter(|row| row.upgrades.iter().any(|line| core.contains(line)))
            .min_by_key(order);
    }
    let Some(row) = chosen else {
        return Ok(false);
    };
    let Some(building) = sites
        .iter()
        .find(|(kind, _)| *kind == row.building)
        .and_then(|(_, list)| least_queued(list))
        .cloned()
    else {
        return Ok(false);
    };
    let cost = ctx.research_price(row.tech);
    // Far off, the wait would stop villagers and soldiers for many minutes.
    if !ctx
        .economy
        .as_ref()
        .is_some_and(|eco| within_reach(eco, cost))
    {
        return Ok(false);
    }
    ctx.hold_town_center = true;
    if building.idle && ctx.can_afford(cost) {
        claim(ctx, row, &building)?;
    } else {
        ctx.saving_castle = true;
        ctx.hold_military_training = true;
        ctx.reserve(cost);
    }
    Ok(true)
}

/// Whether the stock and a minute of harvest like the last bring `cost`: only
/// then is it worth keeping from everything else.
fn within_reach(eco: &Economy, cost: [u32; 4]) -> bool {
    let stock = [eco.food, eco.wood, eco.gold, eco.stone];
    (0..4).all(|i| u64::from(cost[i]) <= u64::from(stock[i]) + eco.recent_deliveries[i])
}

fn claim(ctx: &mut Context<'_>, row: &Technology, building: &Building) -> Done {
    ctx.spend(ctx.research_price(row.tech))?;
    ctx.draining.insert(building.id);
    if building.idle {
        let order = Order::Research {
            building: EntityId(building.id),
            tech: row.tech,
        };
        ctx.order_or_stop("research", order)?;
        let wait = ctx.config.research_retry_seconds * ctx.hz();
        ctx.board
            .cool(&format!("research:{:?}", row.tech), ctx.tick, wait);
    } else if ctx.land_producer(building.kind) {
        ctx.production_drain = true;
    }
    Ok(())
}

fn opens_unique_training(ctx: &Context<'_>, row: &Technology, complete: &[BuildingKind]) -> bool {
    let (Some(civ), Some(economy)) = (ctx.civilisation(), &ctx.economy) else {
        return false;
    };
    if !row.unlocks.iter().any(|&kind| civ.is_castle_unit(kind)) {
        return false;
    }
    let mut researched = economy.researched.clone();
    researched.push(row.tech);
    complete
        .iter()
        .copied()
        .filter(|&site| {
            site != BuildingKind::Castle && civ.has_training(site, |kind| civ.is_castle_unit(kind))
        })
        .any(|site| {
            let before = ctx.training_options(site, economy.age);
            civ.training_options(site, economy.age, &researched)
                .into_iter()
                .any(|kind| {
                    row.unlocks.contains(&kind)
                        && civ.is_castle_unit(kind)
                        && ctx.land_soldier(kind)
                        && before.iter().all(|&previous| {
                            ctx.unit_profile(previous).line != ctx.unit_profile(kind).line
                        })
                })
        })
}

fn priority(
    ctx: &Context<'_>,
    row: &Technology,
    fielded: &Lines,
    opens_production: bool,
) -> (i64, i64, i64) {
    let age = -(age_rank(row.age) as i64);
    let Some(civ) = ctx.civilisation() else {
        let beneficiaries: i64 = row
            .upgrades
            .iter()
            .map(|line| i64::from(fielded.get(*line)))
            .sum();
        return (
            priority_band(ctx, row, beneficiaries > 0),
            -beneficiaries,
            age,
        );
    };
    let combat_age = ctx.economy.as_ref().map_or(row.age, |eco| eco.age);
    let beneficiaries = row
        .upgrades
        .iter()
        .copied()
        .chain(row.improves.iter().copied())
        .map(|kind| {
            let line = ctx.unit_profile(kind).line;
            let affinity = civ
                .unit_advantage(kind, combat_age)
                .max(civ.unit_advantage(line, combat_age));
            f64::from(fielded.get(line)) * (1.0 + ctx.config.civilisation_army_bias * affinity)
        })
        .fold(0.0, f64::max);
    let favoured = row
        .upgrades
        .iter()
        .chain(&row.unlocks)
        .chain(&row.improves)
        .map(|&kind| civ.unit_advantage(kind, combat_age))
        .fold(0.0, f64::max);
    let production = if opens_production {
        ctx.config.civilisation_alternate_site_research_weight
    } else {
        0.0
    };
    (
        priority_band(ctx, row, beneficiaries > 0.0 || production > 0.0),
        -((beneficiaries + favoured + production) * 100.0) as i64,
        age,
    )
}

fn priority_band(ctx: &Context<'_>, row: &Technology, affects_army: bool) -> i64 {
    if affects_army {
        return 0;
    }
    if (row.civilisation_specific && row.building == BuildingKind::Castle)
        || row
            .unlocks
            .iter()
            .any(|unit| ctx.unit_profile(*unit).line == *unit)
    {
        return 1;
    }
    if !row.upgrades.is_empty() || row.economic || ARMS_RESEARCH.contains(&row.building) {
        return 2;
    }
    3
}
