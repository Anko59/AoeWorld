use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// One village's three minutes, its villagers starting `shift` tiles along:
/// foundations its Vassal finished and idle villager-seconds.
fn staffed_village(shift: i32) -> (u64, usize) {
    let (mut w, vassal, _) = setup();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    let town = w
        .player_buildings_of(player, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let steward = w.spawn_kind(player, UnitKind::Steward, at(63, 64)).unwrap();
    w.issue_garrison(player, steward, town).unwrap();
    for i in 0..24 {
        w.spawn_villager(player, at(80 + shift + i % 6, 78 + shift / 2 + i / 6))
            .unwrap();
    }
    let existing: BTreeSet<_> = w.buildings().map(|b| b.id).collect();
    let mut idle = 0;
    let mut total = 0;
    let mut controlled = 0;
    let seconds = 180;
    let tick_hz = w.config.tick_hz;
    for _ in 0..seconds {
        advance(&mut w, tick_hz);
        for u in w
            .units()
            .filter(|u| u.player == player && u.kind == UnitKind::Villager && u.hp > 0)
        {
            total += 1;
            idle += usize::from(u.task == UnitTask::Idle && !u.moving && !u.planning);
            controlled += usize::from(w.vassal_controller(u.id).is_some());
        }
    }
    let newly_complete = w
        .buildings()
        .filter(|b| b.player == player && b.is_complete() && !existing.contains(&b.id))
        .count();
    eprintln!("{newly_complete} new own foundations complete in {seconds}s");
    let finished = w.vassal_status(vassal).unwrap().finished.count;
    eprintln!(
        "{finished} foundations in {seconds}s; idle {idle}/{total} villager-seconds; Vassal-controlled {controlled}/{total}"
    );
    assert_eq!(
        controlled, 0,
        "Vassals plan buildings and never own villagers"
    );
    assert_eq!(total, 4_860);
    (u64::from(finished), idle)
}

/// Where the villagers happen to start decides much: a change of rules moves
/// one village by up to 54 foundations, either way, so 24 starts share the bar.
/// Before Stewards searched wider for farm plots (d16d6c606) they finished 3,035
/// foundations, 89 at least, with 1,207 idle samples out of 116,640, 65 at most
/// in one village. The bars are those numbers; all but the last have three
/// percent of slack.
#[test]
fn vassal_foundations_share_villagers_with_the_economy() {
    let runs: Vec<_> = (0..24).map(staffed_village).collect();
    let finished: u64 = runs.iter().map(|run| run.0).sum();
    let idle: usize = runs.iter().map(|run| run.1).sum();
    assert!(finished >= 2_945, "foundation throughput fell: {runs:?}");
    assert!(
        runs.iter().all(|run| run.0 >= 86),
        "one village fell behind: {runs:?}"
    );
    assert!(idle <= 1_240, "idle share exceeded baseline: {runs:?}");
    assert!(
        runs.iter().all(|run| run.1 <= 65),
        "one village idles: {runs:?}"
    );
}

#[test]
fn vassal_works_never_take_a_villager_a_steward_owns_or_may_adopt() {
    let (mut w, vassal, _) = setup();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    let town = w
        .player_buildings_of(player, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let steward = w.spawn_kind(player, UnitKind::Steward, at(63, 64)).unwrap();
    w.issue_garrison(player, steward, town).unwrap();
    advance(&mut w, 2);
    let wall = w
        .insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(94, 96, 1, 1),
            true,
        )
        .unwrap();
    let enemy = PlayerId(1);
    let raider = w.spawn_kind(enemy, UnitKind::Militia, at(93, 96)).unwrap();
    w.resolve_hit(
        (raider, enemy),
        wall,
        37,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    assert!(w.building(wall).unwrap().hp < w.building(wall).unwrap().max_hp);
    let villagers: Vec<_> = (0..6)
        .map(|i| w.spawn_villager(player, at(80 + i, 78)).unwrap())
        .collect();
    for _ in 0..400 {
        w.advance();
        for &v in &villagers {
            let hired = w.economy.builders.get(&v).is_some_and(|task| {
                w.economy.dispatch.sites.get(&task.building) == Some(&Some(vassal))
            });
            // Only a villager the Steward found no work for may be lent, and
            // it stays the Steward's: nothing is taken before it adopts them.
            assert!(
                !hired || (w.steward_controller(v).is_some() && w.steward_found_no_work(v)),
                "Vassal works took a villager the Steward owns or may adopt"
            );
        }
    }
}

/// Villagers answer a site their owner placed only from close by. One laid out
/// where nobody is near used to wait for ever.
#[test]
fn a_site_nobody_is_near_is_built_by_the_vassal_of_its_land() {
    let (mut w, vassal, _) = setup();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    for i in 0..4 {
        w.spawn_villager(player, at(76 + i, 92)).unwrap();
    }
    let sites = [TileCoord::new(102, 92), TileCoord::new(102, 97)].map(|origin| {
        w.issue_build(player, &[], BuildingKind::House, origin, false)
            .unwrap()
    });
    let holder = |w: &GameWorld, site| w.economy.dispatch.sites.get(&site).copied();
    assert_eq!(holder(&w, sites[0]), Some(None));
    let tick_hz = w.config.tick_hz;
    advance(&mut w, 3 * tick_hz);
    assert_eq!(sites.map(|site| holder(&w, site)), [Some(Some(vassal)); 2]);
    advance(&mut w, 150 * tick_hz);
    assert!(
        sites
            .iter()
            .all(|&site| w.building(site).unwrap().is_complete())
    );
}

#[test]
fn a_vassal_recruits_and_counts_the_unique_units_on_his_land() {
    let (mut w, v, _) = setup();
    let kinds = fixture::unique_units(
        &mut w,
        PlayerId(1),
        [(UnitKind::Champion, 6), (UnitKind::Arbalester, 0)],
    );
    let ids = kinds.map(|kind| {
        let at = TileCoord::new(100 + kind as i32 % 2, 92);
        w.spawn_kind(
            PlayerId(0),
            kind,
            WorldPosition::from_tile_center(at).unwrap(),
        )
        .unwrap()
    });
    advance(&mut w, 40);
    assert_eq!(ids.map(|id| w.vassal_controller(id)), [Some(v); 2]);
    let squads = w.vassal_status(v).unwrap().squads;
    let [foot, ranged] = [squads[0], squads[1]].map(|s| s.holding + s.moving + s.attacking);
    assert_eq!([foot, ranged], [1, 1]);
}
