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
