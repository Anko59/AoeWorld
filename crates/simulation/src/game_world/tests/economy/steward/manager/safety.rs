//! A Steward does not send villagers to their death (#2283): armed enemies
//! in the domain stop new work near them, pull the threatened villagers into
//! the Town Center (or hold when it is full) and, once the enemies are
//! gone, hand the work back.
use super::super::*;
use super::{active, pass};
use aoe_core::CombatStance;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// An enemy soldier that stands where it is put and never attacks, so the
/// tests see the office's reaction to the threat and not a fight.
pub(super) fn raider(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    raider_of(w, UnitKind::Militia, x, y)
}

fn raider_of(w: &mut GameWorld, kind: UnitKind, x: i32, y: i32) -> EntityId {
    if w.player_economy(PlayerId(1)).is_none() {
        w.insert_building(
            PlayerId(1),
            BuildingKind::House,
            TileRect::from_xywh(30, 30, 2, 2),
            true,
        )
        .unwrap();
    }
    let id = w.spawn_kind(PlayerId(1), kind, at(x, y)).unwrap();
    w.issue_stance(PlayerId(1), &[id], CombatStance::NoAttack)
        .unwrap();
    id
}

fn kill(w: &mut GameWorld, id: EntityId) {
    let index = w.lookup[&id];
    w.kill_unit(index);
}

pub(super) fn working(w: &GameWorld, steward: EntityId) -> Vec<EntityId> {
    w.units()
        .filter(|u| u.kind == UnitKind::Villager && w.steward_controller(u.id) == Some(steward))
        .filter(|u| w.gathering_kind(u.id).is_some() || w.economy.builders.contains_key(&u.id))
        .map(|u| u.id)
        .collect()
}

pub(super) fn sheltered(w: &GameWorld, town_center: EntityId) -> usize {
    w.building(town_center)
        .unwrap()
        .garrison
        .iter()
        .filter(|g| g.unit.kind == UnitKind::Villager)
        .count()
}

pub(super) fn seconds(w: &GameWorld, n: u32) -> u32 {
    n * w.config().tick_hz
}

#[test]
fn danger_refreshes_only_on_the_owners_turn() {
    let (mut w, _, _) = active();
    w.set_fog_disabled(true);
    let p = PlayerId(0);
    let spot = TileCoord::new(120, 110);
    let enemy = raider(&mut w, spot.x, spot.y);
    let hz = u64::from(w.config().tick_hz);
    w.tick.0 = w.tick.0.next_multiple_of(hz) + 1;
    w.advance_office_safety();
    assert!(!w.office_danger_at(p, spot));
    w.tick.0 = w.tick.0.next_multiple_of(hz);
    w.advance_office_safety();
    assert!(w.office_danger_at(p, spot));
    kill(&mut w, enemy);
    w.tick.0 += 1;
    w.advance_office_safety();
    assert!(w.office_danger_at(p, spot));
    w.tick.0 = w.tick.0.next_multiple_of(hz);
    w.advance_office_safety();
    assert!(!w.office_danger_at(p, spot));
}

#[test]
fn enemies_in_the_domain_pull_threatened_villagers_into_the_town_center_and_they_work_again() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    assert!(crew.len() >= 3, "the Steward put villagers to work");
    let spot = w.unit(crew[0]).unwrap().position.tile_floor();
    let enemy = raider(&mut w, spot.x + 5, spot.y);
    let ticks = seconds(&w, 60);
    advance(&mut w, ticks);
    assert!(
        sheltered(&w, town_center) >= 1,
        "a threatened villager is garrisoned"
    );
    let near = |w: &GameWorld, id: EntityId| {
        w.unit(id).is_some_and(|u| {
            let tile = u.position.tile_floor();
            (tile.x - spot.x).abs() <= 12 && (tile.y - spot.y).abs() <= 12
        })
    };
    assert!(
        crew.iter().all(|&id| !near(&w, id)),
        "no worker stays within reach of the raider"
    );
    assert_eq!(w.counters()["office_villagers_lost"], 0);
    kill(&mut w, enemy);
    let ticks = seconds(&w, 40);
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(sheltered(&w, town_center), 0, "the threat left: released");
    assert!(
        working(&w, steward).len() >= crew.len() - 1,
        "the work resumed"
    );
}

#[test]
fn no_new_job_is_given_within_reach_of_an_enemy_until_it_leaves() {
    let (mut w, _, steward) = active();
    let ticks = seconds(&w, 10);
    advance(&mut w, ticks);
    let enemy = raider(&mut w, 100, 100);
    let newcomer = w.spawn_villager(PlayerId(0), at(104, 100)).unwrap();
    for _ in 0..4 {
        pass(&mut w);
        assert!(w.gathering_kind(newcomer).is_none());
        assert!(!w.economy.builders.contains_key(&newcomer));
    }
    kill(&mut w, enemy);
    let ticks = seconds(&w, 40);
    advance(&mut w, ticks);
    assert_eq!(w.steward_controller(newcomer), Some(steward));
    assert!(w.gathering_kind(newcomer).is_some() || w.economy.builders.contains_key(&newcomer));
}

#[test]
fn a_world_saved_mid_raid_decides_like_the_one_that_kept_running() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    let spot = w.unit(crew[0]).unwrap().position.tile_floor();
    let enemy = raider(&mut w, spot.x + 5, spot.y);
    let ticks = seconds(&w, 70) + 7;
    advance(&mut w, ticks);
    assert!(sheltered(&w, town_center) >= 1);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(w.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for world in [&mut w, &mut restored] {
        kill(world, enemy);
        let ticks = seconds(world, 30);
        advance(world, ticks);
    }
    assert_eq!(sheltered(&w, town_center), 0);
    let outcome = |w: &GameWorld| {
        let mut rows: Vec<_> = w
            .units()
            .filter(|u| u.kind == UnitKind::Villager)
            .map(|u| {
                (
                    u.id,
                    u.position.tile_floor(),
                    u.moving,
                    w.gathering_kind(u.id).is_some(),
                )
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        (
            rows,
            sheltered(w, town_center),
            w.counters()["office_villagers_lost"],
        )
    };
    assert_eq!(outcome(&restored), outcome(&w));
}

/// Route orders that ended stuck or expired in a minute, with a crowd of
/// villagers at work and, if asked, several raiders among them (#2283: a
/// crowd pulled toward a full door must not flood the router).
fn routes_in_a_minute(raiders: bool) -> (u64, u64, u64, usize, usize) {
    let (mut w, town_center, steward) = active();
    for i in 0..60 {
        w.spawn_villager(PlayerId(0), at(78 + i % 12, 100 + i / 12))
            .unwrap();
    }
    // The town center is full of other villagers.
    for _ in 0..14 {
        let id = w.spawn_villager(PlayerId(0), at(92, 96)).unwrap();
        w.issue_garrison(PlayerId(0), id, town_center).unwrap();
    }
    let ticks = seconds(&w, 90);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    if raiders {
        for &worker in crew.iter().step_by(crew.len().div_ceil(6).max(1)) {
            let at = w.unit(worker).unwrap().position.tile_floor();
            let (dx, dy) = (-6..=6)
                .flat_map(|dx| (-6..=6).map(move |dy| (dx, dy)))
                .find(|&(dx, dy)| {
                    let tile = TileCoord::new(at.x + dx, at.y + dy);
                    (dx * dx + dy * dy) as u32 >= 9
                        && w.terrain().passable(tile, w.config())
                        && !w.economy.blocked_tiles.contains(&tile)
                })
                .unwrap();
            let id = raider(&mut w, at.x + dx, at.y + dy);
            let index = w.lookup[&id];
            w.units[index].state.hp = 60_000;
            w.units[index].state.max_hp = 60_000;
        }
    }
    // A closed ring of walls cuts the town center off from the field, as a
    // river or a palisade does on a real map: its doors cannot be reached.
    for i in 85..98 {
        for (x, y) in [(i, 85), (i, 97), (85, i), (97, i)] {
            let _ = w.insert_building(
                PlayerId(0),
                BuildingKind::StoneWall,
                TileRect::from_xywh(x, y, 1, 1),
                true,
            );
        }
    }
    let before = (
        w.route_metrics.stuck,
        w.route_metrics.expired,
        w.route_metrics.orders,
    );
    let ticks = seconds(&w, 60);
    advance(&mut w, ticks);
    (
        w.route_metrics.stuck - before.0,
        w.route_metrics.expired - before.1,
        w.route_metrics.orders - before.2,
        crew.len(),
        w.economy.garrison_orders.len(),
    )
}

#[test]
fn raiders_among_a_crowd_at_a_full_shelter_do_not_flood_the_router() {
    // Before the reachability check: calm stuck 0, raided stuck 396, orders 153 vs 534.
    let calm = routes_in_a_minute(false);
    let raided = routes_in_a_minute(true);
    assert!(
        raided.0 <= calm.0 + 5 && raided.1 <= calm.1 + 5,
        "calm {calm:?}, raided {raided:?}"
    );
}

#[test]
fn an_enemy_far_from_the_workers_leaves_them_working() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    let far = crew
        .iter()
        .map(|&id| w.unit(id).unwrap().position.tile_floor().x)
        .max()
        .unwrap()
        + 60;
    raider(&mut w, far.min(180), 90);
    let ticks = seconds(&w, 15);
    advance(&mut w, ticks);
    assert_eq!(sheltered(&w, town_center), 0);
}

#[test]
fn a_villager_lost_on_an_offices_job_is_counted_and_a_stray_is_not() {
    let (mut w, _, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let stray = w.spawn_villager(PlayerId(0), at(10, 10)).unwrap();
    kill(&mut w, stray);
    assert_eq!(w.counters()["office_villagers_lost"], 0);
    let worker = working(&w, steward)[0];
    kill(&mut w, worker);
    assert_eq!(w.counters()["office_villagers_lost"], 1);
}

#[test]
fn with_every_shelter_full_a_villager_walking_toward_a_raider_is_turned_to_the_door() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    assert!(!crew.is_empty(), "the Steward put villagers to work");
    let footprint = w.building(town_center).unwrap().footprint;
    let door = at(footprint.min.x - 1, footprint.min.y - 1);
    // Fill the Town Center with villagers no office owns.
    loop {
        let filler = w.spawn_kind(PlayerId(0), UnitKind::Villager, door).unwrap();
        if w.issue_garrison(PlayerId(0), filler, town_center).is_err() {
            break;
        }
        advance(&mut w, 1);
    }
    let walker = crew[0];
    let spot = w.unit(walker).unwrap().position.tile_floor();
    raider(&mut w, spot.x + 3, spot.y);
    // The Steward walks it on, deeper into the danger (a player's order would
    // take the villager from the office).
    w.issue_task_move(walker, at(spot.x + 2, spot.y)).unwrap();
    assert_eq!(
        w.steward_controller(walker),
        Some(steward),
        "still the office's"
    );
    let ticks = seconds(&w, 3);
    advance(&mut w, ticks);
    let here = w.unit(walker).unwrap().position.tile_floor();
    let goal = w.units[w.lookup[&walker]]
        .order
        .map(|o| o.destination.tile_floor());
    // A full shelter sends no villager to its door: the walker holds and
    // gives no route order (#2283).
    assert!(
        goal.is_none(),
        "the walker holds at {here:?}, no order to {goal:?}"
    );
}

#[test]
fn a_villager_whose_shelter_route_was_refused_from_its_tile_is_not_asked_again_and_holds() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let walker = working(&w, steward)[0];
    let spot = w.unit(walker).unwrap().position.tile_floor();
    // The route from this very tile was refused before (the record a refused
    // shelter order leaves).
    w.economy
        .safety
        .refused
        .insert((walker, town_center), (spot.x, spot.y));
    raider(&mut w, spot.x + 3, spot.y);
    let stuck = w.route_metrics.stuck;
    let ticks = seconds(&w, 5);
    advance(&mut w, ticks);
    assert_eq!(
        w.route_metrics.stuck, stuck,
        "a refused pair is not asked again while the villager stays on its tile"
    );
    assert!(
        !w.economy.garrison_orders.contains_key(&walker),
        "no garrison order is given"
    );
    assert!(
        w.units[w.lookup[&walker]].order.is_none(),
        "the villager holds with no order"
    );
}

#[test]
fn a_full_shelter_admits_no_villager_beyond_its_room_at_its_door() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    assert!(!crew.is_empty(), "the Steward put villagers to work");
    let footprint = w.building(town_center).unwrap().footprint;
    let door = at(footprint.min.x - 1, footprint.min.y - 1);
    loop {
        let filler = w.spawn_kind(PlayerId(0), UnitKind::Villager, door).unwrap();
        if w.issue_garrison(PlayerId(0), filler, town_center).is_err() {
            break;
        }
        advance(&mut w, 1);
    }
    let spot = w.unit(crew[0]).unwrap().position.tile_floor();
    raider(&mut w, spot.x + 3, spot.y);
    let ticks = seconds(&w, 3);
    advance(&mut w, ticks);
    // Every villager the office pulls back that is not inside is either
    // walking to the door (counted as room taken) or holding; none may pile
    // beside a full shelter.
    let inside = sheltered(&w, town_center);
    let walking = w
        .economy
        .shelter_intents
        .iter()
        .filter(|&(&id, intent)| {
            intent.office
                && !w.economy.garrison_orders.contains_key(&id)
                && w.units[w.lookup[&id]]
                    .order
                    .is_some_and(|o| beside_footprint(footprint, o.destination.tile_floor()))
        })
        .count();
    assert_eq!(
        walking, 0,
        "no villager walks to a full shelter's door (inside {inside})"
    );
}

fn beside_footprint(rect: TileRect, tile: TileCoord) -> bool {
    tile.x >= rect.min.x - 2
        && tile.x <= rect.max.x + 2
        && tile.y >= rect.min.y - 2
        && tile.y <= rect.max.y + 2
}

#[test]
fn villagers_shelter_from_a_unique_unit_as_from_any_soldier() {
    let (mut w, town_center, steward) = active();
    let [kind] = fixture::unique_units(&mut w, PlayerId(1), [(UnitKind::Champion, 6)]);
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let spot = w.unit(working(&w, steward)[0]).unwrap().position;
    let spot = spot.tile_floor();
    raider_of(&mut w, kind, spot.x + 5, spot.y);
    let ticks = seconds(&w, 60);
    advance(&mut w, ticks);
    assert!(sheltered(&w, town_center) >= 1);
}

#[test]
fn a_held_worker_in_an_unseen_town_goes_back_to_work_as_danger_clears() {
    let (mut w, town_center, steward) = active();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_fog_disabled(true);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(town_center));
    let ticks = seconds(&w, 10);
    advance(&mut w, ticks);
    let worker = working(&w, steward)[0];
    let spot = w.unit(worker).unwrap().position.tile_floor();
    w.economy
        .safety
        .refused
        .insert((worker, town_center), (spot.x, spot.y));
    let enemy = raider(&mut w, spot.x + 3, spot.y);
    let hz = u64::from(w.config().tick_hz);
    w.tick.0 = w.tick.0.next_multiple_of(hz);
    w.advance_office_safety();
    assert!(w.office_danger_at(PlayerId(0), spot));
    assert_eq!(w.unit(worker).unwrap().task, crate::UnitTask::Idle);
    // A town between audits has no further movement report from a held worker.
    let audit = w.tick.0 + 30 * hz;
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    home.visit_by = audit;
    home.council_at = audit;
    kill(&mut w, enemy);
    w.advance_office_safety();
    assert!(!w.office_danger_at(PlayerId(0), spot));
    assert!(w.economy.steward_homes[&steward].visit_by <= w.tick.0);
    pass(&mut w);
    assert!(working(&w, steward).contains(&worker));
    assert!(w.tick.0 < audit);
}
