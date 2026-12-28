//! `World`: everything the slot knows, with the SDK's queries.
use crate::{
    enums::{BuildingKind, ResourceKind, UnitKind, Visibility},
    types::{Animal, Building, Economy, ResourceNode, Unit},
};
use aoe_sdk::{EntityId, TileCoord};
use pyo3::prelude::*;

/// An immutable snapshot taken at a decision point. Queries never block and
/// never see more than fog of war allows.
#[pyclass(frozen, module = "aoeworld")]
#[derive(Clone)]
pub struct World {
    pub inner: aoe_sdk::World,
}

fn units(list: Vec<aoe_sdk::Unit>) -> Vec<Unit> {
    list.into_iter().map(Unit::from).collect()
}

fn buildings(list: Vec<aoe_sdk::Building>) -> Vec<Building> {
    list.into_iter().map(Building::from).collect()
}

type Conquest = (u64, &'static str, u16, u16, u32, i32, i32);

#[pymethods]
impl World {
    /// The game clock, in simulation ticks.
    #[getter]
    fn tick(&self) -> u64 {
        self.inner.tick()
    }
    #[getter]
    fn tick_hz(&self) -> u32 {
        self.inner.tick_hz()
    }
    /// Game time in whole seconds.
    #[getter]
    fn seconds(&self) -> u64 {
        self.inner.seconds()
    }
    /// Map size in tiles, `(width, height)`.
    #[getter]
    fn map_size(&self) -> (i32, i32) {
        self.inner.map_size()
    }
    /// This slot's player id.
    #[getter]
    fn me(&self) -> Option<u16> {
        self.inner.me().map(|player| player.0)
    }
    #[getter]
    fn economy(&self) -> Option<Economy> {
        self.inner.economy().map(Economy::from)
    }
    #[pyo3(signature = (kind=None))]
    fn my_units(&self, kind: Option<UnitKind>) -> Vec<Unit> {
        units(self.inner.my_units(kind.map(Into::into)))
    }
    /// Own units of `kind` that are doing nothing.
    #[pyo3(signature = (kind=None))]
    fn idle_units(&self, kind: Option<UnitKind>) -> Vec<Unit> {
        units(self.inner.idle_units(kind.map(Into::into)))
    }
    /// Foreign units visible right now.
    fn visible_enemies(&self) -> Vec<Unit> {
        units(self.inner.visible_enemies())
    }
    fn unit(&self, id: u32) -> Option<Unit> {
        self.inner.unit(EntityId(id)).map(Unit::from)
    }
    /// Queued destinations in fixed-point subunits, including the active leg.
    fn move_queue(&self, unit:u32)->Vec<(i32,i32)> {
        self.inner.move_queue(EntityId(unit)).iter().map(|p|(p.x,p.y)).collect()
    }
    /// Own buildings, foundations included unless `complete_only`.
    #[pyo3(signature = (kind=None, complete_only=false))]
    fn my_buildings(&self, kind: Option<BuildingKind>, complete_only: bool) -> Vec<Building> {
        let kind = kind.map(Into::into);
        buildings(if complete_only {
            self.inner.my_complete_buildings(kind)
        } else {
            self.inner.my_buildings(kind)
        })
    }
    /// Foreign buildings seen so far (remembered; `visible` says if in sight).
    fn known_enemy_buildings(&self) -> Vec<Building> {
        buildings(self.inner.known_enemy_buildings())
    }
    fn building(&self, id: u32) -> Option<Building> {
        self.inner.building(EntityId(id)).map(Building::from)
    }
    /// (King id, capital id or None, exile tick or None).
    #[getter]
    fn king(&self) -> Option<(u32, Option<u32>, Option<u64>)> {
        use aoe_sdk::CrownState;
        Some(match self.inner.king()? {
            CrownState::Seated { king, capital } => (king.0, Some(capital.0), None),
            CrownState::Away { king, exile_at } => (king.0, None, Some(exile_at)),
        })
    }

    /// Own, finished Town Centers and Castles.
    fn domain_seats(&self) -> Vec<Building> {
        self.inner.domain_seats().map(Building::from).collect()
    }

    /// Recent (reference tick, event, winner, loser, subject, x, y) records.
    fn conquests(&self) -> Vec<Conquest> {
        use aoe_sdk::ConquestKind::*;
        self.inner
            .conquests()
            .map(|event| {
                let kind = match event.kind {
                    SeatCaptured => "seat_captured",
                    ManagerKilled => "manager_killed",
                    KingKilled => "king_killed",
                    KingdomTaken => "kingdom_taken",
                };
                (
                    event.tick,
                    kind,
                    event.winner.0,
                    event.loser.0,
                    event.entity.0,
                    event.at.x,
                    event.at.y,
                )
            })
            .collect()
    }

    fn town_center(&self) -> Option<Building> {
        self.inner.town_center().map(Building::from)
    }
    /// Own foundations that are not finished yet.
    fn unfinished_buildings(&self) -> Vec<Building> {
        buildings(self.inner.unfinished_buildings())
    }
    /// Wild and owned animals in sight.
    fn animals(&self) -> Vec<Animal> {
        self.inner.animals().into_iter().map(Animal::from).collect()
    }
    /// Explored resource nodes that still hold something.
    #[pyo3(signature = (kind=None))]
    fn resources(&self, kind: Option<ResourceKind>) -> Vec<ResourceNode> {
        self.inner
            .resources(kind.map(Into::into))
            .into_iter()
            .map(ResourceNode::from)
            .collect()
    }
    /// The explored node of `kind` nearest to tile `(x, y)`.
    fn nearest_resource(&self, kind: ResourceKind, x: i32, y: i32) -> Option<ResourceNode> {
        self.inner
            .nearest_resource(kind.into(), TileCoord::new(x, y))
            .map(ResourceNode::from)
    }
    fn visibility(&self, x: i32, y: i32) -> Visibility {
        self.inner.visibility(TileCoord::new(x, y)).into()
    }
    /// Map chunks (32x32 tiles) the SDK has read so far, for diagnostics.
    #[getter]
    fn loaded_chunks(&self) -> usize {
        self.inner.loaded_chunks()
    }
    /// Whether ground units can stand on the tile; `None` until its map chunk loaded.
    fn find_bridge_site(&self, x: i32, y: i32, tx: i32, ty: i32) -> Option<((i32, i32), (i32, i32))> {
        self.inner.find_bridge_site(TileCoord::new(x, y), TileCoord::new(tx, ty))
            .map(|(a, b)| ((a.x, a.y), (b.x, b.y)))
    }
    fn passable(&self, x: i32, y: i32) -> Option<bool> {
        self.inner.passable(TileCoord::new(x, y))
    }
    /// Whether this tile has enough exact land data to be a route endpoint.
    fn land_known(&self, x: i32, y: i32) -> bool {
        self.inner.land_known(TileCoord::new(x, y))
    }

    /// A bounded route over explored public land; unknown or disconnected returns None.
    fn land_route(&self, x: i32, y: i32, tx: i32, ty: i32) -> Option<Vec<(i32, i32)>> {
        self.inner.land_route(TileCoord::new(x, y), TileCoord::new(tx, ty))
            .map(|path| path.into_iter().map(|tile| (tile.x, tile.y)).collect())
    }
    /// An explored reachable frontier toward a goal, without crossing unknown water.
    fn land_frontier(&self, x: i32, y: i32, tx: i32, ty: i32) -> Option<(i32, i32)> {
        self.inner.land_frontier(TileCoord::new(x, y), TileCoord::new(tx, ty))
            .map(|tile| (tile.x, tile.y))
    }
    /// A top-left tile for a new building near `(x, y)`: explored, walkable,
    /// clear of resources and buildings, with `gap` free tiles around it.
    /// Top-left tiles in `avoid` (sites the server refused) are never returned.
    #[pyo3(signature = (kind, x, y, max_radius=24, gap=1, avoid=None))]
    fn find_build_site(
        &self,
        kind: BuildingKind,
        x: i32,
        y: i32,
        max_radius: i32,
        gap: i32,
        avoid: Option<Vec<(i32, i32)>>,
    ) -> Option<(i32, i32)> {
        let avoid: Vec<TileCoord> = avoid
            .unwrap_or_default()
            .into_iter()
            .map(|(x, y)| TileCoord::new(x, y))
            .collect();
        self.inner
            .find_build_site(kind.into(), TileCoord::new(x, y), max_radius, gap, &avoid)
            .map(|tile| (tile.x, tile.y))
    }

    fn met_realms(&self) -> Vec<u16> {
        self.inner.met_realms().iter().map(|p| p.0).collect()
    }
    fn deals(&self) -> Vec<crate::deals::OpenDeal> {
        self.inner
            .diplomacy()
            .into_iter()
            .flat_map(|v| &v.offers)
            .map(Into::into)
            .collect()
    }
    fn listed_seats(&self) -> Option<(u16, Vec<crate::deals::DealSeat>)> {
        let list = self.inner.diplomacy()?.seats_listed.as_ref()?;
        Some((list.player.0, list.seats.iter().map(Into::into).collect()))
    }
    fn truce_seconds(&self, player: u16) -> u32 {
        self.inner
            .diplomacy()
            .map_or(0, |v| v.truce_seconds(aoe_sdk::PlayerId(player)))
    }
    fn deal_events(&self) -> Vec<(u64, u16, u16, u32, &'static str)> {
        use aoe_sdk::{DealOutcome::*, DiplomacyMessage, DiplomacyNotice};
        let Some(view) = self.inner.diplomacy() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for entry in &view.log {
            let DiplomacyMessage::Notice(DiplomacyNotice::Deal { offer, outcome }) = entry.message
            else {
                continue;
            };
            let name = match outcome {
                Offered => "offered",
                Countered => "countered",
                Accepted => "accepted",
                Refused => "refused",
                Withdrawn => "withdrawn",
                Expired => "expired",
                Invalidated => "invalidated",
            };
            events.push((entry.id, entry.from.0, entry.to.0, offer, name));
        }
        events
    }

    fn __repr__(&self) -> String {
        format!(
            "World(tick={}, me={:?}, units={}, buildings={})",
            self.inner.tick(),
            self.inner.me().map(|p| p.0),
            self.inner.my_units(None).len(),
            self.inner.my_buildings(None).len()
        )
    }
}
