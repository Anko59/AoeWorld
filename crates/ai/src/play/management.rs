//! Management units and the buildings they need
//! (`ai/aoe_ai/play/management.py`).
//!
//! * Castles (stone) host Vassals (defence, towers, walls, roads) and Generals.
//! * Every Town Center holds an economic office: a Steward the realm trains and
//!   pays for as a person does (the start kit has the first): it runs the economy of its
//!   100-tile domain; the AI sets its resource mix and villager training.
//! * A General leads up to 100 soldiers; with his Train button pressed he buys
//!   them himself from the production buildings in his 50-tile sphere.
//! * More Town Centers widen the domains.
//!
//! Prices are saved ahead of army spending (`save_for_management`): a General
//! costs 800 food and 800 gold.
//!
//! The manager is split by concern: `building` (Town Centers and Castles),
//! `units` (Stewards and Vassals), `general` (Generals and their orders) and
//! `pockets` (soldiers shut in between the realm's buildings).
mod building;
mod general;
mod pockets;
mod units;

use aoe_sdk::rules::unit_train_seconds;
use aoe_sdk::{BuildingKind, UnitKind};

use super::fortification::threat::threatened;
use crate::context::{Context, OrderBudgetExhausted};
use crate::view::Building;

type Done = Result<(), OrderBudgetExhausted>;

fn garrisoned(building: &Building, kind: UnitKind) -> bool {
    building.garrison.iter().any(|entry| entry.1 == kind)
}

/// A finished Town Center with no Steward seated, queued or reporting.
fn unstaffed(b: &Building) -> bool {
    b.kind == BuildingKind::TownCenter
        && b.complete
        && b.steward.is_none()
        && !garrisoned(b, UnitKind::Steward)
        && !b.queued_units.contains(&UnitKind::Steward)
}

/// Town Centers that still need a Steward trained: none before the Castle Age, which a
/// Steward needs, and none for a Town Center a Steward already walks toward.
fn unstaffed_towns(ctx: &Context<'_>) -> usize {
    if !ctx.castle() {
        return 0;
    }
    let roaming = ctx
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Steward && u.alive)
        .count();
    ctx.buildings
        .iter()
        .filter(|b| unstaffed(b))
        .count()
        .saturating_sub(roaming)
}

/// Roaming Vassals and occupied frontier seats; rear seats cannot defend here.
fn available_vassals(ctx: &Context<'_>) -> usize {
    ctx.units
        .iter()
        .filter(|u| u.kind == UnitKind::Vassal)
        .count()
        + ctx
            .buildings
            .iter()
            .filter(|b| garrisoned(b, UnitKind::Vassal) && threatened(ctx, b.center()))
            .count()
}

/// Protect the first available manager of each enabled kind from science.
pub fn funding_reserve(ctx: &Context<'_>) -> [u32; 4] {
    let cfg = ctx.config;
    let mut result = [0; 4];
    if !cfg.save_for_management || !ctx.castle() {
        return result;
    }
    let vassals = cfg.vassals > 0
        && ctx
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Castle)
            .any(|b| threatened(ctx, b.center()));
    let kinds = [
        (vassals, UnitKind::Vassal, BuildingKind::Castle),
        (cfg.generals > 0, UnitKind::General, BuildingKind::Castle),
    ];
    for (enabled, kind, house) in kinds {
        if !enabled || ctx.count(house, true) == 0 {
            continue;
        }
        let mut present = ctx.units.iter().any(|u| u.kind == kind)
            || ctx.buildings.iter().any(|b| garrisoned(b, kind));
        if kind == UnitKind::Vassal {
            present = available_vassals(ctx) > 0;
        }
        let window = (u64::from(unit_train_seconds(kind)) + 20) * ctx.hz();
        let pending = ctx
            .board
            .producing
            .get(&format!("{kind:?}"))
            .is_some_and(|orders| {
                orders
                    .iter()
                    .any(|(tick, _)| ctx.tick.saturating_sub(*tick) < window)
            });
        if !present && !pending {
            for (total, cost) in result.iter_mut().zip(ctx.unit_price(kind)) {
                *total += cost;
            }
        }
    }
    // A Town Center's Steward is bought before science: its office is the realm's economy.
    if unstaffed_towns(ctx) > 0 {
        for (total, cost) in result.iter_mut().zip(ctx.unit_price(UnitKind::Steward)) {
            *total += cost;
        }
    }
    result
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ManagementManager {
    /// Set by `place` when a reachability check had no budget to answer.
    unanswered: bool,
}

impl ManagementManager {
    /// One decision.
    pub fn step(&mut self, ctx: &mut Context<'_>) -> Done {
        let cfg = ctx.config;
        if ctx.home.is_none() || ctx.economy.is_none() {
            return Ok(());
        }
        // The Town Centers' offices take their intents whatever else is managed.
        self.staff(ctx)?;
        self.settings(ctx)?;
        self.open_pockets(ctx)?;
        if cfg.castles == 0 && cfg.vassals == 0 && cfg.generals == 0 && cfg.town_centers <= 1 {
            return Ok(());
        }
        self.expand(ctx)?;
        self.castles(ctx)?;
        self.seat(ctx, UnitKind::Vassal, BuildingKind::Castle)?;
        self.recruit(ctx)?;
        self.generals(ctx)?;
        self.defenders(ctx)
    }
}
