use super::*;
use std::cell::Cell;

/// Candidates of a 12 x 5 window in canonical order, nearest to `(0, 2)`.
fn window() -> Vec<(i64, i32, i32, WorldPosition)> {
    let mut tiles = Vec::new();
    for y in 0..5 {
        for x in 0..12 {
            let at =
                WorldPosition::from_tile_center(TileCoord::new(x + 100, y + 100)).expect("centre");
            tiles.push((i64::from(x * x + (y - 2) * (y - 2)), y + 100, x + 100, at));
        }
    }
    tiles.sort_unstable_by_key(|&(d, y, x, _)| (d, y, x));
    tiles
}

fn adjacent(a: TileCoord, b: TileCoord) -> bool {
    (a.x - b.x).abs() <= 1 && (a.y - b.y).abs() <= 1
}

#[test]
fn a_pocket_whose_tiles_are_all_unreachable_is_still_rejected_cheaply() {
    let proofs = Cell::new(0);
    let found = pick_firing_tile(
        window(),
        (true, FiringArea::FarApproach),
        |_| Ok(true),
        |a, b| Ok(adjacent(a, b)),
        |_| true,
        |_| {
            proofs.set(proofs.get() + 1);
            false
        },
    )
    .expect("search");
    assert!(found.is_none());
    assert_eq!(proofs.get(), 1);
}

#[test]
fn contact_probe_keeps_its_route_until_the_next_blow_is_ready() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 50)).unwrap();
    let actor = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(50))
        .unwrap();
    let distant = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(60))
        .unwrap();
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(49))
        .unwrap();
    w.begin_autonomous_attack(actor, distant, at(50));
    w.tick.0 = (4 - u64::from(actor.0) % 4) % 4;
    let index = w.lookup[&actor];
    w.set_weapon_cooldown(index, 10);
    let attacker = w.combat.attackers[&actor];
    let goal = w.attack_goal(distant, PlayerId(0));
    let stats = w.unit_stats(actor).unwrap();
    let result = w.refresh_contact_target(index, attacker, goal, &stats, &mut Vec::new());
    assert_eq!(result.target, distant);
    assert_eq!(w.combat.stats.targeting_scanned, 0);
}

#[test]
fn a_sealed_far_answer_is_kept_until_its_ground_or_tile_changes() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    // A closed ring 20 tiles round (100, 100): more ground inside than one
    // local search reaches, and no tile inside within an archer's range.
    for d in -20..=20 {
        for tile in [(d, -20), (d, 20), (-20, d), (20, d)] {
            w.economy
                .blocked_tiles
                .insert(TileCoord::new(100 + tile.0, 100 + tile.1));
        }
    }
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(118, 100))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(127, 100))
        .unwrap();
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    let search = w.attack_search(archer, &goal).unwrap();
    assert!(search.far);
    assert!(search.sealed.is_some(), "the search met no tile in range");
    assert!(w.sealed_answer(archer, &goal).is_some());
    // Another target tile is another question.
    let other = Goal::Unit(at(127, 101), 0);
    assert!(w.sealed_answer(archer, &other).is_none());
    // A change far off keeps the answer; a gap in the ring ends it.
    w.collision_opened(TileRect::new(
        TileCoord::new(300, 300),
        TileCoord::new(301, 301),
    ));
    assert!(w.sealed_answer(archer, &goal).is_some());
    w.economy.blocked_tiles.remove(&TileCoord::new(120, 100));
    w.collision_opened(TileRect::new(
        TileCoord::new(120, 100),
        TileCoord::new(121, 101),
    ));
    assert!(w.sealed_answer(archer, &goal).is_none());
    let open = w.attack_search(archer, &goal).unwrap();
    assert!(open.sealed.is_none() && !open.far && open.destination.is_some());
    assert!(
        w.combat.sealed.is_empty(),
        "an open answer ends the sealed one"
    );
}

#[test]
fn a_sealed_answer_ends_when_the_attacker_leaves_its_tile() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    for d in -20..=20 {
        for tile in [(d, -20), (d, 20), (-20, d), (20, d)] {
            w.economy
                .blocked_tiles
                .insert(TileCoord::new(100 + tile.0, 100 + tile.1));
        }
    }
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(118, 100))
        .unwrap();
    let goal = Goal::Unit(at(127, 100), 0);
    assert!(w.attack_search(archer, &goal).unwrap().sealed.is_some());
    let index = w.lookup[&archer];
    w.units[index].state.position = at(117, 100);
    assert!(w.sealed_answer(archer, &goal).is_none());
}
