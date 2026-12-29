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
