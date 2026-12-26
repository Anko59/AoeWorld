use super::manager::{active, pass};
mod wood;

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

/// B has the free place but no work: whoever came would only be sent on.
#[test]
fn a_free_place_without_work_calls_no_one() {
    let (mut w, a, b, before) = transfer_fixture();
    w.issue_steward_settings(
        PlayerId(0),
        a,
        settings([45, 30, 15, 10], before as u8, false),
    )
    .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(102, 106)).unwrap();
    let worker = w.spawn_villager(PlayerId(0), at).unwrap();
    w.steward_track_members();
    assert!(w.steward_place_wanted(PlayerId(0), b));
    // No room for a Farm alone does not turn anybody away: B has wood to cut.
    w.economy.steward_homes.get_mut(&b).unwrap().farms_full = Some(0);
    assert!(w.steward_place_wanted(PlayerId(0), b));
    let at = w.economy.steward_homes[&b].center.tile_floor();
    let at = WorldPosition::from_tile_center(TileCoord::new(at.x + 6, at.y)).unwrap();
    let idle = w.spawn_villager(PlayerId(0), at).unwrap();
    w.steward_track_members();
    w.steward_note_search_in_vain(b, idle);
    // Visited first, B would find that one a job.
    w.economy.steward_homes.get_mut(&b).unwrap().visit_by = u64::MAX;
    assert!(!w.steward_place_wanted(PlayerId(0), b));
    pass(&mut w);
    assert!(!w.economy.stewards.transfers.contains_key(&worker));
}

/// Two radii apart the domains no longer touch: nobody is called across the map.
#[test]
fn a_free_place_beyond_the_next_domain_waits_for_no_one() {
    let (mut w, a, b, before) = transfer_fixture();
    w.issue_steward_settings(
        PlayerId(0),
        a,
        settings([45, 30, 15, 10], before as u8, false),
    )
    .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(102, 106)).unwrap();
    w.spawn_villager(PlayerId(0), at).unwrap();
    w.steward_track_members();
    assert!(w.steward_place_wanted(PlayerId(0), b));
    let far = WorldPosition::from_tile_center(TileCoord::new(92, 293)).unwrap();
    w.economy.steward_homes.get_mut(&b).unwrap().center = far;
    assert!(!w.steward_place_wanted(PlayerId(0), b));
}

/// Without wood for a Farm the villagers here find no work, and no other is
/// trained to stand beside them. With wood they wait only for the first Mill
/// and Farms: then training goes on, whoever may still be walled in.
#[test]
fn nobody_is_trained_while_a_villager_here_finds_no_work() {
    let trains = |wood: u32, walled: bool| {
        let (mut w, _, steward) = active();
        houses(&mut w, 14);
        let owner = PlayerId(0);
        w.economy.players.get_mut(&owner).unwrap().stockpile.wood = wood;
        let at = TileCoord::new(104, 104);
        let worker = w
            .spawn_villager(owner, WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
        for (x, y) in (-1..2).flat_map(|x| (-1..2).map(move |y| (x, y))) {
            if walled && (x, y) != (0, 0) {
                let wall = aoe_core::TileRect::from_xywh(at.x + x, at.y + y, 1, 1);
                w.insert_building(owner, BuildingKind::PalisadeWall, wall, true)
                    .unwrap();
            }
        }
        for _ in 0..6 {
            pass(&mut w);
        }
        super::manager::training_on(&mut w, steward);
        let trained = (0..40).any(|_| {
            pass(&mut w);
            villager_orders(&w) > 0
        });
        let villagers: Vec<_> = w
            .units()
            .filter(|u| u.kind == UnitKind::Villager)
            .map(|u| (u.id, u.task, u.position.tile_floor()))
            .collect();
        let wait = w.steward_status(steward).unwrap().wait;
        let idle = w.steward_found_no_work(worker);
        (
            trained,
            format!("{wait:?}, {worker:?} idle {idle}, {villagers:?}"),
        )
    };
    let runs = [(0, false), (10_000, false), (10_000, true)].map(|(w, x)| trains(w, x));
    let trained = [&runs[0], &runs[1], &runs[2]].map(|run| run.0);
    assert_eq!(trained, [false, true, true], "{runs:#?}");
}
