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

/// Attackers of one building closer than half the distance at which their
/// bodies touch: a blocked soldier may squeeze that far, never into a comrade.
fn standing_in_each_other(w: &GameWorld, troops: &[EntityId]) -> usize {
    let units: Vec<_> = troops.iter().map(|&id| w.unit(id).unwrap()).collect();
    let mut pairs = 0;
    for (n, a) in units.iter().enumerate() {
        for b in &units[n + 1..] {
            let touch = a.kind.collision_radius() + b.kind.collision_radius();
            let reach = i64::from(touch) / 2 - 8;
            let (x, y) = (a.position.x - b.position.x, a.position.y - b.position.y);
            pairs += usize::from(i64::from(x).pow(2) + i64::from(y).pow(2) < reach * reach);
        }
    }
    pairs
}

/// The attackers that hit the house within `ticks`.
fn strikers(
    w: &mut GameWorld,
    house: EntityId,
    ticks: u64,
) -> std::collections::BTreeSet<EntityId> {
    w.set_damage_observation(true);
    let mut struck = std::collections::BTreeSet::new();
    for _ in 0..ticks {
        w.advance();
        let hits = w.take_damage_observations().into_iter();
        struck.extend(
            hits.filter(|hit| hit.target == house)
                .map(|hit| hit.attacker),
        );
    }
    struck
}

fn sturdy_house(w: &mut GameWorld, owner: PlayerId, at: TileRect) -> EntityId {
    let house = w
        .insert_building(owner, BuildingKind::House, at, true)
        .unwrap();
    let target = w.building_mut(house).unwrap();
    target.max_hp = 50_000;
    target.hp = target.max_hp;
    house
}

#[test]
fn melee_attackers_stand_around_a_building_not_in_each_other() {
    let mut w = world();
    w.set_fog_disabled(true);
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    let elephant = imported_melee(&mut w, own, 0);
    let house = sturdy_house(&mut w, enemy, TileRect::from_xywh(110, 100, 2, 2));
    let troops: Vec<_> = (0..12)
        .map(|i| {
            let kind = [UnitKind::Militia, UnitKind::Knight, elephant][i % 3];
            let at = at(100 + (i / 4) as i32, 99 + (i % 4) as i32);
            w.spawn_kind(own, kind, at).unwrap()
        })
        .collect();
    w.issue_player_attack(own, &troops, house).unwrap();
    let struck = strikers(&mut w, house, 600);
    assert_eq!(struck.len(), troops.len(), "everybody finds a side to hit");
    assert_eq!(standing_in_each_other(&w, &troops), 0);
}

#[test]
fn attackers_in_a_one_tile_lane_queue_instead_of_piling_up() {
    let mut w = world();
    w.set_fog_disabled(true);
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    for x in 83..110 {
        for y in [99, 101] {
            let wall = TileRect::from_xywh(x, y, 1, 1);
            w.insert_building(own, BuildingKind::StoneWall, wall, true)
                .unwrap();
        }
    }
    let house = sturdy_house(&mut w, enemy, TileRect::from_xywh(110, 100, 2, 2));
    let troops: Vec<_> = (0..16)
        .map(|i| {
            w.spawn_kind(own, UnitKind::Militia, at(105 - i, 100))
                .unwrap()
        })
        .collect();
    w.issue_player_attack(own, &troops, house).unwrap();
    let struck = strikers(&mut w, house, 600);
    assert!(!struck.is_empty(), "the first in the lane strike");
    assert_eq!(standing_in_each_other(&w, &troops), 0);
}

/// Soldiers who chose the house themselves go to the next one when every side
/// of the first is taken, instead of waiting behind it until it falls.
#[test]
fn attack_moving_soldiers_take_the_next_house_when_one_is_full() {
    let mut w = world();
    w.set_fog_disabled(true);
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    let houses =
        [98, 102, 106].map(|y| sturdy_house(&mut w, enemy, TileRect::from_xywh(110, y, 2, 2)));
    let troops: Vec<_> = (0..48)
        .map(|i| {
            let at = at(98 + i / 8, 99 + i % 8);
            w.spawn_kind(own, UnitKind::Militia, at).unwrap()
        })
        .collect();
    w.issue_player_formation_move(own, &troops, Formation::Line, at(112, 103), false, true)
        .unwrap();
    w.set_damage_observation(true);
    let mut struck = std::collections::BTreeMap::<_, std::collections::BTreeSet<_>>::new();
    for _ in 0..900 {
        w.advance();
        for hit in w.take_damage_observations() {
            struck.entry(hit.target).or_default().insert(hit.attacker);
        }
    }
    let hit = houses.iter().filter(|h| struck.contains_key(h)).count();
    assert!(hit >= 2, "only {hit} of the houses were attacked");
    let fighters: std::collections::BTreeSet<_> = struck.values().flatten().collect();
    assert!(fighters.len() >= 40, "{} of 48 fought", fighters.len());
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
                    .map(|i| {
                        let at = at(99 + i / 4, 98 + i % 4);
                        w.spawn_kind(own, kind, at).unwrap()
                    })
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
                // Each needs a place of its own: the last walk round the wall.
                for _ in 0..400 {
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
fn an_imported_melee_attacker_reserves_its_place_at_the_building() {
    let [own, enemy] = [PlayerId(0), PlayerId(1)];
    // Both zero-range Battle Elephants and projectile-free melee with a
    // longer reach.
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
        assert!(w.destination_tile_reserved(approach), "range {range}");

        w.issue_move(soldier, at(95, 100)).unwrap();
        let destination = w.movement_order(soldier).unwrap().target_tile;
        assert!(w.destination_tile_reserved(destination));
    }
}
