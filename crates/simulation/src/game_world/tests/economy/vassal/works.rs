use super::*;
use crate::{DamageKind, Goal, Intent, OfficeId, OfficeRank, WorksGoal};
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
fn works_plans_only_in_the_castellans_province() {
    let (mut w, holder, _) = province_works();
    w.insert_building(
        PlayerId(0),
        BuildingKind::MiningCamp,
        TileRect::from_xywh(106, 90, 2, 2),
        true,
    )
    .unwrap();
    let fortifications = w.vassal_fortification(holder);
    assert!(fortifications.iter().any(|(kind, _)| kind.is_tower()));
    assert!(fortifications.iter().any(|(kind, _)| kind.is_wall()));
    assert!(fortifications.iter().all(|(_, rect)| rect.max.x <= 96));
    let network = w.vassal_network(holder);
    assert!(!network.is_empty());
    assert!(
        network
            .iter()
            .all(|(_, tile, end)| { tile.x < 96 && end.is_none_or(|far| far.x < 96) })
    );
}

#[test]
fn works_castellan_reports_to_a_march_office() {
    let (mut w, _, castle) = province_works();
    advance(&mut w, 130);
    let seat = OfficeId::new(castle, OfficeRank::Castellan);
    let castellan = w.office(seat).unwrap();
    let march = w.office(castellan.parent.expect("march seat")).unwrap();
    assert_eq!(march.id.rank, OfficeRank::WardenOfTheMarch);
    assert_eq!(march.player, PlayerId(0));
    assert!(march.last_report.is_some());
    let order = castellan.works_order(w.tick().0).unwrap();
    assert!(matches!(
        order.goal,
        Goal::WorksOrder(WorksGoal::Fortify { .. })
    ));
    assert_eq!(order.at, TileCoord::new(95, 114));
    let holder = castellan.holder.unwrap();
    assert!(w.vassal_fortification(holder).iter().any(|(kind, rect)| {
        *kind == BuildingKind::StoneGate && rect.contains(TileCoord::new(93, 114))
    }));
}

#[test]
fn works_repair_assigns_the_only_builder_to_a_wall_before_a_house() {
    let (mut w, holder, _) = province_works();
    w.issue_vassal_settings(PlayerId(0), holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let house = w
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(83, 96, 2, 2),
            true,
        )
        .unwrap();
    let wall = w
        .insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(86, 96, 1, 1),
            true,
        )
        .unwrap();
    let enemy = PlayerId(1);
    let raider = w
        .spawn_kind(enemy, UnitKind::Militia, from_tile(85, 96))
        .unwrap();
    for building in [house, wall] {
        let hp = w.building(building).unwrap().hp;
        w.resolve_hit(
            (raider, enemy),
            building,
            37,
            0,
            DamageKind::Melee,
            &mut Vec::new(),
        );
        assert!(w.building(building).unwrap().hp < hp);
    }
    w.kill_unit(w.lookup[&raider]); // an enemy at the wall keeps hires away (#2283)
    let worker = w.spawn_villager(PlayerId(0), from_tile(86, 97)).unwrap();
    for _ in 0..24 {
        w.advance();
        if w.economy.builders.contains_key(&worker) {
            break;
        }
    }
    assert_eq!(
        w.economy.builders.get(&worker).map(|job| job.building),
        Some(wall)
    );
    let checkpoint = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.install_provinces(split_atlas(w.config().width_tiles));
    loaded
        .restore_snapshot(&checkpoint, [0; 32], &|| false)
        .unwrap();
    w = loaded;
    for _ in 0..100 {
        w.advance();
        if w.works_defences_repaired() > 0 {
            break;
        }
    }
    let b = w.building(wall).unwrap();
    assert_eq!(b.hp, b.max_hp);
    assert!(w.building(house).is_some_and(|b| b.hp < b.max_hp));
    assert_eq!(w.works_defences_repaired(), 1);
}

#[test]
fn works_request_uses_site_office_and_replaces_its_builder() {
    let (mut w, holder, castle) = province_works();
    let player = PlayerId(0);
    production_already_built(&mut w);
    w.issue_vassal_settings(player, holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let castellan = OfficeId::new(castle, OfficeRank::Castellan);
    let request = |tile| Intent {
        goal: Goal::WorksOrder(WorksGoal::Build(BuildingKind::House)),
        at: tile,
        priority: 10,
        deadline: None,
    };
    // The top-left cell is inside, but the building crosses the boundary.
    assert!(!w.issue_works_order(player, castellan, request(TileCoord::new(95, 99))));
    let tile = TileCoord::new(89, 104);
    assert!(!w.issue_works_order(PlayerId(1), castellan, request(tile)));
    assert!(w.issue_works_order(player, castellan, request(tile)));
    let worker = w.spawn_villager(player, from_tile(88, 104)).unwrap();
    advance(&mut w, 35);
    let id = w.building_at_for(player, tile).unwrap();
    let site = OfficeId::new(id, OfficeRank::MasterBuilder);
    assert_eq!(w.office(site).unwrap().parent, Some(castellan));
    assert_eq!(w.office(site).unwrap().holder, Some(worker));
    w.issue_move(worker, from_tile(84, 105)).unwrap();
    let relief = w.spawn_villager(player, from_tile(90, 107)).unwrap();
    advance(&mut w, 40);
    assert_eq!(w.office(site).unwrap().holder, Some(relief));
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

#[test]
fn a_manual_repair_of_a_queued_defence_does_not_count_as_works() {
    let (mut w, holder, _) = province_works();
    let player = PlayerId(0);
    production_already_built(&mut w);
    w.issue_vassal_settings(player, holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let tower = w
        .insert_building(
            player,
            BuildingKind::WatchTower,
            TileRect::from_xywh(89, 103, 1, 1),
            true,
        )
        .unwrap();
    let enemy = PlayerId(1);
    let raider = w
        .spawn_kind(enemy, UnitKind::Militia, from_tile(200, 200))
        .unwrap();
    w.resolve_hit(
        (raider, enemy),
        tower,
        80,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    advance(&mut w, 40);
    assert!(
        w.office(OfficeId::new(tower, OfficeRank::MasterBuilder))
            .is_some()
    );
    let worker = w.spawn_villager(player, from_tile(88, 103)).unwrap();
    w.issue_construct(player, &[worker], tower).unwrap();
    advance(&mut w, 400);
    assert!(w.building(tower).is_some_and(|b| b.hp == b.max_hp));
    assert_eq!(w.works_defences_repaired(), 0);
}

#[test]
fn a_converted_damaged_tower_gets_works_repairs_for_its_new_owner() {
    let (mut w, holder, _) = province_works();
    let player = PlayerId(0);
    let enemy = PlayerId(1);
    production_already_built(&mut w);
    w.issue_vassal_settings(player, holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let at = TileCoord::new(89, 103);
    let old = w
        .insert_building(
            enemy,
            BuildingKind::WatchTower,
            TileRect::from_xywh(at.x, at.y, 1, 1),
            true,
        )
        .unwrap();
    let raider = w
        .spawn_kind(player, UnitKind::Militia, from_tile(200, 200))
        .unwrap();
    w.resolve_hit(
        (raider, player),
        old,
        80,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    assert!(w.convert_building(old, player));
    let tower = w.building_at_for(player, at).unwrap();
    assert!(
        w.building(tower)
            .is_some_and(|b| b.player == player && b.hp < b.max_hp)
    );
    w.spawn_villager(player, from_tile(88, 103)).unwrap();
    advance(&mut w, 400);
    assert!(w.building(tower).is_some_and(|b| b.hp == b.max_hp));
    assert_eq!(w.works_defences_repaired(), 1);
}

#[test]
fn works_reserves_the_destination_of_an_army_still_outside_the_province() {
    let (mut w, holder, _) = province_works();
    let player = PlayerId(0);
    w.issue_vassal_settings(player, holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let site = w
        .vassal_fortification(holder)
        .into_iter()
        .find(|(kind, _)| *kind == BuildingKind::Barracks)
        .unwrap()
        .1
        .min;
    w.spawn_villager(player, from_tile(87, 96)).unwrap();
    w.spawn_kind(player, UnitKind::Militia, from_tile(223, 91))
        .unwrap();
    let general = w
        .spawn_kind(player, UnitKind::General, from_tile(224, 90))
        .unwrap();
    w.issue_player_formation_move(
        player,
        &[general],
        aoe_core::Formation::Line,
        from_tile(site.x, site.y),
        false,
        false,
    )
    .unwrap();
    advance(&mut w, 96);
    assert!(w.building_at_for(player, site).is_none(), "{site:?}");
}

#[test]
fn the_crossing_keeps_its_towers_on_a_regular_replan() {
    let (mut w, holder, _) = province_works();
    advance(&mut w, 130);
    let crossing_towers = |w: &mut GameWorld| {
        w.vassal_fortification(holder)
            .into_iter()
            .filter_map(|(kind, rect)| {
                (kind.is_tower()
                    && rect.min.x.abs_diff(90) <= 2
                    && (rect.min.y.abs_diff(110) <= 2 || rect.min.y.abs_diff(118) <= 2))
                    .then_some(rect)
            })
            .collect::<Vec<_>>()
    };
    let original = crossing_towers(&mut w);
    assert_eq!(original.len(), 2);
    for &rect in &original {
        w.insert_building(PlayerId(0), BuildingKind::WatchTower, rect, true)
            .unwrap();
    }
    w.tick.0 += 1_500;
    assert_eq!(crossing_towers(&mut w), original);
}

#[test]
fn works_request_waits_for_the_local_player_order_and_castellan() {
    let (mut w, holder, castle) = province_works();
    let player = PlayerId(0);
    let to = OfficeId::new(castle, OfficeRank::Castellan);
    let steward = w.office_held_by(OfficeRank::Steward, holder).unwrap().id;
    let call = |tile| {
        Intent::ongoing(
            Goal::WorksOrder(WorksGoal::Build(BuildingKind::House)),
            tile,
        )
    };
    let requested = TileCoord::new(89, 107);
    let directed = TileCoord::new(89, 103);
    w.spawn_villager(player, from_tile(87, 105)).unwrap();
    assert!(!w.request_works(steward, to, call(TileCoord::new(100, 103))));
    assert!(w.request_works(steward, to, call(requested)));
    assert!(w.issue_works_order(player, to, call(directed)));
    w.issue_ungarrison(player, castle, Some(holder)).unwrap();
    let warden = w.office(to).unwrap().parent.unwrap();
    assert!(w.office(warden).unwrap().holder.is_none());
    advance(&mut w, 20);
    assert!(w.building_at_for(player, directed).is_none());
    let replacement = staffing(&mut w, castle);
    assert_eq!(w.office(warden).unwrap().holder, Some(replacement));
    advance(&mut w, 80);
    let ordered = w.building_at_for(player, directed).unwrap();
    let requested = w.building_at_for(player, requested).unwrap();
    assert!(ordered < requested);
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

#[path = "works/border.rs"]
mod border;
