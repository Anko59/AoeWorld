//! Small real-time encounter for observing the combat statistics HUD.
use crate::GameplayService;
use aoe_core::{CombatStance, PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_simulation::{EconomyError, GameWorld, UnitKind};

impl GameplayService {
    pub(crate) fn combat_statistics_demo(seed: Seed) -> Result<Self, EconomyError> {
        let own = PlayerId(0);
        let foe = PlayerId(1);
        let config =
            WorldConfig::new(128, 128, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        let mut world = GameWorld::new(config)?;
        world.set_fog_disabled(true);
        let position = |x, y| {
            WorldPosition::from_tile_center(TileCoord::new(x, y))
                .map_err(|_| EconomyError::InvalidFootprint)
        };
        let paladin = world.spawn_kind(own, UnitKind::Paladin, position(63, 64)?)?;
        world.spawn_kind(own, UnitKind::General, position(60, 64)?)?;
        let mut enemies = Vec::new();
        for (x, y) in [(65, 64), (66, 62), (66, 63), (66, 65), (66, 66)] {
            enemies.push(world.spawn_kind(foe, UnitKind::Militia, position(x, y)?)?);
        }
        world.issue_stance(foe, &enemies, CombatStance::StandGround)?;
        world.issue_attack(own, paladin, enemies[0])?;
        for enemy in enemies {
            world.issue_attack(foe, enemy, paladin)?;
        }
        let service = Self::from_world(world, paladin, None, None);
        service.set_paused(true);
        Ok(service)
    }
}
