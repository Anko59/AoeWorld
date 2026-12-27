use super::*;
use crate::{Age, EconomyError};
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

fn position(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn civilisation_baselines_apply_at_spawn_and_survive_snapshot_restore() {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let a = PlayerId(0);
    let b = PlayerId(1);
    let mut rules = CivilisationRules::new(27);
    let mut scout = *crate::unit_combat(UnitKind::Scout);
    scout.hp = 77;
    scout.los = 9;
    scout.speed_hundredths = Some(145);
    rules.set_unit(scout);
    world.set_civilisation_rules(a, rules).unwrap();
    let a_scout = world
        .spawn_kind(a, UnitKind::Scout, position(20, 20))
        .unwrap();
    let b_scout = world
        .spawn_kind(b, UnitKind::Scout, position(30, 30))
        .unwrap();
    assert_eq!(world.unit(a_scout).unwrap().hp, 77);
    assert_eq!(world.unit_stats(a_scout).unwrap().los, 9);
    assert_ne!(world.unit(b_scout).unwrap().hp, 77);
    assert!(
        world
            .set_civilisation_rules(a, CivilisationRules::new(28))
            .is_err()
    );
    let snapshot = world.snapshot([0; 32]).unwrap();
    let encoded = postcard::to_allocvec(&snapshot).unwrap();
    let decoded = postcard::from_bytes(&encoded).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&decoded, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.civilisation_id(a), Some(27));
    assert_eq!(restored.civilisation_id(b), None);
    assert_eq!(
        restored.unit_stats(a_scout).unwrap(),
        world.unit_stats(a_scout).unwrap()
    );
    assert_eq!(restored.canonical_hash_hex(), world.canonical_hash_hex());
}

#[test]
fn civilisation_scout_keeps_its_baseline_when_age_rules_apply() {
    let generic = *crate::unit_combat(UnitKind::Scout);
    let mut native = generic;
    native.los += 1;
    native.speed_hundredths = generic.speed_hundredths.map(|speed| speed + 10);
    for age in [Tech::FeudalAge, Tech::CastleAge] {
        let standard = crate::apply_research_stats(generic, true, age.bit());
        let custom = crate::apply_research_stats(native, true, age.bit());
        assert_eq!(custom.los, standard.los + 1);
        assert_eq!(
            custom.speed_hundredths,
            standard.speed_hundredths.map(|speed| speed + 10)
        );
    }
}

#[test]
fn civilisation_research_checks_availability_and_prerequisite_count() {
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(42);
    rules.set_tech_available(Tech::TownWatch, false);
    rules.set_tech(
        Tech::Loom,
        ResearchBaseline {
            cost: Stockpile {
                gold: 12,
                ..Stockpile::default()
            },
            seconds: 7,
            requirement: Some(ResearchPrerequisites {
                technologies: Tech::FeudalAge.bit() | Tech::DoubleBitAxe.bit(),
                required: 1,
            }),
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(player).next().unwrap().id;
    world.economy.players.get_mut(&player).unwrap().age = Age::Feudal;
    assert_eq!(
        world.issue_research(player, center, Tech::TownWatch),
        Err(EconomyError::NotResearchable)
    );
    assert_eq!(
        world.issue_research(player, center, Tech::Loom),
        Err(EconomyError::TechRequirementMissing)
    );
    let state = world.economy.players.get_mut(&player).unwrap();
    state.researched = Tech::DoubleBitAxe.bit();
    state.stockpile.gold = 50;
    world.issue_research(player, center, Tech::Loom).unwrap();
    assert_eq!(world.player_economy(player).unwrap().stockpile.gold, 38);
    let entry = world.building(center).unwrap().production_queue[0];
    assert_eq!(entry.total_ticks, u64::from(world.config.tick_hz) * 7);
    assert_eq!(entry.paid.gold, 12);
    world
        .issue_cancel_production(player, center, entry.id, false)
        .unwrap();
    assert_eq!(world.player_economy(player).unwrap().stockpile.gold, 50);
}

#[test]
fn civilisation_villager_cost_is_prepaid_and_refunded_in_the_mixed_queue() {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    let mut villager = *crate::unit_combat(UnitKind::Villager);
    villager.training = Some(crate::UnitTraining {
        cost: crate::UnitCost {
            food: 23,
            ..Default::default()
        },
        seconds: 18,
    });
    rules.set_unit(villager);
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(player).next().unwrap().id;
    let stockpile = world.player_economy(player).unwrap().stockpile;

    world.issue_research(player, center, Tech::Loom).unwrap();
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    let entry = world.building(center).unwrap().production_queue[1];
    assert_eq!(entry.kind, crate::ProductionKind::Unit(UnitKind::Villager));
    assert_eq!(entry.total_ticks, 18 * u64::from(config.tick_hz));
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.food,
        stockpile.food - 23
    );

    world
        .issue_cancel_production(player, center, entry.id, false)
        .unwrap();
    let queue = &world.building(center).unwrap().production_queue;
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].kind, crate::ProductionKind::Technology(Tech::Loom));
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.food,
        stockpile.food
    );
}

#[test]
fn civilisation_projects_same_costs_and_availability_for_game_menu() {
    let mut rules = CivilisationRules::new(4);
    rules.set_tech_available(Tech::TownWatch, false);
    rules.set_unit_available(UnitKind::Militia, false);
    rules.set_tech(
        Tech::Loom,
        ResearchBaseline {
            cost: Stockpile {
                gold: 25,
                ..Stockpile::default()
            },
            seconds: 22,
            requirement: Some(ResearchPrerequisites {
                technologies: Tech::CastleAge.bit() | Tech::ImperialAge.bit(),
                required: 1,
            }),
        },
    );
    let view = crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
    assert!(!view.techs[Tech::TownWatch as usize].available);
    let loom = &view.techs[Tech::Loom as usize];
    assert_eq!(loom.cost.gold, 25);
    assert_eq!(loom.seconds, 22);
    assert_eq!(loom.counted_prerequisites.unwrap().required, 1);
    assert!(!view.buildings[BuildingKind::Barracks as usize].trains(UnitKind::Militia as u16));
}

#[test]
fn civilisation_keeps_the_last_available_unit_in_a_shared_upgrade_line() {
    let mut rules = CivilisationRules::new(18);
    rules.set_unit_available(UnitKind::Galleon, false);
    let researched = Tech::WarGalley.bit() | Tech::HeavyWarships.bit();
    assert_eq!(
        rules.upgrade_unit(UnitKind::Galley, researched),
        UnitKind::WarGalley
    );
    assert_eq!(
        rules.upgrade_unit(UnitKind::FireShip, researched),
        UnitKind::FastFireShip
    );
}

#[test]
fn civilisation_foundation_charges_and_refunds_its_native_cost() {
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    rules.set_building(
        BuildingKind::House,
        BuildingBaseline {
            cost: Stockpile {
                wood: 17,
                ..Stockpile::default()
            },
            seconds: 3,
            hp: 414,
            los: 4,
            footprint: [2, 3],
            melee_armour: 1,
            pierce_armour: 2,
            attack: None,
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(32, 32))
        .unwrap();
    let start = world.player_buildings(player).next().unwrap().footprint.min;
    let initial = world.player_economy(player).unwrap().stockpile.wood;
    let site = world
        .issue_build(
            player,
            &[],
            BuildingKind::House,
            TileCoord::new(start.x + 7, start.y),
            false,
        )
        .unwrap();
    let house = world.building(site).unwrap();
    assert_eq!((house.footprint.width(), house.footprint.height()), (2, 3));
    assert_eq!(house.max_hp, 414);
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.wood,
        initial - 17
    );
    world.issue_cancel_construction(player, site).unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.wood,
        initial
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn civilisation_movement_is_deterministic_across_worker_counts() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut world =
                    GameWorld::new(WorldConfig::new(128, 128, Seed(11)).unwrap()).unwrap();
                world.set_fog_disabled(true);
                let player = PlayerId(0);
                let mut rules = CivilisationRules::new(15);
                let mut villager = *crate::unit_combat(UnitKind::Villager);
                villager.speed_hundredths = Some(115);
                rules.set_unit(villager);
                world.set_civilisation_rules(player, rules).unwrap();
                world
                    .initialize_village(player, TileCoord::new(12, 12))
                    .unwrap();
                for i in 0..260 {
                    let x = 20 + i % 20;
                    let y = 25 + i / 20;
                    let unit = world
                        .spawn_kind(player, UnitKind::Villager, position(x, y))
                        .unwrap();
                    world.issue_move(unit, position(x, y + 36)).unwrap();
                }
                for _ in 0..16 {
                    world.advance();
                }
                world.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}

mod bonuses;
mod durability;
mod native_combat;
mod production;
mod replacement;
mod rewards;
mod stock_effects;
mod team_stats;
mod throughput;
mod traits;

#[test]
fn snapshot_preserves_existing_farm_but_uses_current_rules_for_new_plots() {
    use aoe_core::TileRect;

    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    let kind = BuildingKind::Farm;
    world
        .set_civilisation_rules(player, CivilisationRules::new(1))
        .unwrap();
    world
        .initialize_village(player, TileCoord::new(32, 32))
        .unwrap();
    world
        .insert_building(
            player,
            BuildingKind::Mill,
            TileRect::from_xywh(42, 42, 2, 2),
            true,
        )
        .unwrap();
    let plot = TileRect::from_xywh(50, 50, 3, 3);
    let old = world.insert_building(player, kind, plot, true).unwrap();
    let mut snapshot = world.snapshot([0; 32]).unwrap();
    snapshot
        .buildings
        .iter_mut()
        .find(|b| b.id == old)
        .unwrap()
        .food_remaining = Some(321);
    snapshot.civilisations[0].1.buildings[kind as usize] = Some(BuildingBaseline {
        cost: kind.rules().cost,
        seconds: 3,
        hp: 480,
        los: 4,
        footprint: [3, 3],
        melee_armour: 1,
        pierce_armour: 2,
        attack: None,
    });
    let encoded = postcard::to_allocvec(&snapshot).unwrap();
    let decoded = postcard::from_bytes(&encoded).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&decoded, [0; 32], &|| false)
        .unwrap();
    let farm = restored.building(old).unwrap();
    assert_eq!(farm.footprint, plot);
    assert_eq!(farm.food_remaining, Some(321));
    restored.set_fog_disabled(true);
    let id = restored
        .issue_build(player, &[], kind, TileCoord::new(53, 50), false)
        .unwrap();
    let next = restored.building(id).unwrap();
    assert_eq!(next.footprint, TileRect::from_xywh(53, 50, 5, 5));
    assert_eq!(next.food_remaining, Some(140));
}
