//! Replan requests raised during an unfinished road search (review F1–F3).
use super::*;
use crate::{Stockpile, UnitKind};

#[path = "planning/crowded.rs"]
mod crowded;
#[path = "planning/soldiers.rs"]
mod soldiers;
#[path = "planning/waiting.rs"]
mod waiting;

#[test]
fn paid_work_keeps_kind_then_id_order_and_distant_assigned_sites() {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    let p = PlayerId(0);
    let domain = EntityId(400);
    let mut build = |kind, x, complete| {
        w.insert_building(p, kind, TileRect::from_xywh(x, 100, 1, 1), complete)
            .unwrap()
    };
    let far = build(BuildingKind::Road, 240, false);
    let near = build(BuildingKind::Road, 70, false);
    let wall = build(BuildingKind::StoneWall, 80, false);
    let first = build(BuildingKind::PalisadeWall, 90, false);
    build(BuildingKind::Road, 230, false);
    build(BuildingKind::StoneWall, 91, true);
    w.economy.dispatch.sites.insert(far, Some(domain));
    assert_eq!(
        w.paid_vassal_work(domain, p, TileCoord::new(100, 100)),
        [first, wall, far, near]
    );
}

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
fn f1_occupied_foundation_replan_survives_road_completion() {
    let (mut w, v, tower, _) = pending_domain();
    let player = PlayerId(0);
    let occupied = Site::new(BuildingKind::PalisadeWall, TileCoord::new(96, 98), 0);
    w.issue_build(player, &[], occupied.kind, occupied.tile, false)
        .unwrap();
    w.issue_build(player, &[], tower.kind, tower.tile, false)
        .unwrap();
    for tile in [occupied.tile, tower.tile] {
        w.spawn_militia(PlayerId(1), WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    w.economy.vassals.domains.get_mut(&v).unwrap().plan = vec![occupied, tower];
    // Keep the staffing pass from purchasing unrelated foundations.
    w.economy.players.get_mut(&player).unwrap().stockpile = Stockpile::default();
    w.tick.0 = 1_200;
    w.vassal_develop(v, None);
    w.tick.0 = 2_400;
    w.vassal_develop(v, None);
    assert!(
        w.economy.vassals.domains[&v]
            .refused
            .contains_key(&tower.tile)
    );
    w.tick.0 += 1;
    finish_roads(&mut w, v);
    w.tick.0 = 2_600;
    w.vassal_plan(v);
    let rebuilt = &w.economy.vassals.domains[&v].plan;
    assert_eq!(
        w.economy.vassals.domains[&v].planned, 2_600,
        "F1: fortifications must rebuild by the refusal's 200-tick deadline"
    );
    assert!(
        rebuilt
            .iter()
            .filter(|s| s.kind == tower.kind)
            .all(|s| s.tile != tower.tile),
        "F1: the occupied foundation must not be reused while refused"
    );
}

#[test]
fn occupied_paid_foundation_does_not_hide_a_disconnected_paid_foundation() {
    let (mut w, v, sealed, _) = pending_domain();
    let player = PlayerId(0);
    let occupied = Site::new(BuildingKind::PalisadeWall, TileCoord::new(96, 98), 0);
    let [occupied_id, sealed_id] = [occupied, sealed].map(|site| {
        w.issue_build(player, &[], site.kind, site.tile, false)
            .unwrap()
    });
    w.spawn_militia(
        PlayerId(1),
        WorldPosition::from_tile_center(occupied.tile).unwrap(),
    )
    .unwrap();
    for tile in
        crate::game_world::economy::placement::perimeter(footprint(sealed.kind, sealed.tile))
    {
        w.economy.blocked_tiles.insert(tile);
    }
    assert!(w.foreign_foundation_blocker(occupied_id));
    assert_eq!(
        w.validate_foundation_reach(player, &[], footprint(sealed.kind, sealed.tile)),
        Err(EconomyError::Movement(crate::GameWorldError::Unreachable))
    );
    for id in [occupied_id, sealed_id] {
        assert_eq!(w.economy.builders.assigned_count(id), 0);
    }
    w.economy.vassals.domains.get_mut(&v).unwrap().plan = vec![occupied, sealed];
    w.economy.players.get_mut(&player).unwrap().stockpile = Stockpile::default();

    // The occupied wall has no other place, so it waits while the terrain
    // failure is proven and schedules a rebuild.
    let start = w.tick.0;
    for tick in (start..start + 100).step_by(20) {
        w.tick.0 = tick;
        w.vassal_develop(v, None);
    }
    let d = &w.economy.vassals.domains[&v];
    assert!(!d.refused.contains_key(&occupied.tile));
    let expiry = *d
        .refused
        .get(&sealed.tile)
        .expect("the occupied foundation must not hide the sealed foundation");
    let replan = d.replan_at.expect("the later site must schedule a rebuild");
    assert!(replan <= start + 100 + REFUSED_REPLAN_TICKS);

    w.tick.0 = replan;
    w.vassal_develop(v, None);
    let d = &w.economy.vassals.domains[&v];
    assert_eq!(d.planned, replan);
    assert!(d.plan.iter().all(|site| site.tile != sealed.tile));
    assert!(d.paid.contains(&sealed_id));
    for tick in (expiry..expiry + 100).step_by(20) {
        w.tick.0 = tick;
        w.vassal_develop(v, None);
    }
    let d = &w.economy.vassals.domains[&v];
    assert!(!d.refused.contains_key(&sealed.tile));
    assert_eq!(
        d.replan_at, None,
        "the same disconnection only replans once"
    );
    assert!(w.foreign_foundation_blocker(occupied_id));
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
fn missing_sites_retain_the_occupancy_seen_when_reading_the_plan() {
    let (mut w, v, _, _) = pending_domain();
    let p = PlayerId(0);
    for (x, complete) in [(110, false), (120, true)] {
        w.insert_building(
            p,
            BuildingKind::House,
            TileRect::from_xywh(x, 100, 2, 2),
            complete,
        )
        .unwrap();
    }
    let sites = [110, 115, 120].map(|x| Site::new(BuildingKind::Road, TileCoord::new(x, 100), 0));
    let work = w.vassal_workload(&w.economy.vassals.domains[&v], &sites);
    assert_eq!(work.deficits.len(), sites.len());
    for deficit in work.deficits {
        let tile = sites[deficit.index].tile;
        assert_eq!(deficit.occupied, w.building_at_for(p, tile).is_some());
    }
}

#[test]
fn completed_gate_satisfies_wall_sites_even_when_damaged() {
    let (mut w, v, _, _) = pending_domain();
    let gate = w
        .insert_building(
            PlayerId(0),
            BuildingKind::StoneGate,
            TileRect::from_xywh(95, 98, 4, 1),
            true,
        )
        .unwrap();
    let sites =
        [95, 96, 97, 98].map(|x| Site::new(BuildingKind::PalisadeWall, TileCoord::new(x, 98), 0));
    let work = |w: &GameWorld| w.vassal_workload(&w.economy.vassals.domains[&v], &sites);
    assert!(work(&w).deficits.is_empty());
    w.building_mut(gate).unwrap().hp -= 20;
    let work = work(&w);
    assert!(work.deficits.is_empty());
    assert!(work.open.is_empty());
}

#[test]
fn private_road_on_the_plan_is_counted_once_by_its_owner() {
    let (mut w, v, _, _) = pending_domain();
    let player = PlayerId(0);
    let tile = TileCoord::new(95, 98);
    let road = w
        .insert_building(
            player,
            BuildingKind::Road,
            TileRect::from_xywh(tile.x, tile.y, 1, 1),
            false,
        )
        .unwrap();
    assert_eq!(w.building_at_for(player, tile), Some(road));
    assert_eq!(w.building_at_for(PlayerId(1), tile), None);
    w.economy.vassals.domains.get_mut(&v).unwrap().paid = vec![road];
    let site = Site::new(BuildingKind::Road, tile, 0);
    let work = w.vassal_workload(&w.economy.vassals.domains[&v], &[site]);
    assert!(work.deficits.is_empty());
    assert_eq!(work.open.len(), 1);
    assert_eq!(work.open[0].0, road);
}

#[test]
fn one_development_visit_fills_the_paid_pipeline_with_separate_sites() {
    let (mut w, v, _, _) = pending_domain();
    let sites: Vec<_> = (0..30)
        .map(|n| {
            Site::new(
                BuildingKind::Road,
                TileCoord::new(50 + 2 * n, 110),
                TIER_ROAD,
            )
        })
        .collect();
    let domain = w.economy.vassals.domains.get_mut(&v).unwrap();
    domain.pending = None;
    domain.plan = sites.clone();

    w.vassal_develop(v, None);
    assert_eq!(
        sites
            .iter()
            .filter(|site| w.building_at_for(PlayerId(0), site.tile).is_some())
            .count(),
        24
    );
    w.vassal_develop(v, None);
    assert_eq!(
        sites
            .iter()
            .filter(|site| w.building_at_for(PlayerId(0), site.tile).is_some())
            .count(),
        24,
        "existing paid foundations reserve all pipeline slots"
    );
}

#[test]
fn the_paid_pipeline_extends_a_staffed_wall_run_before_opening_a_distant_one() {
    let (mut w, v, _, worker) = pending_domain();
    let player = PlayerId(0);
    let staffed = TileCoord::new(110, 110);
    let next = TileCoord::new(111, 110);
    let other = TileCoord::new(96, 94);
    let kind = BuildingKind::PalisadeWall;
    w.issue_build_wall(player, &[worker], kind, staffed, staffed, false)
        .unwrap();
    let other_paid = (0..22)
        .map(|x| {
            w.insert_building(
                player,
                BuildingKind::Road,
                TileRect::from_xywh(75 + x, 130, 1, 1),
                false,
            )
            .unwrap()
        })
        .collect();
    let domain = w.economy.vassals.domains.get_mut(&v).unwrap();
    domain.pending = None;
    domain.plan = vec![
        Site::new(kind, staffed, 1),
        Site::new(kind, next, 1),
        Site::new(kind, other, 1),
    ];
    domain.paid = other_paid;

    w.vassal_develop(v, None);

    assert!(w.building_at_for(player, next).is_some());
    assert!(w.building_at_for(player, other).is_none());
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
fn tower_plan_reaches_every_work_point_beyond_the_first_eight() {
    let (mut w, v, _, _) = pending_domain();
    let center = w.economy.vassals.domains[&v].center;
    for (dx, dy) in [
        (-40, -40),
        (-20, -40),
        (0, -40),
        (20, -40),
        (40, -40),
        (-40, -20),
        (-20, -20),
        (0, -20),
        (20, -20),
        (40, -20),
    ] {
        w.insert_building(
            PlayerId(0),
            BuildingKind::MiningCamp,
            TileRect::from_xywh(center.x + dx, center.y + dy, 2, 2),
            true,
        )
        .unwrap();
    }
    let plan = sites(
        &w,
        center,
        PlayerId(0),
        Age::Castle,
        &BTreeMap::new(),
        None,
        VassalSettings::default(),
    );
    assert_eq!(
        plan.iter().filter(|s| s.tier == TIER_WORK_TOWER).count(),
        11
    );
}

/// A full town has room for a tower or Barracks only further off. The next plan finds the one that
/// was built there and orders no second.
#[test]
fn a_building_set_further_off_still_serves_its_point() {
    for (kind, tier, near, packed) in [
        (BuildingKind::WatchTower, TIER_WORK_TOWER, 3, 6),
        (BuildingKind::Barracks, TIER_PRODUCTION, 6, 14),
    ] {
        let (mut w, v, _, _) = pending_domain();
        let player = PlayerId(0);
        let center = w.economy.vassals.domains[&v].center;
        let planned = |w: &GameWorld| {
            let settings = VassalSettings::default();
            let plan = sites(
                w,
                center,
                player,
                Age::Castle,
                &BTreeMap::new(),
                None,
                settings,
            );
            let mut of = plan.iter().filter(|s| s.kind == kind && s.tier == tier);
            let site = of.next().unwrap().tile;
            assert!(of.next().is_none());
            site
        };
        let at = planned(&w);
        // Houses two tiles apart: a tower would fit between them, but close the street.
        for (dx, dy) in (-packed..=packed)
            .step_by(4)
            .flat_map(|dy| (-packed..=packed).step_by(4).map(move |dx| (dx, dy)))
        {
            let house = TileRect::from_xywh(at.x + dx, at.y + dy, 2, 2);
            let taken = (house.min.y..house.max.y)
                .flat_map(|y| (house.min.x..house.max.x).map(move |x| TileCoord::new(x, y)))
                .any(|tile| w.building_at_for(player, tile).is_some());
            if !taken {
                w.insert_building(player, BuildingKind::House, house, true)
                    .unwrap();
            }
        }
        let set = planned(&w);
        let off = (set.x - at.x).abs().max((set.y - at.y).abs());
        assert!(off > near, "{kind:?} stands {off} tiles off");
        let side = kind.rules().side;
        let ground = TileRect::from_xywh(set.x, set.y, side, side);
        w.insert_building(player, kind, ground, true).unwrap();
        assert_eq!(planned(&w), set, "a second {kind:?} is ordered");
    }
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
