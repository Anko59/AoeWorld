//! Provincial staffing on an atlas large enough for more than six districts.
use super::*;

pub(super) fn large_province() -> (GameWorld, EntityId) {
    let side = 448;
    let mut w = GameWorld::new(WorldConfig::new(side, side, Seed(7)).unwrap()).unwrap();
    let seat = TileCoord::new(220, 220);
    w.initialize_village(P0, seat).unwrap();
    let first = w.buildings().next().unwrap().id;
    let runs = (0..(side / CHUNK_TILES).pow(2))
        .map(|chunk| ChunkRun {
            chunk: chunk as u32,
            start: 0,
            len: (CHUNK_TILES * CHUNK_TILES) as u16,
        })
        .collect();
    w.install_provinces(ProvinceAtlas {
        side,
        provinces: vec![Province {
            id: 1,
            area: (side * side) as u32,
            centre: seat,
            seat,
            harbour: None,
            terrain: Default::default(),
            resources: [30_000; 4],
            runs,
            neighbors: Vec::new(),
        }],
    });
    let p = w.economy.players.get_mut(&P0).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 50_000,
        wood: 50_000,
        gold: 50_000,
        stone: 50_000,
    };
    (w, first)
}

#[test]
fn nine_districts_staff_separated_towns_and_four_castles_then_honour_an_extra_order() {
    let (mut w, first) = large_province();
    for x in [60, 220, 380] {
        for y in [60, 220, 380] {
            if (x, y) != (220, 220) {
                w.insert_building(
                    P0,
                    BuildingKind::TownCenter,
                    TileRect::from_xywh(x, y, 4, 4),
                    true,
                )
                .unwrap();
            }
        }
    }
    for (x, y) in [(100, 100), (100, 340), (340, 100), (340, 340), (105, 100)] {
        w.insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(x, y, 4, 4),
            true,
        )
        .unwrap();
    }
    let id = governor_at(&mut w, first);
    let hz = tick_hz(&w);
    advance(&mut w, 100 * hz);
    let card = w.governor_card(id).unwrap();
    assert_eq!((card.capacity, card.stewards, card.vassals), (9, 9, 4));
    assert_eq!(
        w.player_buildings_of(P0, BuildingKind::Castle)
            .filter(|b| sitting(&w, b.id, UnitKind::Vassal).is_some())
            .count(),
        4
    );
    let extra = TileCoord::new(80, 60);
    let town = w
        .insert_building(
            P0,
            BuildingKind::TownCenter,
            TileRect::from_xywh(80, 60, 4, 4),
            true,
        )
        .unwrap();
    w.issue_governor_order(P0, id, GovernorOrder::TrainSteward(extra))
        .unwrap();
    advance(&mut w, 65 * hz);
    assert!(sitting(&w, town, UnitKind::Steward).is_some());
    assert_eq!(w.governor_card(id).unwrap().stewards, 10);
}

#[test]
fn a_held_town_order_keeps_its_wood_and_stone_across_provinces_until_release() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let castle = castle_in_second_province(&mut w);
    let other = governor_at(&mut w, castle);
    // The order cannot yet be placed. A different province has open ground.
    w.issue_governor_order(P0, other, GovernorOrder::FoundTown(TileCoord::new(1, 1)))
        .unwrap();
    governor_at(&mut w, first);
    let cost = w.building_cost(P0, BuildingKind::TownCenter);
    let stock = &mut w.economy.players.get_mut(&P0).unwrap().stockpile;
    stock.wood = cost.wood;
    stock.stone = cost.stone;
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    assert_eq!(w.governor_centres_funded(), 0);
    assert!(w.governor_card(other).unwrap().held_by_king);
    w.issue_governor_order(P0, other, GovernorOrder::Release)
        .unwrap();
    w.issue_ungarrison(P0, castle, Some(other)).unwrap();
    advance(&mut w, 10 * hz);
    assert_eq!(w.governor_centres_funded(), 1);
}

#[test]
fn unpaid_soldiers_keep_their_gold_before_an_automatic_appointment() {
    let (mut w, first) = world_with_provinces([21, 22]);
    w.insert_building(
        P0,
        BuildingKind::Barracks,
        TileRect::from_xywh(110, 110, 3, 3),
        true,
    )
    .unwrap();
    let governor = governor_at(&mut w, first);
    let at = WorldPosition::from_tile_center(TileCoord::new(110, 120)).unwrap();
    let order = w
        .issue_raise_army(
            P0,
            at,
            &aoe_core::ArmyMix(vec![(UnitKind::Militia as u16, 20)]),
        )
        .unwrap();
    let gold = w
        .player_unit_training(P0, UnitKind::Steward)
        .unwrap()
        .cost
        .gold;
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = gold;
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    assert!(
        !w.building(first)
            .unwrap()
            .queued_units()
            .any(|k| k == UnitKind::Steward)
    );
    w.issue_cancel_army(P0, order).unwrap();
    advance(&mut w, 10 * hz);
    assert!(
        w.building(first)
            .unwrap()
            .queued_units()
            .any(|k| k == UnitKind::Steward)
    );
    assert_eq!(w.governor_card(governor).unwrap().capacity, 2);
}

#[test]
fn one_town_settles_a_large_province_in_sequence() {
    let (mut w, first) = large_province();
    w.set_tick_hz(5);
    // No tree grows here, and eight domains lay their farms from this stock.
    w.economy.players.get_mut(&P0).unwrap().stockpile.wood = 1_000_000;
    for x in [110, 330] {
        for y in [110, 330] {
            fixture::survey(&mut w, P0, TileCoord::new(x, y), 175);
        }
    }
    let id = governor_at(&mut w, first);
    let hz = tick_hz(&w);
    let mut previous = 1;
    for _ in 0..900 {
        advance(&mut w, 5 * hz);
        let towns: Vec<_> = w
            .player_buildings_of(P0, BuildingKind::TownCenter)
            .collect();
        assert!(towns.iter().filter(|t| !t.is_complete()).count() <= 1);
        assert!(towns.len() <= previous + 1);
        previous = towns.len();
        if w.governor_card(id).unwrap().stewards == 9 {
            assert_eq!(towns.len(), 9);
            assert_eq!(w.governor_centres_funded(), 8);
            for t in &towns {
                assert!(t.is_complete() && sitting(&w, t.id, UnitKind::Steward).is_some());
                let at = t.footprint.min;
                for u in towns.iter().filter(|u| u.id != t.id) {
                    let other = u.footprint.min;
                    assert!((at.x - other.x).pow(2) + (at.y - other.y).pow(2) >= 64 * 64);
                }
            }
            return;
        }
    }
    let stock = w.player_economy(P0).unwrap().stockpile;
    let unfinished = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .find(|t| !t.is_complete());
    panic!(
        "{previous} towns, waits {:?}, {stock:?}, unfinished {:?}",
        w.governor_card(id).unwrap().stops,
        unfinished.map(|t| t.footprint.min)
    );
}

#[test]
fn an_appointment_waits_behind_the_owners_villager() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let governor = governor_at(&mut w, first);
    w.issue_train(P0, first, UnitKind::Villager).unwrap();
    let at = w.building(first).unwrap().footprint.min;
    w.issue_governor_order(P0, governor, GovernorOrder::TrainSteward(at))
        .unwrap();
    advance(&mut w, 2);
    assert_eq!(
        w.building(first)
            .unwrap()
            .queued_units()
            .collect::<Vec<_>>(),
        [UnitKind::Villager, UnitKind::Steward]
    );
}

#[test]
fn two_nearby_royal_appointments_do_not_leave_the_far_district_empty() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let other = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .find(|b| b.id != first)
        .unwrap()
        .id;
    seated_steward(&mut w, first);
    seated_steward(&mut w, other);
    let id = governor_at(&mut w, first);
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    assert_eq!(w.governor_card(id).unwrap().stewards, 2);
    assert_eq!(w.governor_centres_funded(), 1);
    let founded = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .find(|b| !b.is_complete())
        .unwrap()
        .footprint
        .min;
    for town in [first, other] {
        let at = w.building(town).unwrap().footprint.min;
        assert!((at.x - founded.x).pow(2) + (at.y - founded.y).pow(2) >= 64 * 64);
    }
}

#[test]
fn the_next_vassal_leaves_the_new_towns_steward_money_alone() {
    let (mut w, town) = world_with_provinces([21, 22]);
    seated_steward(&mut w, town);
    w.insert_building(
        P0,
        BuildingKind::Castle,
        TileRect::from_xywh(40, 120, 4, 4),
        true,
    )
    .unwrap();
    let governor = governor_at(&mut w, town);
    let at = WorldPosition::from_tile_center(TileCoord::new(84, 88)).unwrap();
    w.spawn_villager(P0, at).unwrap();
    let steward = w
        .player_unit_training(P0, UnitKind::Steward)
        .unwrap()
        .cost
        .gold;
    let vassal = w
        .player_unit_training(P0, UnitKind::Vassal)
        .unwrap()
        .cost
        .gold;
    let site = w.building_cost(P0, BuildingKind::TownCenter).gold;
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = site + steward;
    let queued = |w: &GameWorld| {
        w.player_buildings_of(P0, BuildingKind::Castle)
            .any(|b| b.queued_units().any(|u| u == UnitKind::Vassal))
    };
    let hz = tick_hz(&w);
    // His Steward has every villager at a site now and then: the town may wait
    // for a free one, and the Vassal is not bought from its money meanwhile.
    for _ in 0..12 {
        advance(&mut w, 5 * hz);
        assert!(!queued(&w), "the town's money went to a Vassal");
        if w.governor_centres_funded() > 0 {
            break;
        }
    }
    assert_eq!(
        w.governor_centres_funded(),
        1,
        "waits {:?}, {:?}",
        w.governor_card(governor).unwrap().stops,
        w.player_economy(P0).unwrap().stockpile
    );
    assert!(!queued(&w));
    assert!(w.player_economy(P0).unwrap().stockpile.gold >= steward);
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold += vassal;
    advance(&mut w, 10 * hz);
    assert!(queued(&w));
}

#[test]
fn a_distant_vassal_claims_its_castle_until_the_king_redirects_it() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let castle = w
        .insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(110, 210, 4, 4),
            true,
        )
        .unwrap();
    let governor = governor_at(&mut w, first);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let officer = w.spawn_kind(P0, UnitKind::Vassal, at(25, 70)).unwrap();
    w.issue_garrison(P0, officer, castle).unwrap();
    assert_eq!(w.governor_card(governor).unwrap().vassals, 1);
    let hz = tick_hz(&w);
    let pending = |w: &GameWorld| {
        w.building(castle)
            .unwrap()
            .queued_units()
            .any(|kind| kind == UnitKind::Vassal)
    };
    advance(&mut w, 10 * hz);
    assert!(!pending(&w));
    w.issue_move(officer, at(25, 50)).unwrap();
    assert_eq!(w.governor_card(governor).unwrap().vassals, 0);
    advance(&mut w, 10 * hz);
    assert!(pending(&w));
}
