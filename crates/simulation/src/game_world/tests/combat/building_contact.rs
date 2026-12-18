use super::*;
use crate::{
    Age, BuildingKind, UnitKind,
    civilisation::{CivilisationRules, ImportedUnit},
};
use aoe_core::{CombatStance, Formation};

fn imported_melee(w: &mut GameWorld, player: PlayerId, range: u16) -> UnitKind {
    let kind = UnitKind::from_imported_land(0).unwrap();
    let mut combat = *crate::unit_combat(UnitKind::Knight);
    combat.kind = kind;
    combat.hp = 250;
    combat.attack = 12;
    combat.melee_armour = 1;
    combat.pierce_armour = 2;
    combat.attack_period_centiseconds = 200;
    combat.speed_hundredths = Some(90);
    combat.los = 7;
    let mut rules = CivilisationRules::new(1);
    rules.add_imported_unit(ImportedUnit {
        native_id: 1132,
        name: "Battle Elephant".into(),
        age: Age::Castle,
        combat,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: Some(500),
        range_hundredths: [0, range],
        death_millis: None,
        unit_class: 6,
        stat_effects: vec![],
    });
    w.set_civilisation_rules(player, rules).unwrap();
    kind
}

#[test]
fn melee_building_attackers_share_the_contact_in_a_one_tile_lane() {
    let mut w = world();
    w.set_fog_disabled(true);
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    let elephant = imported_melee(&mut w, own, 0);
    for x in 83..110 {
        for y in [99, 101] {
            w.insert_building(
                own,
                BuildingKind::StoneWall,
                TileRect::from_xywh(x, y, 1, 1),
                true,
            )
            .unwrap();
        }
    }
    let house = w
        .insert_building(
            enemy,
            BuildingKind::House,
            TileRect::from_xywh(110, 100, 2, 2),
            true,
        )
        .unwrap();
    let target = w.building_mut(house).unwrap();
    target.max_hp = 50_000;
    target.hp = target.max_hp;
    let troops: Vec<_> = (0..40)
        .map(|i| {
            let kind = [UnitKind::Militia, elephant, UnitKind::BatteringRam][i % 3];
            w.spawn_kind(own, kind, at(105 - (i / 9) as i32, 100))
                .unwrap()
        })
        .collect();
    w.issue_player_attack(own, &troops, house).unwrap();
    w.set_damage_observation(true);
    let mut struck = std::collections::BTreeSet::new();
    for _ in 0..360 {
        w.advance();
        for hit in w.take_damage_observations() {
            if hit.target == house {
                struck.insert(hit.attacker);
            }
        }
        if struck.len() == troops.len() {
            break;
        }
    }
    assert_eq!(
        struck.len(),
        troops.len(),
        "all infantry, elephants and rams must hit from the same lane; missing: {:?}",
        troops
            .iter()
            .filter(|&&id| !struck.contains(&id))
            .map(|&id| {
                let unit = w.unit(id).unwrap();
                (id, unit.kind, unit.position, unit.attack_target)
            })
            .collect::<Vec<_>>()
    );
    let contact_positions = troops
        .iter()
        .map(|&id| {
            let position = w.unit(id).unwrap().position;
            assert_eq!(position.tile_floor(), TileCoord::new(109, 100));
            position
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert!(
        contact_positions.len() < troops.len(),
        "friendly attackers may stack at the edge"
    );
}

#[test]
fn elephants_acquire_visible_buildings_without_an_attack_order() {
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    for (building_kind, size) in [
        (BuildingKind::House, 2),
        (BuildingKind::Castle, 4),
        (BuildingKind::StoneWall, 1),
    ] {
        for stance in [CombatStance::Aggressive, CombatStance::Defensive] {
            for march in [false, true] {
                let mut w = world();
                let kind = imported_melee(&mut w, own, 0);
                let target = w
                    .insert_building(
                        enemy,
                        building_kind,
                        TileRect::from_xywh(102, 100, size, size),
                        true,
                    )
                    .unwrap();
                // This guard is inside the old hostile-presence check, outside elephant sight.
                let guard = w.spawn_militia(enemy, at(91, 100)).unwrap();
                w.issue_stance(enemy, &[guard], CombatStance::NoAttack)
                    .unwrap();
                let troops: Vec<_> = (0..8)
                    .map(|_| w.spawn_kind(own, kind, at(100, 100)).unwrap())
                    .collect();
                w.issue_stance(own, &troops, stance).unwrap();
                if march {
                    // The town is beside the route. None of its buildings is a breach.
                    w.issue_player_formation_move(
                        own,
                        &troops,
                        Formation::Line,
                        at(100, 112),
                        false,
                        true,
                    )
                    .unwrap();
                }
                w.set_damage_observation(true);
                let mut struck = std::collections::BTreeSet::new();
                for _ in 0..80 {
                    w.advance();
                    for hit in w.take_damage_observations() {
                        if hit.target == target {
                            struck.insert(hit.attacker);
                        }
                    }
                    if struck.len() == troops.len() {
                        break;
                    }
                }
                assert_eq!(
                    struck.len(),
                    troops.len(),
                    "{building_kind:?}, {stance:?}, march={march}"
                );
            }
        }
    }
}

#[test]
fn an_imported_melee_approach_leaves_its_building_edge_unreserved() {
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    // Both zero-range Battle Elephants and projectile-free melee with a
    // longer reach can share the footprint.
    for range in [0, 180] {
        let mut w = world();
        let kind = imported_melee(&mut w, own, range);
        let soldier = w.spawn_kind(own, kind, at(99, 100)).unwrap();
        let house = w
            .insert_building(
                enemy,
                BuildingKind::House,
                TileRect::from_xywh(102, 100, 2, 2),
                true,
            )
            .unwrap();
        w.issue_attack(own, soldier, house).unwrap();
        let approach = w.movement_order(soldier).unwrap().target_tile;
        assert!(!w.destination_tile_reserved(approach), "range {range}");

        w.issue_move(soldier, at(95, 100)).unwrap();
        let destination = w.movement_order(soldier).unwrap().target_tile;
        assert!(w.destination_tile_reserved(destination));
    }
}
