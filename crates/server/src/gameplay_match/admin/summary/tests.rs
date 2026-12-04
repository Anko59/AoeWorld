use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

#[test]
fn a_unit_carrying_resources_contributes_to_gathering_activity() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let worker = world
        .spawn_kind(
            PlayerId(0),
            UnitKind::Villager,
            WorldPosition::from_tile_center(TileCoord::new(110, 100)).unwrap(),
        )
        .unwrap();
    let mut unit = world.unit(worker).unwrap();
    let gathering = {
        unit.task = UnitTask::Gathering;
        unit_activity(&unit)
    };
    unit.task = UnitTask::Carrying;
    assert_eq!(unit_activity(&unit), gathering);
}
