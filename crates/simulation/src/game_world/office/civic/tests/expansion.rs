use super::*;

#[test]
fn a_second_province_order_staffs_the_new_pioneer_from_the_same_headquarters() {
    let (mut world, home, [first, second]) = two_province_realm();
    let player = PlayerId(0);
    let economy = world.economy.players.get_mut(&player).unwrap();
    economy.age = crate::Age::Castle;
    economy.stockpile.wood = 2_000;
    economy.stockpile.stone = 2_000;
    for (province, site) in [(1, first), (2, second)] {
        let worker = WorldPosition::from_tile_center(TileCoord::new(site.x - 3, site.y)).unwrap();
        world.spawn_villager(player, worker).unwrap();
        world
            .issue_civic_order(player, home, CivicGoal::Settle, site)
            .unwrap();
        for _ in 0..world.config().tick_hz * 6 {
            world.advance();
        }
        let pioneer = world.office_held_by(OfficeRank::Pioneer, home).unwrap();
        assert_eq!(pioneer.territory.province, Some(province));
        let town = world
            .building_at_for(player, site)
            .and_then(|id| world.building(id))
            .unwrap();
        assert_eq!(town.kind, BuildingKind::TownCenter);
    }
    assert!(world.building_at_for(player, first).is_some());
}

#[test]
fn an_annex_order_replaces_a_blocked_province_seat_on_nearby_ground() {
    use aoe_map::{ChunkRun, Province, ProvinceAtlas};

    let (mut world, home) = realm();
    let seat = TileCoord::new(47, 42);
    world.install_provinces(ProvinceAtlas {
        side: 96,
        provinces: vec![Province {
            id: 1,
            area: 1024,
            centre: seat,
            seat,
            harbour: None,
            terrain: Default::default(),
            resources: Default::default(),
            runs: vec![ChunkRun {
                chunk: 4,
                start: 0,
                len: 1024,
            }],
            neighbors: Vec::new(),
        }],
    });
    let player = PlayerId(0);
    world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(47, 42, 2, 2),
            true,
        )
        .unwrap();
    let viceroy = world
        .issue_civic_order(player, home, CivicGoal::Annex, seat)
        .unwrap();
    let replacement = world
        .office(viceroy)
        .unwrap()
        .intent(world.tick.0)
        .unwrap()
        .at;
    assert_ne!(replacement, seat);
    assert!(world.economy.provinces.contains(Some(1), replacement));
    assert!(
        world
            .validate_building_placement(player, BuildingKind::TownCenter, replacement)
            .is_ok()
    );
}

#[test]
fn a_viceroy_defends_the_crossing_of_a_staffed_annexed_seat() {
    use aoe_map::{
        ChunkRun, CrossingKind, Province, ProvinceAtlas, ProvinceCrossing, ProvinceNeighbor,
    };

    let (mut world, home) = realm();
    let player = PlayerId(0);
    let seat = TileCoord::new(46, 38);
    let border = TileCoord::new(63, 42);
    let reached = TileCoord::new(64, 42);
    let province = |id, chunk, seat, other, from, to| Province {
        id,
        area: 1024,
        centre: seat,
        seat,
        harbour: None,
        terrain: Default::default(),
        resources: Default::default(),
        runs: vec![ChunkRun {
            chunk,
            start: 0,
            len: 1024,
        }],
        neighbors: vec![ProvinceNeighbor {
            id: other,
            crossing: Some(ProvinceCrossing {
                from,
                to,
                kind: CrossingKind::Pass,
                walking_seconds: 30,
            }),
        }],
    };
    world.install_provinces(ProvinceAtlas {
        side: 96,
        provinces: vec![
            province(1, 4, seat, 2, border, reached),
            province(2, 5, TileCoord::new(78, 42), 1, reached, border),
        ],
    });
    let town = world
        .insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(46, 38, 4, 4),
            true,
        )
        .unwrap();
    let position = |at| WorldPosition::from_tile_center(at).unwrap();
    let prefect = world
        .spawn_kind(player, UnitKind::Steward, position(TileCoord::new(45, 37)))
        .unwrap();
    world.issue_garrison(player, prefect, town).unwrap();
    for _ in 0..100 {
        world.advance();
    }
    assert_eq!(
        world
            .office(OfficeId::new(town, OfficeRank::Prefect))
            .unwrap()
            .holder,
        Some(prefect)
    );
    let general = world
        .spawn_kind(player, UnitKind::General, position(TileCoord::new(55, 40)))
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Annex, TileCoord::new(42, 41))
        .unwrap();
    for _ in 0..4 {
        world.advance();
    }
    assert_eq!(
        world
            .office_held_by(OfficeRank::General, general)
            .unwrap()
            .intent(world.tick.0),
        Some(Intent::ongoing(
            Goal::Army(ArmyGoal::Defend(position(border))),
            border
        ))
    );
}

#[test]
fn a_pioneer_requests_an_escort_before_building_on_a_threatened_frontier() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(45, 37);
    let economy = world.economy.players.get_mut(&player).unwrap();
    economy.age = crate::Age::Castle;
    economy.stockpile.wood = 1_000;
    economy.stockpile.stone = 1_000;
    world
        .spawn_villager(
            player,
            WorldPosition::from_tile_center(TileCoord::new(43, 38)).unwrap(),
        )
        .unwrap();
    let general = world
        .spawn_kind(
            player,
            UnitKind::General,
            WorldPosition::from_tile_center(TileCoord::new(32, 37)).unwrap(),
        )
        .unwrap();
    world
        .insert_building(
            PlayerId(1),
            BuildingKind::TownCenter,
            TileRect::from_xywh(52, 39, 4, 4),
            true,
        )
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Settle, site)
        .unwrap();
    for _ in 0..6 {
        world.advance();
    }
    let orders = world
        .office_held_by(OfficeRank::General, general)
        .and_then(|office| office.intent(world.tick.0));
    assert!(orders.is_some_and(|intent| {
        matches!(intent.goal, Goal::Army(ArmyGoal::Defend(_)))
            && intent.at != site
            && distance(intent.at, site) <= 64
    }));
    let pioneer = world
        .offices()
        .find(|office| office.id.rank == OfficeRank::Pioneer)
        .unwrap();
    assert!(pioneer.last_report.as_ref().unwrap().threat.is_some());
    assert!(world.building_at(site).is_none());
}

#[test]
fn an_expansion_escort_does_not_replace_a_direct_hold_intent() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(45, 37);
    let general = world
        .spawn_kind(
            player,
            UnitKind::General,
            WorldPosition::from_tile_center(TileCoord::new(38, 37)).unwrap(),
        )
        .unwrap();
    let root = world
        .issue_civic_order(player, home, CivicGoal::Settle, site)
        .unwrap();
    let office = world
        .office_held_by(OfficeRank::General, general)
        .unwrap()
        .id;
    assert!(world.economy.offices.direct(
        player,
        office,
        Intent::ongoing(Goal::Army(ArmyGoal::Hold), site),
    ));
    assert_eq!(world.civic_guard(world.office(root).unwrap(), site), None);
}
