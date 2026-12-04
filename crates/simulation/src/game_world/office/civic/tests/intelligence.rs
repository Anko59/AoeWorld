use super::*;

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
        office.last_report.as_ref().unwrap().alert,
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
