//! When equal melee cohorts meet head on, attack-move must put most of
//! the cohort into the fight and deal damage.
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
