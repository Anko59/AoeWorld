//! One deterministic map/command fixture for tests, profiling and local filming.
use crate::game_world::Terrain;
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{
    EntityId, Formation, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition,
};
use aoe_map::*;
use std::sync::Arc;
#[cfg(feature = "bench-fixtures")]
mod measurement;
mod pages;
#[cfg(feature = "bench-fixtures")]
pub use measurement::{
    measurement_starting_kit, measurement_tower, measurement_world, reset_measurement_actors,
};
#[cfg(test)]
pub(crate) use pages::FLAT_SEED;
pub(crate) use pages::flat_fixture;
#[cfg(test)]
pub(crate) use pages::flat_fixture_seeded;

mod bridges;
mod environment;
pub(crate) use environment::trees;
use environment::{at, base, block, mixed};

pub struct Fixture {
    pub world: GameWorld,
    pub primary: EntityId,
    pub package: MapPackage,
    pub elevation: Vec<ElevationPage>,
    pub water: Vec<WaterPage>,
    pub vegetation: Vec<PotentialBiomePage>,
    pub hydrology: Option<HydrologyEvidencePage>,
    pub cover: Option<ModernLandCoverPage>,
    pub ids: Vec<EntityId>,
    pub commands: Vec<Command>,
}

#[derive(Debug)]
pub enum Command {
    Group(Vec<EntityId>, WorldPosition),
    Move(EntityId, WorldPosition),
    Captain(EntityId, WorldPosition),
}

impl Fixture {
    /// Bind constructor geometry, page evidence, actors and commands without
    /// depending on the engine's changing internal canonical state format.
    pub fn fingerprint(&self) -> String {
        let mut hash = blake3::Hasher::new();
        for bytes in [
            include_bytes!("mod.rs").as_slice(),
            include_bytes!("environment.rs").as_slice(),
            include_bytes!("pages.rs").as_slice(),
            include_bytes!("bridges.rs").as_slice(),
            self.package.content_hash.as_slice(),
        ] {
            hash.update(bytes);
        }
        hash.update(
            format!(
                "{:?}{:?}{:?}{:?}{:?}",
                self.elevation, self.water, self.vegetation, self.hydrology, self.cover
            )
            .as_bytes(),
        );
        hash.update(format!("{:?}{:?}", self.primary, self.commands).as_bytes());
        for u in self.world.units() {
            hash.update(format!("{:?}{:?}{:?}{:?}", u.id, u.player, u.kind, u.position).as_bytes());
        }
        hash.finalize().to_hex().to_string()
    }

    /// Observation starts before this call, including admission and Captain cadence.
    pub fn issue(&mut self) {
        for command in &self.commands {
            match command {
                Command::Group(ids, goal) => {
                    self.world
                        .issue_formation_move(
                            PlayerId(0),
                            ids,
                            Formation::Line,
                            *goal,
                            false,
                            false,
                        )
                        .unwrap();
                }
                Command::Move(id, goal) => {
                    self.world.issue_move(*id, *goal).unwrap();
                }
                Command::Captain(id, goal) => {
                    // Every follower was adopted at spawn: all ids but the Captain.
                    assert_eq!(
                        self.world.captain_status(*id).unwrap().army_size,
                        u16::try_from(self.ids.len() - 1).unwrap()
                    );
                    self.world.issue_move(*id, *goal).unwrap();
                }
            }
        }
    }

    fn group(&mut self, x: i32, y: i32, count: usize, goal: WorldPosition) {
        let ids = mixed(&mut self.world, x, y, count);
        self.ids.extend_from_slice(&ids);
        self.commands.push(Command::Group(ids, goal));
    }

    /// A Captain at `captain` adopts a 100-soldier block at `block_at`, then
    /// receives an ordinary move order toward `goal`.
    fn captain_army(&mut self, captain: (i32, i32), block_at: (i32, i32), goal: WorldPosition) {
        let mut ids = block(&mut self.world, block_at.0, block_at.1, 100);
        let captain = self
            .world
            .spawn_kind(PlayerId(0), UnitKind::Captain, at(captain.0, captain.1))
            .unwrap();
        ids.push(captain);
        self.ids.extend(ids);
        self.commands.push(Command::Captain(captain, goal));
    }

    /// A completed single-lane bridge, opened for collision and navigation.
    fn bridge(&mut self, from: TileCoord, to: TileCoord) {
        let span = aoe_core::BridgeSpan::new(from, to).unwrap();
        self.world
            .insert_building_shape(
                PlayerId(0),
                BuildingKind::Bridge,
                span.footprint(),
                true,
                Some(span),
            )
            .unwrap();
        if let Terrain::Map { overlay, .. } = &mut self.world.terrain {
            overlay.add_bridge(span).unwrap();
        }
        for tile in span.tiles() {
            self.world.economy.blocked_tiles.remove(&tile);
        }
        self.world.collision_opened(span.footprint());
    }

    fn move_unit(&mut self, kind: UnitKind, from: WorldPosition, to: WorldPosition) {
        let id = self.world.spawn_kind(PlayerId(0), kind, from).unwrap();
        self.ids.push(id);
        self.commands.push(Command::Move(id, to));
    }
}

fn forest_wall(f: &mut Fixture, gap: i32) {
    let side = f.world.config.height_tiles;
    let (top, bottom) = (150 - gap / 2, 150 - gap / 2 + gap);
    trees(&mut f.world, TileRect::from_xywh(148, 0, 2, top - 40));
    trees(&mut f.world, TileRect::from_xywh(135, top - 40, 15, 40));
    trees(&mut f.world, TileRect::from_xywh(135, bottom, 15, 40));
    trees(
        &mut f.world,
        TileRect::from_xywh(148, bottom + 40, 2, side - bottom - 40),
    );
}

/// A wall `depth` tiles thick at `x`, across the whole map but for a gate of
/// three tiles at y = 99..102, on the line the armies march along (y = 100).
fn gate_wall(f: &mut Fixture, x: i32, depth: i32) {
    let side = f.world.config.height_tiles;
    trees(&mut f.world, TileRect::from_xywh(x, 0, depth, 99));
    trees(&mut f.world, TileRect::from_xywh(x, 102, depth, side - 102));
}

/// Scattered two-tile clumps of trees in open country from x = 60 to 280: one
/// clump per six-tile cell at a hashed place, as in a real wood with clearings.
fn woods(f: &mut Fixture) {
    for cx in 10..47_i32 {
        for cy in 0..40_i32 {
            let h = (cx.wrapping_mul(73_856_093) ^ cy.wrapping_mul(19_349_663)) as u32;
            let (dx, dy) = ((h >> 4) % 4, (h >> 12) % 4);
            trees(
                &mut f.world,
                TileRect::from_xywh(cx * 6 + dx as i32, cy * 6 + dy as i32, 2, 2),
            );
        }
    }
}

/// No warm-up or commands are hidden inside fixture construction.
pub fn build(name: &str) -> Fixture {
    let mut f = lay_out(name);
    // The armies march on a full store: unfed soldiers desert.
    for player in [PlayerId(0), PlayerId(1)] {
        f.world.provision(player, aoe_core::FOOD_SPOIL_FLOOR);
    }
    f
}

fn lay_out(name: &str) -> Fixture {
    let mut f = base(name);
    if f.build_bridges(name) {
        f.primary = f
            .commands
            .iter()
            .find_map(|c| match c {
                Command::Captain(id, _) => Some(*id),
                _ => None,
            })
            .unwrap_or_else(|| f.ids.first().copied().unwrap_or(EntityId(0)));
        return f;
    }
    match name {
        "river" => f.group(35, 43, 40, at(145, 48)),
        "forest" => {
            trees(&mut f.world, TileRect::from_xywh(75, 15, 12, 31));
            trees(&mut f.world, TileRect::from_xywh(75, 52, 12, 55));
            f.group(35, 43, 40, at(135, 48));
        }
        "town" => {
            for x in [68, 82, 96] {
                for y in [24, 40, 56, 72] {
                    for (kind, dx, dy, complete) in [
                        (BuildingKind::Barracks, 0, 0, true),
                        (BuildingKind::House, 4, 0, false),
                        (BuildingKind::Farm, 0, 4, true),
                    ] {
                        let r = kind.rules();
                        let building = f
                            .world
                            .insert_building(
                                PlayerId(0),
                                kind,
                                TileRect::from_xywh(x + dx, y + dy, r.side, r.depth),
                                complete,
                            )
                            .unwrap();
                        if !complete {
                            // The march begins after the houses have become obstacles.
                            f.world.start_foundation(building).unwrap();
                        }
                    }
                }
            }
            f.group(30, 43, 40, at(145, 48));
        }
        "crossing" => {
            trees(&mut f.world, TileRect::from_xywh(65, 10, 30, 20));
            trees(&mut f.world, TileRect::from_xywh(65, 80, 30, 20));
            f.group(35, 43, 40, at(125, 50));
            f.group(115, 43, 40, at(30, 50));
        }
        "long" => {
            for (x, y) in [(310, 65), (600, 95), (850, 50)] {
                trees(&mut f.world, TileRect::from_xywh(x, y, 45, 24));
            }
            f.ids = mixed(&mut f.world, 35, 90, 99);
            let captain = f
                .world
                .spawn_kind(PlayerId(0), UnitKind::Captain, at(52, 106))
                .unwrap();
            f.ids.push(captain);
            f.commands.push(Command::Captain(captain, at(1045, 100)));
        }
        // Wall-to-wall forest at x = 135..150 near the only way through, thin
        // beyond it: `gap` open tiles at y = 150.
        "army-forest" => forest_wall(&mut f, 5),
        "army-pass" => forest_wall(&mut f, 1),
        "army-woods" => woods(&mut f),
        "army-gate-1" => gate_wall(&mut f, 150, 1),
        "army-gate-4" => gate_wall(&mut f, 151, 4),
        "bridge" => {
            f.bridge(TileCoord::new(83, 65), TileCoord::new(92, 71));
            f.move_unit(UnitKind::Villager, at(80, 63), at(95, 73));
            f.move_unit(UnitKind::Villager, at(95, 73), at(80, 63));
        }
        // A Captain's 100 followers (fixture-scale, one-tile block spacing).
        "captain-river" => f.captain_army((26, 43), (30, 38), at(145, 48)),
        "captain-forest" => {
            trees(&mut f.world, TileRect::from_xywh(75, 15, 12, 31));
            trees(&mut f.world, TileRect::from_xywh(75, 52, 12, 55));
            f.captain_army((26, 43), (30, 38), at(135, 48));
        }
        // The Captain stands on the east bank, the followers on the west bank.
        "captain-far-bank" => f.captain_army((96, 43), (74, 38), at(150, 48)),
        "siege" => {
            let foundation = f
                .world
                .insert_building(
                    PlayerId(0),
                    BuildingKind::Barracks,
                    TileRect::from_xywh(60, 48, 3, 3),
                    false,
                )
                .unwrap();
            f.world.start_foundation(foundation).unwrap();
            f.move_unit(UnitKind::Mangonel, at(40, 49), at(85, 49));
        }
        "gap" => {
            trees(&mut f.world, TileRect::from_xywh(40, 49, 30, 1));
            trees(&mut f.world, TileRect::from_xywh(40, 51, 30, 1));
            f.move_unit(UnitKind::Villager, at(43, 50), at(66, 50));
            f.move_unit(UnitKind::Villager, at(66, 50), at(43, 50));
        }
        _ => panic!("unknown fixture {name}"),
    }
    f.primary = f
        .commands
        .iter()
        .find_map(|c| match c {
            Command::Captain(id, _) => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| f.ids.first().copied().unwrap_or(EntityId(0)));
    f
}
