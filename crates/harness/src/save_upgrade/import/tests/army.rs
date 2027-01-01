//! A save of snapshot 105 kept an open army order and no priced walks.
use super::{Value, WorldSnapshot, place};
use aoe_core::{ArmyMix, PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, UnitKind, WORLD_SNAPSHOT_VERSION};

/// A village raising Villagers, so that one walk is priced.
pub(super) fn open_order() -> (WorldConfig, WorldSnapshot) {
    let (mut game, _) = GameWorld::default_with_village(Seed(5));
    let config = game.config();
    let middle = TileCoord::new(config.width_tiles / 2, config.height_tiles / 2);
    let beside = TileCoord::new(middle.x + 8, middle.y + 8);
    let place = WorldPosition::from_tile_center(beside).unwrap();
    let mix = ArmyMix(vec![(UnitKind::Villager as u16, 30)]);
    game.issue_raise_army(PlayerId(0), place, &mix).unwrap();
    (config, game.snapshot([0; 32]).unwrap())
}

/// The one open order in the named form of a snapshot.
pub(super) fn order(world: &mut Value) -> &mut Value {
    let orders = super::super::field(world, "army_orders").unwrap();
    let open = super::super::field(orders, "open").unwrap();
    &mut open.as_map_mut().unwrap()[0].1
}

fn walks(world: &mut Value) -> &mut Vec<(Value, Value)> {
    let trips = super::super::field(order(world), "trips").unwrap();
    let walks = super::super::field(trips, "walks").unwrap();
    walks.as_map_mut().unwrap()
}

#[test]
fn an_open_army_order_from_snapshot_105_loads_and_prices_its_walks_afresh() {
    let (config, world) = open_order();
    // Snapshot 105 stored herd records in this slot. Use an empty herd list.
    let world = super::without_ranges(&world);
    let mut named = Value::serialized(&world).unwrap();
    assert!(!walks(&mut named).is_empty(), "no walk was priced");
    walks(&mut named).clear();
    let without: WorldSnapshot = named.deserialized().unwrap();

    // The count of kept walks did not exist.
    let count = place(&without, |other| other.clone_from(&world));
    let mut then = without.clone();
    then.version = 105;
    let mut bytes = super::fields::with_guards_since_114(&then);
    assert_eq!(bytes.remove(count), 0);
    let sieges = super::fields::sieges(&without);
    assert!(sieges < count);
    assert_eq!(bytes.remove(sieges), 0);

    let converted = super::super::convert(&bytes).unwrap();
    assert_eq!(converted.world.version, WORLD_SNAPSHOT_VERSION);
    assert_eq!(converted.world, without);
    let mut loaded = GameWorld::new(config).unwrap();
    loaded
        .restore_snapshot(&converted.world, [0; 32], &|| false)
        .unwrap();
    assert_eq!(loaded.army_orders(PlayerId(0)).0.len(), 1);
    for _ in 0..config.tick_hz {
        loaded.advance();
    }
    let later = loaded.snapshot([0; 32]).unwrap();
    let mut later = Value::serialized(&later).unwrap();
    assert!(!walks(&mut later).is_empty());
}
