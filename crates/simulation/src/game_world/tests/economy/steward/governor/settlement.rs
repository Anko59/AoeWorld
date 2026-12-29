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
    // Give the Governor exactly the site and appointment above the realm floor.
    let held = w.player_economy(P0).unwrap().manager_reserve()[2];
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = held + site + steward;
    assert_eq!(
        w.player_economy(P0).unwrap().manager_stock().gold,
        site + steward
    );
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
    assert!(w.player_economy(P0).unwrap().manager_stock().gold >= steward);
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold += vassal;
    advance(&mut w, 10 * hz);
    assert!(queued(&w));
}
