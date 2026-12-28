use super::*;
use crate::UnitKind;

#[test]
fn the_king_starts_free_inside_the_first_town_and_only_leaves_by_name() {
    let (mut game, _) = GameWorld::default_with_village(Seed(17));
    let (king, capital) = game.king(FIRST).unwrap();
    let town = capital.unwrap();
    assert_eq!(game.unit_census()[&FIRST][UnitKind::King as usize], 1);
    assert_eq!(game.building_arrow_count(town), 0);
    assert!(!game.combat.tower_ready.contains_key(&town));
    assert_eq!(game.player_economy(FIRST).unwrap().population_used, 4);
    assert!(game.issue_train(FIRST, town, UnitKind::King).is_err());
    assert!(game.spawn_kind(FIRST, UnitKind::King, at(10, 10)).is_err());
    game.issue_ungarrison(FIRST, town, None).unwrap();
    assert!(game.unit(king).is_none());
    assert!(game.issue_delete(FIRST, &[town]).is_err());
    game.issue_ungarrison(FIRST, town, Some(king)).unwrap();
    assert_eq!(game.king(FIRST), Some((king, None)));
    assert!(game.issue_delete(FIRST, &[king]).is_err());
    let saved = game.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(game.config()).unwrap();
    loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    for world in [&mut game, &mut loaded] {
        assert_eq!(world.king(FIRST), Some((king, None)));
        world.tick.0 += 180 * u64::from(world.config.tick_hz);
        assert!(world.king_in_exile(FIRST));
        world.issue_garrison(FIRST, king, town).unwrap();
        world.advance();
        assert_eq!(world.king(FIRST), Some((king, Some(town))));
        assert!(!world.king_in_exile(FIRST));
    }
}

#[test]
fn a_raider_prevents_deleting_a_town_or_manager_and_the_whole_order_is_refused() {
    let mut game = world();
    let town = game
        .player_buildings_of(FIRST, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let manager = game
        .spawn_kind(FIRST, UnitKind::Steward, at(32, 35))
        .unwrap();
    let worker = game.spawn_villager(FIRST, at(34, 36)).unwrap();
    let enemy = game.spawn_militia(SECOND, at(63, 33)).unwrap();
    assert!(game.issue_delete(FIRST, &[town]).is_err());
    game.issue_delete(FIRST, &[manager]).unwrap(); // more than 30 tiles
    assert!(game.unit(worker).unwrap().hp > 0);
    let governor = game
        .spawn_kind(FIRST, UnitKind::Governor, at(35, 33))
        .unwrap();
    assert!(game.issue_delete(FIRST, &[worker, governor]).is_err());
    assert!(game.unit(worker).unwrap().hp > 0);
    assert!(game.issue_delete(FIRST, &[governor]).is_err());
    assert!(game.unit(governor).unwrap().hp > 0);
    game.issue_delete(SECOND, &[enemy]).unwrap();
    game.issue_delete(FIRST, &[town, governor]).unwrap();
}

fn raid() -> (GameWorld, EntityId, EntityId, EntityId) {
    let mut w = world();
    let home = w
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let king = w.spawn_kind(SECOND, UnitKind::King, at(189, 30)).unwrap();
    w.issue_garrison(SECOND, king, home).unwrap();
    let town = w
        .place_town_center(SECOND, TileCoord::new(120, 120))
        .unwrap();
    let attacker = w.spawn_militia(FIRST, at(110, 110)).unwrap();
    w.advance();
    (w, attacker, home, town)
}

fn strike(w: &mut GameWorld, attacker: EntityId, target: EntityId, damage: u16) {
    w.resolve_hit(
        (attacker, FIRST),
        target,
        damage,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    w.advance();
}

#[test]
fn an_empty_town_falls_at_half_intact_with_its_villagers_but_not_its_army() {
    let (mut w, attacker, home, town) = raid();
    let farm = w
        .insert_building(
            SECOND,
            BuildingKind::Farm,
            TileRect::from_xywh(125, 120, 3, 3),
            true,
        )
        .unwrap();
    let worker = w.spawn_villager(SECOND, at(124, 120)).unwrap();
    let soldier = w.spawn_militia(SECOND, at(124, 121)).unwrap();
    let max = w.building(town).unwrap().max_hp;
    w.building_mut(town).unwrap().hp = max / 2 + 1;
    strike(&mut w, attacker, town, 8);
    let site = w.building(town).unwrap();
    assert_eq!((site.player, site.hp), (FIRST, max / 4));
    assert_eq!(w.building(home).unwrap().player, SECOND);
    assert_eq!(w.building(farm).unwrap().player, FIRST);
    assert_eq!(w.unit(worker).unwrap().player, FIRST);
    assert_eq!(w.unit(soldier).unwrap().player, SECOND);
    assert_eq!(w.razed_by(town), None);
    assert_eq!(w.surrendered_to(SECOND), None);
    assert_eq!(w.counters()["domains_captured"], 1);
    assert_eq!(w.counters()["seats_razed"], 0);
    assert_eq!(
        w.conquest_events()[0].kind,
        aoe_core::ConquestKind::SeatCaptured
    );
}

#[test]
fn seated_managers_die_only_at_zero_and_flight_removes_the_defence() {
    for flee in [false, true] {
        let (mut w, attacker, _, town) = raid();
        let steward = w
            .spawn_kind(SECOND, UnitKind::Steward, at(119, 120))
            .unwrap();
        w.issue_garrison(SECOND, steward, town).unwrap();
        w.advance();
        w.building_mut(town).unwrap().hp = 200;
        strike(&mut w, attacker, town, 10);
        assert_eq!(w.building(town).unwrap().player, SECOND);
        if flee {
            w.issue_ungarrison(SECOND, town, Some(steward)).unwrap();
        }
        strike(&mut w, attacker, town, if flee { 10 } else { 10000 });
        assert_eq!(w.building(town).unwrap().player, FIRST);
        assert_eq!(w.unit(steward).unwrap().hp > 0, flee);
        assert_eq!(
            w.conquest_events()
                .iter()
                .any(|e| e.kind == aoe_core::ConquestKind::ManagerKilled),
            !flee
        );
    }
}

#[test]
fn three_minutes_away_undo_a_vassals_defence_and_the_last_town_ends_exile() {
    let (mut w, attacker, home, town) = raid();
    let castle = w
        .insert_building(
            SECOND,
            BuildingKind::Castle,
            TileRect::from_xywh(90, 150, 4, 4),
            true,
        )
        .unwrap();
    let vassal = w.spawn_kind(SECOND, UnitKind::Vassal, at(89, 150)).unwrap();
    w.issue_garrison(SECOND, vassal, castle).unwrap();
    w.advance();
    let king = w.king(SECOND).unwrap().0;
    w.issue_ungarrison(SECOND, home, Some(king)).unwrap();
    w.tick.0 += 180 * u64::from(w.config.tick_hz) - 1;
    w.building_mut(castle).unwrap().hp = 100;
    strike(&mut w, attacker, castle, 10);
    assert_eq!(w.building(castle).unwrap().player, SECOND);
    strike(&mut w, attacker, castle, 10);
    assert_eq!(w.building(castle).unwrap().player, FIRST);
    assert_eq!(w.unit(vassal).unwrap().hp, 0);
    strike(&mut w, attacker, home, 10000);
    assert_eq!(w.surrendered_to(SECOND), None);
    strike(&mut w, attacker, town, 10000);
    assert_eq!(w.surrendered_to(SECOND), Some(FIRST));
    assert_eq!(w.unit(king).unwrap().hp, 0);
}

#[test]
fn the_king_dying_in_or_out_of_the_capital_gives_every_town_to_his_killer() {
    for outside in [false, true] {
        let (mut w, attacker, home, town) = raid();
        let king = w.king(SECOND).unwrap().0;
        if outside {
            w.issue_ungarrison(SECOND, home, Some(king)).unwrap();
        } else {
            w.building_mut(home).unwrap().hp = 100;
            strike(&mut w, attacker, home, 10);
            assert_eq!(w.building(home).unwrap().player, SECOND);
        }
        strike(&mut w, attacker, if outside { king } else { home }, 10000);
        assert_eq!(w.surrendered_to(SECOND), Some(FIRST));
        assert_eq!(w.building(home).unwrap().player, FIRST);
        assert_eq!(w.building(town).unwrap().player, FIRST);
        assert!(
            w.conquest_events()
                .iter()
                .any(|e| e.kind == aoe_core::ConquestKind::KingKilled && e.entity == king)
        );
    }
}

#[test]
fn the_kingdom_keeps_surviving_officers_and_their_towns_under_the_new_realm() {
    let (mut game, attacker, home, town) = raid();
    let steward = game
        .spawn_kind(SECOND, UnitKind::Steward, at(119, 120))
        .unwrap();
    assert!(game.shelter_restored(steward, town, Default::default()));
    strike(&mut game, attacker, home, 10000);
    assert_eq!(game.building(town).unwrap().player, FIRST);
    assert_eq!(game.steward_town_center(steward), Some(town));
    assert_eq!(game.economy.steward_homes[&steward].player, FIRST);
    assert!(
        game.building(town)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.id == steward && g.unit.player == FIRST)
    );
}

#[test]
fn the_threshold_blow_owns_the_town_even_when_another_army_fires_in_the_same_tick() {
    let (mut game, attacker, _, town) = raid();
    let third = PlayerId(2);
    game.place_town_center(third, TileCoord::new(54, 95))
        .unwrap();
    let later = game.spawn_militia(third, at(110, 117)).unwrap();
    let max = game.building(town).unwrap().max_hp;
    game.building_mut(town).unwrap().hp = max / 2;
    for (from, damage) in [((attacker, FIRST), 10), ((later, third), 10000)] {
        game.resolve_hit(
            from,
            town,
            damage,
            0,
            crate::DamageKind::Melee,
            &mut Vec::new(),
        );
    }
    game.advance();
    let site = game.building(town).unwrap();
    assert_eq!((site.player, site.hp), (FIRST, max / 4));
    assert_eq!(game.conquest_events().len(), 1);
    assert_eq!(game.conquest_events()[0].attacker, Some(attacker));
    assert!(game.diplomacy_log(third).is_empty());
    assert!(
        game.diplomacy_log(FIRST)
            .iter()
            .any(|entry| matches!(entry.message,
        DiplomacyMessage::Conquest(event) if event.attacker.is_none()))
    );
}

#[test]
fn a_palace_razed_with_the_king_inside_ends_the_reign_even_with_two_towns() {
    let (mut game, attacker, home, other) = raid();
    let palace = game
        .insert_building(
            SECOND,
            BuildingKind::Wonder,
            TileRect::from_xywh(180, 33, 5, 5),
            true,
        )
        .unwrap();
    let king = game.king(SECOND).unwrap().0;
    game.issue_ungarrison(SECOND, home, Some(king)).unwrap();
    game.issue_garrison(SECOND, king, palace).unwrap();
    for _ in 0..250 {
        game.advance();
        if game.king(SECOND) == Some((king, Some(palace))) {
            break;
        }
    }
    assert_eq!(game.king(SECOND), Some((king, Some(palace))));
    assert!(game.issue_delete(SECOND, &[palace]).is_err());
    strike(&mut game, attacker, palace, 30000);
    assert!(game.building(palace).is_none());
    assert!(game.defeated(SECOND));
    assert_eq!(game.building(other).unwrap().player, FIRST);
    assert_eq!(game.building(home).unwrap().player, FIRST);
    assert_eq!(
        game.conquest_events()
            .iter()
            .filter(|e| e.kind == aoe_core::ConquestKind::KingKilled)
            .count(),
        1
    );
}

#[test]
fn a_simultaneous_exchange_of_killing_blows_leaves_no_living_king() {
    let (mut game, first, home, _) = raid();
    let second = game.spawn_militia(SECOND, at(66, 66)).unwrap();
    let a = game.spawn_kind(FIRST, UnitKind::King, at(75, 75)).unwrap();
    let b = game.king(SECOND).unwrap().0;
    game.issue_ungarrison(SECOND, home, Some(b)).unwrap();
    for (source, target) in [((first, FIRST), b), ((second, SECOND), a)] {
        game.resolve_hit(
            source,
            target,
            10000,
            0,
            crate::DamageKind::Melee,
            &mut Vec::new(),
        );
    }
    game.advance();
    assert!(game.defeated(FIRST) && game.defeated(SECOND));
    assert!(game.king(FIRST).is_none() && game.king(SECOND).is_none());
}

#[test]
fn the_kings_trip_resumes_in_game_seconds_and_his_defeat_survives_a_load() {
    let (mut w, attacker, home, _) = raid();
    let king = w.king(SECOND).unwrap().0;
    w.tick.0 = 27 * u64::from(w.config.tick_hz);
    w.issue_ungarrison(SECOND, home, Some(king)).unwrap();
    w.tick.0 += 123 * u64::from(w.config.tick_hz);
    let save = w.snapshot([0; 32]).unwrap();
    let mut config = w.config();
    config.tick_hz = 10;
    let mut resumed = GameWorld::new(config).unwrap();
    let report = resumed.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(report.units_lost, 0);
    assert_eq!(resumed.unit(king).unwrap().kind, UnitKind::King);
    resumed.tick.0 += 569;
    assert!(!resumed.king_in_exile(SECOND));
    resumed.tick.0 += 1;
    assert!(resumed.king_in_exile(SECOND));
    strike(&mut resumed, attacker, king, 10_000);
    let save = resumed.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(config).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert!(loaded.defeated(SECOND));
    assert_eq!(loaded.king(SECOND), None);
    assert_eq!(loaded.conquest_events(), resumed.conquest_events());
    assert_eq!(loaded.diplomacy_log(SECOND), resumed.diplomacy_log(SECOND));
    assert!(
        loaded
            .spawn_kind(SECOND, UnitKind::King, at(55, 55))
            .is_err()
    );
}

#[test]
fn the_next_healing_tick_of_a_seated_king_survives_reload_and_a_rate_change() {
    let (mut game, _, home, _) = raid();
    for _ in 0..12 {
        game.advance();
    }
    let due = game.building(home).unwrap().garrison[0].heal_at;
    let save = game.snapshot([0; 32]).unwrap();
    let mut config = game.config();
    for hz in [config.tick_hz, 10] {
        config.tick_hz = hz;
        let mut loaded = GameWorld::new(config).unwrap();
        loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
        assert_eq!(
            loaded.building(home).unwrap().garrison[0].heal_at,
            due * u64::from(hz) / u64::from(game.config.tick_hz)
        );
        loaded.advance();
    }
}

#[test]
fn a_save_cannot_invent_a_capital_or_claim_a_missing_transport() {
    let (w, _, _, town) = raid();
    let king = w.king(SECOND).unwrap().0;
    for fake in [Some(town), None] {
        let mut save = w.snapshot([0; 32]).unwrap();
        let royal = save.units.iter_mut().find(|r| r.unit.id == king).unwrap();
        royal.garrison_in = fake;
        if fake.is_none() {
            save.conquests.crowns.get_mut(&SECOND).unwrap().capital = None;
            royal.embarked_in = Some(town);
        }
        let mut game = GameWorld::new(w.config()).unwrap();
        assert!(matches!(
            game.restore_snapshot(&save, [0; 32], &|| false),
            Err(crate::SnapshotError::Diplomacy)
        ));
    }
}

#[test]
fn the_managers_death_is_public_to_both_combatants_but_only_admins_get_the_attacker() {
    let (mut game, attacker, _, _) = raid();
    let general = game
        .spawn_kind(SECOND, UnitKind::General, at(130, 120))
        .unwrap();
    strike(&mut game, attacker, general, 10_000);
    let [event] = game.conquest_events() else {
        panic!("one manager died")
    };
    assert_eq!(event.kind, aoe_core::ConquestKind::ManagerKilled);
    assert_eq!(event.attacker, Some(attacker));
    for player in [FIRST, SECOND] {
        let log = game.diplomacy_log(player);
        let last = log.last().unwrap();
        let DiplomacyMessage::Conquest(public) = last.message else {
            panic!("missing conquest")
        };
        assert_eq!(public.entity, general);
        assert!(public.attacker.is_none());
        assert!(last.valid_message());
    }
    assert!(!game.defeated(SECOND));
}
