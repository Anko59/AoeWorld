//! Technologies: the table, the research queue, Loom, Town Watch, the Feudal
//! Age, refunds and determinism.
use super::buildings::{finish, set_stock, stock, villager_at};
use super::*;
use crate::{Age, BuildingKind, EconomyError, Tech};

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
