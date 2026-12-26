//! A site without work done waits for its builders, however long they take. Only a foreign unit
//! that stands on it makes the Vassal choose another place (#2632).
use super::*;

/// Longer than the longest walk to a site.
const LONG: u64 = 4_000;

/// The first tower of the plan, paid and in the Vassal's works, and nothing else to build.
fn founded_tower(builders: bool) -> (GameWorld, EntityId, Site, EntityId, EntityId) {
    let (mut w, v, tower, worker) = pending_domain();
    let player = PlayerId(0);
    let hands = if builders { vec![worker] } else { Vec::new() };
    let id = w
        .issue_build(player, &hands, tower.kind, tower.tile, false)
        .unwrap();
    w.queue_foundations(&[id], Some(v));
    w.economy.vassals.domains.get_mut(&v).unwrap().plan = vec![tower];
    w.economy.players.get_mut(&player).unwrap().stockpile = Stockpile::default();
    w.vassal_develop(v, None);
    assert_eq!(w.economy.builders.assigned_count(id), usize::from(builders));
    (w, v, tower, worker, id)
}

fn look_for(w: &mut GameWorld, v: EntityId, ticks: u64) {
    let from = w.tick.0;
    for tick in (from..=from + ticks).step_by(20) {
        w.tick.0 = tick;
        w.vassal_develop(v, None);
        assert!(
            w.economy.vassals.domains[&v].refused.is_empty(),
            "refused after {} ticks",
            tick - from
        );
    }
}

#[test]
fn a_tower_waits_for_a_builder_on_a_long_walk() {
    let (mut w, v, _, _, id) = founded_tower(true);
    look_for(&mut w, v, LONG);
    assert_eq!(w.economy.builders.assigned_count(id), 1);
}

#[test]
fn a_tower_waits_when_its_builder_is_sent_elsewhere() {
    let (mut w, v, _, worker, id) = founded_tower(true);
    let away = WorldPosition::from_tile_center(TileCoord::new(60, 110)).unwrap();
    w.issue_move(worker, away).unwrap();
    assert_eq!(w.economy.builders.assigned_count(id), 0);
    look_for(&mut w, v, LONG);
}

#[test]
fn a_tower_waits_while_no_villager_is_free() {
    let (mut w, v, _, worker, id) = founded_tower(true);
    let [near, far] =
        [60, 110].map(|y| WorldPosition::from_tile_center(TileCoord::new(60, y)).unwrap());
    let busy = w.spawn_villager(PlayerId(0), near).unwrap();
    w.issue_move(busy, far).unwrap();
    w.remove_unit(worker);
    assert_eq!(w.economy.builders.assigned_count(id), 0);
    look_for(&mut w, v, LONG);
}

#[test]
fn a_tower_keeps_its_place_through_a_pause_of_the_works() {
    let (mut w, v, _, _, _) = founded_tower(true);
    let working = w.economy.vassals.domains[&v].status.settings;
    let [fortification, roads, _] = working.percentages();
    let paused = crate::VassalSettings::new(fortification, roads, 0);
    w.issue_vassal_settings(PlayerId(0), v, paused).unwrap();
    look_for(&mut w, v, LONG);
    w.issue_vassal_settings(PlayerId(0), v, working).unwrap();
    look_for(&mut w, v, 20);
}

#[test]
fn a_foreign_unit_that_stands_on_a_tower_site_sends_the_tower_elsewhere() {
    for passing in [true, false] {
        let (mut w, v, tower, _, _) = founded_tower(false);
        let on_it = WorldPosition::from_tile_center(tower.tile).unwrap();
        let guest = w.spawn_militia(PlayerId(1), on_it).unwrap();
        if passing {
            let beyond = WorldPosition::from_tile_center(TileCoord::new(140, 140)).unwrap();
            w.issue_move(guest, beyond).unwrap();
        }
        w.vassal_develop(v, None);
        let refused = &w.economy.vassals.domains[&v].refused;
        assert_eq!(refused.contains_key(&tower.tile), !passing);
        assert_eq!(w.route_metrics.sites_occupied, u64::from(!passing));
        if passing {
            continue;
        }
        finish_roads(&mut w, v);
        w.tick.0 += REFUSED_REPLAN_TICKS;
        w.vassal_plan(v);
        let towers = w.economy.vassals.domains[&v]
            .plan
            .iter()
            .filter(|site| site.kind == tower.kind)
            .collect::<Vec<_>>();
        assert!(!towers.is_empty());
        assert!(towers.iter().all(|site| site.tile != tower.tile));
    }
}
