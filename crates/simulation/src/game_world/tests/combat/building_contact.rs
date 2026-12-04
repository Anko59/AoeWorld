use super::*;
use crate::{
    Age, BuildingKind, UnitKind,
    civilisation::{CivilisationRules, ImportedUnit},
};

fn elephant(w: &mut GameWorld, player: PlayerId) -> UnitKind {
    let kind = UnitKind::from_imported_land(0).unwrap();
    let mut combat = *crate::unit_combat(UnitKind::Knight);
    combat.kind = kind;
    combat.hp = 250;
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
        windup_millis: None,
        range_hundredths: [0, 100],
        death_millis: None,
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
    let elephant = elephant(&mut w, own);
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
