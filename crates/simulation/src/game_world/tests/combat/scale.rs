//! Death bookkeeping, deterministic replay and bounded per-tick work.
use super::*;
use aoe_core::{Seed, WorldConfig};

fn kill_scenario() -> (GameWorld, EntityId, [EntityId; 3]) {
    let mut world = world();
    world
        .place_town_center(PlayerId(0), TileCoord::new(40, 40))
        .unwrap();
    world
        .place_town_center(PlayerId(1), TileCoord::new(150, 150))
        .unwrap();
    // Keep the attacker supplied during its long march to the last victim.
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = 10;
    // The first-spawned victim is swapped out of the dense array when it dies;
    // the others live in different spatial chunks.
    let victims = [at(101, 100), at(60, 200), at(200, 30)]
        .map(|position| world.spawn_villager(PlayerId(1), position).unwrap());
    let militia = world.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    (world, militia, victims)
}

#[test]
fn death_frees_population_at_once_and_removes_the_body_after_native_die_and_decay() {
    let (mut world, militia, [first, second, third]) = kill_scenario();
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        3
    );
    world.issue_attack(PlayerId(0), militia, first).unwrap();
    ticks_until(&mut world, 400, |w| w.unit(first).unwrap().hp == 0);
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        2
    );
    assert!(world.unit_exists(first));
    assert_eq!(world.unit_count(), 4);
    advance(&mut world, 629);
    assert!(world.unit_exists(first));
    advance(&mut world, 1);
    assert!(!world.unit_exists(first));
    assert_eq!(world.unit_count(), 3);
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        2
    );
    // The survivors are still reachable through every index.
    assert_eq!(world.unit(second).unwrap().position, at(60, 200));
    assert_eq!(world.unit(third).unwrap().position, at(200, 30));
    let around =
        |x: i32, y: i32| TileRect::new(TileCoord::new(x - 1, y - 1), TileCoord::new(x + 2, y + 2));
    assert_eq!(world.query(around(60, 200)).0.len(), 1);
    assert_eq!(
        world
            .query(around(101, 100))
            .0
            .iter()
            .map(|u| u.id)
            .collect::<Vec<_>>(),
        [militia]
    );
    world.issue_move(second, at(64, 200)).unwrap();
    advance(&mut world, 100);
    assert_eq!(world.unit(second).unwrap().position, at(64, 200));
    // Removing the last unit of a chunk also drops the chunk.
    world.issue_attack(PlayerId(0), militia, third).unwrap();
    ticks_until(&mut world, 5_000, |w| !w.unit_exists(third));
    assert!(world.unit_exists(second) && world.unit_exists(militia));
}

/// Players 0 and 1 share a crowd; `attackers` of player 0 each attack one of player 1.
fn crowd(units: u32, attackers: usize) -> GameWorld {
    let config = WorldConfig::new(256, 256, Seed(11)).unwrap();
    let mut world = GameWorld::with_population_in_extent(config, units, 0, 2, 64).unwrap();
    let ids = |player| {
        world
            .units()
            .filter(|unit| unit.player == PlayerId(player))
            .map(|unit| unit.id)
            .take(attackers)
            .collect::<Vec<_>>()
    };
    let (ours, theirs) = (ids(0), ids(1));
    for (attacker, target) in ours.into_iter().zip(theirs) {
        world.issue_attack(PlayerId(0), attacker, target).unwrap();
    }
    world
}

#[test]
fn autonomous_combat_looks_follow_each_units_own_cadence() {
    let mut worst = Vec::new();
    for units in [400, 6_000] {
        let mut world = crowd(units, 16);
        let mut peak = 0;
        let mut checks = 0;
        for _ in 0..200 {
            world.advance();
            peak = peak.max(world.combat_stats().attackers);
            checks += u64::from(world.combat_stats().acquisition_checks);
            assert!(world.combat_stats().hits <= world.combat_stats().attackers);
            // At most one position search per attacker and tick (#978:
            // no world-wide search limit).
            assert!(world.combat_stats().attack_searches <= world.combat_stats().attackers);
        }
        // One look per seeker every fourth tick, plus the looks of sleepers
        // an arrival woke: never a world-wide ration, never every tick.
        assert!(
            checks <= u64::from(units) * 200 / 4 * 2,
            "{units}: {checks}"
        );
        worst.push(peak);
    }
    // Default Aggressive acquisition intentionally replaces the former ceiling
    // of sixteen explicit attackers plus their victims. Whole armies defend;
    // spatial inspection stays bounded above, searches by the fighters.
    assert!(worst.iter().all(|peak| *peak > 32), "{worst:?}");
    let mut idle = crowd(6_000, 0);
    for player in [PlayerId(0), PlayerId(1)] {
        let ids = idle
            .units()
            .filter(|u| u.player == player)
            .map(|u| u.id)
            .collect::<Vec<_>>();
        idle.issue_stance(player, &ids, aoe_core::CombatStance::NoAttack)
            .unwrap();
    }
    for _ in 0..20 {
        idle.advance();
        assert_eq!(idle.combat_stats().attackers, 0);
        assert_eq!(idle.combat_stats().hits, 0);
        assert_eq!(idle.combat_stats().targeting_scanned, 0);
    }
}

#[test]
fn a_lethal_hit_on_a_file_kills_one_soldier_and_frees_one_place() {
    let (mut w, attacker, _) = kill_scenario();
    let owner = PlayerId(1);
    // A newly spawned General deploys nearby idle files when recruiting.
    // Form this file under an existing commander so the hit lands on it.
    let general = w
        .spawn_kind(owner, crate::UnitKind::General, at(99, 99))
        .unwrap();
    let head = w.spawn_militia(owner, at(100, 101)).unwrap();
    let hp = w.unit(head).unwrap().hp;
    w.ranks.size = 10;
    w.enlist(head, 3).unwrap();
    let unit = w.unit(head).unwrap();
    w.claim_general_unit(general, unit);
    let members = w.ranks.get(head).to_vec();
    for &soldier in &members {
        w.claim_general_unit(general, soldier.project(unit));
    }
    assert_eq!(w.ranks.count(attacker), 0);
    assert_eq!(w.ranks.count(head), 3);
    assert_eq!(w.general_status(general).unwrap().army_size, 4);
    let ids: Vec<_> = members.iter().map(|s| s.id).collect();
    let population = w.player_economy(owner).unwrap().population_used;
    let soldiers = w.unit_census()[&owner][crate::UnitKind::Militia as usize];
    let bodies = w.unit_count();
    w.resolve_hit(
        (attacker, PlayerId(0)),
        head,
        1_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    assert_eq!(w.ranks.count(head), 2);
    let status = w.general_status(general).unwrap();
    assert_eq!(status.army_size, 3);
    assert_eq!(status.counts, [3, 0, 0, 0, 0]);
    assert_eq!(status.squads[0].unwrap().size, 3);
    for &id in &ids {
        let alive = w.ranks.get(head).iter().any(|s| s.id == id);
        assert_eq!(w.general_controller(id), alive.then_some(general));
    }
    assert_eq!(w.unit(head).unwrap().hp, hp);
    assert_eq!(w.unit_count(), bodies - 1);
    assert_eq!(
        w.player_economy(owner).unwrap().population_used,
        population - 1
    );
    assert_eq!(
        w.unit_census()[&owner][crate::UnitKind::Militia as usize],
        soldiers - 1
    );
    w.deploy_file(head);
    let survivors: Vec<_> = ids.iter().filter_map(|&id| w.unit(id)).collect();
    assert_eq!(survivors.len(), 2);
    assert!(survivors.iter().all(|u| u.hp == hp));
    assert_eq!(w.unit_count(), bodies - 1);
}
