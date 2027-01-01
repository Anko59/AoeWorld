//! A save of snapshot 103 kept a held man's clock and not the way he walks.
use super::{Value, WorldSnapshot, place};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, HumanView, UnitKind, WORLD_SNAPSHOT_VERSION};

/// An Arbalester and a Villager fighting where nobody looks.
pub(super) fn held_fight() -> (WorldConfig, WorldSnapshot) {
    let config = WorldConfig::new(256, 256, Seed(7)).unwrap();
    let mut game = GameWorld::new(config).unwrap();
    game.set_fog_disabled(true);
    game.set_human_seats(&[PlayerId(0)]);
    game.set_human_views(&[HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(204, 210, 32, 20),
        unit_zoom: true,
    }]);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let man = game.spawn_kind(PlayerId(1), UnitKind::Arbalester, at(96));
    let prey = game.spawn_kind(PlayerId(2), UnitKind::Villager, at(100));
    let (man, prey) = (man.unwrap(), prey.unwrap());
    game.issue_attack(PlayerId(1), man, prey).unwrap();
    game.advance();
    (config, game.snapshot([0; 32]).unwrap())
}

/// The saved clocks of held men in the named form of a snapshot.
pub(super) fn clocks(world: &mut Value) -> Vec<&mut Value> {
    let units = super::super::field(world, "units").unwrap();
    units
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter_map(|unit| {
            let gather = super::super::field(unit, "gather").unwrap();
            super::super::field(gather, "Engaged").ok()
        })
        .collect()
}

#[test]
fn a_held_clock_from_snapshot_103_loads_without_a_way() {
    let (config, world) = held_fight();
    let mut named = Value::serialized(&world).unwrap();
    let mut engaged = clocks(&mut named);
    assert_eq!(engaged.len(), 1, "the fight was not held");
    let way = super::super::field(engaged.pop().unwrap(), "way").unwrap();
    assert!(!way.is_null(), "a held man was saved without his way");
    *way = Value::Null;
    let without: WorldSnapshot = named.deserialized().unwrap();

    // The byte that says whether there is a way did not exist.
    let tag = place(&without, |other| other.clone_from(&world));
    let mut then = without.clone();
    then.version = 103;
    let mut bytes = super::fields::with_guards_since_114(&then);
    assert_eq!(bytes.remove(tag), 0);
    let sieges = super::fields::sieges(&without);
    assert!(sieges < tag);
    assert_eq!(bytes.remove(sieges), 0);

    let converted = super::super::convert(&bytes).unwrap();
    assert_eq!(converted.world.version, WORLD_SNAPSHOT_VERSION);
    assert_eq!(converted.world, without);
    let mut loaded = GameWorld::new(config).unwrap();
    let report = loaded
        .restore_snapshot(&converted.world, [0; 32], &|| false)
        .unwrap();
    assert_eq!((report.units, report.units_lost), (2, 0));
}
