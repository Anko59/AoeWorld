//! `connect`, `start_match` and the `Client` a bot holds.
use crate::{
    deals::{self, DealClauses},
    enums::{CombatStance, Formation, BuildingKind, Tech, TradeResource, UnitKind},
    types::Event,
    world::World,
};
use aoe_sdk::{ConnectOptions, DealAction, EntityId, Order, SdkError, TileCoord, ViewPolicy};
use pyo3::prelude::*;
use std::{
    sync::Arc,
    time::Duration,
};
mod errors;
pub(crate) use errors::{error, runtime};
pub use errors::{AoeError, ConnectionClosed, Refused};


/// What one `wait_decision` call returns.
#[pyclass(frozen, get_all, module = "aoeworld")]
pub struct Decision {
    pub world: Py<World>,
    pub events: Vec<Event>,
    pub tick: u64,
}

#[pymethods]
impl Decision {
    fn __repr__(&self) -> String {
        format!("Decision(tick={}, events={})", self.tick, self.events.len())
    }
}

#[pyclass(frozen, get_all, module = "aoeworld")]
#[derive(Clone, Debug, Default)]
pub struct RunSummary {
    pub decisions: u64,
    pub last_tick: u64,
    pub closed: bool,
    pub close_reason: Option<String>,
}

/// A connection to one slot of a match.
#[pyclass(frozen, module = "aoeworld")]
pub struct Client {
    inner: Arc<aoe_sdk::Client>,
}

fn many(ids: Vec<u32>) -> Vec<EntityId> {
    ids.into_iter().map(EntityId).collect()
}

impl Client {
    fn order(&self, order: Order) -> u64 {
        self.inner.send(order)
    }

    pub(crate) fn decision(py: Python<'_>, decision: aoe_sdk::Decision) -> PyResult<Decision> {
        let tick = decision.world.tick();
        let events = decision.events.iter().map(Event::from).collect();
        Ok(Decision {
            world: Py::new(
                py,
                World {
                    inner: decision.world,
                },
            )?,
            events,
            tick,
        })
    }

    fn wait(&self, py: Python<'_>, timeout: Option<Duration>) -> PyResult<Option<Decision>> {
        let client = self.inner.clone();
        let rt = runtime()?;
        let waited = py.allow_threads(move || {
            rt.block_on(async move {
                match timeout {
                    Some(limit) => tokio::time::timeout(limit, client.next_decision())
                        .await
                        .ok(),
                    None => Some(client.next_decision().await),
                }
            })
        });
        match waited {
            None => Ok(None),
            Some(Ok(decision)) => Self::decision(py, decision).map(Some),
            Some(Err(failure)) => Err(error(failure)),
        }
    }
}

#[pymethods]
impl Client {
    /// Waits (GIL released) for the next decision point; `None` on timeout.
    #[pyo3(signature = (timeout=None))]
    fn wait_decision(&self, py: Python<'_>, timeout: Option<f64>) -> PyResult<Option<Decision>> {
        self.wait(
            py,
            timeout.map(|seconds| Duration::from_secs_f64(seconds.max(0.0))),
        )
    }

    /// The current world without waiting.
    #[getter]
    fn world(&self) -> World {
        World {
            inner: self.inner.world(),
        }
    }

    /// How many orders this client has queued so far.
    #[getter]
    fn orders_sent(&self) -> u64 {
        self.inner.orders_sent()
    }

    #[getter]
    fn closed(&self) -> bool {
        self.inner.is_closed()
    }

    /// `(drops, rejoins, reconnect_seconds)`: how often the connection was
    /// lost and regained by the client itself.
    #[getter]
    fn connection_stats(&self) -> (u64, u64, f64) {
        let stats = self.inner.connection_stats();
        (stats.drops, stats.rejoins, stats.reconnect_seconds)
    }

    #[getter]
    fn close_reason(&self) -> Option<String> {
        self.inner.close_reason()
    }

    /// Runs `on_tick(client, decision)` at every decision point until the
    /// game clock reaches `until_tick`, `max_decisions` decisions passed, the
    /// callback returns `False`, or the connection ends. The GIL is released
    /// while waiting, so other threads keep running; Ctrl-C works.
    #[pyo3(signature = (on_tick, until_tick=None, max_decisions=None))]
    fn run(
        slf: &Bound<'_, Self>,
        on_tick: PyObject,
        until_tick: Option<u64>,
        max_decisions: Option<u64>,
    ) -> PyResult<RunSummary> {
        let py = slf.py();
        let this = slf.get();
        let mut summary = RunSummary::default();
        loop {
            py.check_signals()?;
            let decision = match this.wait(py, Some(Duration::from_millis(500))) {
                Ok(Some(decision)) => decision,
                Ok(None) => continue,
                Err(failure) if failure.is_instance_of::<ConnectionClosed>(py) => {
                    summary.closed = true;
                    summary.close_reason = this.inner.close_reason();
                    return Ok(summary);
                }
                Err(failure) => return Err(failure),
            };
            summary.decisions += 1;
            summary.last_tick = decision.tick;
            let decision = Py::new(py, decision)?;
            let keep_going = on_tick.call1(py, (slf, decision))?;
            if !keep_going.is_none(py) && !keep_going.bind(py).is_truthy()? {
                return Ok(summary);
            }
            if until_tick.is_some_and(|tick| summary.last_tick >= tick)
                || max_decisions.is_some_and(|count| summary.decisions >= count)
            {
                return Ok(summary);
            }
        }
    }

    /// Ends the connection (idempotent).
    fn close(&self) {
        self.inner.shutdown();
    }

    /// Walk a unit to tile `(x, y)`. Every order returns its sequence number;
    /// the server's verdict arrives as an `order_result` event.
    #[pyo3(name = "move")]
    fn move_unit(&self, unit: u32, x: i32, y: i32) -> u64 {
        self.order(Order::Move {
            unit: EntityId(unit),
            to: TileCoord::new(x, y),
        })
    }
    fn set_formation(&self, units: Vec<u32>, formation: Formation) -> u64 {
        self.order(Order::SetFormation {
            units: units.into_iter().map(EntityId).collect(),
            formation: formation.into(),
        })
    }
    fn set_stance(&self, units: Vec<u32>, stance: CombatStance) -> u64 {
        self.order(Order::SetStance {
            units: units.into_iter().map(EntityId).collect(),
            stance: stance.into(),
        })
    }
    #[pyo3(signature = (units, x, y, formation=Formation::Line, *, queued=false, attack_move=false))]
    #[allow(clippy::too_many_arguments)]
    fn formation_move(
        &self,
        units: Vec<u32>,
        x: i32,
        y: i32,
        formation: Formation,
        queued: bool,
        attack_move: bool,
    ) -> u64 {
        self.order(Order::FormationMove {
            units: units.into_iter().map(EntityId).collect(),
            formation: formation.into(),
            to: TileCoord::new(x, y),
            queued,
            attack_move,
        })
    }
    #[pyo3(signature = (unit, x, y, *, attack_move=false))]
    fn queue_move(&self, unit: u32, x: i32, y: i32, attack_move: bool) -> u64 {
        self.order(Order::QueueMove {
            unit: EntityId(unit),
            to: TileCoord::new(x, y),
            attack_move,
        })
    }
    fn stop(&self, unit: u32) -> u64 {
        self.order(Order::Stop {
            unit: EntityId(unit),
        })
    }
    fn load(&self, unit_ids: Vec<u32>, transport_id: u32) -> u64 {
        self.order(Order::Load { units: many(unit_ids), transport: EntityId(transport_id) })
    }
    fn unload(&self, transport_id: u32, x: i32, y: i32) -> u64 {
        self.order(Order::Unload { transport: EntityId(transport_id), to: TileCoord::new(x, y) })
    }
    fn set_rally(&self, building: u32, x: i32, y: i32) -> PyResult<u64> {
        let p = aoe_sdk::WorldPosition::from_tile_center(TileCoord::new(x, y))
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
        Ok(self.order(Order::SetRally {
            building: EntityId(building),
            target: aoe_sdk::RallyTarget::Ground(p),
        }))
    }
    fn general_move(&self, unit: u32, x: i32, y: i32) -> PyResult<u64> {
        let p = aoe_sdk::WorldPosition::from_tile_center(TileCoord::new(x, y))
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
        Ok(self.order(Order::GeneralMove { unit: EntityId(unit), to: p }))
    }
    #[pyo3(signature = (unit, enabled=true))]
    fn general_train(&self, unit: u32, enabled: bool) -> u64 {
        self.order(Order::GeneralTrain { unit: EntityId(unit), enabled })
    }
    fn general_mix(&self, unit: u32, mix: [u8; 5]) -> u64 {
        self.order(Order::GeneralMix { unit: EntityId(unit), mix })
    }
    #[pyo3(signature = (unit, weights, cap=100, training=true))]
    fn steward_settings(&self, unit: u32, weights: [u8; 4], cap: u8, training: bool) -> u64 {
        self.order(Order::StewardSettings { unit: EntityId(unit), weights, cap, training })
    }
    fn abbot_attach_general(&self, unit: u32, general: u32) -> u64 { self.order(Order::AbbotAttachGeneral { unit: EntityId(unit), general: EntityId(general) }) }
    fn abbot_attach_town(&self, unit: u32, x: i32, y: i32) -> u64 { self.order(Order::AbbotAttachTown { unit: EntityId(unit), at: TileCoord::new(x, y) }) }
    fn abbot_collect_relics(&self, unit: u32) -> u64 { self.order(Order::AbbotCollectRelics { unit: EntityId(unit) }) }
    fn abbot_release(&self, unit: u32) -> u64 { self.order(Order::AbbotRelease { unit: EntityId(unit) }) }
    fn ranger_sweep(&self, unit: u32, x: i32, y: i32) -> u64 { self.order(Order::RangerSweep { unit: EntityId(unit), at: TileCoord::new(x, y) }) }
    fn ranger_watch(&self, unit: u32, x: i32, y: i32) -> u64 { self.order(Order::RangerWatch { unit: EntityId(unit), at: TileCoord::new(x, y) }) }
    fn ranger_release(&self, unit: u32) -> u64 { self.order(Order::RangerRelease { unit: EntityId(unit) }) }
    fn governor_focus(&self, unit: u32, weights: [u8; 4]) -> u64 { self.order(Order::GovernorFocus { unit: EntityId(unit), weights }) }
    fn governor_found_town(&self, unit: u32, x: i32, y: i32) -> u64 { self.order(Order::GovernorFoundTown { unit: EntityId(unit), near: TileCoord::new(x, y) }) }
    fn governor_train_steward(&self, unit: u32, x: i32, y: i32) -> u64 { self.order(Order::GovernorTrainSteward { unit: EntityId(unit), at: TileCoord::new(x, y) }) }
    fn governor_release(&self, unit: u32) -> u64 { self.order(Order::GovernorRelease { unit: EntityId(unit) }) }
    fn vassal_settings(&self, unit: u32, settings: [u8; 3]) -> u64 {
        self.order(Order::VassalSettings { unit: EntityId(unit), settings })
    }
    fn set_rally_resource(&self, building: u32, resource: u64) -> u64 {
        self.order(Order::SetRally {
            building: EntityId(building),
            target: aoe_sdk::RallyTarget::Resource(resource),
        })
    }
    fn set_rally_building(&self, building: u32, target: u32) -> u64 {
        self.order(Order::SetRally {
            building: EntityId(building),
            target: aoe_sdk::RallyTarget::Building(EntityId(target)),
        })
    }
    fn set_rally_animal(&self, building: u32, animal: u32) -> u64 {
        self.order(Order::SetRally {
            building: EntityId(building),
            target: aoe_sdk::RallyTarget::Animal(EntityId(animal)),
        })
    }
    fn gather(&self, unit: u32, resource: u64) -> u64 {
        self.order(Order::Gather {
            unit: EntityId(unit),
            resource,
        })
    }
    fn build(&self, builders: Vec<u32>, kind: BuildingKind, x: i32, y: i32) -> u64 {
        self.order(Order::Build {
            builders: many(builders),
            kind: kind.into(),
            origin: TileCoord::new(x, y),
        })
    }
    fn build_bridge(&self, builders: Vec<u32>, x1: i32, y1: i32, x2: i32, y2: i32) -> u64 {
        self.order(Order::BuildBridge { builders: many(builders),
            from: TileCoord::new(x1, y1), to: TileCoord::new(x2, y2) })
    }
    #[pyo3(signature = (builders, x1, y1, x2, y2, kind=BuildingKind::PalisadeWall))]
    fn build_wall(
        &self,
        builders: Vec<u32>,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        kind: BuildingKind,
    ) -> u64 {
        self.order(Order::BuildWall {
            builders: many(builders),
            kind: kind.into(),
            from: TileCoord::new(x1, y1),
            to: TileCoord::new(x2, y2),
        })
    }
    fn construct(&self, builders: Vec<u32>, building: u32) -> u64 {
        self.order(Order::Construct {
            builders: many(builders),
            building: EntityId(building),
        })
    }
    fn cancel_construction(&self, building: u32) -> u64 {
        self.order(Order::CancelConstruction {
            building: EntityId(building),
        })
    }
    #[pyo3(signature = (unit, enabled=true))]
    fn auto_scout(&self, unit: u32, enabled: bool) -> u64 {
        self.order(Order::AutoScout { unit: EntityId(unit), enabled })
    }
    fn garrison(&self, unit: u32, building: u32) -> u64 {
        self.order(Order::Garrison { unit: EntityId(unit), building: EntityId(building) })
    }
    fn trade(&self, unit: u32, building: u32) -> u64 {
        self.order(Order::Trade { unit: EntityId(unit), building: EntityId(building) })
    }
    #[pyo3(signature = (building, unit=None))]
    fn ungarrison(&self, building: u32, unit: Option<u32>) -> u64 {
        self.order(Order::Ungarrison { building: EntityId(building), unit: unit.map(EntityId) })
    }
    fn farm(&self, unit: u32, farm: u32) -> u64 {
        self.order(Order::Farm {
            unit: EntityId(unit),
            farm: EntityId(farm),
        })
    }
    /// Prepay or cancel one farm rebuild at a Mill.
    #[pyo3(signature = (building, add=true))]
    fn farm_reseed(&self, building: u32, add: bool) -> u64 {
        self.order(Order::FarmReseed { building: EntityId(building), add })
    }
    fn train(&self, building: u32, kind: UnitKind) -> u64 {
        self.order(Order::Train {
            building: EntityId(building),
            kind: kind.into(),
        })
    }
    #[pyo3(signature = (building, entry_id, batch=false))]
    fn cancel_production(&self, building: u32, entry_id: u64, batch: bool) -> u64 {
        self.order(Order::CancelProduction {
            building: EntityId(building),
            entry_id,
            batch,
        })
    }
    fn research(&self, building: u32, tech: Tech) -> u64 {
        self.order(Order::Research {
            building: EntityId(building),
            tech: tech.into(),
        })
    }
    fn attack(&self, unit: u32, target: u32) -> u64 {
        self.order(Order::Attack {
            unit: EntityId(unit),
            target: EntityId(target),
        })
    }
    fn hunt(&self, units: Vec<u32>, animal: u32) -> u64 {
        self.order(Order::Hunt {
            units: many(units),
            animal: EntityId(animal),
        })
    }
    fn market_buy(&self, building: u32, resource: TradeResource) -> u64 {
        self.order(Order::MarketBuy {
            building: EntityId(building),
            resource: resource.into(),
        })
    }
    fn market_sell(&self, building: u32, resource: TradeResource) -> u64 {
        self.order(Order::MarketSell {
            building: EntityId(building),
            resource: resource.into(),
        })
    }
    fn market_trade(&self, building: u32, resource: TradeResource, buy: bool, lots: u32) -> u64 {
        self.order(Order::MarketTrade {
            building: EntityId(building),
            resource: resource.into(),
            buy,
            lots,
        })
    }

    #[pyo3(signature = (player, give=None, want=None, truce_seconds=0, stance=None))]
    fn offer_deal(
        &self,
        player: u16,
        give: Option<&DealClauses>,
        want: Option<&DealClauses>,
        truce_seconds: u32,
        stance: Option<&str>,
    ) -> PyResult<u64> {
        let terms = deals::proposal(give, want, truce_seconds, stance)?;
        Ok(self.order(deals::order(player, terms)))
    }
    fn accept_deal(&self, player: u16, offer: u32) -> u64 {
        self.order(deals::order(player, DealAction::Accept { offer }))
    }
    fn refuse_deal(&self, player: u16, offer: u32) -> u64 {
        self.order(deals::order(player, DealAction::Refuse { offer }))
    }
    fn withdraw_deal(&self, player: u16, offer: u32) -> u64 {
        self.order(deals::order(player, DealAction::Withdraw { offer }))
    }
    fn list_deal_seats(&self, player: u16) -> u64 {
        self.order(deals::order(player, DealAction::Seats))
    }

    #[pyo3(signature = (tile=None))]
    fn focus_view(&self, tile: Option<(i32, i32)>) {
        self.inner.focus_view(tile.map(|(x, y)| TileCoord::new(x, y)));
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }
    #[pyo3(signature = (*_args))]
    fn __exit__(&self, _args: &Bound<'_, pyo3::types::PyTuple>) {
        self.inner.shutdown();
    }
}

mod fleet;
pub use fleet::Fleet;

/// Joins the slot `slot_token` belongs to. `decision_hz` is how many decision
/// points per game second the bot gets (the game runs 20 ticks a second);
/// `view_padding` and `view_size` bound the map window the server describes.
#[pyfunction]
#[pyo3(signature = (url, slot_token, decision_hz=2.0, view_padding=28, view_size=128, fetch_terrain=true, orders_per_second=90))]
pub fn connect(
    py: Python<'_>,
    url: String,
    slot_token: String,
    decision_hz: f32,
    view_padding: i32,
    view_size: i32,
    fetch_terrain: bool,
    orders_per_second: usize,
) -> PyResult<Client> {
    let options = ConnectOptions {
        decision_hz,
        view: ViewPolicy::Follow {
            padding: view_padding,
            max_side: view_size,
        },
        fetch_terrain,
        orders_per_second: orders_per_second.max(1),
        ..ConnectOptions::default()
    };
    let rt = runtime()?;
    let client = py
        .allow_threads(move || rt.block_on(aoe_sdk::Client::connect(&url, &slot_token, options)))
        .map_err(error)?;
    Ok(Client {
        inner: Arc::new(client),
    })
}
