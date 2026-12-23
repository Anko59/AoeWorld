//! Soldiers nobody sees may stand on one another; a view that opens on them
//! shows them apart.
use super::*;
use crate::HumanView;

fn view(x: i32, y: i32) -> HumanView {
    HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(x, y, 20, 20),
        unit_zoom: true,
    }
}

fn stack(w: &mut GameWorld, count: usize) -> Vec<EntityId> {
    (0..count)
        .map(|_| {
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at(30, 30))
                .unwrap()
        })
        .collect()
}

fn positions(w: &GameWorld, ids: &[EntityId]) -> Vec<WorldPosition> {
    ids.iter().map(|&id| w.unit(id).unwrap().position).collect()
}

#[test]
fn an_unseen_pair_stays_together_until_a_view_opens_on_it() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(0)]);
    let ids = stack(&mut w, 2);
    run(&mut w, 40);
    assert_eq!(positions(&w, &ids), [at(30, 30); 2]);
    w.set_human_views(&[view(20, 20)]);
    run(&mut w, 200);
    let apart = positions(&w, &ids);
    let reach = i64::from(2 * UnitKind::Militia.collision_radius()) * 9 / 10;
    assert!(distance(apart[0], apart[1]) >= reach * reach, "{apart:?}");
}

#[test]
fn a_view_that_opens_on_a_pile_finds_it_laid_out_around() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(0)]);
    let ids = stack(&mut w, 200);
    run(&mut w, 8);
    assert_eq!(
        w.collisions.crowd(at(30, 30).tile_floor(), false).len(),
        200
    );
    w.set_human_views(&[view(20, 20)]);
    let laid = positions(&w, &ids);
    let mut tiles = BTreeMap::new();
    for spot in &laid {
        let tile = spot.tile_floor();
        *tiles.entry((tile.x, tile.y)).or_insert(0) += 1;
        assert!((tile.x - 30).abs() <= 16 && (tile.y - 30).abs() <= 16);
    }
    assert!(tiles.values().all(|&bodies| bodies <= 9), "{tiles:?}");
    assert_eq!(w.counters()["soldiers_off_piles"], 196);
}

/// A camera must not weaken a siege: neither where it opens nor where the
/// ground beside its view is looked at again and again.
#[test]
fn besiegers_stay_at_their_wall_wherever_a_view_opens() {
    for at_view in [20, 38] {
        let mut w = world();
        w.set_fog_disabled(true);
        w.set_human_seats(&[PlayerId(0)]);
        let wall = aoe_core::TileRect::from_xywh(31, 30, 2, 2);
        let house = w
            .insert_building(PlayerId(1), crate::BuildingKind::House, wall, true)
            .unwrap();
        let ids = stack(&mut w, 40);
        w.issue_player_attack(PlayerId(0), &ids, house).unwrap();
        w.set_human_views(&[view(at_view, 20)]);
        for _ in 0..10 {
            w.spread_arriving_piles(&[view(at_view, 20)]);
            w.tick.0 += 1;
        }
        assert_eq!(positions(&w, &ids), [at(30, 30); 40], "view {at_view}");
    }
}

#[test]
fn a_pile_already_on_a_screen_is_not_moved_by_hand() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(0)]);
    w.spawn_kind(PlayerId(0), UnitKind::Militia, at(25, 25))
        .unwrap();
    w.set_human_views(&[view(20, 20)]);
    let ids = stack(&mut w, 40);
    w.set_human_views(&[view(20, 20), view(24, 20)]);
    assert_eq!(positions(&w, &ids), [at(30, 30); 40]);
}

#[test]
fn a_sliding_view_wakes_only_whom_it_uncovers() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(0)]);
    let soldier = |w: &mut GameWorld, x| {
        w.spawn_kind(PlayerId(0), UnitKind::Militia, at(x, 30))
            .unwrap()
    };
    let (_, uncovered) = (soldier(&mut w, 30), soldier(&mut w, 58));
    w.set_human_views(&[view(20, 20)]);
    let woken = |w: &mut GameWorld| -> Vec<EntityId> {
        (0..4)
            .flat_map(|phase| w.idle_spacing.take_woken(phase))
            .map(|(id, _)| id)
            .collect()
    };
    woken(&mut w);
    // The view and the 16 tiles around it reached x = 56 and now reach 60.
    w.set_human_views(&[view(24, 20)]);
    assert_eq!(woken(&mut w), [uncovered]);
    // Back again, nobody new stands at the other edge.
    w.set_human_views(&[view(20, 20)]);
    assert!(woken(&mut w).is_empty());
}
