use super::*;
use crate::{
    Age, BuildingKind, UnitKind,
    civilisation::{CivilisationRules, ImportedUnit},
};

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
        range_hundredths: [0, range],
        unit_class: 6,
        stat_effects: vec![],
    });
    rules.set_unit_timing(
        kind,
        crate::civilisation::UnitTiming {
            windup_millis: Some(500),
            death_millis: None,
        },
    );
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
