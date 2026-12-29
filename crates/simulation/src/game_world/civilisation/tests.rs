use super::*;
use crate::{Age, EconomyError};
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

fn position(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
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
mod team_stats;
mod throughput;
mod traits;
