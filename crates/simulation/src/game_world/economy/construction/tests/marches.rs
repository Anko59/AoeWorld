//! A walkable plan closes to traffic on the first tick its crew has room.
use super::*;
use aoe_core::{Formation, WorldPosition};

const OWNER: PlayerId = PlayerId(0);

fn at(x: i32, y: i32) -> WorldPosition {
    position(TileCoord::new(x, y)).unwrap()
}

fn house(w: &mut GameWorld) -> EntityId {
    w.insert_building(
        OWNER,
        BuildingKind::House,
        TileRect::from_xywh(20, 20, 2, 2),
        false,
    )
    .unwrap()
}

fn work(w: &GameWorld) -> (u64, u64) {
    let m = &w.route_metrics;
    (
        m.searches_started,
        m.issue_work + m.fair_work + m.lookahead_work,
    )
}

#[test]
fn clearing_a_waiting_rank_keeps_the_carrier_and_the_other_mans_place() {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let men = [20, 21].map(|y| w.spawn_militia(OWNER, at(21, y)).unwrap());
    w.issue_formation_move(OWNER, &men, Formation::Line, at(70, 20), false, false)
        .unwrap();
    let slots = men.map(|id| w.formation_destination_slot(id).unwrap());
    let leader = w.units[w.lookup[&men[0]]].formation.unwrap();
    let route = w.movement_order(leader).unwrap();
    // Between turns the men are standing, even the one carrying the route.
    for id in men {
        let u = &mut w.units[w.lookup[&id]].state;
        u.moving = false;
        u.task = UnitTask::Idle;
    }
    let site = house(&mut w);
    let before = work(&w);
    let mut changed = Vec::new();
    for _ in 0..32 {
        if w.clear_foundation(site, &mut changed).is_none() {
            break;
        }
    }
    assert!(!w.foundation_has_blocker(site));
    assert!(men.iter().all(|id| changed.contains(id)));
    assert_eq!(w.movement_order(leader), Some(route));
    assert_eq!(
        men.map(|id| w.formation_destination_slot(id).unwrap()),
        slots
    );
    assert_eq!(work(&w), before);
    for _ in 0..120 * w.config().tick_hz {
        w.advance();
        if men
            .iter()
            .zip(slots)
            .all(|(&id, slot)| w.unit(id).unwrap().position == slot)
        {
            return;
        }
    }
    panic!("{:?}", men.map(|id| w.formation_member_status(id)));
}

#[test]
fn men_whose_army_has_arrived_walk_off_a_new_site() {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let men = [20, 21].map(|y| w.spawn_militia(OWNER, at(21, y)).unwrap());
    w.issue_formation_move(OWNER, &men, Formation::Line, at(21, 20), false, false)
        .unwrap();
    for _ in 0..60 * w.config().tick_hz {
        w.advance();
        if men.iter().all(|&id| !w.in_marching_group(id)) {
            break;
        }
    }
    assert!(men.iter().all(|&id| !w.in_marching_group(id)));
    assert!(w.units[w.lookup[&men[0]]].formation.is_some());
    let site = house(&mut w);
    assert!(w.foundation_has_blocker(site));
    assert!(men.iter().all(|&id| !w.unit(id).unwrap().moving));
    // The first step does not leave the site: they are seen walking.
    assert!(w.clear_foundation(site, &mut Vec::new()).is_some());
    assert!(men.iter().any(|&id| w.unit(id).unwrap().moving));
    for _ in 0..64 {
        if w.clear_foundation(site, &mut Vec::new()).is_none() {
            break;
        }
    }
    assert!(!w.foundation_has_blocker(site));
    assert!(men.iter().all(|&id| !w.unit(id).unwrap().moving));
}

#[test]
fn the_last_step_off_a_plan_gives_the_crew_the_site_before_the_next_march_step() {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    // The builder touches the east wall: they need no step before the work.
    let beside = 22 * 1024 + UnitKind::Villager.collision_radius() + 8;
    let beside = WorldPosition::new(beside, at(22, 21).y);
    let builder = w.spawn_villager(OWNER, beside).unwrap();
    // Three 128-subunit steps from clearing the west edge, headed east.
    let from = WorldPosition::new(20 * 1024 + 240, at(20, 20).y);
    let id = w.spawn_militia(OWNER, from).unwrap();
    w.issue_move(id, at(70, 20)).unwrap();
    let order = w.movement_order(id).unwrap();
    let site = house(&mut w);
    w.issue_construct(OWNER, &[builder], site).unwrap();
    for _ in 0..3 {
        assert!(w.foundation_has_blocker(site));
        assert_eq!(w.building(site).unwrap().work_done, 0);
        w.advance();
    }
    assert!(!w.foundation_has_blocker(site));
    assert!(w.building(site).unwrap().work_done > 0);
    assert!(!w.tile_passable(TileCoord::new(20, 20)));
    let resumed = w.movement_order(id).unwrap();
    assert_eq!(resumed.destination, order.destination);
    assert_eq!(resumed.origin, w.unit(id).unwrap().position);
    assert!(w.unit(id).unwrap().moving);
}

#[test]
fn a_queued_site_can_hire_on_the_last_step_out() {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let builder = w.spawn_villager(OWNER, at(22, 21)).unwrap();
    let from = WorldPosition::new(20 * 1024, at(20, 20).y);
    let id = w.spawn_militia(OWNER, from).unwrap();
    w.issue_move(id, at(70, 20)).unwrap();
    let site = house(&mut w);
    w.queue_foundations(&[site], None);
    w.dispatch_construction(&mut Vec::new());
    assert!(!w.foundation_has_blocker(site));
    assert_eq!(w.economy.builders[&builder].building, site);
    assert_eq!(w.movement_order(id).unwrap().destination, at(70, 20));
}
