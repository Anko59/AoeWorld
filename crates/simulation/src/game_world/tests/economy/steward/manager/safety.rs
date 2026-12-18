//! A Steward does not send villagers to their death (#2283): armed enemies
//! in the domain stop new work near them, pull the threatened villagers into
//! the Town Center (or to its door when it is full) and, once the enemies are
//! gone, hand the work back.
use super::super::*;
use super::{active, pass};
use aoe_core::CombatStance;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// An enemy soldier that stands where it is put and never attacks, so the
/// tests see the office's reaction to the threat and not a fight.
fn raider(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    if w.player_economy(PlayerId(1)).is_none() {
        w.insert_building(
            PlayerId(1),
            BuildingKind::House,
            TileRect::from_xywh(30, 30, 2, 2),
            true,
        )
        .unwrap();
    }
    let id = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(x, y))
        .unwrap();
    w.issue_stance(PlayerId(1), &[id], CombatStance::NoAttack)
        .unwrap();
    id
}

fn kill(w: &mut GameWorld, id: EntityId) {
    let index = w.lookup[&id];
    w.kill_unit(index);
}

fn working(w: &GameWorld, steward: EntityId) -> Vec<EntityId> {
    w.units()
        .filter(|u| u.kind == UnitKind::Villager && w.steward_controller(u.id) == Some(steward))
        .filter(|u| w.gathering_kind(u.id).is_some() || w.economy.builders.contains_key(&u.id))
        .map(|u| u.id)
        .collect()
}

fn sheltered(w: &GameWorld, town_center: EntityId) -> usize {
    w.building(town_center)
        .unwrap()
        .garrison
        .iter()
        .filter(|g| g.unit.kind == UnitKind::Villager)
        .count()
}

fn seconds(w: &GameWorld, n: u32) -> u32 {
    n * w.config().tick_hz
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
    let ring = |tile: TileCoord| {
        tile.x >= footprint.min.x - 2
            && tile.x <= footprint.max.x + 2
            && tile.y >= footprint.min.y - 2
            && tile.y <= footprint.max.y + 2
    };
    let unit = w.unit(walker).unwrap();
    let here = unit.position.tile_floor();
    let goal = w.units[w.lookup[&walker]]
        .order
        .map(|o| o.destination.tile_floor());
    assert!(
        goal.is_some_and(ring) || ring(here),
        "the walker is turned to the full Town Center's door, not left at {here:?} heading to {goal:?}"
    );
}
