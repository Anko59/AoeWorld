use super::*;
use crate::{DamageKind, OfficeRank};
use aoe_map::{
    CHUNK_TILES, ChunkRun, CrossingKind, Province, ProvinceAtlas, ProvinceCrossing,
    ProvinceNeighbor,
};

fn split_atlas(side: i32) -> ProvinceAtlas {
    let columns = side / CHUNK_TILES;
    let provinces = [1, 2]
        .into_iter()
        .map(|id| {
            let runs: Vec<_> = (0..columns)
                .flat_map(|y| (0..columns).map(move |x| (x, y)))
                .filter(|&(x, _)| (x < 3) == (id == 1))
                .map(|(x, y)| ChunkRun {
                    chunk: (y * columns + x) as u32,
                    start: 0,
                    len: (CHUNK_TILES * CHUNK_TILES) as u16,
                })
                .collect();
            let seat = TileCoord::new(if id == 1 { 70 } else { 110 }, 90);
            let (inside, outside) = if id == 1 { (95, 96) } else { (96, 95) };
            Province {
                id,
                area: runs.iter().map(|run| u32::from(run.len)).sum(),
                centre: seat,
                seat,
                harbour: None,
                terrain: Default::default(),
                resources: Default::default(),
                runs,
                neighbors: vec![ProvinceNeighbor {
                    id: 3 - id,
                    crossing: Some(ProvinceCrossing {
                        from: TileCoord::new(inside, 114),
                        to: TileCoord::new(outside, 114),
                        kind: CrossingKind::Pass,
                        walking_seconds: 1,
                    }),
                }],
            }
        })
        .collect();
    ProvinceAtlas { side, provinces }
}

fn staffing(w: &mut GameWorld, castle: EntityId) -> EntityId {
    let b = w.building(castle).unwrap();
    let holder = w
        .spawn_kind(
            b.player,
            UnitKind::Vassal,
            from_tile(b.footprint.min.x - 1, b.footprint.min.y + 2),
        )
        .unwrap();
    w.issue_garrison(PlayerId(0), holder, castle).unwrap();
    advance(w, 2);
    holder
}

fn from_tile(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn production_already_built(w: &mut GameWorld) {
    for (kind, x) in [
        (BuildingKind::Barracks, 73),
        (BuildingKind::ArcheryRange, 77),
        (BuildingKind::Stable, 81),
    ] {
        w.insert_building(PlayerId(0), kind, TileRect::from_xywh(x, 90, 3, 3), true)
            .unwrap();
    }
}

fn province_works() -> (GameWorld, EntityId, EntityId) {
    let (mut w, _, _) = village();
    let villagers: Vec<_> = w
        .units()
        .filter(|unit| unit.kind == UnitKind::Villager)
        .map(|unit| unit.id)
        .collect();
    for villager in villagers {
        w.kill_unit(w.lookup[&villager]);
        w.remove_unit(villager);
    }
    w.install_provinces(split_atlas(w.config().width_tiles));
    w.set_fog_disabled(true);
    w.remove_animals(crate::AnimalKind::Wolf);
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let castle = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(90, 90, 4, 4),
            true,
        )
        .unwrap();
    let holder = staffing(&mut w, castle);
    (w, holder, castle)
}

#[test]
fn an_unreachable_wall_does_not_hide_a_reachable_works_repair() {
    let (mut w, holder, _) = province_works();
    let player = PlayerId(0);
    production_already_built(&mut w);
    w.issue_vassal_settings(player, holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let mut wall_at = |x, y| {
        w.insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(x, y, 1, 1),
            true,
        )
        .unwrap()
    };
    let enclosed = wall_at(86, 96);
    let accessible = wall_at(86, 105);
    for (x, y) in (85..=87).flat_map(|x| (95..=97).map(move |y| (x, y))) {
        if (x, y) != (86, 96) {
            wall_at(x, y);
        }
    }
    let enemy = PlayerId(1);
    let raider = w
        .spawn_kind(enemy, UnitKind::Militia, from_tile(200, 200))
        .unwrap();
    for building in [enclosed, accessible] {
        w.resolve_hit(
            (raider, enemy),
            building,
            50,
            0,
            DamageKind::Melee,
            &mut Vec::new(),
        );
    }
    w.spawn_villager(player, from_tile(86, 106)).unwrap();
    advance(&mut w, 180);
    assert!(w.building(enclosed).is_some_and(|b| b.hp < b.max_hp));
    assert!(w.building(accessible).is_some_and(|b| b.hp == b.max_hp));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn province_works_replay_agrees_at_one_and_four_workers() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _, _) = province_works();
                let player = PlayerId(0);
                let castle = w
                    .insert_building(
                        player,
                        BuildingKind::Castle,
                        TileRect::from_xywh(110, 90, 4, 4),
                        true,
                    )
                    .unwrap();
                staffing(&mut w, castle);
                for x in [84, 85, 86, 108, 109, 110] {
                    w.spawn_villager(player, from_tile(x, 100)).unwrap();
                }
                advance(&mut w, 320);
                assert!(
                    w.offices()
                        .any(|office| office.id.rank == OfficeRank::MasterBuilder)
                );
                w.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}
