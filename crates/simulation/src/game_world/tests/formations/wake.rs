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
    queue_after(&mut w, PlayerId(0), &ids, (230, 52), attack_move);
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
    let before = refusal(&w, "enemy");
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
        refusal(&w, "enemy"),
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

#[test]
fn a_riding_attack_move_group_steers_before_the_castles_first_arrow() {
    let (mut w, _) = rider(true);
    ride_until_riding(&mut w);
    let owner = PlayerId(2);
    w.set_fog_disabled(true);
    let kind = BuildingKind::Castle;
    let rules = kind.rules();
    let castle = w
        .insert_building(
            owner,
            kind,
            TileRect::from_xywh(120, 56, rules.side, rules.depth),
            true,
        )
        .unwrap();
    // The researched castle can fire beyond the militia's short sight, even
    // with the road passing beside its footprint.
    for tech in [
        crate::Tech::Fletching,
        crate::Tech::BodkinArrow,
        crate::Tech::Bracer,
    ] {
        w.complete_research(owner, tech, &mut Vec::new());
    }
    let before_contact = w.members_steered();
    for _ in 0..4000 {
        let before_arrow = w.members_steered();
        w.advance();
        if w.projectiles().any(|shot| shot.attacker == castle) {
            assert!(
                before_arrow > before_contact,
                "the castle fired before the riding militia group steered"
            );
            return;
        }
    }
    panic!("the castle never fired at the group");
}

#[test]
fn an_attack_move_group_steers_until_ten_tiles_past_contact() {
    let (mut w, ids) = rider(true);
    w.issue_stance(PlayerId(0), &ids, aoe_core::CombatStance::NoAttack)
        .unwrap();
    ride_until_riding(&mut w);
    let west = ids
        .iter()
        .map(|&id| w.unit(id).unwrap().position.tile_floor())
        .min_by_key(|tile| tile.x)
        .unwrap();
    let enemy = bystanders(&mut w, west.x - 2, west.y, 1)[0];
    let enemy_at = w.unit(enemy).unwrap().position;
    let before_contact = w.members_steered();
    assert!(
        (0..64).any(|_| {
            tick(&mut w);
            w.members_steered() > before_contact
        }),
        "the group never started steering at contact"
    );

    // The enemy militia has one tile of reach. Add two tiles for contact
    // and ten more before the group can ride again.
    let release = 13 * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
    for _ in 0..800 {
        tick(&mut w);
        if rides(&w) {
            let gap_squared = ids
                .iter()
                .map(|&id| {
                    let at = w.unit(id).unwrap().position;
                    i64::from(at.x - enemy_at.x).pow(2) + i64::from(at.y - enemy_at.y).pow(2)
                })
                .min()
                .unwrap();
            assert!(
                gap_squared > release.pow(2),
                "the group rode again within 13 tiles of the enemy militia"
            );
            return;
        }
    }
    panic!("the group never rode again after leaving contact");
}

/// A plain-move march past a tower at the side of the road. Returns the world
/// at the start, the members, and the tower's tile.
fn tower_march() -> (GameWorld, Vec<EntityId>, TileCoord) {
    tower_march_with(false)
}

/// The march past a tower, plain or attack-move.
fn tower_march_with(attack_move: bool) -> (GameWorld, Vec<EntityId>, TileCoord) {
    let (mut w, ids) = rider(attack_move);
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
    // The playtest number. At the merge base (6cad58df3) this pass cost 20 of
    // 800 hp, the group steering past the tower; riding, it costs 28 (+40%,
    // 1% of the group): a deviation from the plan's "within 10%", reported on
    // #1780. Pinned (12 since the men
    // keep their places along the road, #2317) so any drift is seen.
    assert!(
        (8..=16).contains(&lost),
        "hp lost per tower pass: {lost} of {start}; 12 now, 28 at Task 3, 20 before it"
    );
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

/// A plain move reads no enemy: an enemy arriving in its watched chunks wakes
/// only an attack-move group (a view or a hit still wakes either).
#[test]
fn an_enemy_arrival_wakes_a_dozing_attack_move_group_only() {
    for attack_move in [false, true] {
        let (mut w, _) = rider(attack_move);
        ride_until_riding(&mut w);
        let leader = *w.formations.keys().next().unwrap();
        let dozing = |w: &GameWorld| {
            w.agenda
                .due(crate::game_world::agenda::Phase::Group, leader)
                .is_some()
        };
        while !dozing(&w) {
            tick(&mut w);
        }
        let chunk = ChunkCoord::from_position(w.unit(leader).unwrap().position);
        w.wake_formations_by_arrival(chunk, PlayerId(2));
        assert_eq!(
            !dozing(&w),
            attack_move,
            "attack_move={attack_move}: an enemy arrival woke it or failed to"
        );
    }
}

/// An attack-move group beside a tower is refused for the building, and that
/// refusal starts no clash search: a building is not a unit to look for (#1780
/// Task 8). The contact margin covers the clash box, so no look is needed.
#[test]
fn an_attack_move_group_beside_an_enemy_building_starts_no_clash_search() {
    let (mut w, ids, _) = tower_march_with(true);
    let mut margin = i32::MIN;
    for _ in 0..4000 {
        w.advance();
        for (_, group) in w.formations.iter() {
            margin = margin.max(w.contact_margin(group));
        }
        if w.unit(ids[0])
            .is_none_or(|u| u.position.tile_floor().x > 160)
        {
            break;
        }
    }
    assert!(
        margin >= 8,
        "the group's contact margin {margin} does not cover the clash box"
    );
    assert!(
        refusal(&w, "enemy_building") > 0,
        "the tower never refused the attack-move group"
    );
    assert_eq!(
        w.combat.held.clash_searches, 0,
        "a group refused for a building searched for enemy units"
    );
}

/// An enemy army six tiles ahead still makes a refused attack-move group look
/// for clashes: only a building refusal with the clash box covered is skipped.
#[test]
fn an_enemy_unit_beside_a_refused_attack_move_group_is_still_searched() {
    let (mut w, _ids) = rider(true);
    ride_until_riding(&mut w);
    let leader = *w.formations.keys().next().unwrap();
    let at = w.unit(leader).unwrap().position.tile_floor();
    bystanders(&mut w, at.x + 6, at.y, 9);
    let mut searched = false;
    for _ in 0..800 {
        tick(&mut w);
        if w.combat.held.clash_searches > 0 {
            searched = true;
            break;
        }
    }
    assert!(
        searched,
        "an enemy army six tiles away never made the refused group look for a clash"
    );
}

#[test]
fn a_riders_watch_wakes_on_a_member_in_view_only_once() {
    use crate::game_world::agenda::Phase;
    for attack_move in [false, true] {
        let (mut w, ids) = rider(attack_move);
        ride_until_riding(&mut w);
        let leader = *w.formations.keys().next().unwrap();
        assert!((0..600).any(|_| {
            tick(&mut w);
            w.agenda.due(Phase::Group, leader).is_some()
        }));
        let due = w.agenda.due(Phase::Group, leader);
        let at = w.unit(*ids.last().unwrap()).unwrap().position.tile_floor();
        w.wake_formations_in_view(aoe_core::TileRect::from_xywh(at.x, at.y + 20, 1, 1));
        assert_eq!(w.agenda.due(Phase::Group, leader), due);
        let view = aoe_core::TileRect::from_xywh(at.x, at.y, 1, 1);
        w.wake_formations_in_view(view);
        assert_eq!(w.agenda.due(Phase::Group, leader), None);
        w.wake_formations_in_view(view);
        assert_eq!(w.formations.len(), 1);
    }
}
