//! Contact is a wake, not a ride refusal (#1780 task 3): an unwatched
//! plain-move group rides past enemies, an attack-move group rides until an
//! enemy could reach it before its wake, and being targeted or hit wakes a
//! dozing rider at once.
use super::*;
use aoe_core::{Formation, TileRect};

fn refusal(w: &GameWorld, name: &str) -> u64 {
    w.group_ride_refusals()
        .find(|(reason, _)| *reason == name)
        .map_or(0, |(_, total)| total)
}

fn rides(w: &GameWorld) -> bool {
    w.formations
        .iter()
        .any(|(&leader, group)| w.group_rides(leader, group))
}

/// An unwatched twenty-militia march along row 50 to x = 230, ridden once.
fn rider(attack_move: bool) -> (GameWorld, Vec<EntityId>) {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    let ids = (0..20)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(30 + n % 5, 50 + n / 5),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(230, 52),
        false,
        attack_move,
    )
    .unwrap();
    (w, ids)
}

fn tick(w: &mut GameWorld) {
    w.advance_movement();
    w.refill_route_budgets();
}

fn ride_until_riding(w: &mut GameWorld) {
    assert!(
        (1..=600).any(|_| {
            tick(w);
            rides(w)
        }),
        "the unwatched group never rode"
    );
}

/// A resting enemy that never fights back, `count` bodies from `(x, y)`.
fn bystanders(w: &mut GameWorld, x: i32, y: i32, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            let id = w
                .spawn_kind(PlayerId(2), UnitKind::Militia, center(x + n % 3, y + n / 3))
                .unwrap();
            w.units[w.lookup[&id]].state.stance = aoe_core::CombatStance::NoAttack;
            id
        })
        .collect()
}

#[test]
fn a_plain_move_group_rides_past_an_enemy_army() {
    let (mut w, ids) = rider(false);
    ride_until_riding(&mut w);
    let leader = *w.formations.keys().next().unwrap();
    let at = w.unit(leader).unwrap().position.tile_floor();
    // Seven tiles off the line, well inside the old contact ground.
    bystanders(&mut w, at.x + 20, at.y + 7, 9);
    let before = refusal(&w, "enemy_plain_move");
    assert!(
        rides(&w),
        "an enemy army beside the path ended a plain move's ride"
    );
    let mut rode = 0;
    for _ in 0..2500 {
        rode += u32::from(rides(&w));
        tick(&mut w);
        if w.unit(ids[0]).unwrap().position.tile_floor().x > at.x + 50 {
            break;
        }
    }
    assert!(
        w.unit(ids[0]).unwrap().position.tile_floor().x > at.x + 50,
        "the group never passed the enemy army"
    );
    assert_eq!(
        refusal(&w, "enemy_plain_move"),
        before,
        "a plain move was refused a ride for an enemy"
    );
    assert!(rode > 100, "the group rode only {rode} ticks past the army");
}

#[test]
fn an_attack_move_group_is_awake_before_an_enemy_reaches_it() {
    let (mut w, ids) = rider(true);
    ride_until_riding(&mut w);
    let leader = *w.formations.keys().next().unwrap();
    let at = w.unit(leader).unwrap().position.tile_floor();
    let enemy = bystanders(&mut w, at.x + 12, at.y, 1)[0];
    // The enemy is inside the old contact ground yet two margins away from
    // reaching the group before its wake: it rides on, with an early wake.
    assert!(
        rides(&w),
        "an enemy twelve tiles ahead could not reach the group before its wake"
    );
    let mut fought = false;
    for _ in 0..800 {
        let enemy_at = w.unit(enemy).unwrap().position.tile_floor();
        let nearest = ids
            .iter()
            .map(|id| {
                let p = w.unit(*id).unwrap().position.tile_floor();
                (p.x - enemy_at.x).abs().max((p.y - enemy_at.y).abs())
            })
            .min()
            .unwrap();
        if rides(&w) {
            assert!(
                nearest >= 3,
                "the group rode on with an enemy {nearest} away"
            );
        }
        tick(&mut w);
        fought |= ids
            .iter()
            .any(|id| w.unit(*id).unwrap().attack_target == Some(enemy));
        if fought {
            break;
        }
    }
    assert!(
        fought,
        "the group was never awake when the enemy reached it"
    );
}

/// A plain-move march past a tower at the side of the road. Returns the world
/// at the start, the members, and the tower's tile.
fn tower_march() -> (GameWorld, Vec<EntityId>, TileCoord) {
    let (mut w, ids) = rider(false);
    let kind = BuildingKind::WatchTower;
    let rules = kind.rules();
    w.insert_building(
        PlayerId(2),
        kind,
        TileRect::from_xywh(120, 56, rules.side, rules.depth),
        true,
    )
    .unwrap();
    (w, ids, TileCoord::new(120, 56))
}

fn hp_total(w: &GameWorld, ids: &[EntityId]) -> u32 {
    ids.iter()
        .map(|id| w.unit(*id).map_or(0, |u| u32::from(u.hp)))
        .sum()
}

/// Reports the hit points one tower pass costs (the baseline of the playtest
/// number: within 10% of the merge base), and that a rider is not refused for
/// the tower.
#[test]
fn a_plain_move_group_passes_a_tower_unrefused_and_reports_its_hp_lost() {
    let (mut w, ids, _) = tower_march();
    let start = hp_total(&w, &ids);
    let before = refusal(&w, "enemy_building");
    for _ in 0..4000 {
        w.advance();
        if w.unit(ids[0])
            .is_none_or(|u| u.position.tile_floor().x > 160)
        {
            break;
        }
    }
    let lost = start - hp_total(&w, &ids);
    eprintln!("hp lost per tower pass: {lost} of {start}");
    assert!(lost > 0, "the tower never hit the passing group");
    assert_eq!(
        refusal(&w, "enemy_building"),
        before,
        "a plain move was refused a ride for a tower"
    );
}

#[test]
fn a_dozing_rider_targeted_wakes_next_tick() {
    let (mut w, ids, tower) = tower_march();
    let mut slept_in_range = 0;
    let mut hits = 0;
    let mut pending = None;
    for _ in 0..4000 {
        let (visits, hp) = (w.group_visits(), hp_total(&w, &ids));
        w.advance();
        let slept = w.group_visits() == visits;
        if let Some(seen) = pending.take() {
            assert!(
                w.group_visits() > seen,
                "a rider hit by the tower slept through the next tick"
            );
        }
        let near = ids.iter().any(|id| {
            w.unit(*id).is_some_and(|u| {
                let p = u.position.tile_floor();
                (p.x - tower.x).abs() <= 8 && (p.y - tower.y).abs() <= 8
            })
        });
        slept_in_range += u32::from(slept && near);
        if hp_total(&w, &ids) < hp {
            hits += 1;
            pending = Some(w.group_visits());
        }
        if w.unit(ids[0])
            .is_none_or(|u| u.position.tile_floor().x > 170)
        {
            break;
        }
    }
    assert!(hits > 0, "the tower never hit the group");
    assert!(
        slept_in_range > 0,
        "the group never dozed within the tower's reach"
    );
}
