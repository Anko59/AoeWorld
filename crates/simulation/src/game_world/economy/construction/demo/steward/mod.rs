//! Repeatable local captures for clearing outlines and a depleted fishery.
use super::kingdom::{coastal_world, kingdom_building, kingdom_position};
use crate::{BuildingKind, EconomyError, GameWorld, Stockpile, Terrain, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, ObjectKind, ResourceKind, ResourceNode};

const OWNER: PlayerId = PlayerId(0);

impl GameWorld {
    /// A forest extends beyond the nominal walking radius and encloses two
    /// small clearings. The Town Center's Steward is already entering.
    pub fn steward_clearings_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let mut world = coastal_world(seed)?;
        world.set_fog_disabled(true);
        let town = TileCoord::new(40, 20);
        let center = kingdom_building(&mut world, BuildingKind::TownCenter, town)?;
        let Terrain::Map { generator, overlay } = &mut world.terrain else {
            return Err(EconomyError::InvalidFootprint);
        };
        // One contiguous patch starts within walking reach, then widens
        // around two four-by-four gaps past the radius.
        let square = TileRect::from_xywh(34, 109, 13, 30);
        let holes = [
            TileRect::from_xywh(35, 128, 4, 4),
            TileRect::from_xywh(41, 133, 4, 4),
        ];
        for y in square.min.y..square.max.y {
            for x in square.min.x..square.max.x {
                let tile = TileCoord::new(x, y);
                if holes.iter().any(|hole| hole.contains(tile)) {
                    continue;
                }
                let tree = ResourceNode::starting(tile, ResourceKind::Wood)
                    .ok_or(EconomyError::InvalidResource)?;
                // Natural objects keep their own identity.
                let _ = overlay.insert_starting_resource(generator, tree);
            }
        }
        world.collision_closed(square);
        let steward = world.spawn_kind(
            OWNER,
            UnitKind::Steward,
            kingdom_position(TileCoord::new(town.x - 1, town.y))?,
        )?;
        world.issue_garrison(OWNER, steward, center)?;
        let scout = world.spawn_kind(
            OWNER,
            UnitKind::Scout,
            kingdom_position(TileCoord::new(31, 131))?,
        )?;
        Ok((world, scout))
    }

    /// The natural fish have gone. One paid trap has its last two food left,
    /// two ships are idle and a completed Dock can receive the catch.
    pub fn steward_spent_fishery_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let mut world = coastal_world(seed)?;
        world.config.tick_hz = 1;
        world.set_fog_disabled(true);
        let shore = (24..world.config.width_tiles - 16)
            .find_map(|x| {
                let at = TileCoord::new(x, 58);
                world
                    .validate_building_placement(OWNER, BuildingKind::Dock, at)
                    .is_ok()
                    .then_some(at)
            })
            .ok_or(EconomyError::InvalidFootprint)?;
        let town = TileCoord::new(shore.x - 12, 61);
        let center = kingdom_building(&mut world, BuildingKind::TownCenter, town)?;
        kingdom_building(&mut world, BuildingKind::Dock, shore)?;
        world
            .economy
            .players
            .get_mut(&OWNER)
            .ok_or(EconomyError::NotOwner)?
            .stockpile = Stockpile {
            food: 0,
            wood: 1800,
            gold: 5000,
            stone: 5000,
        };
        let Terrain::Map { generator, .. } = &world.terrain else {
            return Err(EconomyError::InvalidFootprint);
        };
        let side = (world.config.width_tiles + CHUNK_TILES - 1).div_euclid(CHUNK_TILES);
        let mut shoals = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let nodes = generator
                    .chunk_resource_nodes((x, y))
                    .map_err(|_| EconomyError::InvalidResource)?;
                shoals.extend(
                    nodes.into_iter().filter(|n| {
                        matches!(n.object, ObjectKind::ShoreFish | ObjectKind::DeepFish)
                    }),
                );
            }
        }
        for node in shoals {
            world
                .deplete_resource(node.id, node.initial_amount)
                .map_err(|_| EconomyError::InvalidResource)?;
        }
        let trap_at = TileCoord::new(shore.x + 5, shore.y + 1);
        let trap = kingdom_building(&mut world, BuildingKind::FishTrap, trap_at)?;
        world
            .building_mut(trap)
            .ok_or(EconomyError::UnknownEntity)?
            .food_remaining = Some(2);
        let mut ships = (0..3).map(|i| {
            world
                .spawn_kind(
                    OWNER,
                    UnitKind::FishingShip,
                    kingdom_position(TileCoord::new(trap_at.x + 1, trap_at.y + 2 * i))?,
                )
                .map_err(EconomyError::from)
        });
        let Some(primary) = ships.next().transpose()? else {
            return Err(EconomyError::Capacity);
        };
        for ship in ships {
            ship?;
        }
        world.issue_farm(OWNER, primary, trap)?;
        let steward = world.spawn_kind(
            OWNER,
            UnitKind::Steward,
            kingdom_position(TileCoord::new(town.x - 1, town.y))?,
        )?;
        world.issue_garrison(OWNER, steward, center)?;
        Ok((world, primary))
    }
}
