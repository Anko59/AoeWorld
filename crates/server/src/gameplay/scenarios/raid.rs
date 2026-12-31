use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_simulation::{
    BuildingKind, EconomyError, STAGE_VERSION, StageBuilding, StageList, UnitKind,
};

use super::{GameWorld, GameplayService, Seed};
use crate::gameplay::SlotSetup;

impl GameplayService {
    /// Two raiders are already on the way to a worker. Eight defenders are
    /// enough to retaliate if they win, and below the normal attack threshold.
    pub(crate) fn ai_raid_demo(seed: Seed) -> Result<Self, EconomyError> {
        let config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        let mut world = GameWorld::new(config)?;
        let human = PlayerId(0);
        let ai = PlayerId(1);
        let host = world.initialize_village(human, TileCoord::new(151, 101))?;
        let defender = world.initialize_village(ai, TileCoord::new(125, 101))?;
        let stage = StageList {
            version: STAGE_VERSION,
            tick: 0,
            resources: None,
            players: Vec::new(),
            buildings: vec![
                StageBuilding {
                    player: ai,
                    kind: BuildingKind::WatchTower,
                    footprint: TileRect::from_xywh(133, 107, 1, 1),
                },
                StageBuilding {
                    player: ai,
                    kind: BuildingKind::Outpost,
                    footprint: TileRect::from_xywh(143, 112, 1, 1),
                },
            ],
            units: Vec::new(),
            civilisations: None,
        };
        if world.apply_stage_list(&stage).buildings_skipped > 0 {
            return Err(EconomyError::InvalidFootprint);
        }
        let worker = spawn(&mut world, ai, UnitKind::Villager, 130, 103)?;
        let archer = spawn(&mut world, human, UnitKind::Archer, 134, 103)?;
        let militia = spawn(&mut world, human, UnitKind::Militia, 133, 105)?;
        // Keep the fight in the player's view after the raiders fall.
        spawn(&mut world, human, UnitKind::Villager, 130, 106)?;
        for index in 0..8 {
            let kind = if index < 4 {
                UnitKind::Spearman
            } else {
                UnitKind::Archer
            };
            spawn(&mut world, ai, kind, 121 + index % 2, 98 + index / 2)?;
        }
        world.advance();
        world.issue_move(host, at(175, 101)?)?;
        world.issue_attack(human, archer, worker)?;
        world.issue_attack(human, militia, worker)?;
        let service = Self::from_named_world_slots(
            world,
            vec![
                SlotSetup {
                    player: human,
                    primary_unit_id: host,
                    human: true,
                },
                SlotSetup {
                    player: ai,
                    primary_unit_id: defender,
                    human: false,
                },
            ],
            None,
            None,
            [(ai, "Lyon".to_owned())].into(),
        );
        service.set_paused(true);
        Ok(service)
    }
}

fn spawn(
    world: &mut GameWorld,
    player: PlayerId,
    kind: UnitKind,
    x: i32,
    y: i32,
) -> Result<EntityId, EconomyError> {
    world
        .spawn_kind(player, kind, at(x, y)?)
        .map_err(EconomyError::from)
}

fn at(x: i32, y: i32) -> Result<WorldPosition, EconomyError> {
    WorldPosition::from_tile_center(TileCoord::new(x, y))
        .map_err(|_| EconomyError::InvalidFootprint)
}
