//! A Vassal's works do not send villagers to their death (#2283): armed
//! enemies near the works stop new hires there, pull the builders it hired
//! into the castle and, once the enemies are gone, hand the work back.
use super::*;
use aoe_core::CombatStance;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn raider(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    if w.player_economy(PlayerId(1)).is_none() {
        w.insert_building(
            PlayerId(1),
            BuildingKind::House,
            TileRect::from_xywh(30, 30, 2, 2),
            true,
        )
        .unwrap();
    }
    let id = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(x, y))
        .unwrap();
    w.issue_stance(PlayerId(1), &[id], CombatStance::NoAttack)
        .unwrap();
    // The castle shoots at it: it must outlast the arrows.
    let index = w.lookup[&id];
    w.units[index].state.hp = 60_000;
    w.units[index].state.max_hp = 60_000;
    id
}

fn sheltered(w: &GameWorld, castle: EntityId) -> usize {
    w.building(castle)
        .unwrap()
        .garrison
        .iter()
        .filter(|g| g.unit.kind == UnitKind::Villager)
        .count()
}

/// A castle whose works have hired some villagers; returns them.
fn crew() -> (GameWorld, EntityId, Vec<EntityId>) {
    let (mut w, _, castle) = setup();
    w.set_fog_disabled(true);
    for i in 0..8 {
        w.spawn_villager(PlayerId(0), at(86 + i % 4, 96 + i / 4))
            .unwrap();
    }
    let ticks = 90 * w.config().tick_hz;
    for _ in 0..ticks {
        w.advance();
        if w.economy.dispatch.hired.len() >= 3 {
            break;
        }
    }
    let hired: Vec<_> = w.economy.dispatch.hired.iter().copied().collect();
    assert!(hired.len() >= 3, "the works hired villagers");
    (w, castle, hired)
}

#[test]
fn enemies_near_the_works_pull_the_builders_into_the_castle_and_they_build_again() {
    let (mut w, castle, hired) = crew();
    // The farthest builder: a raider beside the castle would be shot dead.
    let nearest = hired
        .iter()
        .copied()
        .max_by_key(|&id| {
            let tile = w.unit(id).unwrap().position.tile_floor();
            (tile.x - 91).abs() + (tile.y - 91).abs()
        })
        .unwrap();
    let spot = w.unit(nearest).unwrap().position.tile_floor();
    let enemy = raider(&mut w, spot.x + 5, spot.y);
    let ticks = 120 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert!(sheltered(&w, castle) >= 1, "a builder is garrisoned");
    for &id in &hired {
        let near = w.unit(id).is_some_and(|u| {
            let tile = u.position.tile_floor();
            (tile.x - spot.x).abs() <= 12 && (tile.y - spot.y).abs() <= 12
        });
        assert!(!near, "no builder stays within reach of the raider");
    }
    assert_eq!(w.counters()["office_villagers_lost"], 0);
    let index = w.lookup[&enemy];
    w.kill_unit(index);
    let ticks = 40 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(sheltered(&w, castle), 0, "the threat left: released");
    assert!(w.economy.dispatch.hired.len() >= 3, "the works resumed");
}

#[test]
fn a_hired_builder_pulled_back_twice_is_pulled_and_counted_both_times() {
    let (mut w, castle, hired) = crew();
    let far = |w: &GameWorld, id: EntityId| {
        let tile = w.unit(id).unwrap().position.tile_floor();
        (tile.x - 91).abs() + (tile.y - 91).abs()
    };
    let first = hired.iter().copied().max_by_key(|&id| far(&w, id)).unwrap();
    let spot = w.unit(first).unwrap().position.tile_floor();
    let enemy = raider(&mut w, spot.x + 5, spot.y);
    let ticks = 120 * w.config().tick_hz;
    advance(&mut w, ticks);
    let pulled: Vec<_> = w
        .building(castle)
        .unwrap()
        .garrison
        .iter()
        .filter(|g| g.unit.kind == UnitKind::Villager)
        .map(|g| g.unit.id)
        .collect();
    assert!(!pulled.is_empty(), "the first raid pulls a builder back");
    let victim = pulled[0];
    w.kill_unit(w.lookup[&enemy]);
    let ticks = 60 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(sheltered(&w, castle), 0, "released after the first raid");
    assert!(
        w.economy.dispatch.hired.contains(&victim),
        "the builder is the works' again"
    );
    let spot = w.unit(victim).unwrap().position.tile_floor();
    raider(&mut w, spot.x + 4, spot.y);
    let ticks = 2 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert!(
        w.economy.garrison_orders.contains_key(&victim) || sheltered(&w, castle) > 0,
        "the second raid pulls it back too"
    );
    assert_eq!(w.counters()["office_villagers_lost"], 0);
    if w.unit(victim).is_some() {
        w.kill_unit(w.lookup[&victim]);
        assert_eq!(w.counters()["office_villagers_lost"], 1);
    }
}

#[test]
fn no_villager_is_hired_for_works_within_reach_of_an_enemy() {
    let (mut w, _, _) = setup();
    w.set_fog_disabled(true);
    raider(&mut w, 88, 120);
    for i in 0..6 {
        w.spawn_villager(PlayerId(0), at(86 + i % 3, 116 + i / 3))
            .unwrap();
    }
    let ticks = 40 * w.config().tick_hz;
    advance(&mut w, ticks);
    for (id, job) in w.economy.builders.iter() {
        let site = w.building(job.building).unwrap().footprint.min;
        let tile = w.unit(*id).unwrap().position.tile_floor();
        assert!(
            !w.office_danger_at(PlayerId(0), site) && !w.office_danger_at(PlayerId(0), tile),
            "{id:?} builds within reach of the raider"
        );
    }
}
