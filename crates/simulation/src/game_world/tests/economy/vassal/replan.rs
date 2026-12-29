//! Replan requests raised during an unfinished road search (review F1–F3).
use super::*;
use crate::{Stockpile, UnitKind};

#[path = "planning/waiting.rs"]
mod waiting;

fn pending_domain() -> (GameWorld, EntityId, Site, EntityId) {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    w.set_fog_disabled(true);
    w.place_town_center(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let castle = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(90, 90, 4, 4),
            true,
        )
        .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(89, 96)).unwrap();
    let v = w.spawn_kind(PlayerId(0), UnitKind::Vassal, at).unwrap();
    w.activate_vassal(v, castle);
    let worker = w.spawn_villager(PlayerId(0), at).unwrap();
    w.tick.0 = 2_400;
    w.vassal_plan(v);
    let tower = w.economy.vassals.domains[&v].plan[0];
    assert_eq!(tower.kind, BuildingKind::WatchTower);
    assert!(w.vassal_planning_pending(v));
    (w, v, tower, worker)
}

fn finish_roads(w: &mut GameWorld, v: EntityId) {
    for _ in 0..2_000 {
        if !w.vassal_planning_pending(v) {
            return;
        }
        w.poll_vassal_plan(v);
    }
    panic!("road job must finish");
}

#[test]
fn a_tower_is_not_founded_against_a_house_built_since_the_plan() {
    for (left, touching) in [(3, false), (2, true)] {
        let (mut w, v, tower, _) = pending_domain();
        let house = TileRect::from_xywh(tower.tile.x - left, tower.tile.y, 2, 2);
        w.insert_building(PlayerId(0), BuildingKind::House, house, true)
            .unwrap();
        w.economy.vassals.domains.get_mut(&v).unwrap().plan = vec![tower];
        w.vassal_develop(v, None);
        let founded = w.building_at_for(PlayerId(0), tower.tile);
        assert_eq!(founded.is_none(), touching);
        let refused = &w.economy.vassals.domains[&v].refused;
        assert_eq!(refused.contains_key(&tower.tile), touching);
    }
}

#[test]
fn blocked_candidates_do_not_hide_valid_sites_after_the_first_thirty_two() {
    let (mut w, v, _, _) = pending_domain();
    let close = (0..38).map(|n| {
        Site::new(
            BuildingKind::Road,
            TileCoord::new(52 + 2 * n, 108),
            TIER_ROAD,
        )
    });
    let far = Site::new(BuildingKind::Road, TileCoord::new(100, 155), TIER_ROAD);
    let mut plan = Vec::new();
    for site in close {
        w.economy.blocked_tiles.insert(site.tile);
        plan.push(site);
    }
    plan.push(far);
    let d = w.economy.vassals.domains.get_mut(&v).unwrap();
    d.pending = None;
    d.plan = plan;
    w.vassal_develop(v, None);
    assert!(w.building_at_for(PlayerId(0), far.tile).is_some());
}

#[test]
fn a_vassal_lays_its_gate_on_its_own_wall_and_the_wall_stays_up() {
    let (mut w, v, _, _) = pending_domain();
    let player = PlayerId(0);
    let walls: Vec<_> = (96..=101)
        .map(|y| {
            let rect = TileRect::from_xywh(98, y, 1, 1);
            w.insert_building(player, BuildingKind::PalisadeWall, rect, true)
                .unwrap()
        })
        .collect();
    let site = Site {
        vertical: true,
        ..Site::new(BuildingKind::PalisadeGate, TileCoord::new(98, 97), 0)
    };
    w.economy.vassals.domains.get_mut(&v).unwrap().plan = vec![site];
    w.vassal_develop(v, None);
    let gate = w.planned_at(player, site.tile).expect("the gate is laid");
    assert_eq!(
        w.building(gate).unwrap().footprint,
        TileRect::from_xywh(98, 97, 1, 4)
    );
    assert!(walls.iter().all(|id| w.building(*id).is_some()));
    let paid = w.economy.players[&player].stockpile;
    w.vassal_develop(v, None);
    assert_eq!(
        w.economy.players[&player].stockpile, paid,
        "the same gate is not laid twice"
    );
}
