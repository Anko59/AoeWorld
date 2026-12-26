//! Provincial staffing on an atlas large enough for more than six districts.
use super::*;

fn large_province() -> (GameWorld, EntityId) {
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
