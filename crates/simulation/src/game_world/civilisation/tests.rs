mod outcomes;
mod prerequisites;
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

#[test]
fn queued_choice_blocks_its_rival_until_cancelled_and_completion_is_final() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(42);
    rules.exclude_pair(Tech::Loom, Tech::TownWatch);
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(owner).next().unwrap().id;
    let state = world.economy.players.get_mut(&owner).unwrap();
    state.age = Age::Feudal;
    state.stockpile.food = 500;
    state.stockpile.gold = 500;
    world.issue_research(owner, center, Tech::Loom).unwrap();
    assert_eq!(
        world.issue_research(owner, center, Tech::TownWatch),
        Err(EconomyError::NotResearchable)
    );
    let entry = world.building(center).unwrap().production_queue[0];
    world
        .issue_cancel_production(owner, center, entry.id, false)
        .unwrap();
    world
        .issue_research(owner, center, Tech::TownWatch)
        .unwrap();
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::NotResearchable)
    );
    let entry = world.building(center).unwrap().production_queue[0];
    world
        .issue_cancel_production(owner, center, entry.id, false)
        .unwrap();
    world.complete_research(owner, Tech::TownWatch, &mut Vec::new());
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::NotResearchable)
    );
    world.complete_research(owner, Tech::Loom, &mut Vec::new());
    assert!(!world.has_researched(owner, Tech::Loom));
}

#[test]
fn public_commands_reach_the_browser_and_world_once() {
    let rules = CivilisationRules::public();
    rules.validate().unwrap();
    let menu = crate::BrowserContent::decode(&crate::browser_content()).unwrap();
    assert_eq!(
        menu.current(UnitKind::Archer, Tech::Crossbowman.bit()),
        UnitKind::Crossbowman
    );
    let loom = Tech::Loom.bit();
    let kind = UnitKind::Villager;
    let base = crate::unit_combat(kind);
    let row = Catalogue(Some(rules)).unit(kind).unwrap();
    assert_eq!(row.combat_at(loom).hp, base.hp + 15);
    let stats = menu
        .roster
        .unwrap()
        .unit_combat(PlayerId(0), kind, loom)
        .unwrap();
    assert_eq!(stats.melee_armour, base.melee_armour + 1);
    assert_eq!(stats.pierce_armour, base.pierce_armour + 2);
}

#[test]
fn queued_choice_blocks_automatic_rival_during_other_completions() {
    let owner = PlayerId(0);
    let (mut world, center) = automatic_choice();
    let actor = world
        .spawn_kind(owner, UnitKind::Militia, position(20, 20))
        .unwrap();
    world.advance();
    let before = world.unit(actor).unwrap().max_hp;
    world.issue_research(owner, center, Tech::Loom).unwrap();
    world.complete_research(owner, Tech::DoubleBitAxe, &mut Vec::new());
    assert!(!world.has_researched(owner, Tech::TownWatch));
    let entry = world.building(center).unwrap().production_queue[0];
    world
        .issue_cancel_production(owner, center, entry.id, false)
        .unwrap();
    assert!(world.has_researched(owner, Tech::TownWatch));
    world.advance();
    assert_eq!(world.unit(actor).unwrap().max_hp, before + 5);
    assert!(world.unit_changes().contains(&actor));
}

#[test]
fn public_commands_reach_only_training_for_conscription() {
    let rules = CivilisationRules::public();
    let mask = Tech::Conscription.bit();
    let site = BuildingKind::Barracks;
    assert_eq!(rules.personal_queue_factor(site, None, mask), 10_000);
    assert_eq!(
        rules.personal_queue_factor(site, Some(UnitKind::Militia), mask),
        7519
    );
}

fn automatic_choice() -> (GameWorld, aoe_core::EntityId) {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(42);
    rules.exclude_pair(Tech::Loom, Tech::TownWatch);
    rules.set_stock_unit_effects(
        UnitKind::Militia,
        vec![NativeUnitEffect {
            tech: Tech::TownWatch,
            stat: NativeUnitStat::HitPoints,
            change: NativeStatChange::Add(500),
        }],
    );
    rules.set_tech(
        Tech::TownWatch,
        ResearchBaseline {
            cost: Stockpile::default(),
            seconds: 0,
            requirement: Some(ResearchPrerequisites {
                technologies: Tech::DoubleBitAxe.bit(),
                required: 1,
            }),
        },
    );
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(owner).next().unwrap().id;
    let state = world.economy.players.get_mut(&owner).unwrap();
    state.age = Age::Feudal;
    state.stockpile.gold = 500;
    state.stockpile.wood = 500;
    state.stockpile.food = 500;
    (world, center)
}

#[test]
fn queued_choice_blocks_automatic_rival_when_two_orders_finish_together() {
    let owner = PlayerId(0);
    let (mut world, center) = automatic_choice();
    let camp = world
        .insert_building(
            owner,
            BuildingKind::LumberCamp,
            aoe_core::TileRect::from_xywh(50, 50, 2, 2),
            true,
        )
        .unwrap();
    let second = world
        .insert_building(
            owner,
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(60, 60, 4, 4),
            true,
        )
        .unwrap();
    assert!(center < camp && camp < second);
    world
        .issue_research(owner, camp, Tech::DoubleBitAxe)
        .unwrap();
    world.issue_research(owner, second, Tech::Loom).unwrap();
    for id in [camp, second] {
        let entry = world
            .building_mut(id)
            .unwrap()
            .production_queue
            .front_mut()
            .unwrap();
        entry.progress_ticks = entry.total_ticks - 1;
    }
    world.advance();
    assert!(world.has_researched(owner, Tech::DoubleBitAxe));
    assert!(world.has_researched(owner, Tech::Loom));
    assert!(!world.has_researched(owner, Tech::TownWatch));
}

#[test]
fn public_commands_reach_feudal_scout_before_husbandry() {
    let scout = Catalogue(None).unit(UnitKind::Scout).unwrap();
    assert_eq!(
        scout
            .combat_at(Tech::FeudalAge.bit() | Tech::Husbandry.bit())
            .speed_hundredths,
        Some(170)
    );
}

#[test]
fn queued_choice_blocks_only_until_the_building_is_lost() {
    for transfer in [true, false] {
        let owner = PlayerId(0);
        let (mut world, center) = automatic_choice();
        world.issue_research(owner, center, Tech::Loom).unwrap();
        world.complete_research(owner, Tech::DoubleBitAxe, &mut Vec::new());
        assert!(!world.has_researched(owner, Tech::TownWatch));
        if transfer {
            world
                .initialize_village(PlayerId(1), TileCoord::new(72, 72))
                .unwrap();
            world.transfer_buildings(owner, PlayerId(1), &[center]);
        } else {
            world.remove_building(center);
        }
        assert!(world.has_researched(owner, Tech::TownWatch));
    }
}

#[test]
fn queued_choice_blocks_elapsed_time_from_passing_to_the_next_card() {
    for no_sleep in [true, false] {
        let owner = PlayerId(0);
        let (mut world, center) = automatic_choice();
        world.economy.no_sleep = no_sleep;
        world.issue_research(owner, center, Tech::Loom).unwrap();
        world
            .issue_research(owner, center, Tech::Wheelbarrow)
            .unwrap();
        world.complete_research(owner, Tech::DoubleBitAxe, &mut Vec::new());
        for _ in 0..10 {
            world.advance();
        }
        let entry = world.building(center).unwrap().production_queue[0];
        world
            .issue_cancel_production(owner, center, entry.id, false)
            .unwrap();
        assert!(world.has_researched(owner, Tech::TownWatch));
        assert_eq!(
            world.building(center).unwrap().production_queue[0].progress_ticks,
            0
        );
    }
}

#[test]
fn public_commands_reach_only_the_selected_actors_and_services() {
    use crate::civilisations::{CivilisationPack, bindings, imported::Slots};
    let mut pack: CivilisationPack =
        serde_json::from_str(include_str!("../../civilisations/default.json")).unwrap();
    let civ = &mut pack.civilisations[0];
    for (tech, commands) in [
        (Tech::Ballistics, vec![(0, 4, -1, 19, 1.)]),
        (Tech::HerbalMedicine, vec![(5, 109, -1, 108, 3.)]),
        (
            Tech::Spies,
            vec![
                (5, 214, -1, 13, 1.2),
                (5, 122, -1, 13, 1.3),
                (5, 592, -1, 13, 1.4),
                (5, 56, -1, 13, 1.5),
            ],
        ),
    ] {
        let id = bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1;
        civ.research.get_mut(&id).unwrap().commands = commands;
    }
    let rules = civ.compiled(&Slots::default()).unwrap();
    let aim = Tech::Ballistics;
    assert_eq!(
        rules.targeted_ability(aim, aim.bit(), Some(UnitKind::Archer), None),
        Some(10000)
    );
    assert_eq!(
        rules.targeted_ability(aim, aim.bit(), Some(UnitKind::Skirmisher), None),
        None
    );
    assert_eq!(
        rules.targeted_ability(aim, aim.bit(), None, Some(BuildingKind::Castle)),
        None
    );
    let heal = Tech::HerbalMedicine;
    assert_eq!(
        rules.targeted_ability(heal, heal.bit(), None, Some(BuildingKind::TownCenter)),
        Some(30000)
    );
    assert_eq!(
        rules.targeted_ability(heal, heal.bit(), None, Some(BuildingKind::Castle)),
        None
    );
    let monk = Catalogue(Some(&rules)).unit(UnitKind::Monk).unwrap();
    assert_eq!(
        monk.combat_at(Tech::Illumination.bit())
            .attack_period_centiseconds,
        monk.combat.attack_period_centiseconds
    );
    let row = Catalogue(Some(&rules)).technology(Tech::Spies).unwrap();
    assert!(!row.spies_service);
    assert_eq!(row.price_factor(), 12);
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let castle = world
        .insert_building(
            owner,
            BuildingKind::Castle,
            aoe_core::TileRect::from_xywh(50, 50, 4, 4),
            true,
        )
        .unwrap();
    let state = world.economy.players.get_mut(&owner).unwrap();
    state.age = Age::Imperial;
    state.stockpile = row.cost;
    world.issue_research(owner, castle, Tech::Spies).unwrap();
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut world = GameWorld::new(world.config()).unwrap();
    world
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let ticks = world.building(castle).unwrap().production_queue[0].total_ticks;
    for _ in 0..=ticks {
        world.advance();
    }
    assert!(world.has_researched(owner, Tech::Spies));
    for (job, rate) in [
        (GatherSource::Farm, 12_000),
        (GatherSource::Hunt, 13_000),
        (GatherSource::Herd, 14_000),
        (GatherSource::ShoreFish, 15_000),
    ] {
        assert_eq!(world.villager_work_rate(owner, job), rate);
    }
    world.complete_research(owner, Tech::FishingLines, &mut Vec::new());
    world.complete_research(owner, Tech::Gillnets, &mut Vec::new());
    assert_eq!(world.fishing_ship_permyriad(owner), 12_100);
}

#[test]
fn public_commands_reach_only_valid_market_fees() {
    let mut rules = CivilisationRules::new(42);
    let mut card = rules.card(Tech::Guilds).unwrap();
    let crate::TechEffect::VillagerEconomy { commission, .. } = &mut card.effect else {
        panic!("missing market terms");
    };
    *commission = Some(10_001);
    rules.bind_card(card.tech, card.building, card.age, card.effect, None);
    assert!(rules.validate().is_err());
}
