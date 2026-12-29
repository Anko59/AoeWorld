//! Attack orders treat enemy buildings in the way as targets (11-19 rule,
//! roadmap 12-03 item 12), and walk round a building that has a short way
//! round (item 15).
use super::*;

fn fort_with_defender(world: &mut GameWorld) -> (EntityId, EntityId) {
    world.set_fog_disabled(true);
    let o = TileCoord::new(100, 100);
    let gates = fort(world, o, true);
    // The south gate lies on the straight line from the attackers.
    world.economy.buildings.get_mut(&gates[0]).unwrap().hp = 32;
    let defender = militia(world, 0, &[(105, 104)])[0];
    world
        .issue_stance(PlayerId(0), &[defender], aoe_core::CombatStance::NoAttack)
        .unwrap();
    (gates[0], defender)
}

#[test]
fn attack_order_on_a_unit_inside_a_closed_fort_breaks_the_gate() {
    let (mut world, _, _) = village();
    let (gate, defender) = fort_with_defender(&mut world);
    let army = militia(&mut world, 1, &[(105, 113), (104, 114), (106, 114)]);
    world
        .issue_player_attack(PlayerId(1), &army, defender)
        .unwrap();
    advance(&mut world, 2_400);
    assert_eq!(world.building(gate).map(|b| b.hp), None, "the gate stood");
    assert!(
        world.unit(defender).is_none_or(|u| u.hp < u.max_hp),
        "the defender was never reached"
    );
}

#[test]
fn an_opening_during_combat_discards_the_route_to_the_closed_gate() {
    let (mut world, _, _) = village();
    let (gate, defender) = fort_with_defender(&mut world);
    let id = militia(&mut world, 1, &[(105, 114)])[0];
    let inside = WorldPosition::from_tile_center(TileCoord::new(105, 105)).unwrap();
    let plan = world.plan_issue(id, inside).unwrap();
    world
        .combat
        .planned_routes
        .insert(id, (inside, Box::new(plan)));

    // The attacker ahead of us destroys the gate in the same combat phase.
    world.remove_building(gate);
    assert!(world.combat.planned_routes.is_empty());
    world.issue_attack(PlayerId(1), id, defender).unwrap();
    assert_eq!(world.unit(id).unwrap().attack_target, Some(defender));
    advance(&mut world, 1_200);
    assert!(world.unit(defender).is_none_or(|u| u.hp < u.max_hp));
}
