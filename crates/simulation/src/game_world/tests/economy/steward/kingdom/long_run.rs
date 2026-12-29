//! Multi-domain measurement on the ordinary prepared-map river terrain.
//! Synthetic geography, real navigation, finite trees, building and income rules.
use super::*;

fn fixture() -> (GameWorld, Vec<EntityId>) {
    let mut w = crate::game_world::terrain_fixtures::build("river").world;
    let old: Vec<_> = w.units().map(|u| u.id).collect();
    for id in old {
        w.kill_unit(w.lookup[&id]);
        w.remove_unit(id);
    }
    w.initialize_village(PlayerId(0), TileCoord::new(40, 40))
        .unwrap();
    let old: Vec<_> = w.units().map(|u| u.id).collect();
    for id in old {
        w.kill_unit(w.lookup[&id]);
        w.remove_unit(id);
    }
    let old: Vec<_> = w.buildings().map(|b| b.id).collect();
    for id in old {
        w.remove_building(id);
    }
    // Removing the start village releases the King. Seat him again so
    // the river towns start with exactly the requested field workers.
    let crown = w.king(PlayerId(0)).unwrap().0;
    w.economy.players.get_mut(&PlayerId(0)).unwrap().age = Age::Castle;
    reserves(&mut w, 20_000, 20_000, 20_000, 20_000);
    let mut workers = Vec::new();
    for &(x, base_y) in &[(48, 40), (120, 40)] {
        let town_center = place_near(&mut w, BuildingKind::TownCenter, TileCoord::new(x, base_y));
        if workers.is_empty() {
            assert!(w.shelter_restored(crown, town_center, Default::default()));
        }
        for y in [20, 25, 30, 35] {
            place_near(
                &mut w,
                BuildingKind::House,
                TileCoord::new(x - 15, base_y + y - 40),
            );
        }
        place_near(&mut w, BuildingKind::Mill, TileCoord::new(x, base_y + 15));
        place_near(
            &mut w,
            BuildingKind::LumberCamp,
            TileCoord::new(x, base_y + 25),
        );
        if let Terrain::Map { generator, overlay } = &mut w.terrain {
            for y in base_y + 30..base_y + 36 {
                for dx in -8..8 {
                    overlay
                        .insert_starting_resource(
                            generator,
                            ResourceNode::starting(TileCoord::new(x + dx, y), ResourceKind::Wood)
                                .unwrap(),
                        )
                        .unwrap();
                }
            }
        }
        w.resource_collision_changed();
        // The measurement reserves one ruler per town before its Steward.
        // The capital already has the village King. A second placeholder
        // there shifts every Steward's id and hence its audit and retry
        // schedule, changing the idle time we compare across views.
        if !workers.is_empty() {
            let placeholder = workers_near(&mut w, TileCoord::new(x - 1, base_y), 1)[0];
            w.kill_unit(w.lookup[&placeholder]);
            w.remove_unit(placeholder);
        }
        // The discarded start village's seeded kit may occupy a tile beside
        // the Town Center, so the Steward takes the first free one nearby; it
        // garrisons straight away and its spawn tile is not part of the measure.
        let steward = (0..25)
            .find_map(|i| {
                w.spawn_kind(
                    PlayerId(0),
                    UnitKind::Steward,
                    position(TileCoord::new(x - 1 + i % 5 - 2, base_y + i / 5 - 2)),
                )
                .ok()
            })
            .unwrap();
        w.issue_garrison(PlayerId(0), steward, town_center).unwrap();
        workers.extend(workers_near(&mut w, TileCoord::new(x, base_y + 22), 20));
    }
    let wolves: Vec<_> = w
        .animals()
        .filter(|a| a.kind == crate::AnimalKind::Wolf)
        .map(|a| a.id)
        .collect();
    for wolf in wolves {
        w.strike_animal(wolf, workers[0], u16::MAX);
    }
    reserves(&mut w, 1800, 1200, 600, 400);
    assert_eq!(
        w.player_economy(PlayerId(0)).unwrap().population_used as usize,
        w.units().count(),
        "measurement setup must not retain removed actors' population"
    );
    (w, workers)
}

#[derive(Clone, Copy, Default)]
struct Job {
    kind: Option<ResourceKind>,
    tile: Option<TileCoord>,
    builder: Option<EntityId>,
}

fn job(w: &GameWorld, id: EntityId) -> Job {
    Job {
        kind: w.gathering_kind(id),
        tile: w.gather_tile(id),
        builder: w.economy.builders.get(&id).map(|t| t.building),
    }
}

fn lays_road(w: &GameWorld, job: Job) -> bool {
    job.builder
        .and_then(|id| w.building(id))
        .is_some_and(|b| b.kind == crate::BuildingKind::Road)
}

#[derive(Default, Debug, PartialEq)]
struct Observation {
    reassignments: u64,
    starts_from_idle: u64,
    office_trips: bool,
    idle_census: u64,
    delivered: [u64; 4],
    hashes: Vec<String>,
}

fn observe(threads: usize, near: bool) -> Observation {
    let domains = 2;
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap()
        .install(|| {
            let (mut w, workers) = fixture();
            // Start at the same garrison state. Otherwise the camera also
            // changes the incoming Stewards' walk to their Town Centers.
            for _ in 0..200 {
                if w.economy.stewards.active.len() == domains {
                    break;
                }
                w.advance();
            }
            assert_eq!(w.economy.stewards.active.len(), domains);
            assert_eq!(w.state_census().idle_villagers, workers.len() as u64);
            let observer = PlayerId(1);
            w.set_human_seats(&[observer]);
            let start = if near { 0 } else { 2000 };
            w.set_human_views(&[crate::HumanView {
                player: observer,
                region: aoe_core::TileRect::from_xywh(start, start, 240, 240),
                unit_zoom: true,
            }]);
            assert_eq!(w.watched_tile(TileCoord::new(48, 40)), near);
            let hz = w.config().tick_hz;
            let mut out = Observation::default();
            let mut previous: Vec<_> = workers.iter().map(|id| job(&w, *id)).collect();
            // Who laid a road asks for work again when its last tile is done,
            // at a moment of its own.
            let mut road_hands = std::collections::BTreeSet::new();
            for tick in 1..=hz * 180 {
                if tick > 1 && tick % (hz * 60) == 1 {
                    let stock = &mut w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile;
                    stock.food = stock.food.saturating_sub(300 * domains as u32);
                    stock.wood = stock.wood.saturating_sub(200 * domains as u32);
                }
                let before = w
                    .economy
                    .income
                    .get(&PlayerId(0))
                    .map_or([0; 4], |i| i.recent(w.tick.0 + 1, hz));
                w.advance();
                out.idle_census += w.state_census().idle_villagers;
                out.office_trips |= w.trips_on_return_leg() > 0;
                let after = w
                    .economy
                    .income
                    .get(&PlayerId(0))
                    .map_or([0; 4], |i| i.recent(w.tick.0, hz));
                for ((sum, new), old) in out.delivered.iter_mut().zip(after).zip(before) {
                    *sum += new.saturating_sub(old);
                }
                for (index, &id) in workers.iter().enumerate() {
                    w.unit(id).expect("all fixture workers survive");
                    let now = job(&w, id);
                    let old = previous[index];
                    out.reassignments += u64::from(
                        old.kind.is_some()
                            && now.kind.is_some()
                            && (old.kind != now.kind || old.tile != now.tile),
                    );
                    if lays_road(&w, now) {
                        road_hands.insert(id);
                    }
                    let started = old.kind.is_none()
                        && old.builder.is_none()
                        && (now.kind.is_some() || now.builder.is_some());
                    // Only the one restart after its road is left out.
                    out.starts_from_idle += u64::from(started && !road_hands.remove(&id));
                    previous[index] = now;
                }
                let work = w.steward_work();
                assert!(work.domains <= domains);
                assert!(
                    work.unit_visits <= 1_024 * domains && work.building_visits <= 2_048 * domains
                );
                assert!(work.resource_nodes <= 1_608 * work.resource_searches);
                assert!(work.resource_blocks <= 25 * work.resource_searches);
                if tick % (hz * 60) == 0 {
                    assert_eq!(
                        w.economy.stewards.active.len(),
                        domains,
                        "both Stewards must remain active"
                    );
                    out.hashes.push(w.canonical_hash_hex());
                }
            }
            out
        })
}

#[test]
fn river_stewards_reassign_and_deliver_out_of_view() {
    let watched = observe(1, true);
    let office = observe(1, false);
    assert_eq!(office, observe(6, false));
    let report = format!("watched {watched:#?}\noffice {office:#?}");
    for run in [&watched, &office] {
        assert!(run.reassignments > 0, "{report}");
        assert!(run.delivered.iter().sum::<u64>() > 0, "{report}");
    }
    let watched_total = watched.delivered.iter().sum::<u64>();
    let office_total = office.delivered.iter().sum::<u64>();
    assert!(
        office_total.abs_diff(watched_total) * 100 <= watched_total * 15,
        "office delivered {office_total} against {watched_total} watched: {report}"
    );
    assert!(!watched.office_trips && office.office_trips, "{report}");
    assert_eq!(
        office.starts_from_idle, watched.starts_from_idle,
        "{report}"
    );
    assert!(
        office.idle_census <= watched.idle_census,
        "idle worker ticks: {} in office against {} watched: {report}",
        office.idle_census,
        watched.idle_census
    );
}
