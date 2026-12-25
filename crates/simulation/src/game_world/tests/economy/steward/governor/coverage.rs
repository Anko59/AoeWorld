use super::*;

#[test]
fn a_governor_trains_and_seats_the_stewards_of_its_province_only() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let distant = w
        .insert_building(
            P0,
            BuildingKind::TownCenter,
            TileRect::from_xywh(25, 180, 4, 4),
            true,
        )
        .unwrap();
    let second = second_town_center(&mut w);
    let before = w.player_economy(P0).unwrap().stockpile;
    let governor = governor_at(&mut w, first);
    assert!(w.office_held_by(OfficeRank::Governor, governor).is_some());
    let queued = |w: &GameWorld| {
        w.building(first)
            .unwrap()
            .queued_units()
            .any(|kind| kind == UnitKind::Steward)
    };
    while !queued(&w) {
        w.advance();
        assert!(w.tick().0 < 1_500, "no Steward was queued");
    }
    let paid = w.player_economy(P0).unwrap().stockpile;
    assert!(
        before.food - paid.food >= 2_400,
        "the realm paid for the Governor and the Steward"
    );
    let ticks = 60 * tick_hz(&w) + 120;
    advance(&mut w, ticks);
    assert!(
        sitting(&w, first, UnitKind::Steward).is_some(),
        "its Town Center has a Steward"
    );
    assert!(
        sitting(&w, second, UnitKind::Steward).is_none(),
        "the other province is nobody's"
    );
    let card = w.governor_card(governor).unwrap();
    assert_eq!(
        (card.stewards, card.province),
        (2, 1),
        "only the two separated towns in province 1"
    );
    assert!(sitting(&w, distant, UnitKind::Steward).is_some());
    let close = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .find(|b| b.id != first && b.id != distant && b.id != second)
        .unwrap();
    assert!(sitting(&w, close.id, UnitKind::Steward).is_none());
    assert!(usize::from(card.stewards) <= GOVERNOR_STEWARDS);
}

#[test]
fn a_governor_in_a_castle_founds_a_town_where_the_province_has_none() {
    let (mut w, _) = world_with_provinces([1, 2]);
    let castle = castle_in_second_province(&mut w);
    let governor = governor_at(&mut w, castle);
    assert_eq!(w.province_rule(2), ProvinceRule::Governed(P0));
    let ticks = 60 * tick_hz(&w);
    advance(&mut w, ticks);
    assert_eq!(w.governor_card(governor).unwrap().vassals, 0);
    let founded: Vec<_> = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .filter(|b| b.footprint.min.x >= 128)
        .map(|b| b.footprint.min)
        .collect();
    assert_eq!(founded.len(), 1, "one town founded in the second province");
    assert!((founded[0].x - 190).abs() <= 24 && (founded[0].y - 60).abs() <= 24);
}

#[test]
fn area_and_resources_limit_both_offices() {
    fn staffing(split: i32, stock: u64) -> (u8, u8) {
        let (mut w, first) = setup();
        let mut map = atlas_split([1, 2], split);
        map.provinces[0].resources = [stock, 0, 0, 0];
        w.install_provinces(map);
        w.insert_building(
            P0,
            BuildingKind::TownCenter,
            TileRect::from_xywh(25, 180, 4, 4),
            true,
        )
        .unwrap();
        w.insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(40, 120, 4, 4),
            true,
        )
        .unwrap();
        let id = governor_at(&mut w, first);
        let ticks = 90 * tick_hz(&w);
        advance(&mut w, ticks);
        let card = w.governor_card(id).unwrap();
        (card.stewards, card.vassals)
    }
    assert_eq!(staffing(3, 500), (1, 0));
    assert_eq!(staffing(4, 500), (1, 0));
    assert_eq!(staffing(3, 20000), (1, 0));
    assert_eq!(staffing(4, 20000), (2, 1));
}

#[test]
fn clustered_towns_leave_room_for_a_distant_foundation() {
    let (mut w, first) = world_with_provinces([1, 2]);
    governor_at(&mut w, first);
    let ticks = 12 * tick_hz(&w);
    advance(&mut w, ticks);
    let towns: Vec<_> = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .collect();
    assert_eq!(towns.len(), 3);
    let new = towns
        .iter()
        .find(|t| !t.is_complete())
        .unwrap()
        .footprint
        .min;
    assert!(new.x < 128);
    assert!((new.x - 90).pow(2) + (new.y - 90).pow(2) >= 64 * 64);
    assert_eq!(
        towns
            .iter()
            .filter(|t| t.queued_units().any(|k| k == UnitKind::Steward))
            .count(),
        1
    );

    let site = towns.iter().find(|t| !t.is_complete()).unwrap().id;
    drop(towns);
    assert!(
        w.economy
            .builders
            .values()
            .any(|task| task.building == site)
    );
    // Allow the walk across the province plus 150 seconds of construction.
    for _ in 0..(600 * tick_hz(&w)) {
        if w.building(site).unwrap().is_complete() {
            return;
        }
        w.advance();
    }
    panic!("no worker finished the distant town");
}

#[test]
fn a_distant_governor_foundation_always_has_a_dispatched_builder() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let governor = governor_at(&mut w, first);
    w.spawn_villager(
        P0,
        WorldPosition::from_tile_center(TileCoord::new(89, 95)).unwrap(),
    )
    .unwrap();
    let near = TileCoord::new(20, 20);
    w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(near))
        .unwrap();
    let ticks = 2 * tick_hz(&w);
    advance(&mut w, ticks);

    let foundation = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .find(|b| {
            b.id != first
                && (b.footprint.min.x - near.x).abs() <= 24
                && (b.footprint.min.y - near.y).abs() <= 24
        })
        .expect("the Governor placed the ordered town");
    assert!(
        w.economy
            .builders
            .values()
            .any(|task| task.building == foundation.id),
        "paying for a distant foundation must also dispatch its builder"
    );
}

#[test]
fn an_explored_offset_is_enough_even_when_chunk_centres_are_dark() {
    let (mut w, _, town) = village();
    let player = w.economy.players.get_mut(&P0).unwrap();
    player.age = Age::Castle;
    player.stockpile = Stockpile {
        food: 10000,
        wood: 10000,
        gold: 10000,
        stone: 10000,
    };
    w.install_provinces(atlas([1, 2]));
    fixture::survey(&mut w, P0, TileCoord::new(50, 130), 5);
    governor_at(&mut w, town);
    let ticks = 12 * tick_hz(&w);
    advance(&mut w, ticks);
    let foundation = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .find(|b| b.id != town)
        .expect("reachable offset on the edge of vision");
    assert!((125..=132).contains(&foundation.footprint.min.y));
}

#[test]
fn the_card_names_the_towns_of_its_province_nearest_first_and_the_seats_it_calls_for() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let abroad = second_town_center(&mut w);
    let near = w
        .insert_building(
            P0,
            BuildingKind::TownCenter,
            TileRect::from_xywh(70, 60, 4, 4),
            true,
        )
        .unwrap();
    let governor = governor_at(&mut w, first);
    let card = w.governor_card(governor).unwrap();
    let towns: Vec<_> = card.towns.iter().flatten().copied().collect();
    let seat = w
        .office_held_by(OfficeRank::Governor, governor)
        .unwrap()
        .territory
        .seat;
    let apart = |id: EntityId| {
        let at = w.building(id).unwrap().footprint.min;
        (at.x - seat.x).pow(2) + (at.y - seat.y).pow(2)
    };
    assert!(towns.contains(&first) && towns.contains(&near));
    assert!(
        towns
            .windows(2)
            .all(|pair| apart(pair[0]) <= apart(pair[1])),
        "nearest to the seat first"
    );
    assert!(
        !towns.contains(&abroad),
        "the other province's town is not listed"
    );
    assert_eq!(card.capacity, 2, "20,000 resources call for two seats");
    assert_eq!((card.castle, card.income), (None, [0; 4]));
    let wire = w
        .building(first)
        .unwrap()
        .garrison
        .iter()
        .find_map(|g| g.governor);
    assert_eq!(wire.map(|status| status.towns), Some(card.towns));
}

#[test]
fn an_ordered_town_beside_a_taken_place_is_founded_once() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let governor = governor_at(&mut w, first);
    let near = TileCoord::new(100, 120);
    // A House on every site of the search within eight tiles of the click.
    for d in [0, 4, 8] {
        for (x, y) in [
            (0, 0),
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ] {
            if (d == 0) != ((x, y) == (0, 0)) {
                continue;
            }
            w.insert_building(
                P0,
                BuildingKind::House,
                TileRect::from_xywh(near.x + x * d, near.y + y * d, 2, 2),
                true,
            )
            .unwrap();
        }
    }
    for x in 0..4 {
        w.spawn_villager(
            P0,
            WorldPosition::from_tile_center(TileCoord::new(90 + 2 * x, 100)).unwrap(),
        )
        .unwrap();
    }
    w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(near))
        .unwrap();
    let ticks = 30 * tick_hz(&w);
    advance(&mut w, ticks);
    let founded = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .filter(|b| {
            (b.footprint.min.x - near.x).abs() <= 24 && (b.footprint.min.y - near.y).abs() <= 24
        })
        .count();
    assert_eq!(founded, 1, "one order, one town");
    assert!(!w.governor_card(governor).unwrap().held_by_king);
}
