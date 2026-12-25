//! Seeded management parity on a locally prepared, source-backed France map.
use super::super::{MatchRules, headless::HeadlessMatch, seats::{Plan, place_villages_observed}};
use aoe_core::{EntityId, Formation, PlayerId, TileCoord, TileRect, WorldPosition};
use aoe_simulation::{
    Age, BUILDING_RULES, BuildingKind, GameWorld, StageBuilding, StagePlayer, Stockpile, UnitKind,
    UnitTask,
};
use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
    sync::atomic::AtomicUsize,
    time::Instant,
};

const SEATS: usize = 8;
const TICKS: usize = 1_200;

#[path = "office_parity/navy.rs"]
mod navy;

fn process_cpu_ticks() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

struct March {
    player: PlayerId,
    members: Vec<EntityId>,
    start: WorldPosition,
    goal: TileCoord,
    arrival: Option<u64>,
}

fn pos(tile: TileCoord) -> WorldPosition {
    WorldPosition::from_tile_center(tile).unwrap()
}

fn around(center: TileCoord, radius: i32) -> impl Iterator<Item = TileCoord> {
    (-radius..=radius).flat_map(move |dy| {
        (-radius..=radius).map(move |dx| TileCoord::new(center.x + dx, center.y + dy))
    })
}

fn garrison_keeper(world: &mut GameWorld, player: PlayerId, kind: UnitKind, building: EntityId) {
    let fp = world.building(building).unwrap().footprint;
    let perimeter = (fp.min.x..fp.max.x)
        .flat_map(|x| [TileCoord::new(x, fp.min.y - 1), TileCoord::new(x, fp.max.y)])
        .chain(
            (fp.min.y..fp.max.y)
                .flat_map(|y| [TileCoord::new(fp.min.x - 1, y), TileCoord::new(fp.max.x, y)]),
        );
    let seat = perimeter
        .into_iter()
        .find(|&tile| world.tile_passable(tile))
        .unwrap();
    let keeper = world.spawn_kind(player, kind, pos(seat)).unwrap();
    world.issue_garrison(player, keeper, building).unwrap();
}

fn distance(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

fn connected_ground(world: &GameWorld, at: TileCoord) -> Vec<TileCoord> {
    let mut seeds: Vec<_> = around(at, 12).collect();
    seeds.sort_by_key(|&tile| distance(tile, at));
    let mut visited = BTreeSet::new();
    let mut widest = Vec::new();
    for start in seeds {
        if visited.contains(&start) || !world.tile_passable(start) {
            continue;
        }
        visited.insert(start);
        let mut queue = VecDeque::from([start]);
        let mut ground = Vec::new();
        while let Some(tile) = queue.pop_front() {
            ground.push(tile);
            for (x, y) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let next = TileCoord::new(tile.x + x, tile.y + y);
                if distance(at, next) <= 42
                    && !visited.contains(&next)
                    && world.tile_passable(next)
                    && world.terrain().crossable(tile, next, world.config())
                {
                    visited.insert(next);
                    queue.push_back(next);
                }
            }
        }
        if ground.len() > 57 && ground.iter().any(|&tile| distance(ground[56], tile) >= 26) {
            return ground;
        }
        if ground.len() > widest.len() {
            widest = ground;
        }
    }
    widest
}

fn towns(world: &mut GameWorld) -> Vec<March> {
    world.set_fog_disabled(true);
    world.set_limits(MatchRules::default().limits(SEATS));
    let mut starts = Vec::new();
    let plan = Plan::new(world, SEATS, Some(93), &|| false).unwrap();
    place_villages_observed(
        world,
        &plan,
        &AtomicUsize::new(0),
        &|| false,
        &mut super::super::seats::default_rules,
        &mut |_, _, found, _| starts.push(found),
    )
    .unwrap();
    let mut setup = world.stage_list();
    setup.units.clear();
    setup.buildings.clear();
    setup.players.clear();
    let rules = BUILDING_RULES
        .iter()
        .find(|r| r.kind == BuildingKind::Castle)
        .unwrap();
    for (index, &at) in starts.iter().enumerate() {
        let player = PlayerId(index as u16);
        let castle = around(at, 30)
            .filter(|tile| (tile.x - at.x).abs() + (tile.y - at.y).abs() >= 15)
            .find(|&tile| {
                world
                    .validate_building_placement(player, BuildingKind::Castle, tile)
                    .is_ok()
            })
            .expect("a castle site in the seeded village");
        setup.buildings.push(StageBuilding {
            player,
            kind: BuildingKind::Castle,
            footprint: TileRect::from_xywh(castle.x, castle.y, rules.side, rules.depth),
        });
        setup.players.push(StagePlayer {
            player,
            age: Age::Castle,
            stockpile: Stockpile {
                food: 8_000,
                wood: 8_000,
                gold: 8_000,
                stone: 8_000,
            },
        });
    }
    let placed = world.apply_stage_list(&setup);
    assert_eq!(placed.buildings_placed, starts.len());

    starts
        .into_iter()
        .enumerate()
        .filter_map(|(index, at)| {
            let player = PlayerId(index as u16);
            let town = world
                .buildings()
                .find(|b| b.player == player && b.kind == BuildingKind::TownCenter)
                .unwrap()
                .id;
            garrison_keeper(world, player, UnitKind::Steward, town);
            let castle = world
                .buildings()
                .find(|b| b.player == player && b.kind == BuildingKind::Castle)
                .unwrap()
                .id;
            garrison_keeper(world, player, UnitKind::Vassal, castle);
            let ground = connected_ground(world, at);
            assert!(!ground.is_empty(), "the town has reachable land");
            let mut tiles = ground.iter().copied();
            for tile in tiles.by_ref().take(32) {
                world.spawn_villager(player, pos(tile)).unwrap();
            }
            // Some real coast and slope starts have room for workers and a
            // castle but no connected 26-tile objective for a seeded army.
            let goal = ground.get(56).and_then(|&start| {
                ground
                    .iter()
                    .copied()
                    .find(|&tile| distance(start, tile) >= 26)
            })?;
            let members = tiles
                .by_ref()
                .take(24)
                .map(|tile| {
                    world
                        .spawn_kind(player, UnitKind::Militia, pos(tile))
                        .unwrap()
                })
                .collect::<Vec<_>>();
            assert_eq!(members.len(), 24);
            let start = pos(tiles.next().unwrap());
            let commander = world.spawn_kind(player, UnitKind::General, start).unwrap();
            assert!(
                members
                    .iter()
                    .all(|&id| world.general_controller(id) == Some(commander))
            );
            let members = world
                .units()
                .filter(|unit| world.general_controller(unit.id) == Some(commander))
                .map(|unit| unit.id)
                .collect();
            world
                .issue_player_formation_move(
                    player,
                    &[commander],
                    Formation::Line,
                    pos(goal),
                    false,
                    false,
                )
                .unwrap();
            Some(March {
                player,
                members,
                start,
                goal,
                arrival: None,
            })
        })
        .collect()
}

#[tokio::test]
async fn office_parity_on_source_france() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/office-france");
    if !path.is_dir() {
        eprintln!(
            "office parity requires a source-backed France package in local-assets/office-france"
        );
        return;
    }
    let packages = crate::map_store::load(Some(&path)).unwrap();
    let (hash, package) = packages.iter().next().expect("France package");
    assert_eq!(packages.len(), 1);
    assert!(package.environment.samples_per_axis > 0);
    assert_eq!(package.request.center_latitude_e7, 466_000_000);
    assert_eq!(package.request.center_longitude_e7, 25_000_000);
    crate::map_store::navigation::prepare_package(package, Some(&path), &|| false, &|_, _| {})
        .expect("prepare static navigation outside the measured window");
    let mut world = HeadlessMatch::bare_world(&path, hash).await.unwrap();
    assert!(
        matches!(world.terrain(), aoe_simulation::Terrain::Map { generator, .. }
        if generator.has_static_navigation())
    );
    let mut marches = towns(&mut world);
    let cpu_before = process_cpu_ticks();
    let began = Instant::now();
    let mut phases = [std::time::Duration::ZERO; 10];
    let (mut idle, mut villagers) = (0, 0);
    for step in 1..=TICKS {
        let mut start = Instant::now();
        world.advance_with_probe(&mut |_| true, &mut |phase| {
            let now = Instant::now();
            phases[phase as usize] += now - start;
            start = now;
        });
        for unit in world
            .units()
            .filter(|u| u.hp > 0 && u.kind == UnitKind::Villager)
        {
            villagers += 1;
            idle += usize::from(unit.task == UnitTask::Idle);
        }
        for march in &mut marches {
            let arrived = march
                .members
                .iter()
                .filter(|&&id| {
                    world.unit(id).is_some_and(|u| {
                        world.formation_destination_slot(id) == Some(u.position)
                            && distance(u.position.tile_floor(), march.goal) <= 16
                            && distance(u.position.tile_floor(), march.start.tile_floor()) > 10
                    })
                })
                .count();
            if march.arrival.is_none() && arrived * 5 >= march.members.len() * 4 {
                march.arrival = Some(step as u64);
            }
        }
    }
    let elapsed = began.elapsed().as_secs_f64();
    let cpu_ticks = process_cpu_ticks()
        .zip(cpu_before)
        .map(|(after, before)| after - before);
    let arrivals: Vec<_> = marches.iter().map(|march| march.arrival).collect();
    let complete = world
        .buildings()
        .filter(|building| building.is_complete())
        .count();
    let foundations = world.buildings().count() - complete;
    let metrics = serde_json::json!({"map": hash, "seed": 93, "seats": SEATS, "ticks": TICKS,
        "navigation": "prebuilt static",
        "workers": world.movement_worker_count(),
        "process_cpu_ticks": cpu_ticks,
        "management_phase_ms": phases[aoe_simulation::TickPhase::StewardEconomy as usize].as_secs_f64() * 1_000.0,
        "idle_percent": 100.0 * idle as f64 / villagers as f64, "buildings": complete,
        "foundations": foundations, "army_80_percent_arrival_ticks": arrivals,
        "ticks_per_second": TICKS as f64 / elapsed, "hash": world.canonical_hash_hex()});
    let evidence =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/office-parity.json");
    std::fs::write(evidence, serde_json::to_vec_pretty(&metrics).unwrap()).unwrap();
    println!("{metrics}");
    for march in &marches {
        if march.arrival.is_none() {
            report_stalled(&world, march);
        }
    }
    assert!(arrivals.iter().all(Option::is_some), "{arrivals:?}");
}

fn report_stalled(world: &GameWorld, march: &March) {
    eprintln!(
        "seat {:?} stalled from {:?} to {:?}",
        march.player,
        march.start.tile_floor(),
        march.goal,
    );
    let units: Vec<_> = march
        .members
        .iter()
        .filter_map(|&id| {
            let u = world.unit(id)?;
            let slot = world
                .formation_destination_slot(id)
                .map(WorldPosition::tile_floor);
            let order = world.movement_order(id).map(|o| o.destination.tile_floor());
            Some((
                id,
                u.position.tile_floor(),
                slot,
                order,
                u.task,
                world.movement_failure(id),
            ))
        })
        .collect();
    eprintln!("units: {units:?}");
    let sites: Vec<_> = world
        .buildings()
        .filter(|b| distance(b.footprint.min, march.goal) <= 12)
        .map(|b| (b.kind, b.footprint, b.is_complete()))
        .collect();
    eprintln!("sites near goal: {sites:?}");
}
