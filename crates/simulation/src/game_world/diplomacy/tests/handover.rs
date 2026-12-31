use super::{FIRST, SECOND, at, world};
use crate::{BuildingKind, GameWorld, HandoverError, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};

fn building(world: &mut GameWorld, kind: BuildingKind, x: i32, y: i32, side: i32) -> EntityId {
    world
        .insert_building(SECOND, kind, TileRect::from_xywh(x, y, side, side), true)
        .unwrap()
}

fn people(world: &GameWorld, player: PlayerId) -> u32 {
    world.player_economy(player).unwrap().population_used
}

/// Two towns of SECOND: the one at (190, 30) and a second one far south.
#[test]
fn a_domain_passes_with_its_buildings_and_villagers_and_no_other() {
    let mut world = world();
    let seat = world.player_building_ids(SECOND)[0];
    let house = building(&mut world, BuildingKind::House, 200, 40, 2);
    let far_town = building(&mut world, BuildingKind::TownCenter, 190, 200, 4);
    let far_house = building(&mut world, BuildingKind::House, 200, 210, 2);
    let near: Vec<_> = (0..3)
        .map(|n| {
            world
                .spawn_kind(SECOND, UnitKind::Villager, at(188 + n, 40))
                .unwrap()
        })
        .collect();
    let far = world
        .spawn_kind(SECOND, UnitKind::Villager, at(188, 205))
        .unwrap();
    let soldier = world.spawn_militia(SECOND, at(190, 42)).unwrap();
    let (first, second) = (people(&world, FIRST), people(&world, SECOND));

    let mut changed = Vec::new();
    let passed = world.transfer_domain(seat, FIRST, &mut changed).unwrap();

    assert_eq!((passed.buildings, passed.people), (2, 3));
    for id in [seat, house] {
        assert_eq!(world.building(id).unwrap().player, FIRST);
    }
    for id in [far_town, far_house] {
        assert_eq!(world.building(id).unwrap().player, SECOND);
    }
    for &id in &near {
        assert_eq!(world.unit(id).unwrap().player, FIRST);
        assert!(changed.contains(&id));
    }
    for id in [far, soldier] {
        assert_eq!(world.unit(id).unwrap().player, SECOND);
    }
    assert_eq!(people(&world, FIRST), first + 3);
    assert_eq!(people(&world, SECOND), second - 3);
}

#[test]
fn a_seated_steward_goes_with_his_town_and_manages_it_for_the_receiver() {
    let mut world = world();
    let seat = world.player_building_ids(SECOND)[0];
    let steward = world
        .spawn_kind(SECOND, UnitKind::Steward, at(188, 34))
        .unwrap();
    assert!(world.shelter_restored(steward, seat, Default::default()));
    assert_eq!(world.economy.steward_homes[&steward].player, SECOND);
    let before = people(&world, SECOND);

    let passed = world.transfer_domain(seat, FIRST, &mut Vec::new()).unwrap();

    assert_eq!(passed.people, 1);
    let home = &world.economy.steward_homes[&steward];
    assert_eq!((home.player, home.town_center), (FIRST, Some(seat)));
    assert!(world.economy.stewards.active.contains(&steward));
    assert_eq!(people(&world, SECOND), before - 1);
}

#[test]
fn only_a_seat_passes_and_only_to_another_realm() {
    let mut world = world();
    let seat = world.player_building_ids(SECOND)[0];
    let house = building(&mut world, BuildingKind::House, 200, 40, 2);
    let mut hand = |id, to| world.transfer_domain(id, to, &mut Vec::new());
    assert_eq!(hand(house, FIRST), Err(HandoverError::NotASeat));
    assert_eq!(hand(seat, SECOND), Err(HandoverError::NoReceiver));
    assert_eq!(hand(seat, PlayerId(9)), Err(HandoverError::NoReceiver));
}

/// A Castle is a seat of its own: it and what lies nearest to it pass alone.
#[test]
fn a_castle_takes_what_is_nearest_to_it_and_leaves_the_town() {
    let mut world = world();
    let town = world.player_building_ids(SECOND)[0];
    let castle = building(&mut world, BuildingKind::Castle, 190, 120, 4);
    let house = building(&mut world, BuildingKind::House, 190, 128, 2);

    let passed = world
        .transfer_domain(castle, FIRST, &mut Vec::new())
        .unwrap();

    assert_eq!(passed.buildings, 2);
    for (id, owner) in [(castle, FIRST), (house, FIRST), (town, SECOND)] {
        assert_eq!(world.building(id).unwrap().player, owner);
    }
}

#[test]
fn barring_a_short_walk_moves_the_boundary_and_never_takes_the_guard() {
    let mut world = world();
    let town = world.player_building_ids(SECOND)[0];
    let castle = building(&mut world, BuildingKind::Castle, 190, 60, 4);
    let worker = world.spawn_villager(SECOND, at(192, 41)).unwrap();
    let soldier = world.spawn_militia(SECOND, at(189, 62)).unwrap();
    assert!(world.shelter_restored(soldier, castle, Default::default()));
    // The worker is nine tiles from the town and 21 from the Castle.
    // Reaching the town now requires a long detour round the wall.
    for x in 169..214 {
        building(&mut world, BuildingKind::StoneWall, x, 38, 1);
    }
    let mut changed = Vec::new();
    let passed = world.transfer_domain(castle, FIRST, &mut changed).unwrap();
    assert_eq!(passed.people, 1);
    assert_eq!(world.building(town).unwrap().player, SECOND);
    assert_eq!(world.unit(worker).unwrap().player, FIRST);
    assert_eq!(world.unit(soldier).unwrap().player, SECOND);
    assert!(changed.contains(&soldier));
    assert!(world.building(castle).unwrap().garrison.is_empty());
}

#[test]
fn a_capital_cannot_be_given_away_or_pass_with_the_nearest_seat() {
    let mut world = world();
    let town = world.player_building_ids(SECOND)[0];
    let king = world
        .spawn_kind(SECOND, UnitKind::King, at(189, 30))
        .unwrap();
    assert!(world.shelter_restored(king, town, Default::default()));
    assert_eq!(
        world.transfer_domain(town, FIRST, &mut Vec::new()),
        Err(HandoverError::Capital)
    );
    world.issue_ungarrison(SECOND, town, Some(king)).unwrap();
    let palace = building(&mut world, BuildingKind::Wonder, 180, 40, 5);
    assert!(world.shelter_restored(king, palace, Default::default()));
    world.transfer_domain(town, FIRST, &mut Vec::new()).unwrap();
    assert_eq!(world.king(SECOND), Some((king, Some(palace))));
    assert_eq!(world.building(palace).unwrap().player, SECOND);
}

fn sale() -> (GameWorld, EntityId) {
    let mut w = world();
    let seat = w.player_building_ids(SECOND)[0];
    building(&mut w, BuildingKind::TownCenter, 190, 70, 4);
    (w, seat)
}

fn sell(w: &mut GameWorld, seat: EntityId) {
    use aoe_core::{DealAction::*, DealTerms};
    let mut terms = DealTerms::default();
    terms.give.domains.push(seat);
    w.deal_order(SECOND, FIRST, Offer(terms)).unwrap();
    let offer = w.open_deals(FIRST).next().unwrap().id;
    w.deal_order(FIRST, SECOND, Accept { offer }).unwrap();
    assert_eq!(w.building(seat).unwrap().player, FIRST);
}

fn advance(w: &mut GameWorld, ticks: u64) {
    for _ in 0..ticks {
        w.advance();
    }
}

#[test]
fn the_field_keeps_its_crop_and_the_farmer_can_deliver_to_the_new_owner() {
    let (mut w, seat) = sale();
    let farm = building(&mut w, BuildingKind::Farm, 195, 30, 5);
    let farmer = w.spawn_villager(SECOND, at(196, 32)).unwrap();
    w.issue_farm(SECOND, farmer, farm).unwrap();
    advance(&mut w, 80);
    let remaining = w.building(farm).unwrap().food_remaining;
    let ready = w.farm_food_ready(farm, 1);
    sell(&mut w, seat);
    assert_eq!(w.building(farm).unwrap().player, FIRST);
    assert_eq!(w.unit(farmer).unwrap().player, FIRST);
    assert_eq!(w.building(farm).unwrap().food_remaining, remaining);
    assert_eq!(w.farm_food_ready(farm, 1), ready);
    assert!(w.issue_farm(SECOND, farmer, farm).is_err());
    let before = w.player_economy(FIRST).unwrap().stockpile.food;
    w.issue_farm(FIRST, farmer, farm).unwrap();
    advance(&mut w, 1200);
    assert!(w.player_economy(FIRST).unwrap().stockpile.food > before);
}

#[test]
fn a_new_farm_rate_applies_only_after_the_sale_and_matches_a_reload() {
    let (mut w, seat) = sale();
    w.set_tick_hz(10);
    let buyer = PlayerId(2);
    let mut rules = crate::civilisation::CivilisationRules::new(1);
    rules.set_farm_production_factor(11_500);
    w.set_civilisation_rules(buyer, rules).unwrap();
    w.insert_building(
        buyer,
        BuildingKind::TownCenter,
        TileRect::from_xywh(50, 90, 4, 4),
        true,
    )
    .unwrap();
    let farm = building(&mut w, BuildingKind::Farm, 195, 30, 5);
    advance(&mut w, 20);
    w.transfer_domain(seat, buyer, &mut Vec::new()).unwrap();
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    for game in [&mut w, &mut loaded] {
        // 20 ticks at 0.04, then 4 at 0.046. The first piece needs 5 new
        // ticks and the second needs 22 more.
        advance(game, 4);
        assert_eq!(game.farm_food_ready(farm, 1), Some(0));
        game.advance();
        assert_eq!(game.farm_food_ready(farm, 1), Some(1));
        advance(game, 21);
        assert_eq!(game.farm_food_ready(farm, 1), Some(1));
        game.advance();
        assert_eq!(game.farm_food_ready(farm, 1), Some(2));
    }
}

#[test]
fn the_seller_cannot_keep_a_field_reserved_or_keep_building_in_the_sold_town() {
    let (mut w, seat) = sale();
    let farm = building(&mut w, BuildingKind::Farm, 195, 35, 5);
    let site = w
        .insert_building(
            SECOND,
            BuildingKind::House,
            TileRect::from_xywh(188, 38, 2, 2),
            false,
        )
        .unwrap();
    let farmer = w.spawn_villager(SECOND, at(195, 68)).unwrap();
    let builder = w.spawn_villager(SECOND, at(190, 68)).unwrap();
    let local = w.spawn_villager(SECOND, at(195, 40)).unwrap();
    w.issue_farm(SECOND, farmer, farm).unwrap();
    w.issue_construct(SECOND, &[builder], site).unwrap();
    assert!(w.economy.gatherers.contains_key(&farmer));
    assert!(w.economy.builders.contains_key(&builder));
    sell(&mut w, seat);
    for id in [builder, farmer] {
        assert_eq!(w.unit(id).unwrap().player, SECOND);
        assert_eq!(w.movement_failure(id), None);
    }
    assert!(!w.economy.gatherers.contains_key(&farmer));
    assert!(!w.economy.builders.contains_key(&builder));
    w.issue_farm(FIRST, local, farm).unwrap();
    assert!(w.issue_construct(SECOND, &[builder], site).is_err());
}

#[test]
fn planned_and_started_foundations_keep_their_place_and_work_for_the_buyer() {
    let (mut w, seat) = sale();
    let planned = TileRect::from_xywh(200, 40, 2, 2);
    let private = w
        .insert_building(SECOND, BuildingKind::House, planned, false)
        .unwrap();
    let site = w
        .insert_building(
            SECOND,
            BuildingKind::House,
            TileRect::from_xywh(190, 40, 2, 2),
            false,
        )
        .unwrap();
    let worker = w.spawn_villager(SECOND, at(189, 40)).unwrap();
    w.issue_construct(SECOND, &[worker], site).unwrap();
    advance(&mut w, 20);
    let progress = w.building(site).unwrap().work_done;
    assert!(progress > 0 && !w.building(site).unwrap().is_complete());
    assert_eq!(w.planned_at(SECOND, planned.min), Some(private));
    sell(&mut w, seat);
    assert_eq!(w.planned_at(SECOND, planned.min), None);
    assert_eq!(w.planned_at(FIRST, planned.min), Some(private));
    assert_eq!(w.building(site).unwrap().work_done, progress);
    assert_eq!(w.building(site).unwrap().player, FIRST);
    w.issue_construct(FIRST, &[worker], site).unwrap();
    advance(&mut w, 1000);
    assert!(w.building(site).unwrap().is_complete());
}

#[test]
fn training_orders_end_with_the_old_owner_and_release_their_population() {
    let (mut w, seat) = sale();
    for player in [FIRST, SECOND] {
        w.economy.players.get_mut(&player).unwrap().stockpile.food = 200;
    }
    for _ in 0..2 {
        w.issue_train(SECOND, seat, UnitKind::Villager).unwrap();
    }
    advance(&mut w, 20);
    assert_eq!(w.economy.queued_units[&SECOND], 2);
    let before = [FIRST, SECOND].map(|p| people(&w, p));
    sell(&mut w, seat);
    assert!(w.building(seat).unwrap().production_queue.is_empty());
    assert!(w.economy.queued_units.is_empty());
    assert!(!w.economy.active_training.contains(&seat));
    assert!(w.issue_train(SECOND, seat, UnitKind::Villager).is_err());
    w.issue_train(FIRST, seat, UnitKind::Villager).unwrap();
    advance(&mut w, 1200);
    assert_eq!(
        [FIRST, SECOND].map(|p| people(&w, p)),
        [before[0] + 1, before[1]]
    );
    assert!(w.economy.queued_units.is_empty());
}

#[test]
fn a_sheltered_villager_changes_sides_but_the_guard_walks_out() {
    let (mut w, seat) = sale();
    let worker = w.spawn_villager(SECOND, at(189, 30)).unwrap();
    let guard = w.spawn_militia(SECOND, at(189, 31)).unwrap();
    for id in [worker, guard] {
        assert!(w.shelter_restored(id, seat, Default::default()));
    }
    let before = [FIRST, SECOND].map(|p| people(&w, p));
    sell(&mut w, seat);
    let town = w.building(seat).unwrap();
    assert_eq!(town.garrison.len(), 1);
    let inside = town.garrison[0].unit;
    assert_eq!((inside.id, inside.player), (worker, FIRST));
    assert_eq!(w.unit(guard).unwrap().player, SECOND);
    assert_eq!(
        [FIRST, SECOND].map(|p| people(&w, p)),
        [before[0] + 1, before[1] - 1]
    );
    w.issue_ungarrison(FIRST, seat, Some(worker)).unwrap();
    assert_eq!(w.unit(worker).unwrap().player, FIRST);
}

#[test]
fn a_closed_gate_admits_the_new_owner_and_the_wall_still_blocks_both() {
    let (mut w, seat) = sale();
    let gate = w
        .insert_building(
            SECOND,
            BuildingKind::StoneGate,
            TileRect::from_xywh(190, 40, 4, 1),
            true,
        )
        .unwrap();
    let wall = building(&mut w, BuildingKind::StoneWall, 189, 40, 1);
    let tile = at(191, 40).tile_floor();
    assert!(w.gate_admits_owner(SECOND, tile));
    assert!(!w.gate_admits_owner(FIRST, tile));
    sell(&mut w, seat);
    for id in [gate, wall] {
        assert_eq!(w.building(id).unwrap().player, FIRST);
    }
    assert!(!w.tile_passable(at(189, 40).tile_floor()));
    assert!(w.gate_admits_owner(FIRST, tile));
    assert!(!w.gate_admits_owner(SECOND, tile));
    assert!(w.set_gate_locked(SECOND, gate, true).is_err());
    w.set_gate_locked(FIRST, gate, true).unwrap();
    assert!(!w.gate_admits_owner(FIRST, tile));
}

#[test]
fn the_vassal_stays_in_a_sold_castle_and_takes_orders_from_the_buyer() {
    let mut w = world();
    let castle = building(&mut w, BuildingKind::Castle, 200, 60, 4);
    let officer = w.spawn_kind(SECOND, UnitKind::Vassal, at(199, 61)).unwrap();
    w.issue_garrison(SECOND, officer, castle).unwrap();
    advance(&mut w, 5);
    assert!(w.vassal_status(officer).is_some());
    sell(&mut w, castle);
    let settings = crate::VassalSettings::new(60, 40, 50);
    assert!(w.issue_vassal_settings(SECOND, officer, settings).is_err());
    w.issue_vassal_settings(FIRST, officer, settings).unwrap();
}

/// A standing castle can change hands on consecutive blows. Each blow
/// settles on its own tick, even when both realms reuse the same walks.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn repeated_captures_take_the_same_people_on_one_and_six_workers() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                let castle = building(&mut w, BuildingKind::Castle, 110, 120, 4);
                let distant = building(&mut w, BuildingKind::House, 111, 244, 2);
                // Interrupt the straight walk from the Castle to its villager.
                building(&mut w, BuildingKind::StoneWall, 112, 134, 1);
                let worker = w.spawn_villager(SECOND, at(112, 142)).unwrap();
                let attacks = [(FIRST, 42), (SECOND, 180)]
                    .map(|(owner, x)| (w.spawn_militia(owner, at(x, 42)).unwrap(), owner));
                let mut hashes = Vec::new();
                for (i, source) in attacks.into_iter().cycle().take(6).enumerate() {
                    let loser = w.building(castle).unwrap().player;
                    let fall = super::super::capture::Fall::seat(
                        loser,
                        source.1,
                        castle,
                        source.0,
                        TileCoord::new(110, 120),
                    );
                    w.diplomacy.conquests.pending.push(fall);
                    w.advance();
                    assert_eq!(w.counters()["domains_captured"], i as u64 + 1);
                    for id in [castle, distant] {
                        assert_eq!(w.building(id).unwrap().player, source.1);
                    }
                    let person = w.unit(worker).unwrap();
                    assert_eq!((person.player, person.position), (source.1, at(112, 142)));
                    for (soldier, owner) in attacks {
                        assert_eq!(w.unit(soldier).unwrap().player, owner);
                    }
                    hashes.push(w.canonical_hash());
                }
                hashes
            })
    };
    assert_eq!(run(1), run(6));
}
