//! Feudal economy regressions, pinned to the DE values cited in docs/economy.md.
use super::buildings::{finish, set_stock, stock, villager_at};
use super::*;
use crate::{Age, Tech, building_combat};

mod workers;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn rich(world: &mut GameWorld) {
    set_stock(world, 10_000, 10_000, 10_000, 10_000);
}

fn built(world: &mut GameWorld, kind: BuildingKind, x: i32) -> EntityId {
    let worker = villager_at(world, x - 1, 100);
    fixture::survey(world, PlayerId(0), at(x + 1, 101), 3);
    let id = world
        .issue_build(PlayerId(0), &[worker], kind, at(x, 100), false)
        .unwrap();
    finish(world, id, 4000);
    id
}

fn age_up(world: &mut GameWorld, center: EntityId) {
    built(world, BuildingKind::LumberCamp, 80);
    built(world, BuildingKind::Mill, 90);
    world
        .issue_research(PlayerId(0), center, Tech::FeudalAge)
        .unwrap();
    advance(world, 130 * world.config.tick_hz);
    assert_eq!(world.player_economy(PlayerId(0)).unwrap().age, Age::Feudal);
}

#[test]
fn every_feudal_tech_has_its_cost_time_age_gate_and_researching_building() {
    use BuildingKind::*;
    use Tech::*;
    let (mut world, _, center) = village();
    rich(&mut world);
    let lumber = built(&mut world, LumberCamp, 80);
    let mill = built(&mut world, Mill, 90);
    let mining = built(&mut world, MiningCamp, 100);
    let cases = [
        (DoubleBitAxe, lumber, LumberCamp, 100, 50, 25),
        (HorseCollar, mill, Mill, 75, 75, 20),
        (GoldMining, mining, MiningCamp, 100, 75, 30),
        (StoneMining, mining, MiningCamp, 100, 75, 30),
        (Wheelbarrow, center, TownCenter, 175, 50, 75),
    ];
    for &(tech, site, kind, food, wood, seconds) in &cases {
        let r = crate::TECH_RULES[tech as usize];
        assert_eq!(
            (
                r.building,
                r.cost.food,
                r.cost.wood,
                r.cost.gold,
                r.cost.stone,
                r.seconds
            ),
            (kind, food, wood, 0, 0, seconds)
        );
        let before = world.canonical_hash();
        assert_eq!(
            world.issue_research(PlayerId(0), site, tech),
            Err(EconomyError::RequiresFeudalAge)
        );
        assert_eq!(world.canonical_hash(), before);
    }
    world
        .issue_research(PlayerId(0), center, FeudalAge)
        .unwrap();
    advance(&mut world, 2600);
    for &(tech, site, _, food, wood, seconds) in &cases {
        let before = stock(&world);
        world.issue_research(PlayerId(0), site, tech).unwrap();
        assert_eq!(
            stock(&world),
            (before.0 - food, before.1 - wood, before.2, before.3)
        );
        advance(&mut world, seconds * 20 - 1);
        assert!(!world.has_researched(PlayerId(0), tech));
        world.advance();
        assert!(world.has_researched(PlayerId(0), tech));
    }
}

#[test]
fn watch_tower_shoots_enemies_with_pierce_armour_range_minimum_and_reload() {
    let arrow = building_combat(BuildingKind::WatchTower).attack.unwrap();
    assert_eq!(
        (
            arrow.attack,
            arrow.min_range,
            arrow.range,
            arrow.period_centiseconds
        ),
        (5, 1, 8, 200)
    );
    let (mut world, _, center) = village();
    rich(&mut world);
    age_up(&mut world, center);
    let tower = built(&mut world, BuildingKind::WatchTower, 130);
    let enemy = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::from_tile_center(at(137, 100)).unwrap(),
        )
        .unwrap();
    let friend = villager_at(&mut world, 132, 100);
    world.units[world.lookup[&enemy]].state.stance = aoe_core::CombatStance::NoAttack;
    world.advance();
    assert_eq!(world.unit(enemy).unwrap().hp, 40, "arrow must travel first");
    advance(&mut world, 20);
    assert_eq!(world.unit(enemy).unwrap().hp, 36); // 5 pierce - 1 armour
    assert_eq!(world.unit(enemy).unwrap().last_hit.unwrap().attacker, tower);
    assert_eq!(world.unit(friend).unwrap().hp, 25);
    advance(&mut world, 19);
    assert_eq!(world.unit(enemy).unwrap().hp, 36);
    advance(&mut world, 21);
    assert_eq!(world.unit(enemy).unwrap().hp, 32);
    let too_close = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::new(131 * 1024, 100 * 1024 + 512),
        )
        .unwrap();
    let too_far = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::from_tile_center(at(139, 100)).unwrap(),
        )
        .unwrap();
    for id in [too_close, too_far] {
        world.units[world.lookup[&id]].state.stance = aoe_core::CombatStance::NoAttack;
    }
    advance(&mut world, 40);
    assert_eq!(world.unit(too_close).unwrap().hp, 40);
    assert_eq!(world.unit(too_far).unwrap().hp, 40);
}

#[test]
fn feudal_research_tower_hits_and_gate_transitions_replay_deterministically() {
    let run = || {
        let (mut world, _, center) = village();
        rich(&mut world);
        age_up(&mut world, center);
        let lumber = world
            .buildings()
            .find(|b| b.kind == BuildingKind::LumberCamp)
            .unwrap()
            .id;
        let mill = world
            .buildings()
            .find(|b| b.kind == BuildingKind::Mill)
            .unwrap()
            .id;
        let mining = built(&mut world, BuildingKind::MiningCamp, 110);
        for (site, tech) in [
            (lumber, Tech::DoubleBitAxe),
            (mill, Tech::HorseCollar),
            (mining, Tech::GoldMining),
            (mining, Tech::StoneMining),
            (center, Tech::Wheelbarrow),
        ] {
            world.issue_research(PlayerId(0), site, tech).unwrap();
            advance(&mut world, crate::TECH_RULES[tech as usize].seconds * 20);
        }
        built(&mut world, BuildingKind::WatchTower, 130);
        built(&mut world, BuildingKind::PalisadeGate, 140);
        let enemy = world
            .spawn_militia(
                PlayerId(1),
                WorldPosition::from_tile_center(at(137, 100)).unwrap(),
            )
            .unwrap();
        let mut hashes = Vec::new();
        for _ in 0..100 {
            world.advance();
            hashes.push(world.canonical_hash());
        }
        assert!(world.unit(enemy).unwrap().hp < 40);
        assert_ne!(hashes.first(), hashes.last());
        hashes
    };
    assert_eq!(run(), run());
}

#[test]
fn watch_tower_does_not_acquire_an_enemy_outside_player_visibility() {
    let (mut world, _, center) = village();
    rich(&mut world);
    age_up(&mut world, center);
    let tower = built(&mut world, BuildingKind::WatchTower, 130);
    let enemy = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::from_tile_center(at(135, 100)).unwrap(),
        )
        .unwrap();
    world.update_observer(tower, Some((PlayerId(0), at(130, 100), 1)));
    assert!(!world.unit_visible_to(PlayerId(0), enemy));
    advance(&mut world, 80);
    assert_eq!(world.unit(enemy).unwrap().hp, 40);
    world.update_building_vision(tower);
    advance(&mut world, 16);
    assert!(world.unit(enemy).unwrap().hp < 40);
}
