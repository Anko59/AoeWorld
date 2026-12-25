//! What a Governor does with its treasury and its Stewards on its own visit (#2282).
use super::*;

fn province_one_with_resources(stock: u64) -> (GameWorld, EntityId) {
    let (mut w, first) = setup();
    let mut map = atlas_split([1, 2], 4);
    map.provinces[0].resources = [stock; 4];
    w.install_provinces(map);
    (w, first)
}

fn towns_in_first_province(w: &GameWorld) -> usize {
    w.player_buildings_of(P0, BuildingKind::TownCenter)
        .filter(|b| b.footprint.min.x < 128)
        .count()
}

#[test]
fn a_governor_with_a_treasury_funds_a_town_foundation_in_its_province() {
    let (mut w, first) = province_one_with_resources(40_000);
    governor_at(&mut w, first);
    let treasury = w.player_economy(P0).unwrap().stockpile;
    let ticks = 90 * tick_hz(&w);
    advance(&mut w, ticks);
    assert!(
        towns_in_first_province(&w) >= 2,
        "no foundation (treasury {treasury:?})"
    );
    assert!(w.governor_centres_funded() >= 1);
}

#[test]
fn a_governor_sends_its_vassal_into_the_castle_that_stands_in_its_province() {
    let (mut w, first) = province_one_with_resources(40_000);
    let castle = w
        .insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(40, 120, 4, 4),
            true,
        )
        .unwrap();
    let vassal = w
        .spawn_kind(
            P0,
            UnitKind::Vassal,
            WorldPosition::from_tile_center(TileCoord::new(60, 125)).unwrap(),
        )
        .unwrap();
    governor_at(&mut w, first);
    let ticks = 60 * tick_hz(&w);
    advance(&mut w, ticks);
    assert!(
        w.building(castle)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.id == vassal),
        "the Vassal stands outside"
    );
    assert!(w.governor_vassals_garrisoned() >= 1);
}

#[test]
fn a_governor_turns_training_on_for_a_steward_under_its_headcount_target() {
    let (mut w, first) = province_one_with_resources(40_000);
    let steward = seated_steward(&mut w, first);
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(false));
    governor_at(&mut w, first);
    let ticks = 30 * tick_hz(&w);
    advance(&mut w, ticks);
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(true));
    assert!(w.governor_training_enabled() >= 1);
}

/// A villager on a Farm of its own west of the province border.
fn farmer(w: &mut GameWorld, x: i32) -> EntityId {
    let farm = w
        .insert_building(
            P0,
            BuildingKind::Farm,
            TileRect::from_xywh(x, 110, 3, 3),
            true,
        )
        .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(x + 3, 110)).unwrap();
    let worker = w.spawn_villager(P0, at).unwrap();
    w.issue_farm(P0, worker, farm).unwrap();
    worker
}

#[test]
fn a_governor_stops_training_where_the_places_are_taken_and_resumes_when_one_opens() {
    let (mut w, first) = province_one_with_resources(2_000);
    let steward = seated_steward(&mut w, first);
    governor_at(&mut w, first);
    farmer(&mut w, 96);
    farmer(&mut w, 100);
    let visit = 12 * tick_hz(&w);
    advance(&mut w, visit);
    let set = |w: &mut GameWorld, cap: usize, training| {
        let settings = crate::StewardSettings {
            cap: u8::try_from(cap).unwrap(),
            training,
            ..crate::StewardSettings::default()
        };
        w.issue_steward_settings(P0, steward, settings).unwrap();
    };
    let places = w.steward_places(steward);
    assert!(places >= 2);
    set(&mut w, places, true);
    let (on, off) = (w.governor_training_enabled(), w.governor_training_stopped());
    advance(&mut w, visit);
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(false));
    assert_eq!(w.governor_training_enabled(), on);
    assert_eq!(w.governor_training_stopped(), off + 1);
    assert_eq!(w.steward_places(steward), places);
    // The limit rises by one: the Governor resumes, one villager fills it.
    set(&mut w, places + 1, false);
    advance(&mut w, visit);
    assert_eq!(w.governor_training_enabled(), on + 1);
    advance(&mut w, 5 * visit);
    assert_eq!(w.steward_places(steward), places + 1);
}

/// The switch was the Governor's: without one nobody would turn it on again.
#[test]
fn a_province_that_loses_its_governor_trains_villagers_again() {
    let (mut w, first) = province_one_with_resources(2_000);
    let steward = seated_steward(&mut w, first);
    let governor = governor_at(&mut w, first);
    let off = crate::StewardSettings {
        training: false,
        ..crate::StewardSettings::default()
    };
    w.issue_steward_settings(P0, steward, off).unwrap();
    w.issue_ungarrison(P0, first, Some(governor)).unwrap();
    assert!(w.province_governor(P0, 1).is_none());
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(true));
}

/// Without a Governor villagers are passed on next door only; under one, to any
/// domain of its province.
#[test]
fn a_governor_joins_the_domains_of_its_whole_province() {
    let (mut w, first) = setup();
    w.install_provinces(atlas_split([1, 2], 7));
    fixture::survey(&mut w, P0, TileCoord::new(200, 230), 150);
    let far = w
        .insert_building(
            P0,
            BuildingKind::TownCenter,
            TileRect::from_xywh(218, 248, 4, 4),
            true,
        )
        .unwrap();
    let a = seated_steward(&mut w, first);
    let b = seated_steward(&mut w, far);
    pass(&mut w);
    assert!(!w.steward_neighbours(a, b));
    governor_at(&mut w, first);
    assert!(w.steward_neighbours(a, b));
}

/// Villagers without a job around the first Town Center, houses for them, and
/// Stewards that take ten each.
fn crowd(w: &mut GameWorld, villagers: i32, stewards: &[EntityId]) {
    for x in 0..24 {
        let ground = TileRect::from_xywh(24 + 3 * (x % 12), 154 + 3 * (x / 12), 2, 2);
        w.insert_building(P0, BuildingKind::House, ground, true)
            .unwrap();
    }
    for i in 0..villagers {
        let tile = TileCoord::new(100 + i % 10, 104 + i / 10);
        w.spawn_villager(P0, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    let settings = crate::StewardSettings {
        cap: 10,
        training: false,
        ..crate::StewardSettings::default()
    };
    for &steward in stewards {
        w.issue_steward_settings(P0, steward, settings).unwrap();
    }
}

fn town_center_at(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let ground = TileRect::from_xywh(x, y, 4, 4);
    w.insert_building(P0, BuildingKind::TownCenter, ground, true)
        .unwrap()
}

/// Land and resources ask for one Steward here. The villagers it has no place
/// for call for another at the Town Center next door; a few do not.
#[test]
fn a_governor_gives_the_villagers_without_a_place_another_steward() {
    for (villagers, stewards) in [(8, 1), (45, 2)] {
        let (mut w, first) = province_one_with_resources(2_000);
        town_center_at(&mut w, 60, 90);
        let steward = seated_steward(&mut w, first);
        let governor = governor_at(&mut w, first);
        crowd(&mut w, villagers, &[steward]);
        let towns = towns_in_first_province(&w);
        let ticks = 90 * tick_hz(&w);
        advance(&mut w, ticks);
        let card = w.governor_card(governor).unwrap();
        assert_eq!(card.stewards, stewards, "{villagers} villagers");
        assert_eq!(towns_in_first_province(&w), towns, "no town is founded");
    }
}

/// Six Stewards are what a Governor plans a province with. They do not keep it
/// from staffing a seventh Town Center for villagers nobody has a place for.
#[test]
fn a_governor_with_six_full_stewards_appoints_another() {
    let (mut w, first) = province_one_with_resources(2_000);
    let mut stewards = vec![seated_steward(&mut w, first)];
    for (x, y) in [(25, 180), (25, 100), (60, 130), (60, 40), (100, 30)] {
        let town = town_center_at(&mut w, x, y);
        stewards.push(seated_steward(&mut w, town));
    }
    assert_eq!(stewards.len(), GOVERNOR_STEWARDS);
    let spare = town_center_at(&mut w, 100, 180);
    let governor = governor_at(&mut w, first);
    crowd(&mut w, 100, &stewards);
    let ticks = 90 * tick_hz(&w);
    advance(&mut w, ticks);
    assert!(sitting(&w, spare, UnitKind::Steward).is_some());
    assert_eq!(w.governor_card(governor).unwrap().stewards, 7);
}

#[test]
fn a_governor_leaves_a_vassal_on_the_players_march_alone() {
    let (mut w, first) = province_one_with_resources(40_000);
    governor_at(&mut w, first);
    w.insert_building(
        P0,
        BuildingKind::Castle,
        TileRect::from_xywh(40, 120, 4, 4),
        true,
    )
    .unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let vassal = w.spawn_kind(P0, UnitKind::Vassal, at(46, 125)).unwrap();
    w.issue_move(vassal, at(110, 125)).unwrap();
    for _ in 0..(8 * tick_hz(&w)) {
        w.advance();
        assert!(
            !w.economy.garrison_orders.contains_key(&vassal),
            "the Governor overruled the player's march"
        );
    }
}
