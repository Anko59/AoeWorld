use super::*;
use aoe_core::{Seed, WorldPosition};

mod enemy;
mod minutes;
mod waste;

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
