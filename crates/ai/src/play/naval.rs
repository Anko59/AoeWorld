//! Fishing and dock defence using only explored public river food and terrain
//! (`ai/aoe_ai/play/naval.py`).
use aoe_sdk::{BuildingKind, EntityId, Order, ResourceKind, UnitKind};

use super::constructor;
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{dist, dist2, nearest};
use crate::roster::{best_recruit, visible_composition, warship};
use crate::view::{Building, Node, Tile, Unit};

type Done = Result<(), OrderBudgetExhausted>;

pub fn water_food(ctx: &Context<'_>, node: &Node) -> bool {
    node.kind == ResourceKind::Food && ctx.world.passable(node.tile()) == Some(false)
}

/// Fish are reached from an adjacent bank, never by a land route into water.
pub fn food_reachable(ctx: &mut Context<'_>, villager: &Unit, node: &Node) -> bool {
    if !water_food(ctx, node) {
        return ctx.land_reachable(villager.tile(), node.tile());
    }
    let (x, y) = node.tile();
    let mut banks = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            let bank = (x + dx, y + dy);
            if (dx != 0 || dy != 0) && ctx.world.passable(bank) == Some(true) {
                banks.push(bank);
            }
        }
    }
    banks.sort_by(|a, b| dist(*a, villager.tile()).total_cmp(&dist(*b, villager.tile())));
    banks
        .into_iter()
        .any(|bank| ctx.land_reachable(villager.tile(), bank))
}

/// Stewards service water by distance, even across a land barrier.
fn steward_covers(ctx: &Context<'_>, tile: Tile) -> bool {
    let reach = i64::from(ctx.config.steward_domain_tiles).pow(2);
    ctx.buildings.iter().any(|b| {
        b.kind == BuildingKind::TownCenter
            && b.complete
            && b.steward.is_some()
            && dist2(tile, b.center()) <= reach
    })
}

/// One decision's fishing grounds, surveyed only if a boat, builder or
/// recruit can use them. A new decision sees new discoveries and depletion.
struct Fishery {
    home: Tile,
    nodes: Option<Vec<Node>>,
}

impl Fishery {
    fn shoals(&mut self, ctx: &mut Context<'_>) -> &[Node] {
        self.nodes.get_or_insert_with(|| {
            let reach = ctx.config.max_gather_distance;
            let mut nodes = ctx.resources_near(ResourceKind::Food, self.home, reach);
            nodes.retain(|n| {
                n.remaining > 0
                    && dist2(n.tile(), self.home) <= i64::from(reach).pow(2)
                    && water_food(ctx, n)
            });
            nodes
        })
    }

    /// Assign idle boats and count the living fleet for recruitment in one pass.
    fn dispatch(&mut self, ctx: &mut Context<'_>) -> Result<u32, OrderBudgetExhausted> {
        let mut ships = 0;
        let mut idle = Vec::new();
        for ship in &ctx.units {
            if ship.kind != UnitKind::FishingShip || !ship.alive {
                continue;
            }
            ships += 1;
            if ship.idle && !ctx.busy.contains(&ship.id) {
                idle.push((ship.id, ship.tile()));
            }
        }
        for (id, tile) in idle {
            let key = format!("fishing:{id}");
            if ctx.board.cooling(&key, ctx.tick) {
                continue;
            }
            // After a refused route the local office can try other water
            // and build traps. Give it the retry interval before intervening
            // again. Outside its territory the boat needs our next choice.
            if ctx
                .board
                .gather_retries
                .get(&id)
                .is_some_and(|r| r.values().any(|until| *until > ctx.tick))
                && steward_covers(ctx, tile)
            {
                continue;
            }
            let nodes = self.shoals(ctx);
            let retries = ctx.board.gather_retries.get(&id);
            let target = nodes
                .iter()
                .filter(|n| {
                    retries
                        .and_then(|r| r.get(&n.id))
                        .is_none_or(|until| *until <= ctx.tick)
                })
                .min_by_key(|n| dist2(tile, n.tile()));
            if let Some(target) = target {
                let order = Order::Gather {
                    unit: EntityId(id),
                    resource: target.id,
                };
                ctx.order_or_stop("gather", order)?;
                let wait = ctx.config.naval_settle_seconds * ctx.hz();
                ctx.board.cool(&key, ctx.tick, wait);
                ctx.require_order_budget()?;
            }
        }
        Ok(ships)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NavalManager {
    /// Python's manager keeps nothing: its state is on the blackboard.
    stateless: std::marker::PhantomData<()>,
}

impl NavalManager {
    pub fn step(&mut self, ctx: &mut Context<'_>) -> Done {
        let Some(home) = ctx.home else {
            return Ok(());
        };
        if ctx.economy.is_none() {
            return Ok(());
        }
        let mut fishery = Fishery { home, nodes: None };
        let ships = fishery.dispatch(ctx)?;
        let dock = ctx
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Dock && b.complete)
            .min_by_key(|b| b.id)
            .cloned();
        let Some(dock) = dock else {
            if constructor::total(ctx, BuildingKind::Dock) == 0
                && ctx.can_afford(ctx.building_price(BuildingKind::Dock))
                && let Some(target) = nearest(fishery.shoals(ctx), home, Node::tile)
                && let Some(builder) = constructor::builder_near(ctx, target.tile())
            {
                let radius = Some(ctx.config.dock_search_radius);
                constructor::place(
                    ctx,
                    BuildingKind::Dock,
                    target.tile(),
                    &[builder.id],
                    radius,
                    0,
                )?;
            }
            return Ok(());
        };
        if !dock.idle || ctx.draining.contains(&dock.id) || ctx.free_population() <= 0 {
            return Ok(());
        }
        let training = ctx.board.tracked.values().any(|t| {
            t.name == "train"
                && matches!(&t.order, Order::Train { building, .. } if building.0 == dock.id)
        });
        if training {
            return Ok(());
        }
        let key = format!("naval-train:{}", dock.id);
        if ctx.board.cooling(&key, ctx.tick) {
            return Ok(());
        }
        let fishing = UnitKind::FishingShip;
        let recruit = if ships < ctx.config.fishing_ships
            && ctx.can_afford(ctx.unit_price(fishing))
            && !ctx.board.blocked_units.contains(&format!("{fishing:?}"))
            && !fishery.shoals(ctx).is_empty()
        {
            Some(fishing)
        } else {
            Self::defender(ctx, &dock)
        };
        if let Some(kind) = recruit
            && ctx.try_spend(ctx.unit_price(kind))?
        {
            let order = Order::Train {
                building: EntityId(dock.id),
                kind,
            };
            ctx.order_or_stop("train", order)?;
            ctx.queued += 1;
            let wait = ctx.config.naval_settle_seconds * ctx.hz();
            ctx.board.cool(&key, ctx.tick, wait);
        }
        Ok(())
    }

    fn defender(ctx: &Context<'_>, dock: &Building) -> Option<UnitKind> {
        if !ctx.feudal() {
            return None;
        }
        let near: Vec<Unit> = ctx
            .enemies
            .iter()
            .filter(|e| dist(e.tile(), dock.center()) <= f64::from(ctx.config.fort_threat_radius))
            .cloned()
            .collect();
        let enemies = visible_composition(&near, warship);
        enemies.iter().next()?; // no warship near the dock: no navy
        let have = ctx.combat_lines().clone();
        let fleet: u32 = have
            .iter()
            .filter(|(kind, _)| ctx.warship(*kind))
            .map(|(_, n)| n)
            .sum();
        if fleet >= ctx.config.warships {
            return None;
        }
        let economy = ctx.economy.as_ref()?;
        let choices: Vec<UnitKind> = ctx
            .training_options(dock.kind, economy.age)
            .into_iter()
            .filter(|kind| ctx.warship(*kind))
            .collect();
        best_recruit(ctx, &choices, &have, &enemies, None, None)
    }
}
