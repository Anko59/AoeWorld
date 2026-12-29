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
