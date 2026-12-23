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
fn single_attack_order_behind_a_wall_is_accepted_and_breaches() {
    let (mut world, _, _) = village();
    let (gate, defender) = fort_with_defender(&mut world);
    let soldier = militia(&mut world, 1, &[(105, 114)])[0];
    world.issue_attack(PlayerId(1), soldier, defender).unwrap();
    assert_eq!(world.unit(soldier).unwrap().attack_target, Some(gate));
    advance(&mut world, 2_400);
    assert!(world.building(gate).is_none(), "the gate stood");
    assert!(world.unit(defender).is_none_or(|u| u.hp < u.max_hp));
}

#[test]
fn attack_order_walks_round_a_lone_enemy_house() {
    let (mut world, _, _) = village();
    world.set_fog_disabled(true);
    world
        .initialize_village(PlayerId(1), TileCoord::new(145, 145))
        .unwrap();
    let house = world
        .insert_building(
            PlayerId(1),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(110, 101, 2, 2),
            true,
        )
        .unwrap();
    let hp = world.building(house).unwrap().hp;
    let enemy = militia(&mut world, 1, &[(140, 102)])[0];
    world
        .issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let soldier = militia(&mut world, 0, &[(90, 102)])[0];
    world.issue_attack(PlayerId(0), soldier, enemy).unwrap();
    for _ in 0..1_200 {
        world.advance();
        assert_ne!(world.unit(soldier).unwrap().attack_target, Some(house));
    }
    assert_eq!(world.building(house).unwrap().hp, hp);
    assert!(world.unit(enemy).is_none_or(|u| u.hp < u.max_hp));
}

#[test]
fn attack_move_walks_round_a_lone_enemy_house_to_a_defender_in_sight() {
    let (mut world, _, _) = village();
    world.set_fog_disabled(true);
    world
        .initialize_village(PlayerId(1), TileCoord::new(145, 145))
        .unwrap();
    let house = world
        .insert_building(
            PlayerId(1),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(106, 101, 2, 2),
            true,
        )
        .unwrap();
    let hp = world.building(house).unwrap().hp;
    let defender = militia(&mut world, 1, &[(108, 101)])[0];
    world
        .issue_stance(PlayerId(1), &[defender], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let army = militia(&mut world, 0, &[(105, 101), (105, 102), (105, 103)]);
    let target = WorldPosition::from_tile_center(TileCoord::new(118, 102)).unwrap();
    world
        .issue_formation_move(PlayerId(0), &army, Formation::Line, target, false, true)
        .unwrap();
    assert_eq!(
        world.movement_order(army[0]).unwrap().destination,
        target,
        "the house was taken for a breach"
    );
    for _ in 0..800 {
        world.advance();
        if world.unit(defender).is_none_or(|u| u.hp < u.max_hp) {
            break;
        }
    }
    assert_eq!(world.building(house).unwrap().hp, hp, "the house was razed");
    assert!(world.unit(defender).is_none_or(|u| u.hp < u.max_hp));
}

#[test]
fn a_distant_player_attack_breaks_the_wall_even_if_the_far_side_is_reachable() {
    for kind in [crate::UnitKind::Militia, crate::UnitKind::Arbalester] {
        let (mut world, _, _) = village();
        world.set_fog_disabled(true);
        world.set_human_seats(&[PlayerId(1)]);
        // Both flanks are open. Going round either would cost more than a breach.
        let mut walls = Vec::new();
        for x in 80..=130 {
            walls.push(
                world
                    .insert_building(
                        PlayerId(0),
                        BuildingKind::StoneWall,
                        aoe_core::TileRect::from_xywh(x, 115, 1, 1),
                        true,
                    )
                    .unwrap(),
            );
        }
        let defender = militia(&mut world, 0, &[(105, 100)])[0];
        let soldier = world
            .spawn_kind(
                PlayerId(1),
                kind,
                WorldPosition::from_tile_center(TileCoord::new(105, 130)).unwrap(),
            )
            .unwrap();
        world.issue_attack(PlayerId(1), soldier, defender).unwrap();
        assert_eq!(
            world.unit(soldier).unwrap().attack_target,
            Some(walls[25]),
            "{kind:?}"
        );
    }
}

#[test]
fn the_contact_shortcut_checks_both_sides_of_a_diagonal_wall_crossing() {
    let (package, pages, water) = fixture::flat_fixture(false);
    let mut world = GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new())
        .unwrap()
        .without_loose_rocks();
    world.set_fog_disabled(true);
    world.set_human_seats(&[PlayerId(1)]);
    let soldier = militia(&mut world, 1, &[(100, 100)])[0];
    let defender = militia(&mut world, 0, &[(120, 120)])[0];
    let mut wall = Vec::new();
    for x in 95..=126 {
        wall.push(
            world
                .insert_building(
                    PlayerId(0),
                    BuildingKind::StoneWall,
                    aoe_core::TileRect::from_xywh(x, 221 - x, 1, 1),
                    true,
                )
                .unwrap(),
        );
    }
    world.issue_attack(PlayerId(1), soldier, defender).unwrap();
    // The line meets (110,111) and (111,110) at once. The lower ID wins.
    assert_eq!(world.unit(soldier).unwrap().attack_target, Some(wall[15]));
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
