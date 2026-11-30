use super::*;
use aoe_core::{Seed, WorldPosition};

#[test]
fn weighted_villager_time_survives_a_checkpoint_and_census_changes() {
    let (mut world, _) = GameWorld::default_with_village(Seed(24));
    let player = PlayerId(0);
    let initial = world.unit_census()[&player][UnitKind::Villager as usize];
    world.start_match_statistics(None);
    let baseline = world.take_match_statistics();
    assert_eq!(baseline.start, 0);
    assert_eq!(baseline.tick, 0);
    assert_eq!(baseline.realms[0].villagers, initial);

    for _ in 0..5 {
        world.advance();
    }
    let midpoint = world.statistics_tick();
    world.change_unit_census(player, None, Some(UnitKind::Villager), 1);
    let snapshot = world.match_statistics_checkpoint().unwrap();
    world.start_match_statistics(Some(snapshot));
    for _ in 0..7 {
        world.advance();
    }
    let result = world.take_match_statistics();
    assert_eq!(result.realms[0].villagers, initial + 1);
    assert_eq!(
        result.realms[0].villager_ticks,
        u64::from(initial) * result.tick + result.tick - midpoint
    );
}

#[test]
fn losses_are_once_per_terminal_transition_and_exclude_voluntary_deletion() {
    let mut world = GameWorld::new(Default::default()).unwrap();
    let victim = PlayerId(1);
    let attacker = PlayerId(0);
    let pos = WorldPosition::new(512, 512);
    let target = world.spawn_kind(victim, UnitKind::Villager, pos).unwrap();
    let other = world.spawn_kind(victim, UnitKind::Villager, pos).unwrap();
    let shooter = world.spawn_kind(attacker, UnitKind::Militia, pos).unwrap();
    world.set_fog_disabled(true);
    world.start_match_statistics(None);
    world.take_match_statistics();
    let index = world.lookup[&target];
    world.kill_unit(world.lookup[&shooter]);
    world.resolve_hit(
        (shooter, attacker),
        target,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    world.kill_unit(index);
    world.issue_delete(victim, &[other]).unwrap();
    assert_eq!(world.unit(other).map(|u| u.hp), Some(0));
    let sample = world.take_match_statistics();
    assert_eq!(sample.pairs.len(), 1);
    assert_eq!(sample.pairs[0].attacker, attacker);
    assert_eq!(sample.pairs[0].victim, victim);
    assert_eq!(sample.pairs[0].kills, 1);
    assert_eq!(sample.realms[0].kills, 1);
    assert_eq!(sample.realms[0].reportable_kills, 1);
    assert_eq!(sample.realms[0].losses, 1);
    assert_eq!(sample.realms[1].losses, 1);
    assert_eq!(world.unit(target).unwrap().hp, 0);
}

#[test]
fn villager_deliveries_share_the_actual_stock_credit() {
    let (mut world, _) = GameWorld::default_with_village(Seed(24));
    let player = PlayerId(0);
    world.start_match_statistics(None);
    world
        .economy
        .players
        .get_mut(&player)
        .unwrap()
        .stockpile
        .food = u32::MAX - 5;
    assert!(world.record_worker_delivery(
        player,
        UnitKind::Villager,
        crate::CarriedResource {
            kind: aoe_map::ResourceKind::Food,
            amount: 50
        }
    ));
    let result = world.take_match_statistics();
    assert_eq!(result.realms[0].deliveries, [5, 0, 0, 0]);
    assert_eq!(result.realms[0].villager_deliveries, [5, 0, 0, 0]);
}

#[test]
fn surrender_and_alliance_do_not_reassign_previous_encounters() {
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let (mut w, _) = GameWorld::default_with_village(Seed(88));
    w.initialize_village(enemy, aoe_core::TileCoord::new(32, 32))
        .unwrap();
    let tile = aoe_core::TileCoord::new(30, 30);
    let pos = WorldPosition::from_tile_center(tile).unwrap();
    let attacker = w.spawn_villager(owner, pos).unwrap();
    let first = w.spawn_villager(enemy, pos).unwrap();
    let second = w.spawn_villager(enemy, pos).unwrap();
    let transferred = w.spawn_villager(enemy, pos).unwrap();
    w.set_fog_disabled(true);
    w.start_match_statistics(None);
    let before = w.take_match_statistics();
    let blow = |w: &mut GameWorld, target| {
        w.resolve_hit(
            (attacker, owner),
            target,
            10_000,
            0,
            crate::DamageKind::Melee,
            &mut Vec::new(),
        );
    };
    blow(&mut w, first);
    w.set_diplomatic_stance(owner, enemy, DiplomaticStance::Neutral)
        .unwrap();
    blow(&mut w, second);
    w.set_diplomatic_stance(owner, enemy, DiplomaticStance::Ally)
        .unwrap();
    w.convert_unit(transferred, owner, &mut Vec::new());
    let sample = w.take_match_statistics();
    assert_eq!(sample.realms[0].villagers, before.realms[0].villagers + 1);
    assert_eq!(sample.realms[1].villagers, before.realms[1].villagers - 3);
    assert_eq!(sample.realms[0].kills, 2);
    assert_eq!(sample.realms[1].losses, 2);
    assert_eq!(
        sample
            .pairs
            .iter()
            .map(|row| (row.stance, row.kills))
            .collect::<Vec<_>>(),
        [(DiplomaticStance::Enemy, 1), (DiplomaticStance::Neutral, 1)]
    );
}

#[test]
fn collection_is_observational_at_every_worker_count() {
    fn sample(threads: usize, record: bool) -> (String, Option<MatchStatistics>) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _) = GameWorld::default_with_village(Seed(21));
                if record {
                    w.start_match_statistics(None);
                    w.take_match_statistics();
                }
                let player = PlayerId(0);
                for _ in 0..72 {
                    w.advance();
                    w.record_worker_delivery(
                        player,
                        UnitKind::Villager,
                        crate::CarriedResource {
                            kind: aoe_map::ResourceKind::Food,
                            amount: 1,
                        },
                    );
                }
                (
                    w.canonical_hash_hex(),
                    record.then(|| w.take_match_statistics()),
                )
            })
    }
    let serial = sample(1, true);
    assert_eq!(serial, sample(4, true));
    assert_eq!(serial.0, sample(1, false).0);
}

#[test]
fn tower_damage_counts_unit_deaths_and_leaves_structure_outcomes_separate() {
    use crate::BuildingKind;
    use aoe_core::{TileCoord, TileRect};
    let owner = PlayerId(0);
    let foe = PlayerId(1);
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.set_fog_disabled(true);
    let tower = w
        .insert_building(
            owner,
            BuildingKind::WatchTower,
            TileRect::from_xywh(20, 20, 1, 1),
            true,
        )
        .unwrap();
    let shelter = w
        .insert_building(
            foe,
            BuildingKind::TownCenter,
            TileRect::from_xywh(31, 31, 4, 4),
            true,
        )
        .unwrap();
    let soldier = w
        .spawn_kind(
            foe,
            UnitKind::Militia,
            WorldPosition::from_tile_center(TileCoord::new(30, 32)).unwrap(),
        )
        .unwrap();
    let pos = WorldPosition::from_tile_center(TileCoord::new(29, 32)).unwrap();
    let victim = w.spawn_villager(foe, pos).unwrap();
    let house = w
        .insert_building(
            foe,
            BuildingKind::House,
            TileRect::from_xywh(38, 38, 2, 2),
            true,
        )
        .unwrap();
    w.start_match_statistics(None);
    w.issue_garrison(foe, soldier, shelter).unwrap();
    for _ in 0..5 {
        w.advance();
    }
    assert!(w.unit(soldier).is_none());
    assert_eq!(w.take_match_statistics().realms[1].composition[0], 1);
    for target in [victim, house] {
        w.resolve_hit(
            (tower, owner),
            target,
            10_000,
            0,
            crate::DamageKind::Pierce,
            &mut Vec::new(),
        );
    }
    let stats = w.take_match_statistics();
    assert_eq!(stats.realms[0].reportable_kills, 1);
    assert_eq!(stats.realms[1].losses, 1);
    assert_eq!(stats.pairs[0].kills, 1);
    assert_eq!(stats.realms[1].composition[0], 1);
}
