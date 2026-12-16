//! Advance only on observed changes. A stalled rendezvous can still take
//! the people already aboard. A refused landing tries the next dry tile.
use super::*;

impl Expedition {
    fn return_home(&mut self, ctx: &mut Context<'_>) -> Result<bool, OrderBudgetExhausted> {
        self.crew.clear();
        move_to(ctx, self.ship, self.port)?;
        self.transition(ctx, Stage::Returning);
        Ok(true)
    }

    fn land(&mut self, ctx: &mut Context<'_>, elapsed: u64) -> Result<bool, OrderBudgetExhausted> {
        let landed: Vec<_> = ctx
            .units
            .iter()
            .filter(|u| {
                u.alive
                    && self.crew.contains(&u.id)
                    && dist2(u.tile(), self.beach) < dist2(u.tile(), self.port)
            })
            .map(|u| u.id)
            .collect();
        if elapsed >= ctx.config.plan_timeout_seconds * ctx.hz() {
            self.avoid(ctx);
            return self.return_home(ctx);
        }
        if landed.is_empty() {
            return Ok(true);
        }
        match self.mission {
            Some(Objective::Attack(goal)) => {
                let (x, y) = shore::target(ctx, self.port, self.beach).unwrap_or(goal);
                ctx.order_or_stop(
                    "formation_move",
                    Order::FormationMove {
                        units: landed.into_iter().map(EntityId).collect(),
                        formation: ctx.config.army_formation,
                        to: TileCoord::new(x, y),
                        queued: false,
                        attack_move: true,
                    },
                )?;
                // Keep the new attack out of the home army's next muster.
                self.transition(ctx, Stage::Attacking);
                Ok(true)
            }
            Some(Objective::Settle) => {
                let nearby =
                    |t| dist2(t, self.beach) < i64::from(ctx.config.settlement_spacing).pow(2);
                if ctx
                    .buildings
                    .iter()
                    .any(|b| b.kind == TOWN && nearby(b.center()))
                {
                    return self.return_home(ctx);
                }
                if ctx
                    .board
                    .plans
                    .iter()
                    .any(|p| p.kind == TOWN && nearby(p.tile))
                {
                    return Ok(true);
                }
                if !ctx.board.cooling("landing-site", ctx.tick) {
                    let wait = ctx.config.landing_site_seconds * ctx.hz();
                    ctx.board.cool("landing-site", ctx.tick, wait);
                    crate::worker_view::focus_army(ctx, self.beach);
                    if constructor::place(
                        ctx,
                        TOWN,
                        self.beach,
                        &landed,
                        Some(ctx.config.dock_search_radius),
                        0,
                    )? {
                        return Ok(true);
                    }
                    // A transport's sight may reveal a single strip of sand.
                    // Expose an inland footprint before trying the same area again.
                    if let Some((id, destination)) =
                        shore::explore_inland(ctx, &landed, self.port, self.beach)
                    {
                        move_to(ctx, id, destination)?;
                    }
                }
                ctx.reserve(ctx.building_price(TOWN));
                Ok(true)
            }
            None => self.return_home(ctx),
        }
    }

    fn avoid(&self, ctx: &mut Context<'_>) {
        ctx.board.cool(
            &format!("beach:{:?}", self.beach),
            ctx.tick,
            ctx.config.plan_timeout_seconds * ctx.hz(),
        );
    }

    fn unload(&mut self, ctx: &mut Context<'_>, at: Tile) -> Done {
        ctx.order_or_stop(
            "unload",
            Order::Unload {
                transport: EntityId(self.ship),
                to: TileCoord::new(at.0, at.1),
            },
        )?;
        self.transition(ctx, Stage::Unloading);
        Ok(())
    }

    pub(super) fn advance(&mut self, ctx: &mut Context<'_>) -> Result<bool, OrderBudgetExhausted> {
        let elapsed = ctx.tick.saturating_sub(self.since);
        if matches!(self.stage, Stage::Ashore) {
            return self.land(ctx, elapsed);
        }
        let Some(ship) = ctx.units.iter().find(|u| u.id == self.ship && u.alive) else {
            return Ok(false);
        };
        let at = ship.tile();
        let cargo = ship.cargo_count;
        let settled = elapsed >= ctx.config.naval_settle_seconds * ctx.hz();
        let stale = !ship.moving && elapsed >= ctx.config.plan_timeout_seconds * ctx.hz();
        match self.stage {
            Stage::Exploring(heading) => {
                if ship.moving || !settled {
                    return Ok(true);
                }
                match shore::survey(ctx, self.port, at, Some(heading)) {
                    Some(Course::Explore { edge, .. }) if !stale => {
                        move_to(ctx, self.ship, edge)?;
                        self.since = ctx.tick;
                        return Ok(true);
                    }
                    Some(Course::Land { beach, objective }) => {
                        // Reuse the sighting while the contact is visible.
                        // A Load brings the ship back as the crew approaches.
                        if self.pickup(ctx, beach, objective)? {
                            return Ok(true);
                        }
                    }
                    _ => {}
                }
                self.return_home(ctx)
            }
            Stage::Boarding => {
                if self.refused && cargo == 0 {
                    self.avoid(ctx);
                    return Ok(false);
                }
                if usize::from(cargo) == self.crew.len() || (stale && cargo > 0) {
                    // Load can bring an offshore ship back to a different berth.
                    self.boarding_berth = at;
                    // The rendezvous search for Unload is local. Use the
                    // ordinary ship route for the long part of a crossing.
                    if let Some(water) = shore::approach(ctx, self.port, self.beach) {
                        move_to(ctx, self.ship, water)?;
                        self.transition(ctx, Stage::Crossing);
                    } else {
                        self.unload(ctx, self.beach)?;
                    }
                } else if cargo > self.cargo {
                    self.cargo = cargo;
                    self.since = ctx.tick;
                } else if stale
                    && ctx
                        .units
                        .iter()
                        .any(|u| u.alive && u.moving && self.crew.contains(&u.id))
                {
                    self.since = ctx.tick;
                } else if stale {
                    self.avoid(ctx);
                    return Ok(false);
                }
                Ok(true)
            }
            Stage::Crossing | Stage::Unloading => {
                if cargo == 0 {
                    if self.mission.is_none() {
                        return self.return_home(ctx);
                    }
                    self.transition(ctx, Stage::Ashore);
                    return self.land(ctx, 0);
                }
                if ship.moving || (!settled && !self.refused) {
                    return Ok(true);
                }
                if matches!(self.stage, Stage::Crossing) {
                    self.unload(ctx, self.beach)?;
                } else if self.refused || stale {
                    // A building may have taken the intended landing tile.
                    // Release passengers locally if the crossing fell short.
                    self.avoid(ctx);
                    if let Some(bank) = shore::adjacent_bank(ctx, at, self.beach, Some(self.beach))
                    {
                        if dist2(bank, self.port) <= dist2(bank, self.beach) {
                            self.mission = None;
                            self.crew.clear();
                        }
                        self.beach = bank;
                        self.unload(ctx, bank)?;
                    } else if let Some((berth, bank)) = shore::home_bank(ctx, self.boarding_berth) {
                        move_to(ctx, self.ship, berth)?;
                        self.mission = None;
                        self.beach = bank;
                        self.transition(ctx, Stage::Crossing);
                    }
                }
                Ok(true)
            }
            Stage::Attacking => {
                if elapsed < ctx.config.landing_attack_seconds * ctx.hz() {
                    return Ok(true);
                }
                self.return_home(ctx)
            }
            Stage::Returning => Ok(ship.moving || !settled),
            Stage::Ashore => unreachable!(),
        }
    }
}
