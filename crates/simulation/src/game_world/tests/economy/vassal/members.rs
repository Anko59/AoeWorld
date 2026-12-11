use super::*;
use crate::{BuildingKind, UnitKind};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

fn overlapping() -> (GameWorld, [EntityId; 2]) {
    let mut config = WorldConfig::new(256, 256, Seed(7)).unwrap();
    config.tick_hz = 4;
    let mut world = GameWorld::new(config).unwrap();
    let holders = [(PlayerId(0), 82), (PlayerId(1), 140)].map(|(owner, x)| {
        let castle = world
            .insert_building(
                owner,
                BuildingKind::Castle,
                TileRect::from_xywh(x, 94, 4, 4),
                true,
            )
            .unwrap();
        let holder = world.allocate_entity_id().unwrap();
        world.activate_vassal(holder, castle);
        world
            .economy
            .vassals
            .domains
            .get_mut(&holder)
            .unwrap()
            .census = true;
        crate::game_world::tests::economy::fixture::survey(
            &mut world,
            owner,
            TileCoord::new(110, 96),
            64,
        );
        holder
    });
    (world, holders)
}

#[test]
fn foreign_unit_crossing_a_circle_edge_within_one_tile_keeps_the_other_domain() {
    let (mut world, [left, right]) = overlapping();
    let center = world.economy.vassals.domains[&left].center;
    let x = (center.x + VASSAL_RADIUS) * 1024;
    let y = center.y * 1024;
    let visitor = world
        .spawn_kind(PlayerId(2), UnitKind::Knight, WorldPosition::new(x, y))
        .unwrap();
    world.economy.walking.moved = vec![visitor, visitor];
    world.vassal_track_members();
    assert_eq!(world.economy.vassals.member_of[&visitor], [left, right]);
    let index = world.lookup[&visitor];
    world.units[index].state.position = WorldPosition::new(x + 1, y);
    world.vassal_track_members();
    let manager = &world.economy.vassals;
    assert_eq!(manager.member_of[&visitor], [right]);
    assert!(!manager.domains[&left].members.contains(&visitor));
    assert!(manager.domains[&right].members.contains(&visitor));
    assert_eq!(world.economy.walking.moved, [visitor, visitor]);
}

#[test]
fn cached_tiles_match_a_full_scan_including_overlaps_and_chunk_edges() {
    let (mut world, [left, right]) = overlapping();
    world.tick.0 = 1;
    world.refresh_vassal_walk();
    for domain in world.economy.vassals.domains.values_mut() {
        assert!(domain.walking.is_some());
        domain.census = true;
    }
    let mut cells = world.vassal_cells();
    let mut actual = Vec::new();
    let domains = &world.economy.vassals.domains;
    for x in 0..256 {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, 96)).unwrap();
        let expected: Vec<_> = domains
            .iter()
            .filter(|(id, d)| {
                (x - d.center.x).abs() <= VASSAL_RADIUS && world.vassal_owns(**id, at)
            })
            .map(|(&id, _)| id)
            .collect();
        if x == 110 {
            assert_eq!(expected, [left, right]);
        }
        for _ in 0..2 {
            cells.at(domains, at, &mut actual);
            assert_eq!(actual, expected, "x={x}");
        }
    }
    cells.forget(left);
    assert!(cells.zones[0].answers.is_empty());
    assert!(!cells.zones[1].answers.is_empty());
}
