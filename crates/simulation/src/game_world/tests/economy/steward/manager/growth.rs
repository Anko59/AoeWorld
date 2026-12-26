//! Growth of an office realm: a Town Center that keeps its queue busy and
//! pays for each villager when it orders it.
use super::*;

#[test]
fn a_sheltered_villager_counts_for_the_new_owner_of_a_tower() {
    let (mut w, _, steward) = active();
    let before = w.steward_places(steward);
    let tower = w
        .insert_building(
            PlayerId(1),
            BuildingKind::WatchTower,
            aoe_core::TileRect::from_xywh(96, 90, 1, 1),
            true,
        )
        .unwrap();
    let worker = w
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(TileCoord::new(97, 90)).unwrap(),
        )
        .unwrap();
    assert!(w.shelter_restored(worker, tower, Default::default()));
    assert_eq!(w.steward_places(steward), before);
    w.transfer_conquered_buildings(PlayerId(1), PlayerId(0));
    assert_eq!(w.steward_places(steward), before + 1);
}

/// A Town Center keeps two villagers queued, not one at a time.
#[test]
fn a_town_center_keeps_two_villagers_queued() {
    let (mut w, town_center, steward) = active();
    training_on(&mut w, steward);
    while !w.building(town_center).unwrap().production_queue.is_empty() {
        w.cancel_production_head_for_test(PlayerId(0), town_center)
            .unwrap();
    }
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.building(town_center).unwrap().production_queue.len(), 2);
}

/// Food limits the queue: food for one villager and a half orders one, paid
/// when ordered; the stockpile never goes below zero.
#[test]
fn the_queue_stops_where_food_runs_out() {
    let (mut w, town_center, steward) = active();
    training_on(&mut w, steward);
    while !w.building(town_center).unwrap().production_queue.is_empty() {
        w.cancel_production_head_for_test(PlayerId(0), town_center)
            .unwrap();
    }
    let cost = crate::VILLAGE_RULES.villager_food_cost;
    w.economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = cost * 3 / 2;
    advance(&mut w, 100);
    // The village has Town Centers besides the one cancelled above: count
    // every villager in training in the realm.
    let queued = w
        .buildings()
        .flat_map(|b| b.queued_units().collect::<Vec<_>>())
        .filter(|&kind| kind == UnitKind::Villager)
        .count();
    assert_eq!(queued, 1, "food for one and a half villagers orders one");
    let food = w.player_economy(PlayerId(0)).unwrap().stockpile.food;
    assert_eq!(food, cost / 2, "paid when ordered, never on credit");
}

/// The Steward is back when the Town Center finishes a villager, not at the
/// 25 to 35 second housekeeping turn: a training center never waits idle.
#[test]
fn the_steward_returns_when_the_town_center_finishes_a_villager() {
    let (mut w, town_center, steward) = active();
    training_on(&mut w, steward);
    // An unseen town: only then is the housekeeping turn 25 to 35 seconds.
    w.set_human_seats(&[PlayerId(1)]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(town_center));
    let period = STEWARD_RULES.period_ticks as u32;
    let finish = |w: &GameWorld| {
        let entry = w
            .building(town_center)
            .unwrap()
            .production_queue
            .front()
            .map(|e| (e.total_ticks, e.progress_ticks))
            .expect("the center is training");
        w.tick.0 + entry.0 - entry.1
    };
    for _ in 0..30 {
        if !w.building(town_center).unwrap().production_queue.is_empty() {
            break;
        }
        advance(&mut w, period);
    }
    advance(&mut w, 2 * period);
    let visit_by = w.economy.steward_homes[&steward].visit_by;
    assert!(
        visit_by.abs_diff(finish(&w)) <= 2,
        "visit at {visit_by}, villager ready {}",
        finish(&w)
    );
    // A later visit, mid-training: the deadline still falls on the finish.
    advance(&mut w, 100);
    w.economy.steward_homes.get_mut(&steward).unwrap().visit_by = 0;
    advance(&mut w, 2 * period);
    let visit_by = w.economy.steward_homes[&steward].visit_by;
    assert!(
        visit_by.abs_diff(finish(&w)) <= 2,
        "visit at {visit_by}, villager ready {}",
        finish(&w)
    );
}

#[test]
fn a_steward_leaves_the_streets_of_a_full_town_open() {
    let (mut w, _, steward) = active();
    let player = PlayerId(0);
    training_on(&mut w, steward);
    for i in 0..25 {
        let tile = TileCoord::new(120 + 2 * (i % 5), 120 + 2 * (i / 5));
        w.spawn_villager(player, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    // Barracks two tiles apart wherever nobody stands: a house fits into each
    // street, but only against the barracks on both sides.
    for y in (85..150).step_by(5) {
        for x in (85..150).step_by(5) {
            let site = aoe_core::TileRect::from_xywh(x, y, 3, 3);
            if !w.rect_has_unit(site)
                && w.validate_building_placement(player, BuildingKind::Barracks, site.min)
                    .is_ok()
                && !w.closes_street(player, BuildingKind::Barracks, site)
            {
                w.insert_building(player, BuildingKind::Barracks, site, true)
                    .unwrap();
            }
        }
    }
    pass(&mut w);
    let houses: Vec<_> = w
        .player_buildings_of(player, BuildingKind::House)
        .map(|b| b.footprint)
        .collect();
    assert!(!houses.is_empty(), "the town still finds room for a house");
    for house in houses {
        assert!(
            !w.closes_street(player, BuildingKind::House, house),
            "{house:?} fills a street"
        );
    }
}

#[test]
fn a_wall_builder_helps_the_house_placed_by_a_steward() {
    let (mut w, _, steward) = active();
    let player = PlayerId(0);
    training_on(&mut w, steward);
    // A starting village without a mill fills every work spot on its
    // first house. Give the office a mill so the house still needs help.
    w.insert_building(
        player,
        BuildingKind::Mill,
        aoe_core::TileRect::from_xywh(105, 105, 2, 2),
        true,
    )
    .unwrap();
    for i in 0..25 {
        let tile = TileCoord::new(120 + 2 * (i % 5), 120 + 2 * (i / 5));
        w.spawn_villager(player, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    pass(&mut w);
    let house = w
        .player_buildings_of(player, BuildingKind::House)
        .find(|b| !b.is_complete())
        .unwrap()
        .into_owned();
    let origin = house.footprint.min;
    let (at, worker) = [(-1, 0), (0, -1), (2, 0), (0, 2)]
        .into_iter()
        .find_map(|(dx, dy)| {
            let at = TileCoord::new(origin.x + dx, origin.y + dy);
            w.validate_building_placement(player, BuildingKind::PalisadeWall, at)
                .ok()?;
            let pos = WorldPosition::from_tile_center(TileCoord::new(
                at.x + dx.signum(),
                at.y + dy.signum(),
            ))
            .unwrap();
            Some((at, w.spawn_villager(player, pos).ok()?))
        })
        .unwrap();
    let wall = w
        .issue_build_wall(player, &[worker], BuildingKind::PalisadeWall, at, at, false)
        .unwrap()[0];
    for _ in 0..400 {
        w.advance();
        if w.building(wall).unwrap().is_complete() {
            assert!(!w.building(house.id).unwrap().is_complete());
            assert_eq!(
                w.economy.builders.get(&worker).map(|job| job.building),
                Some(house.id)
            );
            return;
        }
    }
    panic!("wall never completed");
}

#[test]
fn training_counts_existing_workers_all_tc_queues_and_sheltered_villagers() {
    let (mut w, _, steward) = active();
    training_on(&mut w, steward);
    for i in 0..200 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(3 + (i % 70) * 3, 180 + (i / 70) * 3, 2, 2),
            true,
        )
        .unwrap();
    }
    let second = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(110, 70, 4, 4),
            true,
        )
        .unwrap();
    for i in 0..95 {
        w.spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(115 + (i % 10) * 2, 105 + (i / 10) * 2))
                .unwrap(),
        )
        .unwrap();
    }
    let tc = w
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    w.issue_train(PlayerId(0), tc, UnitKind::Villager).unwrap();
    w.issue_train(PlayerId(0), second, UnitKind::Villager)
        .unwrap();
    pass(&mut w);
    let queued = |w: &GameWorld| {
        w.buildings()
            .flat_map(|b| b.queued_units().collect::<Vec<_>>())
            .filter(|&kind| kind == UnitKind::Villager)
            .count()
    };
    assert_eq!(
        queued(&w),
        2,
        "98 residents plus two reserved births, across both TCs"
    );
    assert_eq!(w.building(second).unwrap().production_queue.len(), 1);
    advance(&mut w, 600);
    assert_eq!(
        w.units().filter(|u| u.kind == UnitKind::Villager).count(),
        100
    );
    assert_eq!(queued(&w), 0);
    // A manually sheltered resident still belongs to the economic census.
    let worker = w.units().find(|u| u.kind == UnitKind::Villager).unwrap().id;
    w.issue_garrison(PlayerId(0), worker, tc).unwrap();
    advance(&mut w, 1_000);
    assert!(
        w.building(tc)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.id == worker)
    );
    assert_eq!(queued(&w), 0);
    // Nobody is trained while others here find no work: only the busy stay,
    // and they fill the domain up to a lower limit.
    let jobless: Vec<_> = w
        .units()
        .filter(|u| w.is_stray_idle(u))
        .map(|u| u.id)
        .collect();
    for id in jobless {
        w.kill_unit(w.lookup[&id]);
    }
    let cap = u8::try_from(w.steward_places(steward)).unwrap();
    let settings = StewardSettings {
        cap,
        training: true,
        ..StewardSettings::default()
    };
    w.issue_steward_settings(PlayerId(0), steward, settings)
        .unwrap();
    pass(&mut w);
    assert_eq!(queued(&w), 0, "{cap} villagers fill {cap} places");
    let lost = w
        .units()
        .find(|u| u.kind == UnitKind::Villager && u.hp > 0)
        .unwrap()
        .id;
    w.kill_unit(w.lookup[&lost]);
    pass(&mut w);
    assert_eq!(queued(&w), 1, "a death frees exactly one economic slot");
}

/// Villagers in the longest queue once those without wood for a Farm have looked in
/// vain: beside `busy` farmers, or while one of them builds a Town Center.
fn queued_beside_the_jobless(busy: i32, rising: bool) -> usize {
    let (mut w, _, steward) = active();
    let owner = PlayerId(0);
    for i in 0..14 {
        let house = aoe_core::TileRect::from_xywh(3 + i * 3, 180, 2, 2);
        w.insert_building(owner, BuildingKind::House, house, true)
            .unwrap();
    }
    super::super::adoption::farmers(&mut w, busy);
    w.economy.players.get_mut(&owner).unwrap().stockpile.wood = 0;
    let at = WorldPosition::from_tile_center(TileCoord::new(104, 86)).unwrap();
    let builder = w.spawn_villager(owner, at).unwrap();
    // Unlike a Mill it is not done before the others have looked twice.
    let site = rising.then(|| {
        let ground = aoe_core::TileRect::from_xywh(106, 84, 4, 4);
        let site = w
            .insert_building(owner, BuildingKind::TownCenter, ground, false)
            .unwrap();
        w.issue_construct(owner, &[builder], site).unwrap();
        site
    });
    for _ in 0..3 {
        pass(&mut w);
    }
    training_on(&mut w, steward);
    pass(&mut w);
    if let Some(site) = site {
        assert!(!w.building(site).unwrap().is_complete());
        let task = w.economy.builders.get(&builder).unwrap();
        assert_eq!(task.building, site);
    }
    // A visit places two orders, and the town started with another Town Center.
    w.buildings()
        .map(|b| {
            let queued = b.queued_units();
            queued.filter(|&kind| kind == UnitKind::Villager).count()
        })
        .max()
        .unwrap()
}

/// A few without work among many slow the training, and a drop-off being
/// built has work for those who wait for it. Only a town that offers neither stops.
#[test]
fn a_few_jobless_slow_the_training_and_those_waiting_for_a_site_do_not() {
    let queues = [(0, false), (40, false), (0, true)].map(|(b, r)| queued_beside_the_jobless(b, r));
    assert_eq!(queues, [0, 1, 2]);
}

/// One villager without work slows a young town and does not stop it; a
/// second one does, and the Governor's switch follows both ways.
#[test]
fn one_villager_without_work_does_not_stop_a_young_town() {
    let (mut w, _, steward) = active();
    let owner = PlayerId(0);
    let looks_in_vain = |w: &mut GameWorld, x: i32| {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, 104)).unwrap();
        let worker = w.spawn_villager(owner, at).unwrap();
        w.steward_track_members();
        w.steward_note_search_in_vain(steward, worker);
        w.steward_note_search_in_vain(steward, worker);
    };
    looks_in_vain(&mut w, 104);
    assert!(w.steward_may_train(owner, steward));
    assert_eq!(w.steward_training_change(steward), Some(true));
    training_on(&mut w, steward);
    looks_in_vain(&mut w, 106);
    assert!(!w.steward_may_train(owner, steward));
    assert_eq!(w.steward_training_change(steward), Some(false));
}

/// A villager over the limit is sent neither past the next domain nor to one
/// where another already finds no work.
#[test]
fn a_villager_over_the_limit_goes_next_door_and_to_work_only() {
    use super::super::settings::{settings, transfer_fixture};
    let (mut w, a, b, _) = transfer_fixture();
    // Room for more than the one who will stand there without work.
    w.issue_steward_settings(PlayerId(0), b, settings([45, 30, 15, 10], 5, false))
        .unwrap();
    let tile = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let dest = |w: &GameWorld| {
        let from = tile(102, 106);
        w.steward_with_room(PlayerId(0), a, from, &Default::default(), None)
            .map(|(id, _)| id)
    };
    assert_eq!(dest(&w), Some(b));
    // Only the distance between the two Town Centers is read from here.
    let near = w.economy.steward_homes[&a].center;
    w.economy.steward_homes.get_mut(&a).unwrap().center = tile(92, 600);
    assert_eq!(dest(&w), None);
    w.economy.steward_homes.get_mut(&a).unwrap().center = near;
    let there = w.economy.steward_homes[&b].center.tile_floor();
    let idle = w
        .spawn_villager(PlayerId(0), tile(there.x + 6, there.y))
        .unwrap();
    w.steward_track_members();
    w.steward_note_search_in_vain(b, idle);
    assert_eq!(dest(&w), None);
}
