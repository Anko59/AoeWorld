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
fn a_world_saved_mid_raid_decides_like_the_one_that_kept_running() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    let spot = w.unit(crew[0]).unwrap().position.tile_floor();
    // Keep the starting scout from ending the raid before the snapshot.
    let scout = w
        .units()
        .find(|u| u.player == PlayerId(0) && u.kind == UnitKind::Scout)
        .unwrap()
        .id;
    w.issue_stance(PlayerId(0), &[scout], CombatStance::NoAttack)
        .unwrap();
    let enemy = raider(&mut w, spot.x + 5, spot.y);
    let ticks = seconds(&w, 70) + 7;
    advance(&mut w, ticks);
    assert!(w.unit(enemy).is_some_and(|u| u.hp > 0));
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

#[test]
fn one_scout_riding_about_sends_nobody_inside_but_a_raid_clears_the_field() {
    let (mut w, town_center, steward) = active();
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let crew = working(&w, steward);
    assert!(!crew.is_empty(), "the Steward put villagers to work");
    let spot = w.unit(crew[0]).unwrap().position.tile_floor();
    raider_of(&mut w, UnitKind::Scout, spot.x + 5, spot.y);
    let ticks = seconds(&w, 30);
    advance(&mut w, ticks);
    assert!(!w.office_danger_at(PlayerId(0), spot));
    assert_eq!(sheltered(&w, town_center), 0);
    assert!(!working(&w, steward).is_empty());
    // A raid beside whoever works now still clears the field.
    let worker = working(&w, steward)[0];
    let spot = w.unit(worker).unwrap().position.tile_floor();
    raider(&mut w, spot.x + 3, spot.y);
    let ticks = seconds(&w, 2);
    advance(&mut w, ticks);
    assert!(w.office_danger_at(PlayerId(0), spot));
    // Time to walk in from the far end of the town. A town that outnumbers
    // the raiders comes out again, so anybody inside at any moment counts.
    let went_in = (0..seconds(&w, 70)).any(|_| {
        w.advance();
        sheltered(&w, town_center) >= 1
    });
    let villagers: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| (u.position.tile_floor(), u.task, w.steward_controller(u.id)))
        .collect();
    let (sorties, intents) = (
        w.counters()["office_sorties"],
        w.economy.shelter_intents.len(),
    );
    assert!(
        went_in,
        "raid at {spot:?}, {sorties} sorties, {intents} on the way, villagers {villagers:?}"
    );
}

#[test]
fn a_scout_counts_as_danger_while_it_attacks_or_rides_with_another() {
    let (mut w, _, steward) = active();
    w.set_fog_disabled(true);
    let ticks = seconds(&w, 20);
    advance(&mut w, ticks);
    let worker = working(&w, steward)[0];
    let spot = w.unit(worker).unwrap().position.tile_floor();
    let scout = raider_of(&mut w, UnitKind::Scout, spot.x + 5, spot.y);
    let hz = u64::from(w.config().tick_hz);
    w.tick.0 = w.tick.0.next_multiple_of(hz);
    w.advance_office_safety();
    assert!(!w.office_danger_at(PlayerId(0), spot));
    w.issue_stance(PlayerId(1), &[scout], CombatStance::Aggressive)
        .unwrap();
    w.issue_attack(PlayerId(1), scout, worker).unwrap();
    w.advance_office_safety();
    assert!(w.office_danger_at(PlayerId(0), spot));
    w.issue_stop(PlayerId(1), scout).unwrap();
    w.issue_stance(PlayerId(1), &[scout], CombatStance::NoAttack)
        .unwrap();
    w.advance_office_safety();
    assert!(!w.office_danger_at(PlayerId(0), spot));
    raider_of(&mut w, UnitKind::Scout, spot.x + 6, spot.y);
    w.advance_office_safety();
    assert!(w.office_danger_at(PlayerId(0), spot));
}
