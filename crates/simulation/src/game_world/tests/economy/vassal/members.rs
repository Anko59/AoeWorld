use super::*;
use crate::{BuildingKind, UnitKind};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

#[test]
fn a_quiet_audit_wakes_for_a_human_or_a_raider_before_the_inspection() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_human_seats(&[PlayerId(2)]);
    let rect = TileRect::from_xywh(82, 94, 4, 4);
    let castle = world
        .insert_building(PlayerId(0), BuildingKind::Castle, rect, true)
        .unwrap();
    let holder = world.allocate_entity_id().unwrap();
    world.activate_vassal(holder, castle);
    assert!(!world.castle_at_rest(holder));
    world
        .economy
        .vassals
        .domains
        .get_mut(&holder)
        .unwrap()
        .inspection = 90;
    assert!(world.castle_at_rest(holder));
    world.set_human_views(&[crate::HumanView {
        player: PlayerId(2),
        region: rect,
        unit_zoom: true,
    }]);
    assert!(!world.castle_at_rest(holder));
    world.set_human_views(&[]);
    // The last view stays watched during the existing pan grace period.
    world.tick.0 += world.config.ticks(40) - 1;
    assert!(!world.castle_at_rest(holder));
    world.tick.0 += 1;
    assert!(world.castle_at_rest(holder));
    world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Knight,
            WorldPosition::from_tile_center(TileCoord::new(90, 95)).unwrap(),
        )
        .unwrap();
    assert!(!world.castle_at_rest(holder));
}

#[test]
fn a_border_raider_wakes_defence_before_a_map_is_due() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(9)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(2)]);
    let rect = TileRect::from_xywh(82, 94, 4, 4);
    let castle = w
        .insert_building(PlayerId(0), BuildingKind::Castle, rect, true)
        .unwrap();
    w.stagger_steward_looks(w.tick.0);
    let id = (0..16)
        .map(|_| w.allocate_entity_id().unwrap())
        .collect::<Vec<_>>()
        .into_iter()
        .find(|&id| {
            w.economy
                .walking
                .opens_later(w.tick.0, w.config.tick_hz, id)
        })
        .unwrap();
    w.activate_vassal(id, castle);
    let key = vec![(0, PlayerId(0))];
    assert!(w.peaceful_opening(id));
    w.set_fog_disabled(true);
    let enemy = w
        .spawn_kind(
            PlayerId(1),
            UnitKind::Knight,
            WorldPosition::from_tile_center(TileCoord::new(161, 95)).unwrap(),
        )
        .unwrap();
    assert!(!w.peaceful_opening(id));
    assert!(w.castle_zone_requests(key.clone()).is_empty());
    let contact = w.unit(enemy).unwrap();
    w.vassal_defend(id, &[contact], &[], &mut Vec::new());
    assert!(w.vassal_status(id).unwrap().alert);
    assert_eq!(w.castle_zone_requests(key.clone()), key);
}
