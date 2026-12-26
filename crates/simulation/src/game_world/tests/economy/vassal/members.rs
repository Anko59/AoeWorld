use super::super::super::VASSAL_LIMIT;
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
fn a_new_census_recruits_in_id_order_across_chunks() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let p = PlayerId(0);
    let castle = w
        .insert_building(
            p,
            BuildingKind::Castle,
            TileRect::from_xywh(82, 94, 4, 4),
            true,
        )
        .unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let holder = w.spawn_kind(p, UnitKind::Vassal, at(81, 95)).unwrap();
    w.issue_garrison(p, holder, castle).unwrap();
    w.advance();
    w.advance();
    let mut expected = Vec::new();
    for i in 0..VASSAL_LIMIT + 2 {
        let x = if i % 2 == 0 { 103 } else { 60 };
        let pos = at(x, 90 + i as i32);
        expected.push(w.spawn_kind(p, UnitKind::Militia, pos).unwrap());
    }
    let civilian = w.spawn_villager(p, at(75, 96)).unwrap();
    let d = w.economy.vassals.domains.get_mut(&holder).unwrap();
    d.walking = None;
    d.census = false;
    for _ in 0..2 {
        w.visit_vassal(holder, &mut Vec::new(), None, &[]);
        let d = &w.economy.vassals.domains[&holder];
        assert!(d.census && d.members.contains(&civilian));
        assert!(expected.iter().all(|id| d.members.contains(id)));
        let soldiers: Vec<_> = d.soldiers.iter().copied().collect();
        assert_eq!(soldiers, expected[..VASSAL_LIMIT]);
    }
}

#[test]
fn vassal_defence_only_responds_to_a_revealed_spy() {
    let (mut w, [id, _]) = overlapping();
    w.set_fog_disabled(true);
    let at = WorldPosition::from_tile_center(TileCoord::new(95, 95)).unwrap();
    let spy = w.spawn_kind(PlayerId(2), UnitKind::Spy, at).unwrap();
    let contacts = [w.unit(spy).unwrap()];
    w.vassal_defend(id, &contacts, &[], &mut Vec::new());
    assert!(!w.vassal_status(id).unwrap().alert);
    w.reveal_spy(spy);
    w.vassal_defend(id, &contacts, &[], &mut Vec::new());
    assert!(w.vassal_status(id).unwrap().alert);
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
fn the_first_castle_map_waits_for_a_threat_then_stays_live() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(9)).unwrap()).unwrap();
    world.set_human_seats(&[PlayerId(2)]);
    let rect = TileRect::from_xywh(82, 94, 4, 4);
    let castle = world
        .insert_building(PlayerId(0), BuildingKind::Castle, rect, true)
        .unwrap();
    let holder = world.allocate_entity_id().unwrap();
    world.activate_vassal(holder, castle);
    crate::game_world::tests::economy::fixture::survey(
        &mut world,
        PlayerId(0),
        TileCoord::new(84, 96),
        64,
    );
    let period = u64::from(world.config.tick_hz);
    for now in 1..=period {
        world.tick.0 = now;
        world.refresh_vassal_walk();
    }
    assert!(world.route_metrics.deferred_castle_zones > 0);
    assert!(world.economy.vassals.domains[&holder].walking.is_none());
    assert!(world.on_demand_garrison(holder));
    let invader = world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Knight,
            WorldPosition::from_tile_center(TileCoord::new(90, 95)).unwrap(),
        )
        .unwrap();
    for now in period + 1..=period * 2 {
        world.tick.0 = now;
        world.refresh_vassal_walk();
    }
    assert!(world.economy.vassals.domains[&holder].walking.is_some());
    assert!(!world.on_demand_garrison(holder));
    world.remove_unit(invader);
    let key = vec![(0, PlayerId(0))];
    assert_eq!(world.castle_zone_requests(key.clone()), key);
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

#[test]
fn a_castle_sends_its_soldiers_after_the_wolf_on_its_own_people() {
    let (mut w, [id, _]) = overlapping();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let soldier = w.spawn_militia(PlayerId(0), at(88)).unwrap();
    let own = w.spawn_villager(PlayerId(0), at(92)).unwrap();
    let far = w.spawn_villager(PlayerId(0), at(200)).unwrap();
    let foreign = w.spawn_villager(PlayerId(2), at(202)).unwrap();
    let hunt = [foreign, far, own].map(|victim| {
        let from = w.unit(victim).unwrap().position;
        let from = WorldPosition::new(from.x + 2_048, from.y);
        (
            w.spawn_animal(crate::AnimalKind::Wolf, from).unwrap(),
            victim,
        )
    });
    let domain = w.economy.vassals.domains.get_mut(&id).unwrap();
    domain.soldiers.insert(soldier);
    // Only the last wolf is after somebody on the castle's own ground.
    let ground = [soldier, own].map(|unit| w.unit(unit).unwrap());
    w.vassal_defend(id, &ground, &hunt[..2], &mut Vec::new());
    assert_eq!(w.unit(soldier).unwrap().attack_target, None);
    w.vassal_defend(id, &ground, &hunt, &mut Vec::new());
    assert_eq!(w.unit(soldier).unwrap().attack_target, Some(hunt[2].0));
}
