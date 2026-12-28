use super::*;

#[test]
fn a_blocked_front_exit_uses_the_next_nearest_front_tile() {
    let (mut world, _, center) = village();
    let rect = world.building(center).unwrap().footprint;
    world
        .spawn_unit(
            PlayerId(1),
            WorldPosition::from_tile_center(rect.max).unwrap(),
        )
        .unwrap();
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 500);
    let tile = world
        .units()
        .max_by_key(|u| u.id)
        .unwrap()
        .position
        .tile_floor();
    assert!(
        tile == TileCoord::new(rect.max.x - 1, rect.max.y)
            || tile == TileCoord::new(rect.max.x, rect.max.y - 1),
        "{tile:?}"
    );
}

#[test]
fn training_charges_food_on_acceptance_completes_at_twenty_five_seconds() {
    let (mut world, _, center) = village();
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().stockpile.food,
        150
    );
    assert_eq!(world.building(center).unwrap().production_queue.len(), 1);
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_used,
        4
    );
    advance(&mut world, 499);
    assert_eq!(world.unit_count(), 4);
    assert_eq!(
        world.building(center).unwrap().production_queue[0].progress_ticks,
        499
    );
    world.advance();
    assert_eq!(world.unit_count(), 5);
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_used,
        5
    );
    assert!(world.building(center).unwrap().production_queue.is_empty());
    let new_unit = world.units().max_by_key(|unit| unit.id).unwrap();
    assert_eq!(new_unit.kind, UnitKind::Villager);
    assert!(world.tile_passable(new_unit.position.tile_floor()));
    assert_ne!(new_unit.id, center);
    assert!(
        world
            .units()
            .filter(|unit| unit.position == new_unit.position)
            .count()
            == 1
    );
}

#[test]
fn queued_training_finishes_and_refusals_are_atomic_and_typed() {
    let (mut world, _, center) = village();
    let before = world.canonical_hash();
    for (player, building, kind, expected) in [
        (
            PlayerId(1),
            center,
            UnitKind::Villager,
            EconomyError::NotOwner,
        ),
        (
            PlayerId(0),
            EntityId(u32::MAX),
            UnitKind::Villager,
            EconomyError::UnknownEntity,
        ),
        (
            PlayerId(0),
            center,
            UnitKind::Scout,
            EconomyError::WrongUnitKind,
        ),
    ] {
        assert_eq!(world.issue_train(player, building, kind), Err(expected));
        assert_eq!(world.canonical_hash(), before);
    }
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 1000);
    assert_eq!(world.unit_count(), 5);
    assert_eq!(
        world.building(center).unwrap().production_queue[0].progress_ticks,
        0
    );
    world
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(20, 20, 2, 2),
            true,
        )
        .unwrap();
    advance(&mut world, 500);
    assert_eq!(world.unit_count(), 6);
    assert!(world.building(center).unwrap().production_queue.is_empty());
}

#[test]
fn food_queue_and_serial_training_limits_use_one_rules_table() {
    let (mut world, _, center) = village();
    let player = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    player.population_cap = 20;
    player.stockpile.food = 800;
    for _ in 0..15 {
        world
            .issue_train(PlayerId(0), center, UnitKind::Villager)
            .unwrap();
    }
    assert_eq!(VILLAGE_RULES.production_queue_limit, 15);
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_train(PlayerId(0), center, UnitKind::Villager),
        Err(EconomyError::TrainingQueueFull)
    );
    assert_eq!(world.canonical_hash(), before);
    advance(&mut world, 500);
    assert_eq!(world.unit_count(), 5);
    assert_eq!(world.building(center).unwrap().production_queue.len(), 14);
    assert_eq!(
        world.building(center).unwrap().production_queue[0].progress_ticks,
        0
    );
    advance(&mut world, 7000);
    assert_eq!(world.unit_count(), 19);
    assert!(world.building(center).unwrap().production_queue.is_empty());
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().stockpile.food,
        50 - 18 // Six game minutes of upkeep for the starting Scout (3 food a minute).
    );
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = 49;
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_train(PlayerId(0), center, UnitKind::Villager),
        Err(EconomyError::InsufficientFood)
    );
    assert_eq!(world.canonical_hash(), before);
}

#[test]
fn rally_trained_unit_walks_to_ground_and_changes_the_replay_state() {
    let (mut world, _, center) = village();
    let target = WorldPosition::from_tile_center(TileCoord::new(72, 68)).unwrap();
    let before = world.canonical_hash();
    world
        .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Ground(target))
        .unwrap();
    assert_ne!(before, world.canonical_hash());
    let accepted = world.canonical_hash();
    assert_eq!(
        world.issue_set_rally(PlayerId(1), center, crate::RallyTarget::Ground(target)),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(accepted, world.canonical_hash());
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 1000);
    let trained = world.units().max_by_key(|u| u.id).unwrap();
    assert_eq!(trained.position, target);
    assert_eq!(
        world
            .building(center)
            .unwrap()
            .rally_point
            .unwrap()
            .position,
        target
    );
}

#[test]
fn rally_to_an_exhausted_node_assigns_new_villagers_the_nearest_same_kind() {
    for kind in [ResourceKind::Wood, ResourceKind::Food, ResourceKind::Stone] {
        let (package, pages, water) = fixture::flat_fixture(false);
        let mut world =
            GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
        world
            .initialize_village(PlayerId(0), TileCoord::new(64, 64))
            .unwrap();
        let center = world.buildings().next().unwrap().id;
        let old = world
            .starting_resources()
            .into_iter()
            .find(|n| n.kind == kind)
            .unwrap();
        world.set_fog_disabled(true);
        world
            .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Resource(old.id))
            .unwrap();
        let Terrain::Map { generator, overlay } = &mut world.terrain else {
            unreachable!()
        };
        overlay
            .deplete(generator, old.id, old.initial_amount)
            .unwrap();
        let next = world
            .nearest_resource(old.tile, kind, 10, Some(old.id))
            .unwrap();
        world
            .issue_train(PlayerId(0), center, UnitKind::Villager)
            .unwrap();
        advance(&mut world, 500);
        let trained = world.units().max_by_key(|u| u.id).unwrap().id;
        assert_eq!(world.gather_target(trained), Some(next.id), "{kind:?}");
        advance(&mut world, 1000);
        assert!(
            world.resource_remaining(next.id).unwrap() < next.initial_amount,
            "{kind:?}"
        );
    }
}

#[test]
fn rally_rejects_invalid_targets_atomically() {
    let (mut world, _, center) = village();
    let before = world.canonical_hash();
    for target in [
        crate::RallyTarget::Ground(WorldPosition::new(-1, 0)),
        crate::RallyTarget::Resource(u64::MAX),
        crate::RallyTarget::Building(EntityId(u32::MAX)),
        crate::RallyTarget::Animal(EntityId(u32::MAX)),
    ] {
        assert!(world.issue_set_rally(PlayerId(0), center, target).is_err());
        assert_eq!(world.canonical_hash(), before);
    }
}

mod army;
mod camp_rally;
mod farm_rally;
mod farm_shelter;
mod housing_cap;
mod mixed;
mod population;
mod queues;
pub(super) mod spent_rally;
mod timers;

#[test]
fn roster_links_every_queue_to_the_combat_row_for_its_wire_code() {
    for kind in UnitKind::ALL {
        let row = crate::UNIT_COMBAT[kind as usize];
        assert_eq!(row.kind, kind);
        let mut producers = Vec::new();
        for building in crate::BUILDING_RULES {
            let queue: &[UnitKind] = {
                let producer = building.kind;
                aoe_core::unit_roster!(queue producer)
            };
            assert_eq!(building.trainable, queue, "{:?}", building.kind);
            if queue.contains(&kind) {
                producers.push(building.kind);
            }
        }
        let count = match kind {
            UnitKind::Governor => 2,
            UnitKind::Captain
            | UnitKind::Merchant
            | UnitKind::King
            | UnitKind::Pioneer
            | UnitKind::TrebuchetUnpacked => 0,
            _ => 1,
        };
        assert_eq!(producers.len(), count, "{kind:?}");
        if count > 0 {
            assert!(row.training.unwrap().seconds > 0, "{kind:?}");
        }
    }
}

#[test]
fn queued_population_counts_units_behind_research_until_cancelled_or_lost() {
    let (mut world, _, center) = village();
    let owner = PlayerId(0);
    super::buildings::set_stock(&mut world, 1000, 1000, 1000, 1000);
    world
        .issue_research(owner, center, crate::Tech::Loom)
        .unwrap();
    assert!(world.economy.queued_units.is_empty());
    for n in 1..=7 {
        world
            .issue_train(owner, center, UnitKind::Villager)
            .unwrap();
        assert_eq!(world.economy.queued_units[&owner], n);
        world.assert_queued_population();
    }
    let queue = world
        .building(center)
        .unwrap()
        .into_owned()
        .production_queue;
    world
        .issue_cancel_production(owner, center, queue[1].id, true)
        .unwrap();
    assert_eq!(world.economy.queued_units[&owner], 2);
    world.assert_queued_population();
    world
        .issue_cancel_production(owner, center, queue[0].id, false)
        .unwrap();
    assert_eq!(world.economy.queued_units[&owner], 2);
    world.assert_queued_population();
    world.remove_building(center);
    assert!(world.economy.queued_units.is_empty());
    world.assert_queued_population();
}

impl GameWorld {
    pub(in crate::game_world::tests) fn assert_queued_population(&self) {
        let mut counted = std::collections::BTreeMap::new();
        for building in self.economy.buildings.values() {
            let units = building.queued_units().count();
            if units > 0 {
                *counted.entry(building.player).or_insert(0_usize) += units;
            }
        }
        assert_eq!(self.economy.queued_units, counted);
    }
}

#[test]
fn conquest_cancels_the_losing_queue_and_preserves_the_winners() {
    let (mut world, _, center) = village();
    let (loser, winner) = (PlayerId(0), PlayerId(1));
    world
        .initialize_village(winner, TileCoord::new(192, 192))
        .unwrap();
    let other = world
        .player_buildings_of(winner, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    for (owner, site) in [(loser, center), (winner, other)] {
        world.issue_train(owner, site, UnitKind::Villager).unwrap();
    }
    world.assert_queued_population();
    world.transfer_conquered_buildings(loser, winner);
    world.assert_queued_population();
    assert_eq!(world.building(center).unwrap().player, winner);
    assert!(world.building(center).unwrap().production_queue.is_empty());
    assert_eq!(world.economy.queued_units[&winner], 1);
    assert!(!world.economy.queued_units.contains_key(&loser));
}
