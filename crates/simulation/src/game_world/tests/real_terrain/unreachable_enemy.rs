//! Seeing an enemy behind an impassable enclosure must not cancel a march.
use super::*;
use crate::game_world::terrain_fixtures::build;

fn enclose_forest_pocket(world: &mut GameWorld) {
    for rect in [
        TileRect::from_xywh(68, 46, 5, 1),
        TileRect::from_xywh(68, 50, 5, 1),
        TileRect::from_xywh(68, 47, 1, 3),
        TileRect::from_xywh(72, 47, 1, 3),
    ] {
        forest(world, rect);
    }
}

#[test]
fn attack_move_drops_a_visible_enclosed_enemy_and_continues() {
    let mut f = build("forest");
    enclose_forest_pocket(&mut f.world);
    let id = f
        .world
        .spawn_kind(PlayerId(0), UnitKind::Militia, center(62, 48))
        .unwrap();
    let enemy = f
        .world
        .spawn_kind(PlayerId(1), UnitKind::Militia, center(70, 48))
        .unwrap();
    f.world
        .issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let goal = center(110, 48);
    f.world
        .issue_formation_move(
            PlayerId(0),
            &[id],
            aoe_core::Formation::Line,
            goal,
            false,
            true,
        )
        .unwrap();
    let mut targeted_ticks = 0;
    let mut still = 0;
    let mut longest_still = 0;
    let mut previous = f.world.unit(id).unwrap().position;
    let mut arrived = None;
    for tick in 1..=6000 {
        f.world.advance();
        let u = f.world.unit(id).unwrap();
        targeted_ticks += u32::from(u.attack_target == Some(enemy));
        still = if previous == u.position { still + 1 } else { 0 };
        longest_still = longest_still.max(still);
        previous = u.position;
        if u.position == goal && !u.moving && !u.planning {
            arrived = Some(tick);
            break;
        }
    }
    eprintln!(
        "enclosed enemy: arrived={arrived:?} targeted_ticks={targeted_ticks} longest_still={longest_still}"
    );
    assert!(arrived.is_some(), "the retained march must continue");
    assert!(
        targeted_ticks <= 100,
        "unreachable enemies must be dropped, not reacquired forever"
    );
    assert!(
        longest_still <= 100,
        "a rejected fight must not freeze the march"
    );
    assert_eq!(
        f.world.unit(enemy).unwrap().hp,
        f.world.unit(enemy).unwrap().max_hp
    );
}

#[test]
fn general_army_continues_past_a_visible_enclosed_enemy() {
    let mut f = build("general-forest");
    for rect in [
        TileRect::from_xywh(54, 35, 13, 1),
        TileRect::from_xywh(54, 47, 13, 1),
        TileRect::from_xywh(54, 36, 1, 11),
        TileRect::from_xywh(66, 36, 1, 11),
    ] {
        forest(&mut f.world, rect);
    }
    let enemy = f
        .world
        .spawn_kind(PlayerId(1), UnitKind::Militia, center(60, 41))
        .unwrap();
    f.world
        .issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let mut previous: Vec<_> = f
        .ids
        .iter()
        .map(|&id| f.world.unit(id).unwrap().position)
        .collect();
    let mut still = vec![0; f.ids.len()];
    let mut longest_still = 0;
    let mut passed = 0;
    f.issue();
    for _ in 0..12_000 {
        f.world.advance();
        passed = 0;
        for (n, &id) in f.ids.iter().enumerate() {
            let u = f.world.unit(id).unwrap();
            if u.position.x >= 100 * 1024 {
                passed += 1;
                continue;
            }
            still[n] = if u.position == previous[n] {
                still[n] + 1
            } else {
                0
            };
            longest_still = longest_still.max(still[n]);
            previous[n] = u.position;
        }
        if passed == f.ids.len() {
            break;
        }
    }
    eprintln!(
        "general enclosed enemy: passed={passed}/{} longest_still={longest_still}",
        f.ids.len()
    );
    assert_eq!(
        passed,
        f.ids.len(),
        "an unreachable sighting must not consume the army's march"
    );
    assert!(
        longest_still <= 100,
        "drop an unreachable fight within five seconds"
    );
    assert_eq!(
        f.world.unit(enemy).unwrap().hp,
        f.world.unit(enemy).unwrap().max_hp
    );
}

#[test]
fn an_idle_soldier_prefers_a_reachable_enemy_to_a_nearer_enclosed_enemy() {
    let mut f = build("forest");
    enclose_forest_pocket(&mut f.world);
    let guard = f.world.spawn_militia(PlayerId(0), center(67, 48)).unwrap();
    let sealed = f.world.spawn_militia(PlayerId(1), center(70, 48)).unwrap();
    let open = f.world.spawn_militia(PlayerId(1), center(67, 52)).unwrap();
    f.world
        .issue_stance(
            PlayerId(1),
            &[sealed, open],
            aoe_core::CombatStance::NoAttack,
        )
        .unwrap();
    assert!(f.world.unit_visible_to(PlayerId(0), sealed));
    assert!(f.world.unit_visible_to(PlayerId(0), open));
    assert!(!f.world.attack_spot_free(guard, sealed));
    assert!(f.world.attack_spot_free(guard, open));
    for _ in 0..20 {
        f.world.advance();
    }
    assert_eq!(f.world.unit(guard).unwrap().attack_target, Some(open));
}

#[test]
fn an_attack_move_looks_past_every_unreachable_enemy_in_sight() {
    use aoe_core::{CombatStance, Formation};
    let mut f = build("forest");
    let w = &mut f.world;
    enclose_forest_pocket(w);
    let own = PlayerId(0);
    let foe = PlayerId(1);
    let guard = w.spawn_militia(own, center(67, 48)).unwrap();
    let closed = [(69, 47), (69, 48), (69, 49), (70, 48)]
        .map(|(x, y)| w.spawn_militia(foe, center(x, y)).unwrap());
    let open = w.spawn_militia(foe, center(67, 52)).unwrap();
    w.issue_stance(foe, &closed, CombatStance::NoAttack)
        .unwrap();
    w.issue_stance(foe, &[open], CombatStance::NoAttack)
        .unwrap();
    for target in closed {
        assert!(w.unit_visible_to(own, target));
        assert!(!w.attack_spot_free(guard, target));
    }
    assert!(w.attack_spot_free(guard, open));
    w.issue_formation_move(own, &[guard], Formation::Line, center(104, 52), false, true)
        .unwrap();
    w.tick.0 = (4 - u64::from(guard.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(guard).unwrap().attack_target, Some(open));
}

#[test]
fn an_archer_looks_past_an_enemy_with_no_reachable_firing_position() {
    use aoe_core::CombatStance;
    let mut f = build("forest");
    let w = &mut f.world;
    let height = w.config().height_tiles;
    forest(w, TileRect::from_xywh(68, 0, 5, height));
    let own = PlayerId(0);
    let foe = PlayerId(1);
    let archer = w.spawn_kind(own, UnitKind::Archer, center(67, 48)).unwrap();
    let sealed = w.spawn_militia(foe, center(73, 48)).unwrap();
    let reachable = w.spawn_militia(foe, center(67, 54)).unwrap();
    w.issue_stance(foe, &[sealed, reachable], CombatStance::NoAttack)
        .unwrap();
    w.set_fog_disabled(true);
    assert!(w.unit_visible_to(own, sealed));
    assert!(w.unit_visible_to(own, reachable));

    for _ in 0..20 {
        w.advance();
    }
    assert_eq!(w.unit(archer).unwrap().attack_target, Some(reachable));
}

#[test]
fn an_archer_looks_past_an_enemy_whose_reachable_firing_tile_is_occupied() {
    use aoe_core::{CombatStance, Formation};
    let mut f = build("forest");
    let w = &mut f.world;
    forest(w, TileRect::from_xywh(68, 0, 3, w.config().height_tiles));
    let own = PlayerId(0);
    let foe = PlayerId(1);
    let archer = w.spawn_kind(own, UnitKind::Archer, center(66, 48)).unwrap();
    let near = w.spawn_militia(foe, center(71, 48)).unwrap();
    let open = w.spawn_militia(foe, center(66, 54)).unwrap();
    w.issue_stance(foe, &[near, open], CombatStance::NoAttack)
        .unwrap();
    w.set_fog_disabled(true);
    assert!(w.unit_visible_to(own, near));
    assert!(w.unit_visible_to(own, open));
    assert!(w.attack_spot_free(archer, near));
    let guard = w.spawn_militia(own, center(67, 48)).unwrap();
    w.issue_stance(own, &[guard], CombatStance::NoAttack)
        .unwrap();
    assert!(w.attack_spot_free(archer, open));

    w.issue_formation_move(own, &[archer], Formation::Line, center(66, 70), false, true)
        .unwrap();
    w.tick.0 = (4 - u64::from(archer.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(archer).unwrap().attack_target, Some(open));
}

#[test]
fn soldiers_on_one_ground_share_a_refusal_and_nobody_else_hears_it() {
    let mut f = build("forest");
    let w = &mut f.world;
    enclose_forest_pocket(w);
    let (own, foe) = (PlayerId(0), PlayerId(1));
    let mut archers = Vec::new();
    // Three on one tile, two beside them, one outside, two swordsmen inside.
    for (x, y) in [(69, 48), (69, 48), (69, 48), (69, 47), (70, 49), (67, 52)] {
        archers.push(w.spawn_kind(own, UnitKind::Archer, center(x, y)).unwrap());
    }
    archers.push(w.spawn_militia(own, center(70, 47)).unwrap());
    archers.push(w.spawn_militia(own, center(71, 47)).unwrap());
    let enemies = [(64, 47), (64, 48), (64, 49), (63, 48)]
        .map(|(x, y)| w.spawn_militia(foe, center(x, y)).unwrap());
    let mut refusals = crate::game_world::combat::targeting::refusals::Refusals::default();
    let mut refused = 0;
    for &archer in &archers {
        refusals.next_asker();
        for enemy in enemies {
            let alone = w.attack_spot_free(archer, enemy);
            assert_eq!(w.attack_spot_among(&mut refusals, archer, enemy), alone);
            refused += usize::from(!alone);
        }
    }
    assert!(!w.attack_spot_free(archers[0], enemies[0]));
    assert!(w.attack_spot_free(archers[5], enemies[0]));
    // Five archers and two swordsmen were refused at four enemies: one search
    // for each kind and enemy, not twenty-eight.
    assert!(refused >= 28, "{refused}");
    assert_eq!(refusals.len(), 2 * enemies.len());
}

/// Rings round a target read so far for a free melee place.
fn scans(w: &GameWorld) -> u64 {
    w.combat
        .room_scans
        .load(std::sync::atomic::Ordering::Relaxed)
}

#[test]
fn swordsmen_share_a_full_ring_and_each_keeps_his_own_press() {
    let mut f = build("forest");
    let w = &mut f.world;
    let (own, foe) = (PlayerId(0), PlayerId(1));
    let enemy = w.spawn_militia(foe, center(64, 48)).unwrap();
    let around = |dx, dy| WorldPosition::new(center(64, 48).x + dx, center(64, 48).y + dy);
    // Bodies half a man apart leave no place round the enemy.
    for y in -5..=5 {
        for x in -5..=5 {
            if (x, y) != (0, 0) {
                w.spawn_militia(own, around(x * 200, y * 200)).unwrap();
            }
        }
    }
    // Some pressed by comrades behind the crowd, others who stand alone, all
    // of them in one chunk: a refusal holds for one ground of one chunk.
    let mut askers = Vec::new();
    for dx in [2600, 2650, 2700, 2750, 2800, 2850, 2900, 2950] {
        askers.push(w.spawn_militia(own, around(dx, 0)).unwrap());
    }
    for tile in 72..77 {
        askers.push(w.spawn_militia(own, center(tile, 48)).unwrap());
    }
    w.set_fog_disabled(true);
    let before = scans(w);
    let alone: Vec<_> = askers
        .iter()
        .map(|&id| w.attack_spot_free(id, enemy))
        .collect();
    assert_eq!(scans(w) - before, askers.len() as u64);
    assert!(alone.contains(&true) && alone.contains(&false), "{alone:?}");

    let before = scans(w);
    let mut refusals = crate::game_world::combat::targeting::refusals::Refusals::default();
    // Those who stand alone ask first: nobody inherits their answer.
    for (&id, &alone) in askers.iter().zip(&alone).rev() {
        refusals.next_asker();
        assert_eq!(w.attack_spot_among(&mut refusals, id, enemy), alone);
    }
    assert_eq!(refusals.len(), 1);
    assert_eq!(scans(w) - before, 2, "one ring read for thirteen soldiers");
}
