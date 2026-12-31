//! A person's new Steward goes into its Town Center with training on.
use super::*;
use crate::game_world::tests::{snapshot_roundtrip::roundtrip, world};

const P0: PlayerId = PlayerId(0);

fn train_steward(w: &mut GameWorld, town: EntityId) {
    w.issue_train(P0, town, UnitKind::Steward).unwrap();
    let ticks = 60 * w.config().tick_hz;
    advance(w, ticks);
}

fn inside(w: &GameWorld, town: EntityId) -> Option<EntityId> {
    w.building(town)?
        .garrison
        .iter()
        .find(|g| g.unit.kind == UnitKind::Steward)
        .map(|g| g.unit.id)
}

fn walking(w: &GameWorld) -> Option<EntityId> {
    w.units()
        .find(|u| u.kind == UnitKind::Steward)
        .map(|u| u.id)
}

/// Fills every place of the Town Center with villagers.
fn crowd(w: &mut GameWorld, town: EntityId) {
    let building = w.building(town).unwrap();
    for i in 0..w.building_garrison_capacity(&building) {
        let tile = TileCoord::new(84 + i32::from(i % 5), 84 + i32::from(i / 5));
        let id = w
            .spawn_villager(P0, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
        w.issue_garrison(P0, id, town).unwrap();
    }
    let ticks = 30 * w.config().tick_hz;
    advance(w, ticks);
    assert_eq!(
        w.building(town).unwrap().garrison.len(),
        usize::from(w.building_garrison_capacity(&building))
    );
}

#[test]
fn a_new_steward_governs_from_inside_and_stays_out_once_ordered_out() {
    let (mut w, town) = setup();
    train_steward(&mut w, town);
    let steward = inside(&w, town).expect("it went in by itself");
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(true));
    assert_eq!(w.steward_town_center(steward), Some(town));
    w.issue_ungarrison(P0, town, Some(steward)).unwrap();
    let ticks = 30 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(walking(&w), Some(steward));
    assert_eq!(inside(&w, town), None);
}

#[test]
fn an_ai_realms_steward_stays_outside_with_training_off() {
    let (mut w, town) = setup();
    w.diplomacy.conquests.ai_seats.insert(P0);
    train_steward(&mut w, town);
    let steward = walking(&w).expect("the AI seats it itself");
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(false));
}

#[test]
fn a_new_steward_waits_beside_a_full_town_center_and_goes_in_when_there_is_room() {
    for told_otherwise in [false, true] {
        let (mut w, town) = setup();
        crowd(&mut w, town);
        train_steward(&mut w, town);
        let steward = walking(&w).expect("no place for it");
        assert_eq!(
            w.issue_train(P0, town, UnitKind::Steward),
            Err(crate::EconomyError::StewardExists)
        );
        if told_otherwise {
            w.issue_stop(P0, steward).unwrap();
        }
        let villager = w.building(town).unwrap().garrison[0].unit.id;
        w.issue_ungarrison(P0, town, Some(villager)).unwrap();
        advance(&mut w, 20);
        assert_eq!(inside(&w, town), (!told_otherwise).then_some(steward));
    }
}

#[test]
fn a_waiting_steward_still_waits_after_a_load_and_not_after_its_town_falls() {
    let (mut w, town) = setup();
    crowd(&mut w, town);
    train_steward(&mut w, town);
    let steward = walking(&w).unwrap();
    let (mut loaded, _) = roundtrip(&w, world());
    let villager = loaded.building(town).unwrap().garrison[0].unit.id;
    loaded.issue_ungarrison(P0, town, Some(villager)).unwrap();
    advance(&mut loaded, 20);
    assert_eq!(inside(&loaded, town), Some(steward));

    w.destroy_building(town);
    advance(&mut w, 2);
    assert!(w.economy.steward_waiting.is_empty());
    assert!(!w.economy.garrison_orders.contains_key(&steward));
}

#[test]
fn a_destroyed_town_center_puts_its_steward_out() {
    let (mut w, town) = setup();
    train_steward(&mut w, town);
    let steward = inside(&w, town).unwrap();
    w.destroy_building(town);
    advance(&mut w, 2);
    assert_eq!(walking(&w), Some(steward));
    assert_eq!(w.steward_town_center(steward), None);
}

#[test]
fn training_switched_off_stays_off_in_the_next_town_and_after_a_load() {
    let (mut w, first) = setup();
    let second = w
        .insert_building(
            P0,
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(110, 90, 4, 4),
            true,
        )
        .unwrap();
    train_steward(&mut w, first);
    let steward = inside(&w, first).unwrap();
    train_steward(&mut w, second);
    let other = inside(&w, second).unwrap();
    w.issue_ungarrison(P0, second, Some(other)).unwrap();
    let off = settings(crate::StewardSettings::default().weights, 100, false);
    w.issue_steward_settings(P0, steward, off).unwrap();
    w.issue_ungarrison(P0, first, Some(steward)).unwrap();
    w.issue_garrison(P0, steward, second).unwrap();
    let ticks = 30 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(inside(&w, second), Some(steward));
    assert_eq!(w.steward_settings(steward), Some(off));
    let (mut loaded, _) = roundtrip(&w, world());
    advance(&mut loaded, ticks);
    assert_eq!(loaded.steward_settings(steward), Some(off));
}

#[test]
fn a_waiting_steward_takes_no_place_from_villagers_on_their_way_in() {
    let (mut w, town) = setup();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    // Spawned first, so a load meets it before the villagers.
    let steward = w.spawn_kind(P0, UnitKind::Steward, at(78, 84)).unwrap();
    let building = w.building(town).unwrap();
    let places = w.building_garrison_capacity(&building);
    let villagers: Vec<_> = (0..places)
        .map(|i| {
            let tile = at(70 + i32::from(i % 5), 70 + i32::from(i / 5));
            let id = w.spawn_villager(P0, tile).unwrap();
            w.issue_garrison(P0, id, town).unwrap();
            id
        })
        .collect();
    w.send_steward_home(P0, steward, town).unwrap();
    // Told again while it waits: still no place, and no order lost.
    assert_eq!(
        w.issue_garrison(P0, steward, town),
        Err(crate::EconomyError::GarrisonFull)
    );
    let (loaded, _) = roundtrip(&w, world());
    assert!(loaded.economy.steward_waiting.contains(&steward));
    for id in villagers {
        assert_eq!(loaded.economy.garrison_orders.get(&id), Some(&town));
    }
}

#[test]
fn a_steward_laid_before_its_seat_is_known_to_be_ai_has_training_off() {
    let (mut w, _) = setup();
    let at = WorldPosition::from_tile_center(TileCoord::new(78, 84)).unwrap();
    let steward = w.spawn_kind(P0, UnitKind::Steward, at).unwrap();
    w.set_diplomacy_ai_seats(&[P0]);
    assert_eq!(w.steward_settings(steward).map(|s| s.training), Some(false));
}
