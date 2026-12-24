//! The SDK's fog-filtered `World` as a `View`, mirroring
//! `crates/sdk-python/src/world.rs`.
use aoe_sdk::{BuildingKind, ResourceKind, TileCoord, Visibility, World};

use crate::view::{Animal, Building, Economy, Node, Tile, Unit, View};

fn coord(tile: Tile) -> TileCoord {
    TileCoord::new(tile.0, tile.1)
}

fn tile(coord: TileCoord) -> Tile {
    (coord.x, coord.y)
}

/// One unit per SDK view call, independent of how much the query returns.
/// Private computation is measured separately by the decision probe.
pub const QUERY_LIMIT: u32 = 1_000_000;

/// Cancellation payload handled by the stepped seat's unwind boundary.
#[derive(Debug)]
pub struct QueryLimitExceeded;

pub struct DecisionView<'a> {
    world: &'a World,
    remaining: std::cell::Cell<u32>,
}

impl<'a> DecisionView<'a> {
    pub fn new(world: &'a World) -> Self {
        Self {
            world,
            remaining: std::cell::Cell::new(QUERY_LIMIT),
        }
    }
}

trait Access {
    fn query(&self) -> &World;
}

impl Access for World {
    fn query(&self) -> &World {
        self
    }
}

impl Access for DecisionView<'_> {
    fn query(&self) -> &World {
        // View methods return ordinary values. Cancel the entire decision
        // before the excess query without invoking the process panic hook.
        let Some(left) = self.remaining.get().checked_sub(1) else {
            std::panic::resume_unwind(Box::new(QueryLimitExceeded));
        };
        self.remaining.set(left);
        self.world
    }
}

impl<T: Access> View for T {
    fn tick(&self) -> u64 {
        World::tick(self.query())
    }
    fn tick_hz(&self) -> u32 {
        World::tick_hz(self.query())
    }
    fn map_size(&self) -> (i32, i32) {
        World::map_size(self.query())
    }
    fn me(&self) -> Option<u16> {
        World::me(self.query()).map(|player| player.0)
    }
    fn civilisation(&self) -> Option<&aoe_sdk::rules::Civilisation> {
        World::civilisation(self.query())
    }
    fn primary_unit_id(&self) -> Option<u32> {
        Some(World::primary_unit_id(self.query()).0)
    }
    fn economy(&self) -> Option<Economy> {
        World::economy(self.query()).map(Economy::from)
    }
    fn diplomacy(&self) -> Option<&aoe_sdk::DiplomacyView> {
        World::diplomacy(self.query())
    }
    fn relics(&self) -> Option<&aoe_sdk::RelicView> {
        World::relics(self.query())
    }
    fn my_units(&self) -> Vec<Unit> {
        World::my_units(self.query(), None)
            .into_iter()
            .map(Unit::from)
            .collect()
    }
    fn my_buildings(&self) -> Vec<Building> {
        World::my_buildings(self.query(), None)
            .into_iter()
            .map(Building::from)
            .collect()
    }
    fn visible_enemies(&self) -> Vec<Unit> {
        World::visible_enemies(self.query())
            .into_iter()
            .map(Unit::from)
            .collect()
    }
    fn visible_neutrals(&self) -> Vec<Unit> {
        World::visible_neutrals(self.query())
            .into_iter()
            .map(Unit::from)
            .collect()
    }
    fn known_enemy_buildings(&self) -> Vec<Building> {
        World::known_enemy_buildings(self.query())
            .into_iter()
            .map(Building::from)
            .collect()
    }
    fn town_center(&self) -> Option<Building> {
        World::town_center(self.query()).map(Building::from)
    }
    fn animals(&self) -> Vec<Animal> {
        World::animals(self.query())
            .into_iter()
            .map(Animal::from)
            .collect()
    }
    fn resources(&self, kind: ResourceKind) -> Vec<Node> {
        World::resources(self.query(), Some(kind))
            .into_iter()
            .map(Node::from)
            .collect()
    }
    fn resources_in(&self, kind: ResourceKind, min: Tile, max: Tile) -> Vec<Node> {
        let area = aoe_sdk::TileRect::new(coord(min), TileCoord::new(max.0 + 1, max.1 + 1));
        World::resources_in(self.query(), Some(kind), area)
            .into_iter()
            .map(Node::from)
            .collect()
    }
    fn visibility(&self, at: Tile) -> Visibility {
        World::visibility(self.query(), coord(at))
    }
    fn passable(&self, at: Tile) -> Option<bool> {
        World::passable(self.query(), coord(at))
    }
    fn known_water(&self, at: Tile) -> bool {
        World::known_water(self.query(), coord(at))
    }
    fn water_obstacles(&self) -> Vec<aoe_sdk::TileRect> {
        World::water_obstacles(self.query()).collect()
    }
    fn land_known(&self, at: Tile) -> bool {
        World::land_known(self.query(), coord(at))
    }
    fn land_revision(&self) -> u64 {
        World::land_revision(self.query())
    }
    fn land_reachable(&self, from: Tile, to: Tile) -> bool {
        World::land_reachable(self.query(), coord(from), coord(to))
    }
    fn land_route(&self, from: Tile, to: Tile) -> Option<Vec<Tile>> {
        World::land_route(self.query(), coord(from), coord(to))
            .map(|path| path.into_iter().map(tile).collect())
    }
    fn land_frontier(&self, from: Tile, to: Tile) -> Option<Tile> {
        World::land_frontier(self.query(), coord(from), coord(to)).map(tile)
    }
    fn find_build_site(
        &self,
        kind: BuildingKind,
        near: Tile,
        max_radius: i32,
        gap: i32,
        avoid: &[Tile],
    ) -> Option<Tile> {
        let avoid: Vec<_> = avoid.iter().map(|&tile| coord(tile)).collect();
        World::find_build_site(self.query(), kind, coord(near), max_radius, gap, &avoid).map(tile)
    }
    fn find_bridge_site(&self, from: Tile, to: Tile) -> Option<(Tile, Tile)> {
        World::find_bridge_site(self.query(), coord(from), coord(to))
            .map(|(a, b)| (tile(a), tile(b)))
    }
    fn closed_grounds(&self, stand: &[Tile]) -> Vec<Vec<Tile>> {
        let stand: Vec<_> = stand.iter().map(|&at| coord(at)).collect();
        World::closed_grounds(self.query(), &stand)
            .into_iter()
            .map(|ground| ground.into_iter().map(tile).collect())
            .collect()
    }
    fn way_out(
        &self,
        places: &[(Tile, u32)],
        price: &dyn Fn(BuildingKind) -> Option<u32>,
    ) -> Option<(usize, u32)> {
        let places: Vec<_> = places
            .iter()
            .map(|&(at, worth)| (coord(at), worth))
            .collect();
        World::way_out(self.query(), &places, price)
            .map(|(number, building, _)| (number, building.0))
    }
}
