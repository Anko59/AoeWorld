//! The building rules table, placement, refunds, population, drop-off, barracks
//! and the outpost.
use super::*;

mod engineer;
mod finalization;
use crate::ConstructionState;

pub(super) fn set_stock(world: &mut GameWorld, food: u32, wood: u32, gold: u32, stone: u32) {
    let stock = &mut world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile;
    (stock.food, stock.wood, stock.gold, stock.stone) = (food, wood, gold, stone);
}
pub(super) fn stock(world: &GameWorld) -> (u32, u32, u32, u32) {
    let s = world.player_economy(PlayerId(0)).unwrap().stockpile;
    (s.food, s.wood, s.gold, s.stone)
}
pub(super) fn villager_at(world: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let at = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world.spawn_villager(PlayerId(0), at).unwrap()
}
/// A villager against the west wall of a site whose first column is `x`: at work from the first tick.
pub(super) fn villager_beside(world: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let mut at = WorldPosition::from_tile_center(TileCoord::new(x - 1, y)).unwrap();
    at.x = x * aoe_core::FIXED_SUBUNITS_PER_TILE - UnitKind::Villager.collision_radius() - 8;
    world.spawn_villager(PlayerId(0), at).unwrap()
}
/// Advance until `id` is complete, returning the ticks it took.
pub(super) fn finish(world: &mut GameWorld, id: EntityId, limit: u32) -> u32 {
    for tick in 1..=limit {
        world.advance();
        if world.building(id).is_some_and(|b| b.is_complete()) {
            return tick;
        }
    }
    panic!("building {id:?} not complete after {limit} ticks");
}
fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

#[test]
fn each_camp_accepts_only_its_resources_and_the_center_everything() {
    use BuildingKind::*;
    use ResourceKind::*;
    for (kind, accepted) in [
        (TownCenter, vec![Food, Wood, Gold, Stone]),
        (LumberCamp, vec![Wood]),
        (MiningCamp, vec![Gold, Stone]),
        (Mill, vec![Food]),
        (House, vec![]),
        (Farm, vec![]),
        (Barracks, vec![]),
        (PalisadeWall, vec![]),
        (Outpost, vec![]),
    ] {
        for resource in [Food, Wood, Gold, Stone] {
            assert_eq!(kind.accepts(resource), accepted.contains(&resource));
        }
    }
}

#[test]
fn foundation_is_charged_on_placement_and_starts_at_zero_progress() {
    let (mut world, _, _) = village();
    let builder = villager_beside(&mut world, 100, 100);
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    assert_eq!(stock(&world), (200, 175, 100, 200));
    let house = world.building(id).unwrap();
    assert_eq!(house.state, ConstructionState::Planned);
    assert_eq!(house.progress_permille(), 0);
    assert_eq!((house.footprint.width(), house.footprint.height()), (2, 2));
    assert_eq!((house.hp, house.max_hp), (1, 550));
    assert!(world.tile_passable(at(100, 100)) && world.tile_passable(at(101, 101)));
    // A foundation never changes the count: four starting units plus this builder.
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_used,
        5
    );
    world.advance();
    let house = world.building(id).unwrap();
    assert_eq!(house.state, ConstructionState::UnderConstruction);
    assert!(house.progress_permille() > 0);
    assert!(!world.tile_passable(at(100, 100)) && !world.tile_passable(at(101, 101)));
    assert_eq!(stock(&world), (200, 175, 100, 200));
}

#[test]
fn invalid_placements_and_orders_are_refused_atomically() {
    let (mut world, scout, center) = village();
    let villager = villager_at(&mut world, 99, 100);
    let tc = world.building(center).unwrap().footprint;
    world
        .issue_build(
            PlayerId(0),
            &[villager],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    let stranger = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(at(30, 30)).unwrap(),
        )
        .unwrap();
    let before = world.canonical_hash();
    let cases: Vec<(
        PlayerId,
        Vec<EntityId>,
        BuildingKind,
        TileCoord,
        EconomyError,
    )> = vec![
        // Outside the map, over the Town Center, over another foundation.
        (
            PlayerId(0),
            vec![villager],
            BuildingKind::House,
            at(255, 255),
            EconomyError::InvalidFootprint,
        ),
        (
            PlayerId(0),
            vec![villager],
            BuildingKind::House,
            tc.min,
            EconomyError::InvalidFootprint,
        ),
        (
            PlayerId(0),
            vec![villager],
            BuildingKind::House,
            at(101, 101),
            EconomyError::InvalidFootprint,
        ),
        // Units on the footprint never refuse it; see construction/eject.rs.
        (
            PlayerId(0),
            vec![villager],
            BuildingKind::TownCenter,
            at(150, 150),
            EconomyError::RequiresCastleAge,
        ),
        (
            PlayerId(0),
            vec![villager],
            BuildingKind::Farm,
            at(150, 150),
            EconomyError::RequirementMissing,
        ),
        (
            PlayerId(0),
            vec![scout],
            BuildingKind::House,
            at(150, 150),
            EconomyError::WrongUnitKind,
        ),
        (
            PlayerId(0),
            vec![stranger],
            BuildingKind::House,
            at(150, 150),
            EconomyError::NotOwner,
        ),
        (
            PlayerId(0),
            vec![EntityId(9999)],
            BuildingKind::House,
            at(150, 150),
            EconomyError::UnknownEntity,
        ),
        // Empty land groups still validate the site. Fish Traps require a ship.
        (
            PlayerId(0),
            vec![],
            BuildingKind::House,
            tc.min,
            EconomyError::InvalidFootprint,
        ),
        (
            PlayerId(0),
            vec![],
            BuildingKind::FishTrap,
            at(150, 150),
            EconomyError::OrderTooLarge,
        ),
    ];
    for (player, builders, kind, origin, expected) in cases {
        assert_eq!(
            world.issue_build(player, &builders, kind, origin, false),
            Err(expected),
            "{kind:?} at {origin:?}"
        );
        assert_eq!(world.canonical_hash(), before);
    }
    set_stock(&mut world, 0, 24, 0, 0);
    let poor = world.canonical_hash();
    assert_eq!(
        world.issue_build(
            PlayerId(0),
            &[villager],
            BuildingKind::House,
            at(150, 150),
            false
        ),
        Err(EconomyError::InsufficientResources)
    );
    set_stock(&mut world, 0, 100, 0, 4);
    assert_eq!(
        world.issue_build(
            PlayerId(0),
            &[villager],
            BuildingKind::Outpost,
            at(150, 150),
            false
        ),
        Err(EconomyError::InsufficientResources),
        "the outpost needs 5 stone"
    );
    set_stock(&mut world, 0, 24, 0, 0);
    assert_eq!(world.canonical_hash(), poor);
}

#[test]
fn cancelling_after_progress_refunds_only_the_undone_share() {
    let (mut world, _, _) = village();
    let builder = villager_beside(&mut world, 100, 100);
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::LumberCamp,
            at(100, 100),
            false,
        )
        .unwrap();
    // One builder needs 35 s = 700 ticks; stop at 350 ticks (half done).
    advance(&mut world, 350);
    let permille = world.building(id).unwrap().progress_permille();
    assert_eq!(permille, 500);
    world.issue_cancel_construction(PlayerId(0), id).unwrap();
    assert_eq!(stock(&world).1, 100 + 50);
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    finish(&mut world, id, 600);
    assert_eq!(
        world.issue_cancel_construction(PlayerId(0), id),
        Err(EconomyError::AlreadyComplete)
    );
}

#[test]
fn a_seats_town_center_lookup_excludes_other_seats() {
    let mut world = crate::GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let seat = PlayerId(0);
    let first = world
        .place_town_center(seat, TileCoord::new(32, 32))
        .unwrap();
    world
        .place_town_center(PlayerId(1), TileCoord::new(82, 82))
        .unwrap();
    let expansion = world
        .place_town_center(seat, TileCoord::new(108, 108))
        .unwrap();

    let towns = world
        .player_buildings_of(seat, crate::BuildingKind::TownCenter)
        .map(|building| building.id)
        .collect::<Vec<_>>();
    assert_eq!(towns, [first, expansion]);
}
