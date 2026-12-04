use super::*;

#[test]
fn a_second_province_order_reassigns_the_only_outrider() {
    let (mut world, home, [first, second]) = two_province_realm();
    let player = PlayerId(0);
    let scout = world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(first).unwrap(),
        )
        .unwrap();
    for (province, watch) in [(1, first), (2, second)] {
        world
            .issue_civic_order(player, home, CivicGoal::Watch, watch)
            .unwrap();
        for _ in 0..world.config().tick_hz * 6 {
            world.advance();
        }
        let outrider = world.office_held_by(OfficeRank::Outrider, scout).unwrap();
        assert_eq!(outrider.territory.province, Some(province));
        assert_eq!(outrider.intent(world.tick.0).unwrap().at, watch);
    }
    assert!(world.unit(scout).unwrap().position.tile_floor().x > first.x);
}

#[test]
fn an_outrider_keeps_watch_instead_of_charging_a_visible_enemy() {
    let (mut world, home) = realm();
    let watch = TileCoord::new(47, 42);
    let at = |tile| WorldPosition::from_tile_center(tile).unwrap();
    let player = PlayerId(0);
    let enemy = PlayerId(1);
    let scout = world
        .spawn_kind(player, UnitKind::Scout, at(watch))
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Watch, watch)
        .unwrap();
    for _ in 0..world.config().tick_hz {
        world.advance();
    }
    let hostile = world
        .spawn_kind(enemy, UnitKind::Knight, at(TileCoord::new(50, 42)))
        .unwrap();
    world
        .issue_stance(enemy, &[hostile], aoe_core::CombatStance::NoAttack)
        .unwrap();
    for _ in 0..world.config().tick_hz * 3 {
        world.advance();
    }
    assert_eq!(world.unit(scout).unwrap().position.tile_floor(), watch);
    assert!(world.unit(scout).unwrap().attack_target.is_none());
    assert!(
        world
            .civic_intelligence(player, TileRect::from_xywh(40, 35, 18, 18))
            .contacts
            .len()
            == 1
    );
}

#[test]
fn an_intelligence_order_never_reports_an_unseen_army() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(47, 42);
    world.set_fog_disabled(false);
    world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Knight,
            WorldPosition::from_tile_center(site).unwrap(),
        )
        .unwrap();
    let office = world
        .issue_civic_order(player, home, CivicGoal::Watch, site)
        .unwrap();
    for _ in 0..world.config().tick_hz * 6 {
        world.advance();
    }
    assert!(
        world
            .office(office)
            .unwrap()
            .last_report
            .as_ref()
            .unwrap()
            .threat
            .is_none()
    );
}

#[test]
fn a_border_watch_reports_a_visible_enemy_settlement() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let border = TileCoord::new(47, 42);
    let town = TileRect::from_xywh(50, 42, 4, 4);
    world.set_fog_disabled(false);
    world
        .insert_building(PlayerId(1), BuildingKind::TownCenter, town, true)
        .unwrap();
    world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(border).unwrap(),
        )
        .unwrap();
    let intelligence = world
        .issue_civic_order(player, home, CivicGoal::Watch, border)
        .unwrap();
    for _ in 0..world.config().tick_hz * 7 {
        world.advance();
    }
    let threat = world
        .office(intelligence)
        .unwrap()
        .last_report
        .as_ref()
        .unwrap()
        .threat
        .unwrap();
    assert!(town.contains(threat.at));
    assert!(threat.seen <= world.tick.0);
}

#[test]
fn a_watch_shares_counted_armies_and_towns_seen_by_its_scout() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let enemy = PlayerId(1);
    let watch = TileCoord::new(47, 42);
    let close_town = TileRect::from_xywh(49, 41, 4, 4);
    let remote_town = TileRect::from_xywh(66, 42, 4, 4);
    world.set_fog_disabled(false);
    for town in [close_town, remote_town] {
        world
            .insert_building(enemy, BuildingKind::TownCenter, town, true)
            .unwrap();
    }
    let pos = |at| WorldPosition::from_tile_center(at).unwrap();
    let scout = world
        .spawn_kind(player, UnitKind::Scout, pos(watch))
        .unwrap();
    let armies = [TileCoord::new(46, 42), TileCoord::new(46, 43)]
        .map(|at| world.spawn_kind(enemy, UnitKind::Knight, pos(at)).unwrap());
    world
        .issue_stance(player, &[scout], aoe_core::CombatStance::NoAttack)
        .unwrap();
    world
        .issue_stance(enemy, &armies, aoe_core::CombatStance::NoAttack)
        .unwrap();
    world
        .spawn_kind(player, UnitKind::Scout, pos(TileCoord::new(64, 42)))
        .unwrap();
    assert_eq!(
        world.visibility(player, remote_town.min),
        TileVisibility::Visible
    );

    world
        .issue_civic_order(player, home, CivicGoal::Watch, watch)
        .unwrap();
    for _ in 0..world.config().tick_hz * 6 {
        world.advance();
    }
    let area = TileRect::from_xywh(0, 0, 96, 96);
    let contacts = world.civic_intelligence(player, area).contacts;
    assert_eq!(contacts.len(), 2);
    assert!(contacts.iter().any(|contact| {
        contact.kind == IntelContactKind::Army && contact.player == enemy && contact.size == 2
    }));
    assert!(contacts.iter().any(|contact| {
        contact.kind == IntelContactKind::Town && close_town.contains(contact.at)
    }));
    assert!(contacts.iter().all(|contact| contact.seen <= world.tick.0));
    assert!(world.civic_intelligence(enemy, area).contacts.is_empty());
}

#[test]
fn an_outrider_records_nearby_relics_and_seen_land_for_a_settlement() {
    let (mut world, _) = GameWorld::relic_demo(Seed(13)).unwrap();
    let player = PlayerId(0);
    let home = world
        .insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(57, 57, 4, 4),
            true,
        )
        .unwrap();
    let (relic, location) = world.ground_relics().next().unwrap();
    let at = location.tile_floor();
    let scout = TileCoord::new(at.x - 3, at.y);
    world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(scout).unwrap(),
        )
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Watch, scout)
        .unwrap();
    for _ in 0..world.config().tick_hz * 6 {
        world.advance();
    }
    let area = TileRect::from_xywh(at.x - 8, at.y - 8, 17, 17);
    let intel = world.civic_intelligence(player, area);
    assert!(
        intel
            .discoveries
            .iter()
            .any(|d| d.kind == IntelDiscoveryKind::Relic(relic) && d.at == at)
    );
    let surveyed = intel
        .discoveries
        .iter()
        .find(|d| d.kind == IntelDiscoveryKind::Settlement)
        .unwrap();
    let order = world
        .issue_civic_order(player, home, CivicGoal::Settle, at)
        .unwrap();
    assert_eq!(
        world
            .office(order)
            .unwrap()
            .intent(world.tick.0)
            .unwrap()
            .at,
        surveyed.at
    );
}

#[test]
fn an_outrider_withdraws_from_a_visible_attacker() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let border = TileCoord::new(47, 42);
    let scout = world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(border).unwrap(),
        )
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Watch, border)
        .unwrap();
    for _ in 0..world.config().tick_hz * 6 {
        world.advance();
    }
    let outrider = world
        .office_held_by(OfficeRank::Outrider, scout)
        .unwrap()
        .id;
    let patrol = TileCoord::new(63, 42);
    world.apply_civic_action(outrider, Action::Move(scout, patrol), &mut Vec::new());
    assert_eq!(world.movement_goal(scout).unwrap().tile_floor(), patrol);
    let raider = world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Knight,
            WorldPosition::from_tile_center(TileCoord::new(48, 42)).unwrap(),
        )
        .unwrap();
    let index = world.lookup[&scout];
    world.units[index].state.last_hit = Some(crate::HitRecord {
        attacker: raider,
        tick: world.tick(),
    });
    let position = world.units[index].state.position;
    let mut redirected = false;
    for _ in 0..world.config().tick_hz / 2 {
        world.advance();
        redirected |= world.units[index]
            .order
            .is_some_and(|order| order.target_tile.x < border.x);
    }
    assert!(world.unit(scout).unwrap().position.tile_floor().x <= position.tile_floor().x);
    let office = world.office_held_by(OfficeRank::Outrider, scout).unwrap();
    assert_eq!(
        office.last_report.as_ref().unwrap().alert(),
        Some(OfficeAlert::Attacked)
    );
    assert!(
        redirected,
        "the scout never took a route away from the raider"
    );
}

#[test]
fn a_civic_retreat_preserves_the_players_move_order() {
    let (mut world, _) = realm();
    let player = PlayerId(0);
    let scout = world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(TileCoord::new(47, 42)).unwrap(),
        )
        .unwrap();
    let destination = WorldPosition::from_tile_center(TileCoord::new(63, 42)).unwrap();
    assert!(world.issue_move(scout, destination).unwrap());
    assert!(!world.civic_can_retreat(player, scout));
}

#[test]
fn an_outrider_sweeps_unseen_parts_of_the_province() {
    use aoe_map::{ChunkRun, Province, ProvinceAtlas};
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let at = TileCoord::new(16, 15);
    world.install_provinces(ProvinceAtlas {
        side: 96,
        provinces: vec![Province {
            id: 1,
            area: 3072,
            centre: TileCoord::new(48, 16),
            seat: at,
            harbour: None,
            terrain: Default::default(),
            resources: Default::default(),
            runs: (0..3)
                .map(|chunk| ChunkRun {
                    chunk,
                    start: 0,
                    len: 1024,
                })
                .collect(),
            neighbors: Vec::new(),
        }],
    });
    world.set_fog_disabled(false);
    world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(at).unwrap(),
        )
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Scout, at)
        .unwrap();
    let edge = TileCoord::new(79, 16);
    for _ in 0..1_500 {
        world.advance();
        if world.visibility(player, edge) != TileVisibility::Unexplored {
            break;
        }
    }
    assert_ne!(world.visibility(player, edge), TileVisibility::Unexplored);
}

#[test]
fn intelligence_waits_on_the_same_unstarted_outpost() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(47, 42);
    let existing = world
        .insert_building(
            player,
            BuildingKind::Outpost,
            TileRect::from_xywh(47, 42, 1, 1),
            false,
        )
        .unwrap();
    world
        .spawn_villager(
            player,
            WorldPosition::from_tile_center(TileCoord::new(77, 70)).unwrap(),
        )
        .unwrap();
    let stock = &mut world.economy.players.get_mut(&player).unwrap().stockpile;
    stock.wood = 500;
    stock.stone = 500;
    world
        .issue_civic_order(player, home, CivicGoal::Watchtower, site)
        .unwrap();
    for _ in 0..world.config().tick_hz * 4 {
        world.advance();
    }
    let known: Vec<_> = world
        .player_buildings_of(player, BuildingKind::Outpost)
        .map(|site| site.id)
        .collect();
    assert_eq!(known, [existing]);
}

#[test]
fn intelligence_commissions_an_outpost_with_the_shared_builders() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(47, 42);
    world
        .spawn_villager(
            player,
            WorldPosition::from_tile_center(TileCoord::new(46, 42)).unwrap(),
        )
        .unwrap();
    let stock = &mut world.economy.players.get_mut(&player).unwrap().stockpile;
    stock.wood = 500;
    stock.stone = 500;
    world
        .issue_civic_order(player, home, CivicGoal::Watchtower, site)
        .unwrap();
    for _ in 0..600 {
        world.advance();
        if world.building_at(site).is_some_and(|id| {
            world
                .building(id)
                .is_some_and(|building| building.is_complete())
        }) {
            break;
        }
    }
    let outpost = world
        .building_at(site)
        .and_then(|id| world.building(id))
        .unwrap();
    assert_eq!(outpost.kind, BuildingKind::Outpost);
    assert!(outpost.is_complete());
    assert_eq!(world.civic_outcomes().intelligence_watches, 1);
}
