use super::*;
use crate::BuildingKind;
use aoe_core::{PlayerId, TileRect};

const OWNER: PlayerId = PlayerId(0);
fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

pub(super) fn setup() -> (GameWorld, EntityId, EntityId, EntityId) {
    let (mut world, _) = super::tests::fixture(128, &[TileCoord::new(50, 50)]);
    world.set_fog_disabled(true);
    let monk = world.spawn_kind(OWNER, UnitKind::Monk, at(50, 51)).unwrap();
    let relic = world.allocate_entity_id().unwrap();
    world.relics.ground.insert(relic, at(55, 51));
    let monastery = world
        .insert_building(
            OWNER,
            BuildingKind::Monastery,
            TileRect::from_xywh(60, 50, 3, 3),
            true,
        )
        .unwrap();
    (world, monk, relic, monastery)
}

pub(super) fn until(world: &mut GameWorld, done: impl Fn(&GameWorld) -> bool) {
    for _ in 0..400 {
        if done(world) {
            return;
        }
        world.advance();
    }
    assert!(done(world), "the ordered action never finished");
}

#[test]
fn carried_and_stored_relics_continue_after_serialized_restore() {
    let (mut world, monk, relic, monastery) = setup();
    world.issue_pickup_relic(OWNER, monk, relic).unwrap();
    until(&mut world, |w| w.carried_relic(monk) == Some(relic));
    world.issue_deposit_relic(OWNER, monk, monastery).unwrap();

    let restore = |world: &GameWorld| {
        let bytes = postcard::to_allocvec(&world.snapshot([0; 32]).unwrap()).unwrap();
        let snapshot = postcard::from_bytes(&bytes).unwrap();
        let mut restored = GameWorld::new(world.config()).unwrap();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        restored
    };
    let mut world = restore(&world);
    assert_eq!(world.carried_relic(monk), Some(relic));
    until(&mut world, |w| w.monastery_relic_count(monastery) == 1);
    let gold = |w: &GameWorld| w.player_economy(OWNER).unwrap().stockpile.gold;
    let opening = gold(&world);
    let interval = 2 * world.config().tick_hz;
    for _ in 0..interval / 2 {
        world.advance();
    }
    let mut world = restore(&world);
    assert_eq!(world.monastery_relic_count(monastery), 1);
    for _ in 1..interval / 2 {
        world.advance();
    }
    assert_eq!(gold(&world), opening);
    world.advance();
    assert_eq!(gold(&world), opening + 1);
}
