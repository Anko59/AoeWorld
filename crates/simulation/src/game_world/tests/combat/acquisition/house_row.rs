use super::*;
use aoe_core::{CombatStance, Formation};

const OWN: PlayerId = PlayerId(0);
const ENEMY: PlayerId = PlayerId(1);

fn building(w: &mut GameWorld, kind: BuildingKind, x: i32, y: i32) -> EntityId {
    w.insert_building(ENEMY, kind, TileRect::from_xywh(x, y, 2, 2), true)
        .unwrap()
}

fn defender(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let id = w.spawn_militia(ENEMY, at(x, y)).unwrap();
    w.issue_stance(ENEMY, &[id], CombatStance::NoAttack)
        .unwrap();
    id
}

fn town(half_rows: i32) -> (GameWorld, EntityId, EntityId) {
    let mut w = world();
    w.set_fog_disabled(true);
    let centre = building(&mut w, BuildingKind::House, 102, 100);
    for row in (-half_rows..=half_rows).filter(|&row| row != 0) {
        building(&mut w, BuildingKind::House, 102, 100 + 2 * row);
    }
    let guard = defender(&mut w, 104, 100);
    (w, centre, guard)
}

#[test]
fn long_house_row_is_breached_then_the_defender_is_fought() {
    let (mut w, house, guard) = town(6);
    let fighter = w.spawn_militia(OWN, at(101, 100)).unwrap();
    let house_hp = w.building(house).unwrap().hp;
    let guard_hp = w.unit(guard).unwrap().hp;
    ticks_until(&mut w, 60, |w| w.building(house).unwrap().hp < house_hp);
    assert_eq!(w.unit(fighter).unwrap().attack_target, Some(house));
    assert_eq!(w.unit(guard).unwrap().hp, guard_hp);
    w.economy.buildings.get_mut(&house).unwrap().hp = 1;
    ticks_until(&mut w, 160, |w| w.building(house).is_none());
    ticks_until(&mut w, 240, |w| w.unit(guard).unwrap().hp < guard_hp);
}

#[test]
fn a_short_way_around_a_house_reaches_the_defender_without_raiding() {
    let (mut w, house, guard) = town(0);
    let fighter = w.spawn_militia(OWN, at(101, 100)).unwrap();
    let house_hp = w.building(house).unwrap().hp;
    let guard_hp = w.unit(guard).unwrap().hp;
    ticks_until(&mut w, 300, |w| {
        assert_ne!(w.unit(fighter).unwrap().attack_target, Some(house));
        w.unit(guard).unwrap().hp < guard_hp
    });
    assert_eq!(w.building(house).unwrap().hp, house_hp);
}

#[test]
fn a_sealed_defender_sends_a_soldier_to_the_blocker_and_past_a_decoy_farm() {
    let (mut w, house, guard) = town(1);
    building(&mut w, BuildingKind::House, 104, 98);
    building(&mut w, BuildingKind::House, 104, 102);
    for y in [98, 100, 102] {
        building(&mut w, BuildingKind::House, 106, y);
    }
    let farm = building(&mut w, BuildingKind::Farm, 99, 100);
    let fighter = w.spawn_militia(OWN, at(101, 100)).unwrap();
    let house_hp = w.building(house).unwrap().hp;
    let farm_hp = w.building(farm).unwrap().hp;
    ticks_until(&mut w, 60, |w| w.building(house).unwrap().hp < house_hp);
    assert_eq!(w.unit(fighter).unwrap().attack_target, Some(house));
    assert_eq!(w.building(farm).unwrap().hp, farm_hp);
    assert_eq!(w.unit(guard).unwrap().hp, w.unit(guard).unwrap().max_hp);
}

#[test]
fn attack_moving_formation_engages_a_house_blocking_its_contact() {
    let (mut w, house, guard) = town(6);
    let army = [
        w.spawn_militia(OWN, at(101, 100)).unwrap(),
        w.spawn_militia(OWN, at(101, 101)).unwrap(),
    ];
    // The destination is on our side of the row. These troops see the
    // defender while marching, independently of a route to the destination.
    w.issue_player_formation_move(OWN, &army, Formation::Line, at(100, 110), false, true)
        .unwrap();
    let house_hp = w.building(house).unwrap().hp;
    ticks_until(&mut w, 60, |w| w.building(house).unwrap().hp < house_hp);
    assert!(
        army.iter()
            .any(|&id| w.unit(id).unwrap().attack_target == Some(house))
    );
    assert_eq!(w.unit(guard).unwrap().hp, w.unit(guard).unwrap().max_hp);
}

#[test]
fn soldiers_at_the_end_of_an_attack_move_hit_the_houses_at_their_slots() {
    let mut w = world();
    w.set_fog_disabled(true);
    let house = building(&mut w, BuildingKind::House, 102, 100);
    defender(&mut w, 112, 100);
    let army = [
        w.spawn_militia(OWN, at(95, 100)).unwrap(),
        w.spawn_militia(OWN, at(95, 101)).unwrap(),
    ];
    w.issue_player_formation_move(OWN, &army, Formation::Line, at(101, 100), false, true)
        .unwrap();
    let hp = w.building(house).unwrap().hp;
    ticks_until(&mut w, 320, |w| w.building(house).unwrap().hp < hp);
}

#[test]
fn an_explicit_attack_order_breaks_a_house_on_a_long_local_detour() {
    let (mut w, house, guard) = town(6);
    let soldier = w.spawn_militia(OWN, at(101, 100)).unwrap();
    let house_hp = w.building(house).unwrap().hp;
    w.issue_attack(OWN, soldier, guard).unwrap();
    ticks_until(&mut w, 60, |w| w.building(house).unwrap().hp < house_hp);
}

#[test]
fn idle_and_holding_troops_hit_ordinary_buildings_with_or_without_distant_enemies() {
    for stance in [CombatStance::Aggressive, CombatStance::StandGround] {
        for kind in [BuildingKind::House, BuildingKind::Farm, BuildingKind::Mill] {
            for enemies_nearby in [false, true] {
                let mut w = world();
                w.set_fog_disabled(true);
                let fighter = w.spawn_militia(OWN, at(101, 100)).unwrap();
                w.issue_stance(OWN, &[fighter], stance).unwrap();
                let target = building(&mut w, kind, 102, 100);
                if enemies_nearby {
                    defender(&mut w, 110, 100);
                }
                let hp = w.building(target).unwrap().hp;
                ticks_until(&mut w, 60, |w| w.building(target).unwrap().hp < hp);
                if stance == CombatStance::StandGround {
                    assert_eq!(w.unit(fighter).unwrap().position, at(101, 100));
                }
            }
        }
    }
}

#[test]
fn a_soldier_picks_up_the_building_when_its_defender_disappears() {
    let mut w = world();
    let soldier = w.spawn_militia(OWN, at(101, 100)).unwrap();
    let guard = defender(&mut w, 100, 100);
    let house = building(&mut w, BuildingKind::House, 102, 100);
    w.issue_attack(OWN, soldier, guard).unwrap();
    w.issue_delete(ENEMY, &[guard]).unwrap();
    w.advance();
    assert_eq!(w.unit(soldier).unwrap().attack_target, Some(house));
}
