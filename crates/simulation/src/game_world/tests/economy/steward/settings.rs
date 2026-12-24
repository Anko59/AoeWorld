use super::manager::{active, pass};
use super::*;
use crate::{StewardSettings, StewardWait};
use aoe_map::ResourceKind;

fn town_center(w: &mut GameWorld) {
    w.insert_building(
        PlayerId(0),
        BuildingKind::TownCenter,
        aoe_core::TileRect::from_xywh(110, 70, 4, 4),
        true,
    )
    .unwrap();
}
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
fn settings(weights: [u8; 4], cap: u8, training: bool) -> StewardSettings {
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

#[test]
fn training_is_off_by_default_and_the_toggle_starts_villager_orders() {
    let (mut w, _, steward) = active();
    houses(&mut w, 14);
    town_center(&mut w);
    pass(&mut w);
    assert_eq!(villager_orders(&w), 0);
    assert_eq!(w.steward_status(steward).unwrap().wait, StewardWait::Paused);
    w.issue_steward_settings(PlayerId(0), steward, settings([45, 30, 15, 10], 100, true))
        .unwrap();
    pass(&mut w);
    assert!(villager_orders(&w) > 0);
}

#[test]
fn dismiss_includes_stopped_unmanaged_workers_carrying_a_load() {
    let (mut w, _, steward) = active();
    let others: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    for id in others {
        w.issue_move(
            id,
            WorldPosition::from_tile_center(TileCoord::new(220, 100)).unwrap(),
        )
        .unwrap();
        assert_eq!(w.unit(id).unwrap().task, UnitTask::Moving);
    }
    let worker = w
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(100, 100)).unwrap(),
        )
        .unwrap();
    w.units[w.lookup[&worker]].state.carried = Some(crate::CarriedResource {
        kind: ResourceKind::Wood,
        amount: 10,
    });
    w.issue_stop(PlayerId(0), worker).unwrap();
    assert_eq!(w.unit(worker).unwrap().task, UnitTask::Carrying);
    assert_eq!(w.steward_controller(worker), None);
    let economy = w.player_economy(PlayerId(0)).unwrap();
    w.issue_steward_dismiss(PlayerId(0), steward).unwrap();
    assert_eq!(w.unit(worker).unwrap().hp, 0);
    let after = w.player_economy(PlayerId(0)).unwrap();
    assert_eq!(after.population_used, economy.population_used - 1);
    assert_eq!(
        after.stockpile, economy.stockpile,
        "dismissal does not deposit its load"
    );
}

fn transfer_fixture() -> (GameWorld, EntityId, EntityId, usize) {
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
fn a_destination_slot_stays_reserved_while_the_first_transfer_is_travelling() {
    let (mut w, a, b, before) = transfer_fixture();
    for _ in 0..3 {
        pass(&mut w);
        assert_eq!(managed(&w, b), 0, "fixture: first arrival still travelling");
        assert_eq!(
            managed(&w, a),
            before - 1,
            "one free slot permits only one departure across passes"
        );
    }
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
fn transfer_lookup_does_not_flood_regions() {
    let (mut w, a, b, _) = transfer_fixture();
    // Force a detour across multiple region chunks.
    for y in 0..100 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(50, y, 1, 1),
            true,
        )
        .unwrap();
    }
    let before = w.region_stats();
    let at = WorldPosition::from_tile_center(TileCoord::new(10, 10)).unwrap();
    let destination = w.steward_with_room(PlayerId(0), a, at, &Default::default(), None);
    assert_eq!(destination.map(|(id, _)| id), Some(b));
    assert_eq!(w.region_stats().searched, before.searched);
    assert_eq!(w.region_stats().proof_floods, before.proof_floods);
}

#[test]
fn cold_steward_transfer_stays_local() {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    world
        .initialize_village(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    let (mut w, a, b, before) = transfer_in(world);
    // Farm orders during setup may already have populated navigation.
    w.regions = Default::default();
    assert_eq!(w.region_stats().builds, 0);
    pass(&mut w);
    assert_eq!(managed(&w, a), before - 1);
    assert!(w.economy.stewards.transfers.to(b).next().is_some());
    let stats = w.region_stats();
    assert_eq!(
        stats.builds, 0,
        "clear walk should label no chunks: {stats:?}"
    );
    assert_eq!(stats.global_rebuilds, 0, "{stats:?}");
    assert!(stats.searched <= 8, "{stats:?}");
}

#[test]
fn a_steward_counts_the_wood_old_buildings_cost_as_spent() {
    let (mut w, town_center, steward) = active();
    let settings = StewardSettings {
        weights: [50, 50, 0, 0],
        ..w.steward_settings(steward).unwrap()
    };
    w.issue_steward_settings(PlayerId(0), steward, settings)
        .unwrap();
    super::super::buildings::set_stock(&mut w, 100, 101, 0, 0);
    let ids: Vec<_> = w.buildings().map(|b| b.id).collect();
    for id in ids {
        w.upkeep_starts_at(id, u64::MAX);
    }
    assert_eq!(
        w.steward_favoured_resource(steward),
        Some(ResourceKind::Food)
    );
    w.upkeep_starts_at(town_center, 0);
    assert_eq!(
        w.steward_favoured_resource(steward),
        Some(ResourceKind::Wood)
    );
}
