//! One transport expedition at a time. Orders are requests. Only observed
//! cargo and the passengers reappearing on the far bank advance a landing.
use super::{Done, constructor};
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::dist2;
use crate::view::{Tile, Unit};
use aoe_sdk::{BuildingKind, EntityId, Order, TileCoord, UnitKind};

mod shore;
mod voyage;
use shore::{Course, Objective};

const TOWN: BuildingKind = BuildingKind::TownCenter;
const SHIP: UnitKind = UnitKind::TransportShip;
const DOCK: BuildingKind = BuildingKind::Dock;

#[derive(Clone, Copy, Debug)]
enum Stage {
    Exploring(Tile),
    Boarding,
    Crossing,
    Unloading,
    Attacking,
    Ashore,
    Returning,
}

#[derive(Clone, Debug)]
pub(crate) struct Expedition {
    ship: u32,
    port: Tile,
    boarding_berth: Tile,
    stage: Stage,
    beach: Tile,
    mission: Option<Objective>,
    crew: Vec<u32>,
    since: u64,
    cargo: u8,
    refused: bool,
}

fn raid_ready(ctx: &Context<'_>) -> bool {
    ctx.army.len() >= ctx.config.landing_min_soldiers
}

fn settlers_ready(ctx: &Context<'_>) -> bool {
    ctx.castle()
        && ctx.villagers.len() >= ctx.config.landing_min_villagers
        && ctx.can_afford_building(TOWN)
}

fn recruit(ctx: &mut Context<'_>, port: Tile, mission: Objective, capacity: usize) -> Vec<u32> {
    let (mut list, minimum) = match mission {
        Objective::Attack(_) => (
            ctx.army
                .iter()
                .filter(|u| {
                    u.alive
                        && u.attack_target.is_none()
                        && u.kind != UnitKind::Vassal
                        && !ctx.busy.contains(&u.id)
                })
                .map(|u| (u.tile(), u.id))
                .collect::<Vec<_>>(),
            ctx.config.landing_min_soldiers,
        ),
        Objective::Settle => (
            constructor::crew_near(ctx, port, capacity)
                .into_iter()
                .filter(|u| u.alive)
                .map(|u| (u.tile(), u.id))
                .collect(),
            1,
        ),
    };
    list.sort_by_key(|&(tile, id)| (dist2(tile, port), id));
    let mut ids = Vec::new();
    for (tile, id) in list {
        if dist2(tile, port) > i64::from(ctx.config.max_gather_distance).pow(2)
            || ctx.land_budget_exhausted()
        {
            break;
        }
        if ctx.home.is_some_and(|home| ctx.land_reachable(home, tile)) {
            ids.push(id);
            if ids.len() == capacity {
                break;
            }
        }
    }
    if ids.len() < minimum {
        ids.clear();
    }
    ids
}

fn move_to(ctx: &mut Context<'_>, id: u32, to: Tile) -> Done {
    ctx.order_or_stop(
        "move",
        Order::Move {
            unit: EntityId(id),
            to: TileCoord::new(to.0, to.1),
        },
    )?;
    Ok(())
}

impl Expedition {
    pub(crate) fn refused(&mut self, order: &Order) {
        if matches!(order, Order::Load { transport, .. } | Order::Unload { transport, .. } if transport.0 == self.ship)
        {
            self.refused = true;
        }
    }

    fn transition(&mut self, ctx: &Context<'_>, stage: Stage) {
        self.stage = stage;
        self.refused = false;
        self.since = ctx.tick;
    }

    fn reserve(&self, ctx: &mut Context<'_>) {
        ctx.busy.insert(self.ship);
        if self.crew.is_empty() {
            return;
        }
        ctx.busy.extend(&self.crew);
        match self.mission {
            Some(Objective::Settle) => {
                ctx.reserved_workers.extend(&self.crew);
                if !matches!(self.stage, Stage::Ashore) {
                    // Local offices can still spend while the crew travels.
                    // Hold the center and one farm per settler against that
                    // demand. Only the center's actual price is required ashore.
                    let mut cost = ctx.building_price(TOWN);
                    cost[1] += ctx.building_price(BuildingKind::Farm)[1] * self.crew.len() as u32;
                    ctx.reserve(cost);
                }
            }
            Some(Objective::Attack(_)) => ctx.army.retain(|unit| !self.crew.contains(&unit.id)),
            None => {}
        }
    }

    fn pickup(
        &mut self,
        ctx: &mut Context<'_>,
        beach: Tile,
        objective: Objective,
    ) -> Result<bool, OrderBudgetExhausted> {
        let Some(ship) = ctx.units.iter().find(|u| u.id == self.ship) else {
            return Ok(false);
        };
        let seats = ship.transport_capacity.saturating_sub(ship.cargo_count);
        if seats == 0 {
            return Ok(false);
        }
        self.crew = recruit(ctx, self.port, objective, usize::from(seats));
        if self.crew.is_empty() {
            return Ok(false);
        }
        self.beach = beach;
        self.mission = Some(objective);
        ctx.order_or_stop(
            "load",
            Order::Load {
                units: self.crew.iter().copied().map(EntityId).collect(),
                transport: EntityId(self.ship),
            },
        )?;
        self.transition(ctx, Stage::Boarding);
        Ok(true)
    }

    fn depart(ctx: &mut Context<'_>, ship: u32, port: Tile, course: Course) -> Done {
        let mut trip = Self {
            ship,
            port,
            boarding_berth: port,
            stage: Stage::Boarding,
            beach: port,
            mission: None,
            crew: Vec::new(),
            since: ctx.tick,
            cargo: 0,
            refused: false,
        };
        match course {
            Course::Explore { heading, edge } => {
                move_to(ctx, ship, edge)?;
                trip.stage = Stage::Exploring(heading);
            }
            Course::Land { beach, objective } => {
                if !trip.pickup(ctx, beach, objective)? {
                    return Ok(());
                }
            }
        }
        trip.reserve(ctx);
        ctx.board.expedition = Some(trip);
        Ok(())
    }
}

fn provision(ctx: &mut Context<'_>, home: Tile) -> Done {
    let Some(dock) = ctx
        .buildings
        .iter()
        .find(|b| b.kind == DOCK && b.complete && b.idle)
        .cloned()
    else {
        if constructor::total(ctx, DOCK) == 0
            && ctx.can_afford(ctx.building_price(DOCK))
            && let Some(coast) = shore::dock_site(ctx, home)
            && let Some(worker) = constructor::builder_near(ctx, coast)
        {
            constructor::place(
                ctx,
                DOCK,
                coast,
                &[worker.id],
                Some(ctx.config.dock_search_radius),
                0,
            )?;
        }
        return Ok(());
    };
    let key = format!("naval-train:{}", dock.id);
    if ctx.free_population() <= 0
        || ctx.board.cooling(&key, ctx.tick)
        || ctx.board.blocked_units.contains("TransportShip")
        || ctx
            .board
            .tracked
            .values()
            .any(|t| matches!(&t.order, Order::Train { building, .. } if building.0 == dock.id))
        || ctx.buildings.iter().any(|b| b.queued_units.contains(&SHIP))
    {
        return Ok(());
    }
    if let Some(port) = shore::berth(ctx, &dock, home)
        && shore::survey(ctx, port, port, None).is_some()
        && let Some(eco) = &ctx.economy
        && ctx.training_options(DOCK, eco.age).contains(&SHIP)
        && ctx.try_spend(ctx.unit_price(SHIP))?
    {
        ctx.order_or_stop(
            "train",
            Order::Train {
                building: EntityId(dock.id),
                kind: SHIP,
            },
        )?;
        ctx.queued += 1;
        ctx.draining.insert(dock.id);
        ctx.board
            .cool(&key, ctx.tick, ctx.config.naval_settle_seconds * ctx.hz());
    }
    Ok(())
}

pub(crate) fn step(ctx: &mut Context<'_>) -> Done {
    if let Some(mut trip) = ctx.board.expedition.take() {
        let ongoing = trip.advance(ctx);
        if matches!(ongoing, Ok(false)) {
            ctx.board.cool(
                "landing",
                ctx.tick,
                ctx.config.landing_review_seconds * ctx.hz(),
            );
        } else {
            trip.reserve(ctx);
            ctx.board.expedition = Some(trip);
        }
        return ongoing.map(|_| ());
    }
    if !ctx.feudal()
        || ctx.board.cooling("landing", ctx.tick)
        || (!raid_ready(ctx) && !settlers_ready(ctx))
    {
        return Ok(());
    }
    let Some(home) = ctx.home else {
        return Ok(());
    };
    ctx.board.cool(
        "landing",
        ctx.tick,
        ctx.config.landing_review_seconds * ctx.hz(),
    );
    if let Some(ship) = ctx.units.iter().find(|u| u.alive && u.kind == SHIP) {
        if !ship.idle || ship.cargo_count != 0 || ship.commanded_by.is_some() {
            return Ok(());
        }
        let port = ship.tile();
        let id = ship.id;
        if let Some(course) = shore::survey(ctx, port, port, None) {
            Expedition::depart(ctx, id, port, course)?;
        }
        return Ok(());
    }
    provision(ctx, home)
}
