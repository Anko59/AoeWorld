//! Technologies: the table, the research queue, Loom, Town Watch, the Feudal
//! Age, refunds and determinism.
use super::buildings::{finish, set_stock, stock, villager_at};
use super::*;
use crate::{Age, BuildingKind, DamageKind, EconomyError, Tech, UnitKind, damage_dealt};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn feudal(world: &mut GameWorld) {
    let p = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Feudal;
    p.researched |= Tech::FeudalAge.bit();
}

fn rich(world: &mut GameWorld) {
    set_stock(world, 1000, 1000, 1000, 1000);
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .population_cap = 50;
}

/// Build and finish a building of `kind` with its top-left tile at `origin`.
fn built(world: &mut GameWorld, kind: BuildingKind, origin: TileCoord) -> EntityId {
    let worker = villager_at(world, origin.x - 1, origin.y);
    let id = world
        .issue_build(PlayerId(0), &[worker], kind, origin, false)
        .unwrap();
    finish(world, id, 4000);
    id
}

fn run_ticks(world: &mut GameWorld, seconds: u32) {
    advance(world, seconds * world.config().tick_hz);
}

fn research(world: &mut GameWorld, center: EntityId, tech: Tech) -> Result<(), EconomyError> {
    world.issue_research(PlayerId(0), center, tech)
}

#[test]
fn loom_raises_hit_points_and_armour_of_existing_damaged_and_new_villagers() {
    let (mut world, scout, center) = village();
    let healthy = villager_at(&mut world, 70, 70);
    let hurt = villager_at(&mut world, 71, 70);
    world.units[world.lookup[&hurt]].state.hp = 10;
    assert_eq!(world.unit_armour(healthy), Some((0, 0)));
    set_stock(&mut world, 0, 0, 50, 0);
    research(&mut world, center, Tech::Loom).unwrap();
    assert_eq!(stock(&world), (0, 0, 0, 0), "paid when queued");
    run_ticks(&mut world, 24);
    assert_eq!(world.unit(healthy).unwrap().max_hp, 25, "not yet");
    run_ticks(&mut world, 1);
    assert!(world.has_researched(PlayerId(0), Tech::Loom));
    let (healthy_now, hurt_now) = (world.unit(healthy).unwrap(), world.unit(hurt).unwrap());
    assert_eq!((healthy_now.hp, healthy_now.max_hp), (40, 40));
    // The damage already taken (15) is kept.
    assert_eq!((hurt_now.hp, hurt_now.max_hp), (25, 40));
    assert_eq!(world.unit_armour(healthy), Some((1, 2)));
    let fresh = villager_at(&mut world, 72, 70);
    let fresh = world.unit(fresh).unwrap();
    assert_eq!((fresh.hp, fresh.max_hp), (40, 40));
    // A militia hit (attack 4, melee) now does 3 instead of 4.
    let (melee, pierce) = world.unit_armour(fresh.id).unwrap();
    assert_eq!(damage_dealt(4, DamageKind::Melee, melee, pierce), 3);
    // Only villagers gain from it.
    let scout = world.unit(scout).unwrap();
    assert_eq!((scout.kind, scout.max_hp), (UnitKind::Scout, 45));
    assert_eq!(world.unit_armour(scout.id), Some((0, 2)));
}

#[test]
fn research_without_the_resources_is_refused_and_changes_nothing() {
    let (mut world, _, center) = village();
    feudal(&mut world);
    set_stock(&mut world, 74, 500, 49, 0);
    let before = world.canonical_hash();
    for tech in [Tech::Loom, Tech::TownWatch] {
        assert_eq!(
            research(&mut world, center, tech),
            Err(EconomyError::InsufficientResources)
        );
    }
    assert_eq!(world.canonical_hash(), before);
    assert!(world.building(center).unwrap().production_queue.is_empty());
    set_stock(&mut world, 75, 0, 50, 0);
    research(&mut world, center, Tech::Loom).unwrap();
    research(&mut world, center, Tech::TownWatch).unwrap();
    assert_eq!(
        world
            .building(center)
            .unwrap()
            .queued_technologies()
            .collect::<Vec<_>>(),
        [Tech::Loom, Tech::TownWatch]
    );
}

#[test]
fn town_watch_adds_four_to_the_line_of_sight_of_every_building() {
    let (mut world, _, center) = village();
    feudal(&mut world);
    rich(&mut world);
    let house = built(&mut world, BuildingKind::House, at(80, 80));
    assert_eq!(world.building(center).unwrap().los, 8);
    set_stock(&mut world, 75, 0, 0, 0);
    research(&mut world, center, Tech::TownWatch).unwrap();
    run_ticks(&mut world, 25);
    assert_eq!(stock(&world).0, 0);
    assert_eq!(world.building(center).unwrap().los, 12);
    assert_eq!(
        world.building(house).unwrap().los,
        BuildingKind::House.rules().los + 4
    );
    set_stock(&mut world, 0, 100, 0, 10);
    let later = built(&mut world, BuildingKind::Outpost, at(90, 90));
    assert_eq!(
        world.building(later).unwrap().los,
        BuildingKind::Outpost.rules().los + 4
    );
}

#[test]
fn feudal_age_needs_two_building_types_and_sets_the_age() {
    let (mut world, _, center) = village();
    rich(&mut world);
    assert_eq!(
        research(&mut world, center, Tech::FeudalAge),
        Err(EconomyError::TechRequirementMissing)
    );
    // Houses, walls and outposts do not count.
    built(&mut world, BuildingKind::House, at(80, 80));
    built(&mut world, BuildingKind::Outpost, at(90, 90));
    built(&mut world, BuildingKind::House, at(84, 80));
    assert_eq!(
        research(&mut world, center, Tech::FeudalAge),
        Err(EconomyError::TechRequirementMissing)
    );
    // One type, however many of it.
    built(&mut world, BuildingKind::LumberCamp, at(100, 100));
    built(&mut world, BuildingKind::LumberCamp, at(104, 100));
    let refused = world.canonical_hash();
    assert_eq!(
        research(&mut world, center, Tech::FeudalAge),
        Err(EconomyError::TechRequirementMissing)
    );
    assert_eq!(world.canonical_hash(), refused, "a refusal changes nothing");
    assert_eq!(world.player_economy(PlayerId(0)).unwrap().age, Age::Dark);
    built(&mut world, BuildingKind::Mill, at(110, 100));
    let food = stock(&world).0;
    research(&mut world, center, Tech::FeudalAge).unwrap();
    assert_eq!(stock(&world).0, food - 500);
    run_ticks(&mut world, 129);
    assert_eq!(world.player_economy(PlayerId(0)).unwrap().age, Age::Dark);
    run_ticks(&mut world, 1);
    assert_eq!(world.player_economy(PlayerId(0)).unwrap().age, Age::Feudal);
    assert!(world.has_researched(PlayerId(0), Tech::FeudalAge));
    assert_eq!(
        research(&mut world, center, Tech::FeudalAge),
        Err(EconomyError::AlreadyResearched)
    );
}

#[test]
fn cancelling_research_refunds_the_whole_cost_and_frees_the_queue() {
    let (mut world, _, center) = village();
    set_stock(&mut world, 75, 0, 50, 0);
    research(&mut world, center, Tech::Loom).unwrap();
    run_ticks(&mut world, 10);
    world
        .cancel_production_head_for_test(PlayerId(0), center)
        .unwrap();
    assert_eq!(stock(&world), (75, 0, 50, 0));
    assert!(world.building(center).unwrap().production_queue.is_empty());
    // Cancelling an idle building cannot create resources.
    world
        .cancel_production_head_for_test(PlayerId(0), center)
        .unwrap();
    assert_eq!(stock(&world), (75, 0, 50, 0));
    assert_eq!(
        world.cancel_production_head_for_test(PlayerId(1), center),
        Err(EconomyError::NotOwner)
    );
    run_ticks(&mut world, 30);
    assert!(!world.has_researched(PlayerId(0), Tech::Loom));
    research(&mut world, center, Tech::Loom).unwrap();
}

#[test]
fn a_technology_is_researched_once_per_player() {
    let (mut world, _, center) = village();
    feudal(&mut world);
    rich(&mut world);
    let second = world.place_town_center(PlayerId(0), at(120, 60)).unwrap();
    research(&mut world, center, Tech::Loom).unwrap();
    // The other Town Center may not research the same technology meanwhile.
    assert_eq!(
        research(&mut world, second, Tech::Loom),
        Err(EconomyError::ResearchBusy)
    );
    research(&mut world, second, Tech::TownWatch).unwrap();
    run_ticks(&mut world, 25);
    assert_eq!(
        research(&mut world, center, Tech::Loom),
        Err(EconomyError::AlreadyResearched)
    );
    assert_eq!(
        research(&mut world, second, Tech::Loom),
        Err(EconomyError::AlreadyResearched)
    );
    // A different technology can be queued behind a unit.
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    research(&mut world, center, Tech::Wheelbarrow).unwrap();
    assert_eq!(
        world.building(center).unwrap().queued_technologies().next(),
        Some(Tech::Wheelbarrow)
    );
}

#[test]
fn research_replays_deterministically() {
    let run = || {
        let (mut world, _, center) = village();
        rich(&mut world);
        feudal(&mut world);
        let hurt = villager_at(&mut world, 70, 70);
        world.units[world.lookup[&hurt]].state.hp = 7;
        research(&mut world, center, Tech::Loom).unwrap();
        run_ticks(&mut world, 12);
        world
            .cancel_production_head_for_test(PlayerId(0), center)
            .unwrap();
        research(&mut world, center, Tech::Loom).unwrap();
        run_ticks(&mut world, 26);
        research(&mut world, center, Tech::TownWatch).unwrap();
        run_ticks(&mut world, 26);
        world.canonical_hash()
    };
    assert_eq!(run(), run());
    let (mut idle, _, _) = village();
    rich(&mut idle);
    run_ticks(&mut idle, 64);
    assert_ne!(run(), idle.canonical_hash());
}

/// A Town Center for `player` at `(x, y)`; `village()` seats player 0 near (64, 64).
fn town_center_for(world: &mut GameWorld, player: u16, x: i32, y: i32) {
    world
        .insert_building(
            PlayerId(player),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(x, y, 4, 4),
            true,
        )
        .unwrap();
}

/// Players 1 to 10 with a Town Center each, player `i` at distance `i` along y = 100.
fn ten_neighbours(world: &mut GameWorld) {
    for i in 1..=10_u16 {
        town_center_for(world, i, 100 + 10 * i32::from(i), 100);
    }
    world.refresh_diffusion();
}

/// Gives Loom without a research event, so the table is refreshed by hand.
fn give_loom(world: &mut GameWorld, player: u16) {
    let state = world.economy.players.get_mut(&PlayerId(player)).unwrap();
    state.researched |= Tech::Loom.bit();
    world.economy.diffusion.discounts_dirty = true;
    world.refresh_diffusion();
}

#[test]
fn the_table_is_recomputed_only_when_a_research_or_a_town_center_changes() {
    let (mut world, _, _) = village();
    ten_neighbours(&mut world);
    let neighbours = world.economy.diffusion.neighbour_recomputes;
    let discounts = world.economy.diffusion.discount_recomputes;
    assert!(world.research_diffusion_discounts(PlayerId(0)).is_empty());
    assert!(world.research_diffusion_discounts(PlayerId(0)).is_empty());
    run_ticks(&mut world, 2);
    assert_eq!(world.economy.diffusion.neighbour_recomputes, neighbours);
    assert_eq!(world.economy.diffusion.discount_recomputes, discounts);
    // A research completion rebuilds the discounts only: neighbours are unchanged.
    world.complete_research(PlayerId(1), Tech::Loom, &mut Vec::new());
    run_ticks(&mut world, 1);
    assert_eq!(world.economy.diffusion.neighbour_recomputes, neighbours);
    assert_eq!(world.economy.diffusion.discount_recomputes, discounts + 1);
    assert_eq!(
        world.research_diffusion_discounts(PlayerId(0)),
        vec![(Tech::Loom, 6)]
    );
    // A Town Center event rebuilds both the neighbours and the discounts.
    town_center_for(&mut world, 11, 240, 240);
    run_ticks(&mut world, 1);
    assert_eq!(world.economy.diffusion.neighbour_recomputes, neighbours + 1);
    assert_eq!(world.economy.diffusion.discount_recomputes, discounts + 2);
}

#[test]
fn a_town_center_foundation_is_not_a_position_for_its_owner_or_its_neighbours() {
    let (mut world, _, _) = village();
    // Player 1 has only a foundation nearer than player 2's complete Town Center.
    world
        .insert_building(
            PlayerId(1),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(120, 100, 4, 4),
            false,
        )
        .unwrap();
    town_center_for(&mut world, 2, 160, 100);
    give_loom(&mut world, 1);
    give_loom(&mut world, 2);
    assert_eq!(world.nearest_town_players(PlayerId(0)), &[PlayerId(2)]);
    assert_eq!(world.research_diffusion_percent(PlayerId(0), Tech::Loom), 6);
    assert!(world.research_diffusion_discounts(PlayerId(1)).is_empty());
}

#[test]
fn five_of_the_ten_nearest_players_with_a_tech_make_it_cost_seventy_percent() {
    let (mut world, _, center) = village();
    ten_neighbours(&mut world);
    for player in 1..=5 {
        give_loom(&mut world, player);
    }
    assert_eq!(
        world.research_diffusion_percent(PlayerId(0), Tech::Loom),
        30
    );
    assert_eq!(
        world.research_diffusion_discounts(PlayerId(0)),
        vec![(Tech::Loom, 30)]
    );
    // Loom costs 50 gold; 30% off leaves 35, and 34 is not enough.
    set_stock(&mut world, 0, 0, 34, 0);
    assert_eq!(
        research(&mut world, center, Tech::Loom),
        Err(EconomyError::InsufficientResources)
    );
    set_stock(&mut world, 0, 0, 35, 0);
    research(&mut world, center, Tech::Loom).unwrap();
    assert_eq!(stock(&world), (0, 0, 0, 0));
    assert_eq!(world.diffused_research_discounts(), 1);
}

#[test]
fn nobody_having_the_tech_leaves_the_full_price() {
    let (mut world, _, center) = village();
    ten_neighbours(&mut world);
    assert_eq!(world.research_diffusion_percent(PlayerId(0), Tech::Loom), 0);
    assert!(world.research_diffusion_discounts(PlayerId(0)).is_empty());
    set_stock(&mut world, 0, 0, 49, 0);
    assert!(research(&mut world, center, Tech::Loom).is_err());
    set_stock(&mut world, 0, 0, 50, 0);
    research(&mut world, center, Tech::Loom).unwrap();
    assert_eq!(stock(&world), (0, 0, 0, 0));
    assert_eq!(world.diffused_research_discounts(), 0);
}

#[test]
fn a_player_beyond_the_ten_nearest_does_not_count() {
    let (mut world, _, center) = village();
    ten_neighbours(&mut world);
    // Player 11 is far beyond the ten and is the only one with the tech.
    town_center_for(&mut world, 11, 240, 240);
    give_loom(&mut world, 11);
    assert_eq!(world.nearest_town_players(PlayerId(0)).len(), 10);
    assert_eq!(world.research_diffusion_percent(PlayerId(0), Tech::Loom), 0);
    set_stock(&mut world, 0, 0, 50, 0);
    research(&mut world, center, Tech::Loom).unwrap();
    assert_eq!(stock(&world), (0, 0, 0, 0));
}

#[test]
fn the_nearest_players_are_taken_nearest_first_and_only_players_with_a_town_center_count() {
    let (mut world, _, _) = village();
    ten_neighbours(&mut world);
    let expected: Vec<PlayerId> = (1..=10).map(PlayerId).collect();
    assert_eq!(world.nearest_town_players(PlayerId(0)), expected);
    // A player with no Town Center of its own has no first Town Center to
    // measure from, so it gets no discount at all.
    let (mut lone, _, _) = village();
    lone.refresh_diffusion();
    assert!(lone.nearest_town_players(PlayerId(9)).is_empty());
}

#[test]
fn diffused_prices_round_each_resource_down() {
    let base = crate::Stockpile {
        food: 75,
        wood: 0,
        gold: 50,
        stone: 3,
    };
    let price = crate::diffused_price(base, 30);
    assert_eq!(
        (price.food, price.wood, price.gold, price.stone),
        (52, 0, 35, 2)
    );
    assert_eq!(crate::diffused_price(base, 0), base);
}
