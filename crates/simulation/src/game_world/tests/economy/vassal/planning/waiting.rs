//! A site without work done waits for its builders, however long they take. Only a foreign unit
//! that stands on it makes the Vassal choose another place (#2632).
use super::*;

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
