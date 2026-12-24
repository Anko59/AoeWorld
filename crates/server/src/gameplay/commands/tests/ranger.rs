//! A player's order on a Ranger's scout takes it from the crew.
use super::*;
use aoe_core::{PlayerId, TileCoord, WorldConfig};
use aoe_simulation::{GameWorld, UnitKind};

#[test]
fn an_attack_order_or_auto_scout_off_releases_the_scout() {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(58)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let me = PlayerId(0);
    let ranger = w.spawn_kind(me, UnitKind::Ranger, at(40, 40)).unwrap();
    let scouts: Vec<_> = (0..4)
        .map(|n| {
            w.spawn_kind(me, UnitKind::Scout, at(41 + 2 * n, 42))
                .unwrap()
        })
        .collect();
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(100, 100))
        .unwrap();
    for _ in 0..5 * u64::from(w.config().tick_hz) {
        w.advance();
    }
    assert!(scouts.iter().all(|&id| w.ranger_of(id) == Some(ranger)));
    for action in [
        PendingAction::Attack {
            entity_id: scouts[0],
            target_id: enemy,
        },
        PendingAction::AttackSelection {
            entity_ids: vec![scouts[1]],
            target_id: enemy,
        },
        PendingAction::AutoScout {
            entity_id: scouts[2],
            enabled: false,
        },
    ] {
        assert_eq!(apply(&mut w, me, action), CommandResult::Accepted);
    }
    let kept: Vec<_> = scouts.iter().map(|&id| w.ranger_of(id)).collect();
    assert_eq!(kept, [None, None, None, Some(ranger)]);
}
