//! Death bookkeeping, deterministic replay and bounded per-tick work.
use super::*;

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
fn a_lethal_hit_on_a_file_kills_one_soldier_and_frees_one_place() {
    let (mut w, attacker, _) = kill_scenario();
    let owner = PlayerId(1);
    // A newly spawned Captain deploys nearby idle files when recruiting.
    // Form this file under an existing commander so the hit lands on it.
    let captain = w
        .spawn_kind(owner, crate::UnitKind::Captain, at(99, 99))
        .unwrap();
    let head = w.spawn_militia(owner, at(100, 101)).unwrap();
    let hp = w.unit(head).unwrap().hp;
    w.ranks.size = 10;
    w.enlist(head, 3).unwrap();
    let unit = w.unit(head).unwrap();
    w.claim_captain_unit(captain, unit);
    let members = w.ranks.get(head).to_vec();
    for &soldier in &members {
        w.claim_captain_unit(captain, soldier.project(unit));
    }
    assert_eq!(w.ranks.count(attacker), 0);
    assert_eq!(w.ranks.count(head), 3);
    assert_eq!(w.captain_status(captain).unwrap().army_size, 4);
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
    let status = w.captain_status(captain).unwrap();
    assert_eq!(status.army_size, 3);
    assert_eq!(status.counts, [3, 0, 0, 0, 0]);
    assert_eq!(status.companies[0].unwrap().size, 3);
    for &id in &ids {
        let alive = w.ranks.get(head).iter().any(|s| s.id == id);
        assert_eq!(w.captain_controller(id), alive.then_some(captain));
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
