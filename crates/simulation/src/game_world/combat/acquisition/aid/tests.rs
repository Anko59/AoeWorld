use super::*;
use crate::UnitKind;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn battle() -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    world
}

#[test]
fn a_volley_into_a_packed_rank_proves_the_same_blocked_firing_area_once() {
    let mut world = battle();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let impact = at(100, 100);
    let mut pair = None;
    for _ in 0..64 {
        let helper = world.spawn_kind(own, UnitKind::Archer, impact).unwrap();
        let id = world.spawn_militia(enemy, at(125, 100)).unwrap();
        pair = Some((helper, id));
        world
            .combat
            .ally_attacks
            .push((own, impact.tile_floor(), id));
    }

    // Every tile centre from which an archer could shoot is taken.
    for x in 119..=131 {
        for y in 94..=106 {
            world.spawn_militia(enemy, at(x, y)).unwrap();
        }
    }
    let before = world.route_scheduler_stats().metrics.group_collision_work;
    let (helper, source) = pair.unwrap();
    assert!(!world.attack_spot_free(helper, source));
    let baseline = world.route_scheduler_stats().metrics.group_collision_work;
    assert!(baseline > before);
    let mut changed = Vec::new();
    world.answer_ally_attacks(&mut changed);
    assert!(changed.is_empty());
    let after = world.route_scheduler_stats().metrics.group_collision_work;
    assert_eq!(after - baseline, baseline - before);
}

#[test]
fn a_refused_alert_leaves_other_stances_and_later_targets_eligible() {
    let mut world = battle();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let origin = at(100, 100);
    let hold = world.spawn_militia(own, origin).unwrap();
    let charge = world.spawn_militia(own, origin).unwrap();
    world
        .issue_stance(own, &[hold], CombatStance::StandGround)
        .unwrap();
    let far = world.spawn_militia(enemy, at(110, 100)).unwrap();
    let near = world.spawn_militia(enemy, at(101, 100)).unwrap();
    for target in [near, far, far] {
        world
            .combat
            .ally_attacks
            .push((own, origin.tile_floor(), target));
    }
    let mut changed = Vec::new();
    world.answer_ally_attacks(&mut changed);
    assert_eq!(changed, [charge, hold]);
    assert_eq!(world.unit(charge).unwrap().attack_target, Some(far));
    assert_eq!(world.unit(hold).unwrap().attack_target, Some(near));
}

#[test]
fn the_same_enclosure_allows_an_archer_to_answer_across_the_wall() {
    let mut world = battle();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let origin = at(100, 100);
    let sword = world.spawn_militia(own, origin).unwrap();
    let bow = world.spawn_kind(own, UnitKind::Archer, origin).unwrap();
    for x in 97_i32..=103 {
        for y in 97_i32..=103 {
            if (x - 100).abs().max((y - 100).abs()) == 3 {
                world
                    .insert_building(
                        own,
                        crate::BuildingKind::StoneWall,
                        aoe_core::TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }

    let far = world.spawn_militia(enemy, at(115, 100)).unwrap();
    let near = world.spawn_militia(enemy, at(105, 100)).unwrap();
    for helper in [sword, bow] {
        assert!(!world.attack_spot_free(helper, far));
    }
    assert!(world.attack_spot_free(bow, near));
    assert!(!world.attack_spot_free(sword, near));
    for id in [far, near] {
        world
            .combat
            .ally_attacks
            .push((own, origin.tile_floor(), id));
    }
    let mut changed = Vec::new();
    world.answer_ally_attacks(&mut changed);
    assert_eq!(changed, [bow]);
    assert_eq!(world.unit(bow).unwrap().attack_target, Some(near));
}

/// Whether a way exists was asked of the whole land for an archer, in one step.
#[test]
fn an_archer_who_would_help_over_a_long_way_round_does_not_read_the_whole_land() {
    let (own, enemy) = (PlayerId(0), PlayerId(1));
    let mut world = GameWorld::new(WorldConfig::new(512, 4_096, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for y in 0..3_000 {
        world.economy.blocked_tiles.insert(TileCoord::new(80, y));
    }
    world.spawn_kind(own, UnitKind::Archer, at(62, 10)).unwrap();
    let foe = world.spawn_militia(enemy, at(90, 10)).unwrap();
    let hurt = TileCoord::new(62, 10);
    world.combat.ally_attacks.push((own, hurt, foe));
    let before = world.region_stats().searched;
    let mut changed = Vec::new();
    world.answer_ally_attacks(&mut changed);
    let read = world.region_stats().searched - before;
    assert!(changed.is_empty(), "the foe is far off by any way there is");
    assert!((1..=128).contains(&read), "two short questions: {read}");
}
