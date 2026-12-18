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
