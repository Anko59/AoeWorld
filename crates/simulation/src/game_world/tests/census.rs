use super::*;
use std::sync::Arc;

#[test]
fn opening_a_file_of_soldiers_preserves_the_field_count_and_each_identity() {
    let mut w = world();
    let owner = PlayerId(0);
    let head = w
        .spawn_militia(owner, WorldPosition::new(20_000, 20_000))
        .unwrap();
    let before = w.unit_census();
    w.ranks.size = 10;
    w.enlist(head, 9).unwrap();
    let soldiers: Vec<_> = w.ranks.get(head).iter().map(|s| s.id).collect();
    assert_eq!(soldiers.len(), 9);
    assert_eq!(w.units().len(), 1);
    assert_eq!(w.unit_count(), 10);
    assert_eq!(before[&owner][UnitKind::Militia as usize], 1);
    assert_eq!(w.unit_census()[&owner][UnitKind::Militia as usize], 10);
    w.deploy_view(TileRect::from_xywh(100, 100, 8, 8));
    assert_eq!(w.units().len(), 1);
    w.deploy_view(TileRect::from_xywh(18, 18, 4, 4));
    assert_eq!(w.units().len(), 10);
    assert_eq!(w.unit_count(), 10);
    assert_eq!(w.unit_census()[&owner][UnitKind::Militia as usize], 10);
    assert_eq!(w.unit_census_rebuilds(), 1);
    for id in soldiers {
        let soldier = w.unit(id).unwrap();
        assert_eq!((soldier.player, soldier.kind), (owner, UnitKind::Militia));
    }
}

#[test]
fn census_updates_birth_death_and_removal_without_rescanning() {
    let mut w = world();
    let empty = w.unit_census();
    let id = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Militia,
            WorldPosition::new(20_000, 20_000),
        )
        .unwrap();
    let live = w.unit_census();
    assert!(!Arc::ptr_eq(&empty, &live));
    assert_eq!(live[&PlayerId(0)][UnitKind::Militia as usize], 1);
    let hash = w.canonical_hash();
    assert!(Arc::ptr_eq(&live, &w.unit_census()));
    assert_eq!(hash, w.canonical_hash());
    w.kill_unit(w.lookup[&id]);
    let dead = w.unit_census();
    assert!(!Arc::ptr_eq(&live, &dead));
    assert!(dead.get(&PlayerId(0)).is_none());
    w.remove_unit(id);
    assert_eq!(*w.unit_census(), *dead);
    assert_eq!(w.unit_census_rebuilds(), 1);
}

#[test]
fn the_benchmark_counts_shared_positions_only_while_soldiers_are_in_a_file() {
    let mut w = world();
    let head = w
        .spawn_militia(PlayerId(0), WorldPosition::new(20_000, 20_000))
        .unwrap();
    w.ranks.size = 10;
    w.enlist(head, 5).unwrap();
    assert_eq!(w.counters()["file_soldier_ticks"], 0);
    w.advance();
    assert_eq!(w.counters()["file_soldier_ticks"], 5);
    w.deploy_file(head);
    w.advance();
    assert_eq!(w.counters()["file_soldier_ticks"], 5);
    assert_eq!(w.unit_count(), 6);
}

#[test]
fn the_watch_margin_deploys_a_file_even_when_the_camera_has_not_moved() {
    let mut w = world();
    let owner = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_human_seats(&[owner]);
    let view = crate::HumanView {
        player: owner,
        region: TileRect::from_xywh(24, 18, 8, 8),
        unit_zoom: true,
    };
    w.set_human_views(&[view]);
    let head = w
        .spawn_militia(owner, WorldPosition::new(20_000, 20_000))
        .unwrap();
    w.ranks.size = 10;
    w.enlist(head, 3).unwrap();
    assert_eq!((w.units().len(), w.unit_count()), (1, 4));
    w.set_human_views(&[view]);
    assert_eq!((w.units().len(), w.unit_count()), (4, 4));
    assert_eq!(w.ranks.count(head), 0);
}

#[test]
fn the_minimap_counts_every_soldier_and_hides_enemy_spies() {
    let mut w = world();
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 21)).unwrap();
    let head = w.spawn_militia(owner, at(20)).unwrap();
    w.ranks.size = 10;
    w.enlist(head, 9).unwrap();
    let count = |world: &GameWorld, viewer| {
        world
            .minimap_units(viewer, false, |_| 1)
            .into_iter()
            .filter(|&(_, player, _, _)| player == owner)
            .map(|(_, _, _, n)| n)
            .sum::<u32>()
    };
    assert_eq!(count(&w, owner), 10);
    assert_eq!(count(&w, enemy), 0);
    w.spawn_militia(enemy, at(22)).unwrap();
    let spy = w.spawn_kind(owner, UnitKind::Spy, at(20)).unwrap();
    assert!(w.unit_visible_to(enemy, head));
    assert!(!w.unit_visible_to(enemy, spy));
    assert_eq!(count(&w, owner), 11);
    assert_eq!(count(&w, enemy), 10);
    let all: u32 = w
        .minimap_units(enemy, true, |_| 1)
        .into_iter()
        .filter(|&(_, player, _, _)| player == owner)
        .map(|(_, _, _, n)| n)
        .sum();
    assert_eq!(all, 11);
    w.set_fog_disabled(true);
    assert_eq!(count(&w, enemy), 10);
    w.deploy_file(head);
    assert_eq!(count(&w, owner), 11);
    assert_eq!(count(&w, enemy), 10);
}

#[test]
fn minimap_sites_match_live_sightings_and_remember_unseen_losses() {
    let mut w = world();
    let owner = PlayerId(0);
    let other = PlayerId(1);
    let site = TileCoord::new(65, 65);
    let id = w.place_town_center(owner, site).unwrap();
    let check = |world: &GameWorld, player| {
        let expected: Vec<_> = world
            .known_buildings(player)
            .iter()
            .map(|b| (b.footprint, b.player))
            .collect();
        let actual: Vec<_> = world.minimap_buildings(player, false, |f| f);
        assert_eq!(actual, expected);
        actual.len()
    };
    assert_eq!(check(&w, owner), 1);
    assert_eq!(check(&w, other), 0);
    let at = WorldPosition::from_tile_center(TileCoord::new(64, 64)).unwrap();
    let scout = w.spawn_unit(other, at).unwrap();
    assert_eq!(check(&w, other), 1);
    w.advance();
    w.remove_unit(scout);
    w.advance();
    w.remove_building(id);
    assert_eq!(check(&w, owner), 0);
    assert_eq!(check(&w, other), 1);
    w.set_fog_disabled(true);
    assert_eq!(check(&w, other), 0);
}

#[test]
fn the_watch_margin_still_deploys_files_at_the_map_edges() {
    for (corner, head_tile) in [(0, 12), (248, 243)] {
        let mut w = world();
        let owner = PlayerId(0);
        w.set_fog_disabled(true);
        w.set_human_seats(&[owner]);
        let at = WorldPosition::from_tile_center(TileCoord::new(head_tile, head_tile)).unwrap();
        let head = w.spawn_militia(owner, at).unwrap();
        w.ranks.size = 10;
        w.enlist(head, 3).unwrap();
        w.set_human_views(&[crate::HumanView {
            player: owner,
            region: TileRect::from_xywh(corner, corner, 8, 8),
            unit_zoom: true,
        }]);
        assert_eq!(w.ranks.count(head), 0);
        assert_eq!(w.units().len(), 4);
    }
}
