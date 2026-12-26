//! Equal melee cohorts meeting head on: the quality-metrics `melee` case at
//! simulation scale. An attack-move must put most of the cohort into the fight
//! and deal damage, not walk through an equal enemy force untouched.
use super::*;
use aoe_core::Formation;

fn cohort(
    w: &mut GameWorld,
    player: PlayerId,
    at: (i32, i32),
    count: i32,
    width: i32,
) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(
                player,
                UnitKind::Militia,
                center(at.0 + n % width, at.1 + n / width),
            )
            .unwrap()
        })
        .collect()
}

/// Dealt damage per member of `ids`, and damage they received, in quarter HP.
fn clash(w: &mut GameWorld, ids: &[EntityId], ticks: u64) -> (Vec<u64>, u64) {
    let mut dealt = vec![0_u64; ids.len()];
    let mut received = 0;
    w.set_damage_observation(true);
    for _ in 0..ticks {
        w.advance();
        for hit in w.take_damage_observations() {
            if let Some(n) = ids.iter().position(|&id| id == hit.attacker) {
                dealt[n] += u64::from(hit.amount_quarters);
            }
            if ids.contains(&hit.target) {
                received += u64::from(hit.amount_quarters);
            }
        }
    }
    (dealt, received)
}

#[test]
fn an_attack_move_cohort_fights_an_equal_melee_force_instead_of_marching_through_it() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = cohort(&mut w, PlayerId(0), (40, 40), 40, 5);
    cohort(&mut w, PlayerId(1), (70, 40), 40, 5);
    // The objective sits past the enemy, as a player's attack-move does: the
    // order is a march, and the fight has to start on the way.
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(90, 44),
        false,
        true,
    )
    .unwrap();
    let (dealt, received) = clash(&mut w, &ids, 1_200);
    let engaged = dealt.iter().filter(|&&d| d > 0).count();
    let total: u64 = dealt.iter().sum();
    eprintln!("melee clash engaged={engaged}/40 dealt={total} received={received}");
    assert!(
        engaged >= 30,
        "a melee attack-move must put most of the cohort into the fight, not {engaged} of 40"
    );
    assert!(
        total >= received,
        "an equal melee cohort must not lose the exchange {total} / {received}"
    );
}

#[test]
fn a_lone_attack_move_militia_fights_the_enemy_it_walks_into() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, center(40, 40))
        .unwrap();
    w.spawn_kind(PlayerId(1), UnitKind::Militia, center(55, 40))
        .unwrap();
    w.issue_attack_move(id, center(70, 40)).unwrap();
    let (dealt, _) = clash(&mut w, &[id], 1_200);
    assert!(
        dealt[0] > 0,
        "a single unit's attack-move must fight what it meets"
    );
}

/// Two hundred militia a side on attack-move through each other. The start
/// alone moves the time of the first blows by some fifty ticks, so the times of
/// eight starts are averaged.
#[test]
fn combat_metrics_for_two_hundred_attack_movers_on_each_side() {
    let mut late = 0;
    for shift in 0..8 {
        let mut w = wide_world();
        let left = cohort(&mut w, PlayerId(0), (40 - shift, 40), 200, 10);
        let right = cohort(&mut w, PlayerId(1), (74 - shift, 40 + shift % 3), 200, 10);
        for (player, ids, goal) in [
            (PlayerId(0), &left, center(95, 50)),
            (PlayerId(1), &right, center(25, 50)),
        ] {
            w.issue_formation_move(player, ids, Formation::Line, goal, false, true)
                .unwrap();
        }
        let ids: Vec<_> = left.into_iter().chain(right).collect();
        let fight = super::super::combat::engage::measure_fight(&mut w, &ids, &ids, 1200);
        // Before the uncapped looks (dev c8c9337): 400 of 400 engaged, 3,658
        // hits, 344 kills, first hit p50 371 and p95 490.
        assert!(fight.engaged * 100 >= fight.fighters * 95, "{fight:?}");
        assert!(fight.hits > 3_000 && fight.kills > 300, "{fight:?}");
        late += fight.first_hit_p95.unwrap();
    }
    assert!(late <= 8 * 520, "first hit p95 {}", late / 8);
}

#[test]
fn army_2192_reaches_a_muster_building_from_inside_a_base() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = cohort(&mut w, PlayerId(0), (40, 40), 40, 5);
    for x in (37..54).step_by(4) {
        for y in [37, 49] {
            w.insert_building(
                PlayerId(0),
                BuildingKind::House,
                aoe_core::TileRect::from_xywh(x, y, 2, 2),
                true,
            )
            .unwrap();
        }
    }
    w.insert_building(
        PlayerId(0),
        BuildingKind::Barracks,
        aoe_core::TileRect::from_xywh(80, 42, 3, 3),
        true,
    )
    .unwrap();
    // Clipping the corner is a blocked hop, not a muster.
    assert_eq!(
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            center(80, 42),
            false,
            true
        ),
        Err(crate::GameWorldError::InvalidPosition.into())
    );
    let result = w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(81, 43),
        false,
        true,
    );
    for _ in 0..1200 {
        w.advance();
    }
    result.unwrap();
    let out = ids
        .iter()
        .filter(|&&id| w.unit(id).unwrap().position.tile_floor().x > 70)
        .count();
    assert_eq!(out, ids.len(), "left base={out}/40");
}

#[test]
fn army_2192_exposed_flank_answers_fire_on_the_march() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_fog_disabled(true);
    let ids = cohort(&mut w, PlayerId(0), (40, 40), 4, 1);
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Archer, center(40, 46))
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(90, 42),
        false,
        true,
    )
    .unwrap();
    // A closer bystander on the same flank must not divert the response.
    w.spawn_militia(PlayerId(1), center(40, 45)).unwrap();
    w.issue_attack(PlayerId(1), enemy, ids[3]).unwrap();
    // Advance the march, then isolate the scheduled look before impact.
    w.advance_movement();
    for _ in 0..20 {
        w.tick.0 += 1;
        w.engage_formations(&mut Vec::new());
    }
    let targets = ids
        .iter()
        .map(|&id| w.unit(id).unwrap().attack_target)
        .collect::<Vec<_>>();
    assert!(targets.contains(&Some(enemy)), "targets={targets:?}");
    assert_eq!(targets[3], Some(enemy));
    let (dealt, received) = clash(&mut w, &ids, 400);
    assert!(
        received > 0 && dealt.iter().sum::<u64>() > 0,
        "{dealt:?} vs {received}"
    );
}

#[test]
fn an_attack_hop_on_a_house_does_not_redirect_the_army_to_its_own_base() {
    let mut w = wide_world();
    let ids = army(&mut w, 10);
    w.insert_building(
        PlayerId(0),
        BuildingKind::House,
        aoe_core::TileRect::from_xywh(80, 42, 2, 2),
        true,
    )
    .unwrap();
    assert_eq!(
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            center(81, 43),
            false,
            true
        ),
        Err(crate::GameWorldError::InvalidPosition.into())
    );
}
