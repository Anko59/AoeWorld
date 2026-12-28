//! Trade Carts and Trade Cogs: a trained trade unit shuttles on its own between
//! its home Market (Dock) and the farthest one of a realm it may trade with
//! (`trades_with`), and is paid on arrival at each end. Two Markets of one realm
//! are no route. A manual order cancels the run (`cancel_auto_scout` is the
//! common order-cancellation hook); `issue_trade` starts it again.
//!
//! Gold per leg, from the Conquerors formula reverse-engineered in the openage
//! docs (`reverse_engineering/game_mechanics/market.md`): `2 * w * (d / size +
//! 0.3) * d + 0.5`, with `d = sqrt(max(0, dx - 5)^2 + max(0, dy - 5)^2)` the
//! centre-to-centre distance in tiles, `size` the map edge and `w` the unit's
//! work rate: 0.23 for a Cart and 0.299 for a Cog (AoE2 DE forum "An accurate
//! formula for trade", measured in the DE client). `saved.rs` keeps the runs in a save.
use crate::game_world::agenda::Phase;
use crate::{BuildingKind, CarriedResource, EconomyError, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId};
use std::cmp::Reverse;

mod saved;
mod waiting;

/// Ticks between partner searches of a run that has no reachable partner.
const RETRY_TICKS: u64 = 40;
/// Ticks between looks at a trader on its way.
const MOVE_TICKS: u64 = 20;

/// Order of preference among partners: the farthest first, then the id.
type PartnerRank = (Reverse<u64>, EntityId);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TradeRun {
    /// The market or dock this leg set out from, once `visited`.
    pub(crate) from: EntityId,
    /// The trader has stood at `from`: a run walks to the named building first
    /// and earns nothing until it then arrives at the other end.
    visited: bool,
    /// Where the unit is heading; paid on arrival. `None` while no partner exists.
    pub(crate) to: Option<EntityId>,
    /// The last partner whose approach was refused: the next search goes on behind it.
    refused: Option<PartnerRank>,
    /// Its owner was told that it waits for a partner; until it is paid again.
    told: bool,
}

impl TradeRun {
    /// A run that first walks to `from`, then to `to` or the farthest partner.
    fn new(from: EntityId, to: Option<EntityId>) -> Self {
        Self {
            from,
            visited: false,
            to,
            refused: None,
            told: false,
        }
    }
}

impl UnitKind {
    pub const fn is_trader(self) -> bool {
        matches!(self, Self::TradeCart | Self::TradeCog)
    }
    /// The building kind this trader shuttles between.
    pub const fn trade_building(self) -> BuildingKind {
        if matches!(self, Self::TradeCog) {
            BuildingKind::Dock
        } else {
            BuildingKind::Market
        }
    }
    /// Work rate of the DE trade formula.
    fn trade_work_rate(self) -> f64 {
        if matches!(self, Self::TradeCog) {
            0.299
        } else {
            0.23
        }
    }
}

/// Gold one leg pays. `dx2`/`dy2` are the centre offsets in half tiles.
pub(crate) fn leg_gold(kind: UnitKind, dx2: u32, dy2: u32, map_edge: i32) -> u32 {
    let reach = |half: u32| (f64::from(half) / 2.0 - 5.0).max(0.0);
    let d = (reach(dx2).powi(2) + reach(dy2).powi(2)).sqrt().max(0.1);
    let size = f64::from(map_edge.max(1));
    let gold = 2.0 * kind.trade_work_rate() * (d / size + 0.3) * d + 0.5;
    gold as u32
}

impl GameWorld {
    fn trade_centre_x2(&self, id: EntityId) -> Option<(i32, i32)> {
        let b = self.economy.buildings.get(&id)?;
        Some((
            b.footprint.min.x + b.footprint.max.x,
            b.footprint.min.y + b.footprint.max.y,
        ))
    }

    fn trade_leg_gold(&self, kind: UnitKind, a: EntityId, b: EntityId) -> u32 {
        match (self.trade_centre_x2(a), self.trade_centre_x2(b)) {
            (Some(a), Some(b)) => leg_gold(
                kind,
                a.0.abs_diff(b.0),
                a.1.abs_diff(b.1),
                self.config.width_tiles.min(self.config.height_tiles),
            ),
            _ => 0,
        }
    }

    /// Whether traders of `player` may run to the Markets and Docks of `other`:
    /// the one place that says who trades with whom, never a realm with itself.
    pub(crate) fn trades_with(&self, player: PlayerId, other: PlayerId) -> bool {
        player != other && self.spared(player, other)
    }

    /// A route has one own end and one of another realm. A Market that changes
    /// hands can turn a running one into none.
    fn trade_route(&self, player: PlayerId, from: EntityId, to: EntityId) -> bool {
        let owner = |id| self.economy.buildings.get(&id).map(|b| b.player);
        match (owner(from), owner(to)) {
            (Some(a), Some(b)) => (a == player) != (b == player),
            _ => false,
        }
    }

    fn trade_usable(&self, player: PlayerId, kind: BuildingKind, id: EntityId) -> bool {
        self.economy.buildings.get(&id).is_some_and(|b| {
            (b.player == player || self.trades_with(player, b.player))
                && b.kind == kind
                && b.hp > 0
                && b.is_complete()
        })
    }

    /// The place of `to` among the partners of a run from `from`; the first is the best.
    fn partner_rank(&self, from: EntityId, to: EntityId) -> Option<PartnerRank> {
        let (origin, at) = (self.trade_centre_x2(from)?, self.trade_centre_x2(to)?);
        let (dx, dy) = (
            u64::from(origin.0.abs_diff(at.0)),
            u64::from(origin.1.abs_diff(at.1)),
        );
        Some((Reverse(dx * dx + dy * dy), to))
    }

    /// The farthest building of the trader's kind at the other end of a route from
    /// `from`, ties to the lowest id: another realm's for an own `from`, an own one
    /// for another realm's. `after` is the last one that could not be reached.
    fn trade_partner(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: EntityId,
        after: Option<PartnerRank>,
    ) -> Option<EntityId> {
        let building = kind.trade_building();
        let own = self.economy.buildings.get(&from)?.player == player;
        let seats = self.economy.players.keys().copied();
        seats
            // Seats first: most realms of a large game are no partners.
            .filter(|&seat| (seat == player) != own && (!own || self.trades_with(player, seat)))
            .filter_map(|seat| self.economy.dropoffs.get(&(seat, building)))
            .flatten()
            .copied()
            .filter(|&id| self.trade_usable(player, building, id))
            .filter_map(|id| self.partner_rank(from, id))
            // Closer than 12 tiles (half-tile units, squared) is not a route.
            .filter(|rank| rank.0.0 > 4 * 144 && after.is_none_or(|last| *rank > last))
            .min()
            .map(|(_, id)| id)
    }

    /// The run waits: nothing is carried on a leg that does not exist.
    fn trade_waits(&mut self, id: EntityId, run: TradeRun, changed: &mut Vec<EntityId>) -> u64 {
        if let Some(&index) = self.lookup.get(&id)
            && self.units[index].state.carried.take().is_some()
        {
            // One that stood there with its load stands there without a job now.
            let task = &mut self.units[index].state.task;
            if *task == crate::UnitTask::Carrying {
                *task = crate::UnitTask::Idle;
            }
            changed.push(id);
        }
        self.economy.trade.insert(id, run);
        RETRY_TICKS
    }

    /// Start a freshly trained trader shuttling from `home`.
    pub(crate) fn begin_trade(&mut self, unit: EntityId, home: EntityId) {
        self.begin_trade_to(unit, home, None);
    }

    /// Start a run from own `home`, bound for `to` (another realm's building) first.
    fn begin_trade_to(&mut self, unit: EntityId, home: EntityId, to: Option<EntityId>) {
        self.economy.trade.insert(unit, TradeRun::new(home, to));
        self.agenda.schedule(Phase::Trade, unit, self.tick.0);
    }

    /// Order a trader to trade between the named own building and the farthest one
    /// of a realm it may trade with. The building must be of the trader's kind and
    /// complete. Another realm's makes the route from the nearest own one to it.
    pub fn issue_trade(
        &mut self,
        player: PlayerId,
        unit: EntityId,
        building: EntityId,
    ) -> Result<(), EconomyError> {
        let u = self
            .unit(unit)
            .filter(|u| u.hp > 0)
            .ok_or(EconomyError::UnknownEntity)?;
        if u.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !u.kind.is_trader() {
            return Err(EconomyError::WrongUnitKind);
        }
        let (kind, at) = (u.kind, u.position.tile_floor());
        let b = self
            .economy
            .buildings
            .get(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        let abroad = b.player != player;
        if abroad && !self.trades_with(player, b.player) {
            return Err(EconomyError::NotOwner);
        }
        if b.kind != kind.trade_building() {
            return Err(EconomyError::WrongUnitKind);
        }
        if !b.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        let home = if abroad {
            Some(
                self.nearest_trade_home(player, kind, at)
                    .ok_or(EconomyError::UnknownEntity)?,
            )
        } else {
            None
        };
        self.issue_stop(player, unit)?;
        match home {
            Some(home) => self.begin_trade_to(unit, home, Some(building)),
            None => self.begin_trade(unit, building),
        }
        Ok(())
    }

    /// `issue_trade` for the building (own or another realm's) covering `tile`:
    /// the client knows a friend's market by position only.
    pub fn issue_trade_at(
        &mut self,
        player: PlayerId,
        unit: EntityId,
        tile: aoe_core::TileCoord,
    ) -> Result<(), EconomyError> {
        let kind = self
            .unit(unit)
            .filter(|u| u.player == player)
            .map(|u| u.kind.trade_building())
            .ok_or(EconomyError::UnknownEntity)?;
        let seats: Vec<_> = self.economy.players.keys().copied().collect();
        let found = seats
            .into_iter()
            .filter(|&p| p == player || self.trades_with(player, p))
            .filter_map(|p| self.economy.dropoffs.get(&(p, kind)))
            .flatten()
            .copied()
            .find(|id| {
                self.economy.buildings.get(id).is_some_and(|b| {
                    b.footprint.min.x <= tile.x
                        && tile.x < b.footprint.max.x
                        && b.footprint.min.y <= tile.y
                        && tile.y < b.footprint.max.y
                })
            })
            .ok_or(EconomyError::UnknownEntity)?;
        self.issue_trade(player, unit, found)
    }

    fn nearest_trade_home(
        &self,
        player: PlayerId,
        kind: UnitKind,
        at: aoe_core::TileCoord,
    ) -> Option<EntityId> {
        self.economy
            .dropoffs
            .get(&(player, kind.trade_building()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|&b| self.trade_usable(player, kind.trade_building(), b))
            .min_by_key(|b| {
                let c = self.trade_centre_x2(*b).unwrap_or((0, 0));
                (
                    i64::from(c.0 - 2 * at.x).pow(2) + i64::from(c.1 - 2 * at.y).pow(2),
                    *b,
                )
            })
    }

    pub(crate) fn cancel_trade(&mut self, id: EntityId) {
        // Only a trader's leg payment is dropped: every manual order reaches
        // here, and a villager's gathered load must survive it.
        if self.economy.trade.remove(&id).is_none() {
            return;
        }
        self.agenda.cancel(Phase::Trade, id);
        if let Some(&index) = self.lookup.get(&id) {
            self.units[index].state.carried = None;
        }
    }

    /// Looks at the traders whose wake is due, not at every trader.
    pub(super) fn advance_trade(&mut self, changed: &mut Vec<EntityId>) {
        let mut due = Vec::new();
        if !self.agenda.drain(Phase::Trade, self.tick.0, &mut due) {
            return;
        }
        self.agenda.visit(Phase::Trade, due.len());
        for id in due {
            match self.trade_step(id, changed) {
                Some(wait) => {
                    let at = self.tick.0 + self.config.ticks(wait);
                    self.agenda.schedule(Phase::Trade, id, at);
                }
                None => self.cancel_trade(id),
            }
        }
    }

    /// One look at a trader's run: the base ticks to sleep, or `None` when the
    /// run is over.
    fn trade_step(&mut self, id: EntityId, changed: &mut Vec<EntityId>) -> Option<u64> {
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && u.death_tick.is_none())?;
        let index = self.lookup[&id];
        let mut run = self.economy.trade.get(&id).copied()?;
        if self.units[index].order.is_some() || unit.planning || unit.moving {
            return Some(MOVE_TICKS);
        }
        let building = unit.kind.trade_building();
        // A lost or unfinished endpoint ends the leg; look for a partner again.
        if !self.trade_usable(unit.player, building, run.from) {
            let other = self
                .economy
                .dropoffs
                .get(&(unit.player, building))
                .and_then(|v| {
                    v.iter()
                        .copied()
                        .find(|&b| self.trade_usable(unit.player, building, b))
                });
            run = TradeRun {
                told: run.told,
                ..TradeRun::new(other.unwrap_or(run.from), None)
            };
            // The last one fell: wait for the next one to be built.
            if other.is_none() {
                return Some(self.trade_waits(id, run, changed));
            }
        }
        if run.to.is_some_and(|to| {
            !self.trade_usable(unit.player, building, to)
                || !self.trade_route(unit.player, run.from, to)
        }) {
            run.to = None;
        }
        let at = unit.position.tile_floor();
        if !run.visited {
            let footprint = self.economy.buildings.get(&run.from)?.footprint;
            if super::placement::adjacent(footprint, at) {
                run.visited = true;
                changed.push(id);
            } else if self.approach_garrison(id, footprint).is_ok() {
                self.units[index].state.task = crate::UnitTask::Moving;
                changed.push(id);
                self.economy.trade.insert(id, run);
                return Some(MOVE_TICKS);
            } else {
                // Start from the next own building instead, in a round by id.
                let own = self.economy.dropoffs.get(&(unit.player, building));
                let usable = own
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&b| b != run.from && self.trade_usable(unit.player, building, b));
                let next = usable.clone().filter(|&b| b > run.from).min();
                run.from = next.or_else(|| usable.min()).unwrap_or(run.from);
                return Some(self.trade_waits(id, run, changed));
            }
        }
        if run.to.is_none() {
            run.to = self.trade_partner(unit.player, unit.kind, run.from, run.refused);
            // Nobody is left behind the refused one: begin again with the best.
            if run.to.is_none() {
                run.refused = None;
            }
        }
        let Some(to) = run.to else {
            self.tell_trader_waits(id, &unit, &mut run);
            return Some(self.trade_waits(id, run, changed));
        };
        let arrived = self
            .economy
            .buildings
            .get(&to)
            .is_some_and(|b| super::placement::adjacent(b.footprint, at));
        if arrived {
            let gold = self.trade_leg_gold(unit.kind, run.from, to);
            self.economy.trade_gold += u64::from(gold);
            if unit.kind == UnitKind::TradeCog {
                self.economy.sea_trade_gold += u64::from(gold);
            }
            if let Some(state) = self.economy.players.get_mut(&unit.player) {
                state.stockpile.gold = state.stockpile.gold.saturating_add(gold);
            }
            // The next leg starts here: back to where this one began, or
            // the farthest partner if that building is gone.
            run = TradeRun {
                from: to,
                visited: true,
                to: Some(run.from),
                refused: None,
                told: false,
            };
            changed.push(id);
        }
        if let Some(target) = run.to
            && let Some(footprint) = self.economy.buildings.get(&target).map(|b| b.footprint)
            && !super::placement::adjacent(footprint, at)
        {
            match self.approach_garrison(id, footprint) {
                Ok(()) => {
                    self.units[index].state.task = crate::UnitTask::Moving;
                    changed.push(id);
                    run.refused = None;
                }
                // Unreachable partner: look for another one next time.
                Err(_) => {
                    run.refused = self.partner_rank(run.from, target);
                    run.to = None;
                    return Some(self.trade_waits(id, run, changed));
                }
            }
        }
        let load = run
            .to
            .filter(|_| run.visited)
            .map(|to| self.trade_leg_gold(unit.kind, run.from, to))
            .filter(|&gold| gold > 0)
            .map(|gold| CarriedResource {
                kind: aoe_core::ResourceKind::Gold,
                amount: gold.min(u32::from(u16::MAX)) as u16,
            });
        if self.units[index].state.carried != load {
            self.units[index].state.carried = load;
            changed.push(id);
        }
        self.economy.trade.insert(id, run);
        Some(MOVE_TICKS)
    }
}

impl crate::game_world::economy::Economy {
    pub(crate) fn hash_trade(&self, hash: &mut blake3::Hasher) {
        hash.update(&(self.trade.len() as u64).to_le_bytes());
        for (id, run) in &self.trade {
            hash.update(&id.0.to_le_bytes());
            hash.update(&run.from.0.to_le_bytes());
            hash.update(&[u8::from(run.visited)]);
            hash.update(&run.to.map_or(u32::MAX, |e| e.0).to_le_bytes());
            hash.update(&run.refused.map_or(u32::MAX, |(_, e)| e.0).to_le_bytes());
        }
    }
}
