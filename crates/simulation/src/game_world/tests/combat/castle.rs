//! Integer Castle mechanics; values from the local licensed DE VER 8.9 DAT.
use super::*;
use crate::{Age, BuildingKind, Tech, UnitKind};
mod rest;

fn castle() -> GameWorld {
    let mut w = world();
    super::military::feudal(&mut w);
    w.complete_research(PlayerId(0), Tech::CastleAge, &mut Vec::new());
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().age, Age::Castle);
    w
}

#[test]
fn ram_building_bonus_is_distinct_from_base_melee_damage() {
    let mut w = castle();
    let b = w
        .insert_building(
            PlayerId(1),
            BuildingKind::House,
            TileRect::from_xywh(100, 100, 2, 2),
            true,
        )
        .unwrap();
    let ram = w
        .spawn_kind(PlayerId(0), UnitKind::BatteringRam, at(99, 100))
        .unwrap();
    let hp = w.building(b).unwrap().hp;
    w.issue_attack(PlayerId(0), ram, b).unwrap();
    w.advance();
    assert_eq!(hp - w.building(b).unwrap().hp, 154);
}

#[test]
fn mangonel_splash_is_local_includes_friendly_fire_and_replays() {
    fn run() -> ([u16; 3], [u8; 32]) {
        let mut w = castle();
        let m = w
            .spawn_kind(PlayerId(0), UnitKind::Mangonel, at(100, 100))
            .unwrap();
        let target = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(105, 100))
            .unwrap();
        let nearby = w
            .spawn_kind(PlayerId(0), UnitKind::Knight, at(105, 101))
            .unwrap();
        let far = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 100))
            .unwrap();
        w.issue_attack(PlayerId(0), m, target).unwrap();
        advance(&mut w, 30);
        (
            [target, nearby, far].map(|id| w.unit(id).unwrap().hp),
            w.canonical_hash(),
        )
    }
    let (hp, hash) = run();
    assert!(hp[0] < 100 && hp[1] < 100);
    assert_eq!(hp[2], 100);
    assert_eq!((hp, hash), run());
}

#[test]
fn monk_heals_injured_owned_units_without_overhealing_or_healing_enemies() {
    let mut w = castle();
    let monk = w
        .spawn_kind(PlayerId(0), UnitKind::Monk, at(100, 100))
        .unwrap();
    let friend = w
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(102, 100))
        .unwrap();
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(102, 101))
        .unwrap();
    for id in [friend, enemy] {
        let i = w.lookup[&id];
        w.units[i].state.hp = 90;
        // This fixture measures healing, with both armies holding fire.
        let player = w.unit(id).unwrap().player;
        w.issue_stance(player, &[id], aoe_core::CombatStance::NoAttack)
            .unwrap();
    }
    let ticks = 5 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(w.unit(friend).unwrap().hp, 100);
    assert_eq!(w.unit(enemy).unwrap().hp, 90);
    assert_eq!(w.unit(monk).unwrap().hp, 30);
}

#[test]
fn castle_targets_all_four_footprint_range_edges_and_replays() {
    fn run(x: i32, y: i32) -> (u16, [u8; 32]) {
        let mut w = castle();
        w.set_fog_disabled(true);
        w.insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(100, 100, 4, 4),
            true,
        )
        .unwrap();
        let enemy = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(x, y))
            .unwrap();
        advance(&mut w, 60);
        (w.unit(enemy).unwrap().hp, w.canonical_hash())
    }
    for (x, y) in [(92, 102), (111, 102), (102, 92), (102, 111)] {
        let result = run(x, y);
        assert!(
            result.0 < 100,
            "Castle must hit the enemy at ({x}.5, {y}.5)"
        );
        assert_eq!(result, run(x, y));
    }
    for (x, y) in [(91, 102), (112, 102), (102, 91), (102, 112)] {
        assert_eq!(run(x, y).0, 100, "outside footprint range at ({x}, {y})");
    }
}

#[test]
fn castle_fires_and_murder_holes_removes_minimum_range() {
    let mut w = castle();
    let c = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(100, 100, 4, 4),
            true,
        )
        .unwrap();
    assert_eq!(
        (
            w.building(c).unwrap().hp,
            BuildingKind::Castle.rules().cost.stone
        ),
        (4800, 650)
    );
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(106, 100))
        .unwrap();
    // This range/armour fixture holds fire; pursuit is covered separately.
    w.issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let ticks = 2 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert!(w.unit(enemy).unwrap().hp < 100);
    assert_eq!(
        w.building_attack(PlayerId(0), BuildingKind::Castle)
            .unwrap()
            .min_range,
        1
    );
    w.complete_research(PlayerId(0), Tech::MurderHoles, &mut Vec::new());
    assert_eq!(
        w.building_attack(PlayerId(0), BuildingKind::Castle)
            .unwrap()
            .min_range,
        0
    );
}

#[test]
fn ballistics_leads_a_moving_target_but_unresearched_arrows_miss() {
    fn shot(ballistics: bool) -> u16 {
        let mut w = castle();
        if ballistics {
            w.complete_research(PlayerId(0), Tech::Ballistics, &mut Vec::new());
        }
        let archer = w
            .spawn_kind(PlayerId(0), UnitKind::Crossbowman, at(100, 100))
            .unwrap();
        let victim = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(104, 100))
            .unwrap();
        let i = w.lookup[&victim];
        w.issue_move(victim, at(104, 110)).unwrap();
        for _ in 0..2 {
            w.advance();
        }
        w.issue_attack(PlayerId(0), archer, victim).unwrap();
        w.advance();
        let p = *w.projectiles().next().unwrap();
        let delta = w.units[i].state.position.y - w.units[i].state.previous_position.y;
        w.units[i].state.position.y += ((p.impact.0 - w.tick.0) as i32) * delta;
        w.issue_stop(PlayerId(1), victim).unwrap();
        w.tick = aoe_core::Tick(p.impact.0 - 1);
        w.advance();
        w.unit(victim).unwrap().hp
    }
    assert_eq!(shot(false), 100);
    assert_eq!(shot(true), 97);
}

#[test]
fn masonry_preserves_damage_and_applies_to_future_buildings_not_walls() {
    let mut w = castle();
    let house = w
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(90, 90, 2, 2),
            true,
        )
        .unwrap();
    let wall = w
        .insert_building(
            PlayerId(0),
            BuildingKind::PalisadeWall,
            TileRect::from_xywh(94, 90, 1, 1),
            true,
        )
        .unwrap();
    w.building_mut(house).unwrap().hp -= 37;
    w.complete_research(PlayerId(0), Tech::Masonry, &mut Vec::new());
    assert_eq!(
        (
            w.building(house).unwrap().hp,
            w.building(house).unwrap().max_hp
        ),
        (953, 990)
    );
    assert_eq!(w.building(wall).unwrap().max_hp, 250);
    let next = w
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(96, 90, 2, 2),
            true,
        )
        .unwrap();
    assert_eq!(w.building(next).unwrap().max_hp, 990);
}

#[test]
fn owner_load_prices_friendly_fire_without_crediting_a_kill() {
    for owner in [PlayerId(0), PlayerId(2)] {
        let mut w = castle();
        let me = PlayerId(0);
        if owner != me {
            let mut ally = w.economy.players[&me];
            ally.player = owner;
            w.economy.players.insert(owner, ally);
            w.set_diplomatic_stance(me, owner, crate::DiplomaticStance::Ally)
                .unwrap();
        }
        let m = w.spawn_kind(me, UnitKind::Mangonel, at(100, 100)).unwrap();
        let target = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(105, 100))
            .unwrap();
        let friend = w.spawn_kind(owner, UnitKind::Knight, at(105, 101)).unwrap();
        w.units[w.lookup[&friend]].state.hp = 1;
        let cost = w
            .player_unit_training(owner, UnitKind::Knight)
            .unwrap()
            .cost;
        w.issue_attack(me, m, target).unwrap();
        advance(&mut w, 30);
        let load = w.owner_load(owner);
        assert_eq!(load.losses, 1);
        assert_eq!(load.value_lost, u64::from(cost.food + cost.gold));
        assert_eq!(w.owner_load(me).value_destroyed, 0);
        assert_eq!(w.owner_load(me).kills, 0);
    }
}

#[test]
fn a_mangonel_struck_at_its_feet_still_fires_at_the_enemies_it_can_reach() {
    let mut w = castle();
    let mangonel = w
        .spawn_kind(PlayerId(0), UnitKind::Mangonel, at(100, 100))
        .unwrap();
    let militia = w.spawn_militia(PlayerId(1), at(101, 100)).unwrap();
    w.issue_attack(PlayerId(1), militia, mangonel).unwrap();
    // It answers the blow, but the striker is inside three tiles.
    ticks_until(&mut w, 60, |w| {
        w.unit(mangonel).unwrap().attack_target == Some(militia)
    });
    let far = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(100, 105))
        .unwrap();
    let index = w.lookup[&far];
    w.units[index].state.stance = aoe_core::CombatStance::NoAttack;
    let full = w.unit(far).unwrap().hp;
    // The Militia needs thirteen blows, about 26 s, to break the Mangonel.
    advance(&mut w, 200);
    assert!(w.unit(mangonel).unwrap().hp > 0);
    assert!(
        w.unit(far).is_none_or(|u| u.hp < full),
        "the Mangonel never fired at the Knight five tiles away"
    );
}
