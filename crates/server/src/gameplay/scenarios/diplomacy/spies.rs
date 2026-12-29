//! Two villages after a border fight. Keep the game paused so the viewer
//! can inspect the crew and order the Castle before the other King sets off.
use super::*;
use aoe_core::{TileCoord, WorldConfig, WorldPosition};
use aoe_simulation::{Age, BuildingKind, DiplomaticStance, LateGameSeat, UnitKind};

impl GameplayService {
    pub(crate) fn spies_demo(seed: Seed) -> Result<Self, EconomyError> {
        let mut config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        config.tick_hz = 4;
        let mut world = GameWorld::new(config)?;
        let (us, them) = (PlayerId(0), PlayerId(1));
        let home = TileCoord::new(96, 128);
        let ours = world.initialize_village(us, home)?;
        let theirs = world.initialize_village(them, TileCoord::new(176, 128))?;
        world.seed_late_game(
            us,
            home,
            &LateGameSeat {
                age: Age::Imperial,
                buildings: vec![
                    (BuildingKind::Castle, 1),
                    (BuildingKind::Stable, 1),
                    (BuildingKind::House, 4),
                ],
                radius: 16,
                stockpile: 5000,
                ..Default::default()
            },
        )?;
        let at = |x, y| {
            WorldPosition::from_tile_center(TileCoord::new(x, y))
                .map_err(|_| EconomyError::InvalidFootprint)
        };
        let stable = world
            .player_buildings_of(us, BuildingKind::Stable)
            .next()
            .ok_or(EconomyError::UnknownEntity)?
            .id;
        world.issue_train(us, stable, UnitKind::Ranger)?;
        // Fight in sight of the town so the Ranger has a recorded objective under fog.
        let town = world
            .player_buildings_of(them, BuildingKind::TownCenter)
            .next()
            .ok_or(EconomyError::UnknownEntity)?
            .footprint
            .min;
        let invader = world.spawn_kind(us, UnitKind::Archer, at(town.x - 2, town.y + 1)?)?;
        let defender = world.spawn_militia(them, at(town.x - 3, town.y + 1)?)?;
        world.introduce(us, them);
        world.declare_stance(us, them, DiplomaticStance::Enemy)?;
        world.issue_attack(us, invader, defender)?;
        for _ in 0..125 * config.tick_hz {
            world.advance();
        }
        let Some((king, Some(town))) = world.king(them) else {
            return Err(EconomyError::UnknownEntity);
        };
        world.issue_ungarrison(them, town, Some(king))?;
        world.issue_move(king, at(214, 178)?)?;
        Ok(Self::diplomacy_scene(world, [ours, theirs], false))
    }
}
