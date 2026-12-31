use super::*;

const HZ: u32 = 10;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A village with `count` Militia beside its Town Center and an empty store.
fn starving(count: i32) -> (GameWorld, Vec<EntityId>) {
    let (mut world, _, _) = village();
    world.set_tick_hz(HZ);
    let army = (0..count)
        .map(|n| {
            world
                .spawn_kind(PLAYER, UnitKind::Militia, at(56 + n % 10, 72 + n / 10))
                .unwrap()
        })
        .collect();
    set_stock(&mut world, 0, 0, 0, 0);
    (world, army)
}

fn seconds(world: &mut GameWorld, n: u32) {
    advance(world, n * HZ);
}

fn bill(world: &GameWorld) -> u32 {
    world.food_upkeep(PLAYER).0
}

fn gone(world: &GameWorld) -> u64 {
    world.economy.soldiers_deserted
}

fn people(world: &GameWorld) -> u32 {
    world.player_economy(PLAYER).unwrap().population_used
}

#[test]
fn soldiers_start_to_leave_after_a_minute_and_the_army_shrinks_by_halves() {
    let (mut world, _) = starving(100);
    let full = bill(&world);
    let housed = people(&world);
    seconds(&mut world, 59);
    assert_eq!(gone(&world), 0);
    assert_eq!(world.hierarchy_alerts(PLAYER).map_or(0, |a| a.len()), 1);
    seconds(&mut world, 81);
    let half = bill(&world);
    assert!((full / 3..full * 2 / 3).contains(&half), "{half} of {full}");
    assert_eq!(u64::from(housed - people(&world)), gone(&world));
    let census = world.unit_census()[&PLAYER][UnitKind::Militia as usize];
    assert_eq!(u64::from(100 - census), gone(&world));
    seconds(&mut world, 400);
    assert!(bill(&world) < full / 10, "{}", bill(&world));
}

#[test]
fn an_army_shrinks_to_what_its_income_feeds() {
    let (mut world, _) = starving(100);
    // Half the army's bill comes in, in lumps.
    for _ in 0..90 {
        let tick = world.tick().0;
        world.economy.credit_delivery(
            PLAYER,
            CarriedResource {
                kind: ResourceKind::Food,
                amount: 10,
            },
            tick,
            HZ,
        );
        seconds(&mut world, 6);
    }
    let left = bill(&world);
    assert!((85..=120).contains(&left), "{left}");
}

#[test]
fn an_army_fed_as_fast_as_it_eats_keeps_its_soldiers() {
    let (mut world, _) = starving(100);
    let each = bill(&world) / 10 - 1;
    // Nearly a tenth of the bill every tenth of a minute: the store is emptied
    // again and again, and stays short for a moment each time.
    for _ in 0..200 {
        let tick = world.tick().0;
        world.economy.credit_delivery(
            PLAYER,
            CarriedResource {
                kind: ResourceKind::Food,
                amount: u16::try_from(each).unwrap(),
            },
            tick,
            HZ,
        );
        seconds(&mut world, 6);
    }
    assert_eq!(gone(&world), 0);
    // Twenty minutes of gaps: told at most once in each ten.
    assert!(world.hierarchy_alerts(PLAYER).map_or(0, |a| a.len()) <= 2);
}

#[test]
fn a_realm_that_buys_a_minute_every_two_loses_soldiers_until_the_bill_fits() {
    let (mut world, _) = starving(100);
    let minute = bill(&world);
    for _ in 0..10 {
        let tick = world.tick().0;
        world.economy.credit_delivery(
            PLAYER,
            CarriedResource {
                kind: ResourceKind::Food,
                amount: u16::try_from(minute).unwrap(),
            },
            tick,
            HZ,
        );
        seconds(&mut world, 120);
    }
    // Half of the first bill is what arrives.
    let left = bill(&world);
    assert!(left <= minute * 13 / 20, "{left} of {minute}");
    assert!(left >= minute / 3, "{left} of {minute}");
}

#[test]
fn the_newest_leaves_first_even_when_he_costs_more_than_older_ones() {
    let (mut world, _) = starving(40);
    let knight = world
        .spawn_kind(PLAYER, UnitKind::Knight, at(70, 72))
        .unwrap();
    for _ in 0..200 {
        seconds(&mut world, 1);
        if gone(&world) > 0 {
            break;
        }
    }
    assert_eq!(gone(&world), 1);
    assert!(world.is_deserter(knight));
}

#[test]
fn a_deserter_blocks_nobody_and_walks_through_shut_gates() {
    let (mut world, army) = starving(40);
    seconds(&mut world, 75);
    let deserter = *army.iter().find(|&&id| world.is_deserter(id)).unwrap();
    let from = world.unit(deserter).unwrap().position;
    assert_eq!(world.collisions.sampling_slot(deserter), u64::MAX);
    // Another man may stand exactly where he stands.
    world.spawn_militia(PLAYER, from).unwrap();
    // Every tile around him is a shut gate.
    let here = from.tile_floor();
    for x in here.x - 3..=here.x + 3 {
        for y in here.y - 3..=here.y + 3 {
            let tile = TileCoord::new(x, y);
            world.economy.blocked_tiles.insert(tile);
            world
                .economy
                .gate_tiles
                .insert(tile, EntityId(u32::MAX - 1));
        }
    }
    seconds(&mut world, 1);
    assert_ne!(world.unit(deserter).unwrap().position, from);
}

#[test]
fn a_deserter_built_over_walks_out_and_no_building_work_sees_him() {
    let (mut world, army) = starving(40);
    seconds(&mut world, 75);
    let deserter = *army.iter().find(|&&id| world.is_deserter(id)).unwrap();
    let from = world.unit(deserter).unwrap().position;
    let here = from.tile_floor();
    let area = TileRect::from_xywh(here.x - 1, here.y - 1, 3, 3);
    assert!(world.query(area).0.iter().any(|u| u.id == deserter));
    let standing = world.query_standing(area).0;
    assert!(standing.iter().all(|u| u.id != deserter));
    for x in area.min.x..area.max.x {
        for y in area.min.y..area.max.y {
            world.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    seconds(&mut world, 1);
    assert_ne!(world.unit(deserter).unwrap().position, from);
    assert_eq!(world.collisions.sampling_slot(deserter), u64::MAX);
}

#[test]
fn a_realm_with_nobody_who_would_leave_is_not_warned() {
    let (mut world, scout, _) = village();
    world.set_tick_hz(HZ);
    world.issue_delete(PLAYER, &[scout]).unwrap();
    for x in [56, 58] {
        world.spawn_kind(PLAYER, UnitKind::Monk, at(x, 72)).unwrap();
    }
    set_stock(&mut world, 0, 0, 0, 0);
    seconds(&mut world, 200);
    let alerts = world.hierarchy_alerts(PLAYER);
    assert!(alerts.is_none_or(|log| {
        log.iter()
            .all(|a| a.kind != aoe_core::AlertKind::ArmyHungry)
    }));
    assert_eq!(gone(&world), 0);
}

#[test]
fn food_coming_back_stops_the_desertions() {
    let (mut world, _) = starving(100);
    seconds(&mut world, 100);
    let lost = gone(&world);
    assert!(lost > 0);
    set_stock(&mut world, 10_000, 0, 0, 0);
    seconds(&mut world, 120);
    assert_eq!(gone(&world), lost);
    assert_eq!(world.player_economy(PLAYER).unwrap().upkeep_hunger, 0);
}

#[test]
fn a_deserter_leaves_its_group_takes_no_order_and_vanishes_out_of_sight() {
    let (mut world, army) = starving(40);
    world
        .issue_formation_move(
            PLAYER,
            &army,
            aoe_core::Formation::Box,
            at(64, 90),
            false,
            false,
        )
        .unwrap();
    seconds(&mut world, 75);
    let deserter = *army
        .iter()
        .rev()
        .find(|&&id| world.is_deserter(id))
        .unwrap();
    assert!(world.formation(deserter).is_none());
    assert_eq!(world.unit(deserter).unwrap().task, UnitTask::Deserting);
    let (census, owed) = (world.unit_census(), bill(&world));
    let _ = world.issue_move(deserter, at(64, 64));
    let _ = world.issue_formation_move(
        PLAYER,
        &[deserter, army[0]],
        aoe_core::Formation::Box,
        at(100, 40),
        false,
        false,
    );
    let foe = world
        .spawn_militia(
            aoe_core::PlayerId(1),
            world.unit(deserter).unwrap().position,
        )
        .unwrap();
    assert!(world.issue_attack(PLAYER, deserter, foe).is_err());
    assert!(world.issue_delete(PLAYER, &[deserter]).is_err());
    assert!(world.unit(deserter).is_some());
    let hp = world.unit(deserter).unwrap().hp;
    world.resolve_hit(
        (foe, aoe_core::PlayerId(1)),
        deserter,
        500,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    assert_eq!(world.unit(deserter).unwrap().hp, hp, "no blow reaches it");
    assert_eq!(world.unit_census()[&PLAYER], census[&PLAYER]);
    assert_eq!(bill(&world), owed);
    world.advance();
    assert_eq!(world.unit(deserter).unwrap().task, UnitTask::Deserting);
    assert!(world.movement_order(deserter).is_none());
    let mut waited = 0;
    while world.unit(deserter).is_some() {
        seconds(&mut world, 1);
        waited += 1;
        assert!(waited <= 60);
    }
    assert!(waited < 55, "it should be out of sight before its time");
}

#[test]
fn a_deserter_nobody_loses_sight_of_is_gone_after_a_minute() {
    let (mut world, army) = starving(40);
    world.set_fog_disabled(true);
    // Read once now, so the kept counts are the ones checked at the end.
    let _ = world.unit_census();
    // What the village owes besides these forty.
    let others = bill(&world) - 40 * UnitKind::Militia.food_upkeep_weight();
    seconds(&mut world, 75);
    let deserter = *army
        .iter()
        .rev()
        .find(|&&id| world.is_deserter(id))
        .unwrap();
    let start = world.unit(deserter).unwrap().position;
    seconds(&mut world, 40);
    assert_ne!(world.unit(deserter).unwrap().position, start);
    seconds(&mut world, 25);
    assert!(world.unit(deserter).is_none());
    let left = army
        .iter()
        .filter(|&&id| world.unit(id).is_some() && !world.is_deserter(id))
        .count() as u32;
    let census = world.unit_census()[&PLAYER][UnitKind::Militia as usize];
    assert_eq!(census, left, "a deserter is counted out once");
    assert_eq!(
        bill(&world),
        others + left * UnitKind::Militia.food_upkeep_weight()
    );
}

#[test]
fn desertion_under_way_survives_a_save() {
    let (mut world, army) = starving(60);
    seconds(&mut world, 75);
    let leaving: Vec<_> = army
        .iter()
        .copied()
        .filter(|&id| world.is_deserter(id))
        .collect();
    assert!(!leaving.is_empty());
    let mut fresh = super::super::super::world();
    fresh.set_tick_hz(HZ);
    let (mut loaded, report) = super::super::super::snapshot_roundtrip::roundtrip(&world, fresh);
    assert_eq!(report.units_lost, 0);
    assert!(leaving.iter().all(|&id| loaded.is_deserter(id)));
    let places = |world: &GameWorld| -> Vec<_> {
        let found = leaving.iter().filter_map(|&id| world.unit(id));
        found.map(|u| u.position).collect()
    };
    assert_eq!(places(&loaded), places(&world));
    assert_eq!(bill(&loaded), bill(&world));
    assert_eq!(people(&loaded), people(&world));
    assert_eq!(loaded.unit_census()[&PLAYER], world.unit_census()[&PLAYER]);
    // The deadline is kept: each is still there exactly as long as unsaved.
    let there = |world: &GameWorld| -> Vec<bool> {
        leaving.iter().map(|&id| world.unit(id).is_some()).collect()
    };
    seconds(&mut world, 5);
    seconds(&mut loaded, 5);
    assert_eq!(there(&loaded), there(&world));
    seconds(&mut loaded, 56);
    assert!(leaving.iter().all(|&id| loaded.unit(id).is_none()));
}

#[test]
fn an_army_that_has_just_fallen_is_not_sent_off_at_once() {
    let (mut world, army) = starving(100);
    seconds(&mut world, 75);
    for &id in &army[5..] {
        let _ = world.issue_delete(PLAYER, &[id]);
    }
    let before = gone(&world);
    seconds(&mut world, 2);
    assert!(gone(&world) - before <= 1, "{}", gone(&world) - before);
}

#[test]
fn an_upgrade_leaves_deserters_out_of_the_count() {
    let (mut world, _) = starving(40);
    seconds(&mut world, 75);
    let census = world.unit_census()[&PLAYER][UnitKind::Militia as usize];
    world.upgrade_units(
        PLAYER,
        UnitKind::Militia,
        UnitKind::ManAtArms,
        &mut Vec::new(),
    );
    let after = world.unit_census();
    assert_eq!(after[&PLAYER][UnitKind::ManAtArms as usize], census);
    assert_eq!(after[&PLAYER][UnitKind::Militia as usize], 0);
}

#[test]
fn a_marching_file_opens_only_as_far_as_men_leave() {
    let (mut world, army) = starving(1);
    world.enlist(army[0], 59).unwrap();
    seconds(&mut world, 75);
    let left = u64::from(world.ranks.count(army[0]));
    assert!(gone(&world) > 0);
    assert_eq!(left + gone(&world), 59);
    assert!(!world.is_deserter(army[0]));
}

#[test]
fn a_deserter_is_no_target_and_gives_no_sight() {
    let (mut world, army) = starving(40);
    seconds(&mut world, 75);
    let deserter = *army
        .iter()
        .rev()
        .find(|&&id| world.is_deserter(id))
        .unwrap();
    let unit = world.unit(deserter).unwrap();
    assert!(world.unit_observer(&unit).is_none());
    let enemy = aoe_core::PlayerId(1);
    let at = world.unit(deserter).unwrap().position;
    let foe = world.spawn_militia(enemy, at).unwrap();
    assert!(world.issue_attack(enemy, foe, deserter).is_err());
}

#[test]
fn hungry_soldiers_leave_their_shelter_to_desert() {
    let (mut world, army) = starving(10);
    set_stock(&mut world, 5_000, 0, 0, 0);
    let shelter = world
        .player_buildings_of(PLAYER, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    for &id in &army {
        world.issue_garrison(PLAYER, id, shelter).unwrap();
    }
    seconds(&mut world, 60);
    let inside = world.building(shelter).unwrap().garrison.len();
    assert!(inside > 0);
    set_stock(&mut world, 0, 0, 0, 0);
    seconds(&mut world, 300);
    assert!(gone(&world) > 0);
    assert!(world.building(shelter).unwrap().garrison.len() < inside);
}

#[test]
fn villagers_officers_and_engines_stay() {
    let (mut world, _) = starving(0);
    let stay: Vec<_> = [
        UnitKind::Villager,
        UnitKind::Captain,
        UnitKind::General,
        UnitKind::Monk,
        UnitKind::BatteringRam,
    ]
    .into_iter()
    .enumerate()
    .map(|(n, kind)| {
        world
            .spawn_kind(PLAYER, kind, at(56 + 2 * n as i32, 72))
            .unwrap()
    })
    .collect();
    seconds(&mut world, 400);
    assert!(stay.iter().all(|&id| world.unit(id).is_some()));
    assert!(stay.iter().all(|&id| !world.is_deserter(id)));
}
