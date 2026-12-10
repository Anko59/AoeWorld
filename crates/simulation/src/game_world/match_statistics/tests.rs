use super::*;
use aoe_core::{Seed, WorldPosition};

#[test]
fn fresh_world_engine_counters_are_named_and_zeroed() {
    let (world, _) = GameWorld::default_with_village(Seed(24));
    let counters = world.counters();

    assert!(counters.contains_key("movers_visited"));
    assert!(
        counters
            .keys()
            .any(|name| name.starts_with("ride_refused_"))
    );
    assert!(counters.keys().all(|name| {
        name.bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    }));
    assert!(counters.values().all(|&value| value == 0));
}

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
        },
        None,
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
                        None,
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
    let record = &w.selected_combat_records(owner, &[tower])[0];
    assert_eq!((record.kills, record.razes), (1, 1));
}

#[test]
fn selected_records_are_summed_by_kind_and_keep_razes_separate() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    w.set_fog_disabled(true);
    let pos = WorldPosition::new(512, 512);
    let a = w.spawn_kind(own, UnitKind::Militia, pos).unwrap();
    let b = w.spawn_kind(own, UnitKind::Militia, pos).unwrap();
    let c = w.spawn_kind(own, UnitKind::Archer, pos).unwrap();
    let ruin = w
        .insert_building(
            enemy,
            crate::BuildingKind::House,
            aoe_core::TileRect::from_xywh(8, 8, 2, 2),
            true,
        )
        .unwrap();
    for attacker in [a, b, c] {
        let target = w.spawn_kind(enemy, UnitKind::Villager, pos).unwrap();
        w.resolve_hit(
            (attacker, own),
            target,
            10_000,
            0,
            crate::DamageKind::Melee,
            &mut vec![],
        );
    }
    w.resolve_hit(
        (b, own),
        ruin,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut vec![],
    );
    let rows = w.selected_combat_records(own, &[a, b, b, c]);
    assert_eq!(
        rows.iter()
            .map(|r| (r.kind.as_str(), r.kills, r.razes))
            .collect::<Vec<_>>(),
        [("Archer", 1, 0), ("Militia", 2, 1)]
    );
    assert!(w.selected_combat_records(enemy, &[a, b, c]).is_empty());

    let save = w.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(Default::default()).unwrap();
    restored
        .restore_snapshot(&save, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.selected_combat_records(own, &[a, b, c]), rows);
}

#[test]
fn battle_membership_visibility_losses_and_quiet_expiry() {
    use aoe_core::TileCoord;
    let mut w = GameWorld::new(Default::default()).unwrap();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let pos = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let a = w.spawn_kind(own, UnitKind::Militia, pos(49, 48)).unwrap();
    let b = w.spawn_kind(enemy, UnitKind::Militia, pos(50, 48)).unwrap();
    let near = w.spawn_kind(enemy, UnitKind::Militia, pos(54, 48)).unwrap();
    w.spawn_kind(enemy, UnitKind::Militia, pos(120, 120))
        .unwrap();
    let hidden = w.spawn_kind(enemy, UnitKind::Militia, pos(65, 48)).unwrap();
    let price = w
        .player_unit_training(enemy, UnitKind::Militia)
        .unwrap()
        .cost;
    let value = u64::from(price.food + price.wood + price.gold + price.stone);
    let blow = |w: &mut GameWorld, target, attack| {
        w.resolve_hit(
            (a, own),
            target,
            attack,
            0,
            crate::DamageKind::Melee,
            &mut vec![],
        );
    };
    blow(&mut w, b, 5);
    let rows = w.battle_statistics(own, &[a], None);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].enemy.committed, value);
    assert!(rows[0].enemy.hp < rows[0].enemy.max_hp);
    assert!(w.battle_statistics(PlayerId(2), &[a], None).is_empty());
    blow(&mut w, hidden, 10_000);
    assert_eq!(w.battle_statistics(own, &[a], None)[0].enemy.lost, 0);

    w.set_fog_disabled(true);
    assert_eq!(
        w.battle_statistics(own, &[a], None)[0].enemy.committed,
        2 * value
    );
    blow(&mut w, near, 10_000);
    let rows = w.battle_statistics(own, &[a], None);
    assert_eq!(rows[0].enemy.lost, value);
    assert_eq!(rows[0].enemy.committed, 2 * value);
    let civilian = w
        .spawn_kind(enemy, UnitKind::Villager, pos(53, 48))
        .unwrap();
    blow(&mut w, civilian, 10_000);
    let civilian_value = u64::from(crate::VILLAGE_RULES.villager_food_cost);
    let rows = w.battle_statistics(own, &[a], None);
    assert_eq!(rows[0].enemy.lost, value + civilian_value);
    assert_eq!(rows[0].enemy.committed, 2 * value + civilian_value);
    w.tick.0 += 30 * u64::from(w.config.tick_hz);
    assert!(w.battle_statistics(own, &[a], None).is_empty());
}

#[test]
fn concurrent_regions_keep_bursts_local_at_every_worker_count() {
    use aoe_core::{TileCoord, WorldConfig};
    fn run(workers: usize) -> (String, Vec<crate::BattleStatistics>) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let own = PlayerId(0);
                let enemy = PlayerId(1);
                let mut w = GameWorld::new(WorldConfig::new(640, 640, Seed(42)).unwrap()).unwrap();
                w.set_fog_disabled(true);
                let mut fights = Vec::new();
                for i in 0..80 {
                    let at = |dx| {
                        WorldPosition::from_tile_center(TileCoord::new(
                            32 + (i % 8) * 56 + dx,
                            32 + (i / 8) * 56,
                        ))
                        .unwrap()
                    };
                    let a = w.spawn_kind(own, UnitKind::Paladin, at(0)).unwrap();
                    let b = w.spawn_kind(enemy, UnitKind::Paladin, at(1)).unwrap();
                    fights.push((a, b));
                }
                for _ in 0..32 {
                    for &(a, b) in &fights {
                        for (attacker, player, target) in [(a, own, b), (b, enemy, a)] {
                            w.resolve_hit(
                                (attacker, player),
                                target,
                                1,
                                0,
                                crate::DamageKind::Melee,
                                &mut Vec::new(),
                            );
                        }
                    }
                    w.advance();
                }
                let reports: Vec<_> = fights
                    .iter()
                    .map(|&(a, _)| {
                        let mut rows = w.battle_statistics(own, &[a], None);
                        assert_eq!(rows.len(), 1);
                        let report = rows.pop().unwrap();
                        assert!(report.own.hp < report.own.max_hp);
                        assert!(report.enemy.hp < report.enemy.max_hp);
                        report
                    })
                    .collect();
                assert_eq!(
                    reports
                        .iter()
                        .map(|row| row.at)
                        .collect::<BTreeSet<_>>()
                        .len(),
                    80
                );
                (w.canonical_hash_hex(), reports)
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn recent_entries_expire_on_their_own_clock_and_can_be_reopened() {
    use super::recent::{QUIET, Recent};
    let mut recent = Recent::default();
    let id = EntityId(1);
    *recent.touch(id, 0, || 4) += 1;
    assert_eq!(recent.get(id, QUIET - 1), Some((&5, 0)));
    recent.touch(id, QUIET - 1, || 9);
    recent.touch(EntityId(2), QUIET, || 7);
    assert_eq!(recent.get(id, QUIET), Some((&5, QUIET - 1)));
    assert_eq!(recent.get(id, 2 * QUIET - 1), None);
    assert_eq!(*recent.touch(id, 2 * QUIET - 1, || 9), 9);
    recent.touch(EntityId(3), 2 * QUIET, || 7);
    assert_eq!(recent.get(id, 2 * QUIET), Some((&9, 2 * QUIET - 1)));
    assert_eq!(recent.get(EntityId(2), 2 * QUIET), None);
}

#[test]
fn a_civilian_that_delivered_the_lethal_hit_stays_in_the_fight() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.set_fog_disabled(true);
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let at = WorldPosition::new(512, 512);
    let civilian = w.spawn_kind(own, UnitKind::Villager, at).unwrap();
    let victim = w.spawn_kind(enemy, UnitKind::Militia, at).unwrap();
    w.resolve_hit(
        (civilian, own),
        victim,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    let civilian_state = w.unit(civilian).unwrap();
    assert_eq!(civilian_state.attack_target, None);
    assert_eq!(civilian_state.last_hit, None);
    let price = u64::from(crate::VILLAGE_RULES.villager_food_cost);
    let rows = w.battle_statistics(own, &[civilian], None);
    assert_eq!(rows[0].own.committed, price);
    assert_eq!(rows[0].own.hp, 4 * u64::from(civilian_state.hp));
    assert_eq!(rows[0].own.max_hp, 4 * u64::from(civilian_state.max_hp));
}
