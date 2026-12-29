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
