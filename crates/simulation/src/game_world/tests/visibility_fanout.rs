use super::*;
use crate::TileVisibility;
use aoe_core::TileRect;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn visibility_tiles_agree_with_per_tile_visibility() {
    let mut w = world();
    let walker = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    w.spawn_unit(PlayerId(0), at(70, 30)).unwrap();
    w.spawn_unit(PlayerId(1), at(60, 60)).unwrap();
    w.issue_move(walker, at(45, 20)).unwrap();
    for _ in 0..300 {
        w.advance();
    }
    // A rectangle that spans several 32 x 32 chunks and starts off-grid.
    for rect in [
        TileRect::from_xywh(5, 5, 90, 50),
        TileRect::from_xywh(0, 0, 33, 1),
        TileRect::from_xywh(31, 31, 2, 2),
        TileRect::from_xywh(200, 200, 56, 56),
    ] {
        for player in [PlayerId(0), PlayerId(1), PlayerId(9)] {
            let tiles = w.visibility_tiles(player, rect);
            let expected = (rect.min.y..rect.max.y)
                .flat_map(|y| (rect.min.x..rect.max.x).map(move |x| TileCoord::new(x, y)))
                .map(|tile| match w.visibility(player, tile) {
                    TileVisibility::Unexplored => 0,
                    TileVisibility::Explored => 1,
                    TileVisibility::Visible => 2,
                })
                .collect::<Vec<u8>>();
            assert_eq!(tiles, expected, "{player:?} {rect:?}");
        }
    }
    assert!(
        w.visibility_tiles(PlayerId(0), TileRect::from_xywh(5, 5, 90, 50))
            .contains(&2)
    );
}

#[test]
fn remembered_building_changes_are_taken_once_and_follow_memory() {
    let mut w = world();
    let scout = w.spawn_unit(PlayerId(0), at(64, 64)).unwrap();
    let hall = w
        .place_town_center(PlayerId(1), TileCoord::new(65, 65))
        .unwrap();
    w.advance();
    let first = w.take_remembered_building_changes();
    assert!(
        first[&PlayerId(0)].contains(&hall),
        "seen for the first time"
    );
    assert!(
        first[&PlayerId(1)].contains(&hall),
        "the owner remembers it too"
    );
    assert!(w.take_remembered_building_changes().is_empty());
    w.advance();
    assert!(
        w.take_remembered_building_changes().is_empty(),
        "an unchanged building is not reported again"
    );
    w.building_mut(hall).unwrap().hp -= 100;
    w.advance();
    let hit = w.take_remembered_building_changes();
    assert_eq!(
        hit.keys().copied().collect::<Vec<_>>(),
        [PlayerId(0), PlayerId(1)]
    );
    assert_eq!(
        w.remembered_building(PlayerId(0), hall).map(|b| b.hp),
        w.building(hall).map(|b| b.hp)
    );
    // Out of sight the memory, and so the report, stays still.
    w.issue_move(scout, at(20, 20)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    let _ = w.take_remembered_building_changes();
    w.building_mut(hall).unwrap().hp -= 100;
    w.advance();
    let unseen = w.take_remembered_building_changes();
    assert!(!unseen.contains_key(&PlayerId(0)));
    assert!(unseen[&PlayerId(1)].contains(&hall));
    assert_ne!(
        w.remembered_building(PlayerId(0), hall).map(|b| b.hp),
        w.building(hall).map(|b| b.hp)
    );
}

#[test]
fn chunk_candidates_cover_every_unit_a_query_returns() {
    let mut w = world();
    for n in 0..40 {
        let _ = w.spawn_unit(PlayerId(n % 3), at(10 + 5 * n as i32, 20 + 3 * n as i32));
    }
    let rect = TileRect::from_xywh(30, 25, 70, 60);
    let mut candidates = Vec::new();
    w.collect_chunk_unit_ids(rect, &mut candidates);
    let (inside, _) = w.query(rect);
    assert!(!inside.is_empty());
    assert!(inside.iter().all(|unit| candidates.contains(&unit.id)));
    let mut none = Vec::new();
    w.collect_chunk_unit_ids(TileRect::from_xywh(-5, 0, 10, 10), &mut none);
    assert!(none.is_empty(), "an invalid rectangle selects nothing");
    assert_eq!(w.entity_id_bound(), 40);
}

#[test]
fn rejected_unknown_building_orders_do_not_accumulate_dirty_ids_on_idle_ticks() {
    let mut w = world();
    let before = w.canonical_hash();
    for id in 1000..2024 {
        assert_eq!(
            w.cancel_production_head_for_test(PlayerId(0), EntityId(id)),
            Err(crate::EconomyError::UnknownEntity)
        );
        w.advance();
    }
    assert_eq!(w.buildings().count(), 0);
    assert!(w.vision.dirty_buildings.is_empty(), "rejected ids retained");
    assert_eq!(w.remember_visible_buildings(), 0);
    // Compare at the same tick: only time, not rejected input, can change the hash.
    let mut idle = world();
    for _ in 1000..2024 {
        idle.advance();
    }
    assert_ne!(w.canonical_hash(), before);
    assert_eq!(w.canonical_hash(), idle.canonical_hash());
}

#[test]
fn removed_buildings_leave_no_pending_memory_refresh() {
    let mut w = world();
    let id = w
        .insert_building(
            PlayerId(0),
            crate::BuildingKind::House,
            TileRect::from_xywh(20, 20, 2, 2),
            true,
        )
        .unwrap();
    w.building_mut(id).unwrap().hp -= 1;
    assert!(w.vision.dirty_buildings.contains(&id));
    w.remove_building(id);
    assert!(!w.vision.dirty_buildings.contains(&id));
    w.mark_building_changed(id);
    assert!(!w.vision.dirty_buildings.contains(&id));
}

#[test]
fn unstarted_foundation_is_private_until_work_begins() {
    let mut w = world();
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let site = TileRect::from_xywh(64, 64, 2, 2);
    let attacker = w
        .spawn_kind(enemy, crate::UnitKind::Militia, at(62, 64))
        .unwrap();
    let foundation = w
        .insert_building(owner, crate::BuildingKind::House, site, false)
        .unwrap();
    w.advance();
    assert_eq!(w.visibility(owner, site.min), TileVisibility::Unexplored);
    assert_eq!(w.visibility(enemy, site.min), TileVisibility::Visible);
    assert!(w.known_buildings(owner).iter().any(|b| b.id == foundation));
    assert!(
        w.remembered_building(owner, foundation)
            .is_none_or(|b| b.work_done == 0)
    );
    assert!(!w.known_buildings(enemy).iter().any(|b| b.id == foundation));
    assert!(w.remembered_building(enemy, foundation).is_none());
    assert!(w.tile_passable(site.min));
    assert_eq!(
        w.issue_attack(enemy, attacker, foundation),
        Err(crate::EconomyError::InvalidTarget)
    );

    let builder = w.spawn_villager(owner, at(64, 63)).unwrap();
    w.issue_construct(owner, &[builder], foundation).unwrap();
    w.advance();
    assert!(w.building(foundation).unwrap().work_done > 0);
    assert!(!w.tile_passable(site.min));
    assert!(w.remembered_building(owner, foundation).is_some());
    assert!(w.remembered_building(enemy, foundation).is_some());
    assert!(w.take_remembered_building_changes()[&enemy].contains(&foundation));
    assert!(w.issue_attack(enemy, attacker, foundation).is_ok());
}

#[test]
fn private_sites_do_not_reserve_ground_for_other_players() {
    let mut w = world();
    w.set_fog_disabled(true);
    let a = PlayerId(0);
    let b = PlayerId(1);
    let at_site = TileCoord::new(64, 64);
    let house = crate::BuildingKind::House;
    let site = TileRect::from_xywh(64, 64, 2, 2);
    let owner_plan = w.insert_building(a, house, site, false).unwrap();
    let overlapping_corner = TileCoord::new(65, 65);
    assert_eq!(
        w.validate_building_placement(a, house, overlapping_corner),
        Err(crate::EconomyError::InvalidFootprint)
    );
    assert_eq!(
        w.validate_building_placement(b, house, overlapping_corner),
        Ok(())
    );
    assert_eq!(
        w.insert_building(a, house, site, false),
        Err(crate::EconomyError::InvalidFootprint)
    );
    let other_plan = w.insert_building(b, house, site, false).unwrap();
    for (viewer, own_plan) in [(a, owner_plan), (b, other_plan)] {
        assert_eq!(
            w.known_buildings(viewer)
                .iter()
                .map(|b| b.id)
                .collect::<Vec<_>>(),
            [own_plan]
        );
    }
    w.start_foundation(other_plan).unwrap();
    let uninvolved = PlayerId(2);
    assert_eq!(
        w.validate_building_placement(uninvolved, house, overlapping_corner),
        Err(crate::EconomyError::InvalidFootprint)
    );
    assert_eq!(
        w.start_foundation(owner_plan),
        Err(crate::EconomyError::InvalidFootprint)
    );
    w.remove_building(owner_plan);
    assert_eq!(w.building_at(at_site), Some(other_plan));
    assert!(!w.tile_passable(at_site));
}

#[test]
fn save_restore_rebuilds_private_and_started_foundation_indexes() {
    let mut w = world();
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    w.set_fog_disabled(true);
    let house = crate::BuildingKind::House;
    let planned_site = TileRect::from_xywh(40, 40, 2, 2);
    let active_site = TileRect::from_xywh(50, 50, 2, 2);
    let planned = w
        .insert_building(owner, house, planned_site, false)
        .unwrap();
    let active = w.insert_building(owner, house, active_site, false).unwrap();
    w.start_foundation(active).unwrap();
    let (restored, _) = super::snapshot_roundtrip::roundtrip(&w, world());
    assert!(restored.tile_passable(planned_site.min));
    assert!(!restored.tile_passable(active_site.min));
    assert_eq!(
        restored.building_at_for(owner, planned_site.min),
        Some(planned)
    );
    assert!(!restored.building_entity_visible_to(enemy, planned));
    assert!(restored.building_entity_visible_to(enemy, active));
}

/// A player left out of one take keeps its changes for the next: an AI
/// session viewed every second tick must not lose a building it saw change.
#[test]
fn building_changes_left_out_of_a_take_wait_for_the_next() {
    let mut w = world();
    w.spawn_unit(PlayerId(0), at(64, 64)).unwrap();
    let hall = w
        .place_town_center(PlayerId(1), TileCoord::new(65, 65))
        .unwrap();
    w.advance();
    let owner = w.take_remembered_building_changes_of(|player| player == PlayerId(1));
    assert_eq!(owner.keys().copied().collect::<Vec<_>>(), [PlayerId(1)]);
    w.building_mut(hall).unwrap().hp -= 100;
    w.advance();
    let rest = w.take_remembered_building_changes();
    assert!(
        rest[&PlayerId(0)].contains(&hall),
        "kept from the first tick"
    );
    assert!(
        rest[&PlayerId(1)].contains(&hall),
        "the second tick's change"
    );
}
