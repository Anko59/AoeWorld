use super::manager::{active, pass};
use super::*;
use crate::{StewardSettings, StewardWait};

mod home;
mod repairs;
mod shelter;

fn houses(w: &mut GameWorld, count: i32) {
    for i in 0..count {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(3 + (i % 70) * 3, 180 + (i / 70) * 3, 2, 2),
            true,
        )
        .unwrap();
    }
}
fn villager_orders(w: &GameWorld) -> usize {
    w.buildings()
        .flat_map(|b| b.queued_units().collect::<Vec<_>>())
        .filter(|&kind| kind == UnitKind::Villager)
        .count()
}
fn managed(w: &GameWorld, steward: EntityId) -> usize {
    w.units()
        .filter(|u| w.steward_controller(u.id) == Some(steward))
        .count()
}
fn two_stewards(world: GameWorld) -> (GameWorld, EntityId, EntityId) {
    let (mut w, a_town_center) = setup_in(world);
    let b_town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(150, 90, 4, 4),
            true,
        )
        .unwrap();
    let a = trained(&mut w, a_town_center);
    w.issue_garrison(PlayerId(0), a, a_town_center).unwrap();
    advance(&mut w, 2);
    let b = trained(&mut w, b_town_center);
    w.issue_garrison(PlayerId(0), b, b_town_center).unwrap();
    advance(&mut w, 2);
    (w, a, b)
}
pub(super) fn settings(weights: [u8; 4], cap: u8, training: bool) -> StewardSettings {
    StewardSettings {
        weights,
        cap,
        training,
    }
}

#[test]
fn settings_command_is_owner_only_and_refuses_bad_values_without_change() {
    let (mut w, _, steward) = active();
    let kept = w.steward_settings(steward).unwrap();
    let hash = w.canonical_hash();
    let good = settings([10, 20, 30, 40], 25, true);
    assert_eq!(
        w.issue_steward_settings(PlayerId(1), steward, good),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_steward_settings(PlayerId(0), EntityId(999_999), good),
        Err(EconomyError::UnknownEntity)
    );
    for bad in [
        settings([10, 20, 30, 40], 101, true),
        settings([0, 0, 0, 0], 25, true),
        settings([101, 0, 0, 0], 25, true),
    ] {
        assert_eq!(
            w.issue_steward_settings(PlayerId(0), steward, bad),
            Err(EconomyError::InvalidStewardSettings)
        );
    }
    assert_eq!(w.steward_settings(steward), Some(kept));
    assert_eq!(w.canonical_hash(), hash, "refusals must not mutate state");
    w.issue_steward_settings(PlayerId(0), steward, good)
        .unwrap();
    assert_eq!(w.steward_settings(steward), Some(good));
    assert_ne!(w.canonical_hash(), hash, "settings are canonical state");
}

pub(super) fn transfer_fixture() -> (GameWorld, EntityId, EntityId, usize) {
    transfer_in(village().0)
}

fn transfer_in(world: GameWorld) -> (GameWorld, EntityId, EntityId, usize) {
    let (mut w, a, b) = two_stewards(world);
    let mut workers = Vec::new();
    for i in 0..4 {
        let farm = w
            .insert_building(
                PlayerId(0),
                BuildingKind::Farm,
                aoe_core::TileRect::from_xywh(96 + 4 * i, 110, 3, 3),
                true,
            )
            .unwrap();
        let worker = w
            .spawn_villager(
                PlayerId(0),
                WorldPosition::from_tile_center(TileCoord::new(99 + 4 * i, 110)).unwrap(),
            )
            .unwrap();
        w.issue_farm(PlayerId(0), worker, farm).unwrap();
        workers.push(worker);
    }
    pass(&mut w);
    assert!(
        workers
            .iter()
            .all(|id| w.steward_controller(*id) == Some(a))
    );
    let before = managed(&w, a);
    w.issue_steward_settings(PlayerId(0), b, settings([45, 30, 15, 10], 1, false))
        .unwrap();
    w.issue_steward_settings(PlayerId(0), a, settings([45, 30, 15, 10], 0, false))
        .unwrap();
    (w, a, b, before)
}

#[test]
fn a_transfer_slot_is_reserved_until_arrival_but_released_on_owner_redirect_or_death() {
    let (mut w, a, b, before) = transfer_fixture();
    let original: Vec<_> = w
        .units()
        .filter(|u| w.steward_controller(u.id) == Some(a))
        .map(|u| u.id)
        .collect();
    pass(&mut w);
    let first = *original
        .iter()
        .find(|id| w.steward_controller(**id).is_none())
        .unwrap();
    pass(&mut w);
    assert_eq!(
        managed(&w, a),
        before - 1,
        "F3: the travelling arrival reserves the only slot"
    );
    assert_eq!(managed(&w, b), 0);
    w.issue_move(
        first,
        WorldPosition::from_tile_center(TileCoord::new(20, 20)).unwrap(),
    )
    .unwrap();
    pass(&mut w);
    assert_eq!(
        managed(&w, a),
        before - 2,
        "an owner redirect cancels the reservation even while moving"
    );
    let second = *original
        .iter()
        .find(|id| **id != first && w.steward_controller(**id).is_none())
        .unwrap();
    w.kill_unit(w.lookup[&second]);
    pass(&mut w);
    assert_eq!(managed(&w, a), before - 3, "a dead arrival frees the slot");
}

#[test]
fn blocked_first_worker_does_not_suppress_later_transfers() {
    let (mut w, a, b, before) = transfer_fixture();
    for y in 0..w.config().height_tiles {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(103, y, 1, 1),
            true,
        )
        .unwrap();
    }
    pass(&mut w);
    assert_eq!(managed(&w, a), before - 1);
    assert!(w.economy.stewards.transfers.to(b).next().is_some());
}

#[test]
fn an_incoming_villager_reserves_the_last_training_place() {
    let (mut w, _, b, _) = transfer_fixture();
    houses(&mut w, 14);
    pass(&mut w);
    assert_eq!(w.economy.stewards.transfers.to(b).count(), 1);
    w.issue_steward_settings(PlayerId(0), b, settings([45, 30, 15, 10], 1, true))
        .unwrap();
    pass(&mut w);
    assert_eq!(w.economy.stewards.transfers.to(b).count(), 1);
    assert_eq!(villager_orders(&w), 0);
    assert_eq!(w.steward_status(b).unwrap().wait, StewardWait::Full);
}

#[test]
fn a_queued_villager_reserves_the_last_transfer_place() {
    let (mut w, a, b, before) = transfer_fixture();
    houses(&mut w, 14);
    let center = w.economy.steward_homes[&b].town_center.unwrap();
    w.issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    pass(&mut w);
    assert_eq!(villager_orders(&w), 1);
    assert_eq!(managed(&w, a), before);
    assert_eq!(w.economy.stewards.transfers.to(b).count(), 0);
}

#[test]
fn a_full_roster_sends_an_idle_unmanaged_resident_to_the_free_place() {
    let (mut w, a, b, before) = transfer_fixture();
    w.issue_steward_settings(
        PlayerId(0),
        a,
        settings([45, 30, 15, 10], before as u8, false),
    )
    .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(102, 106)).unwrap();
    let worker = w.spawn_villager(PlayerId(0), at).unwrap();
    pass(&mut w);
    assert_eq!(managed(&w, a), before);
    assert_eq!(w.economy.stewards.transfers.to(b).next(), Some(worker));
    // Its owner stopped this one: it stays, though more places are free.
    w.issue_steward_settings(PlayerId(0), b, settings([45, 30, 15, 10], 3, false))
        .unwrap();
    let stopped = w.spawn_villager(PlayerId(0), at).unwrap();
    w.issue_stop(PlayerId(0), stopped).unwrap();
    pass(&mut w);
    assert!(!w.economy.stewards.transfers.contains_key(&stopped));
}

/// A, visited first, has one place and could train; next door B is full and
/// has an idle villager without one. The place waits for that villager.
#[test]
fn a_free_place_goes_to_an_unplaced_villager_before_one_is_trained() {
    let (mut w, a, b, before) = transfer_fixture();
    assert!(a < b);
    houses(&mut w, 14);
    let tile = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    w.issue_steward_settings(
        PlayerId(0),
        a,
        settings([45, 30, 15, 10], before as u8, false),
    )
    .unwrap();
    let farm = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(156, 100, 3, 3),
            true,
        )
        .unwrap();
    let farmer = w.spawn_villager(PlayerId(0), tile(159, 100)).unwrap();
    w.issue_farm(PlayerId(0), farmer, farm).unwrap();
    pass(&mut w);
    assert_eq!((managed(&w, a), managed(&w, b)), (before, 1));
    let worker = w.spawn_villager(PlayerId(0), tile(158, 106)).unwrap();
    w.issue_steward_settings(
        PlayerId(0),
        a,
        settings([45, 30, 15, 10], before as u8 + 1, true),
    )
    .unwrap();
    w.steward_track_members();
    assert!(w.steward_place_wanted(PlayerId(0), a));
    pass(&mut w);
    assert_eq!(villager_orders(&w), 0);
    assert_eq!(w.economy.stewards.transfers.to(a).next(), Some(worker));
    assert!(!w.steward_place_wanted(PlayerId(0), a));
}

#[test]
fn reserve_stops_and_releases_a_working_steward_without_reissuing_his_orders() {
    let (mut w, _, steward) = active();
    let p = PlayerId(0);
    w.issue_manager_reserve(p, Some(100)).unwrap();
    super::manager::training_on(&mut w, steward);
    for _ in 0..3 {
        pass(&mut w);
    }
    assert_eq!(villager_orders(&w), 0);
    assert!(w.player_economy(p).unwrap().reserve_refusals() > 0);
    w.issue_manager_reserve(p, Some(0)).unwrap();
    for _ in 0..3 {
        pass(&mut w);
    }
    assert!(villager_orders(&w) > 0);
}
