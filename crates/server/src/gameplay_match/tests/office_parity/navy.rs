use super::*;
use aoe_map::WaterKind;

fn wet(world: &GameWorld, at: TileCoord) -> bool {
    matches!(world.terrain(), aoe_simulation::Terrain::Map { generator, .. }
        if generator.tile_at(at).is_some_and(|tile|
            matches!(tile.water, WaterKind::River | WaterKind::Lake | WaterKind::Ocean)))
}

fn ships_and_dock(world: &mut GameWorld) -> (Vec<EntityId>, TileCoord) {
    let mid = TileCoord::new(
        world.config().width_tiles / 2,
        world.config().height_tiles / 2,
    );
    let player = PlayerId(0);
    world.set_fog_disabled(true);
    let (shore, starts, target) = around(mid, 256)
        .step_by(4)
        .filter(|&at| wet(world, at))
        .find_map(|center| {
            let starts: Vec<_> = around(center, 4)
                .filter(|&at| distance(at, center) >= 3 && wet(world, at))
                .step_by(2)
                .take(6)
                .collect();
            if starts.len() != 6 {
                return None;
            }
            let shore = around(center, 10).find(|&at| {
                world
                    .validate_building_placement(player, BuildingKind::Dock, at)
                    .is_ok()
            })?;
            Some((shore, starts, center))
        })
        .expect("France has a navigable source river with a Dock contact");
    let rule = BUILDING_RULES
        .iter()
        .find(|rule| rule.kind == BuildingKind::Dock)
        .unwrap();
    let mut setup = world.stage_list();
    setup.units.clear();
    setup.buildings = vec![StageBuilding {
        player,
        kind: BuildingKind::Dock,
        footprint: TileRect::from_xywh(shore.x, shore.y, rule.side, rule.depth),
    }];
    setup.players.clear();
    assert_eq!(world.apply_stage_list(&setup).buildings_placed, 1);
    let fleet = starts
        .into_iter()
        .map(|at| world.spawn_kind(player, UnitKind::Galley, pos(at)).unwrap())
        .collect();
    world.set_fog_disabled(false);
    (fleet, target)
}

#[tokio::test]
async fn navy_offices_on_source_france() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/office-france");
    if !path.is_dir() {
        eprintln!("naval parity requires the source France package in local-assets/office-france");
        return;
    }
    let packages = crate::map_store::load(Some(&path)).unwrap();
    let (hash, package) = packages.iter().next().expect("France package");
    assert_eq!(packages.len(), 1);
    assert_eq!(package.request.center_latitude_e7, 466_000_000);
    assert_eq!(package.request.center_longitude_e7, 25_000_000);
    crate::map_store::navigation::prepare_package(package, Some(&path), &|| false, &|_, _| {})
        .unwrap();
    let mut world = HeadlessMatch::bare_world(&path, hash).await.unwrap();
    let _marches = towns(&mut world);
    let (fleet, target) = ships_and_dock(&mut world);
    let starts: Vec<_> = fleet
        .iter()
        .map(|&id| world.unit(id).unwrap().position)
        .collect();
    assert!(world.issue_navy_patrol_selection(PlayerId(0), &fleet, pos(target)));
    let cpu = process_cpu_ticks();
    let began = Instant::now();
    let mut moved = vec![false; fleet.len()];
    let mut phases = [std::time::Duration::ZERO; 10];
    for _ in 0..TICKS {
        let mut start = Instant::now();
        world.advance_with_probe(&mut |_| true, &mut |phase| {
            let now = Instant::now();
            phases[phase as usize] += now - start;
            start = now;
        });
        for (&id, (start, moved)) in fleet.iter().zip(starts.iter().zip(&mut moved)) {
            *moved |= world.unit(id).is_some_and(|unit| unit.position != *start);
        }
    }
    let elapsed = began.elapsed().as_secs_f64();
    let process_cpu_ticks = process_cpu_ticks()
        .zip(cpu)
        .map(|(after, before)| after - before);
    let moved = moved.into_iter().filter(|&moved| moved).count();
    let output = serde_json::json!({"map": hash, "seed": 93, "seats": SEATS, "ticks": TICKS,
        "workers": world.movement_worker_count(), "fleet": fleet.len(), "ships_moved": moved,
        "ticks_per_second": TICKS as f64 / elapsed, "process_cpu_ticks": process_cpu_ticks,
        "phases_ms": phases.map(|phase| phase.as_secs_f64() * 1_000.0),
        "hash": world.canonical_hash_hex()});
    let evidence = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/navy-parity.json");
    std::fs::write(evidence, serde_json::to_vec_pretty(&output).unwrap()).unwrap();
    println!("{output}");
    assert_eq!(moved, fleet.len());
}
