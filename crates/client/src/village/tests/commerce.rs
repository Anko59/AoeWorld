use super::super::commerce::report;
use super::buildings::building;
use aoe_core::PlayerId;
use aoe_protocol::{Age, GameplayPlayerState, ProductionState, Stockpile, Tech, UnitKind};
use wasm_bindgen_test::wasm_bindgen_test;

fn player() -> GameplayPlayerState {
    GameplayPlayerState {
        player: PlayerId(0),
        stockpile: Stockpile {
            food: 10_000,
            wood: 10_000,
            gold: 10_000,
            stone: 10_000,
        },
        population_used: 4,
        population_cap: 100,
        age: Age::Dark,
        researched: 0,
        market_prices: Default::default(),
        recent_deliveries: [0; 4],
        unit_counts: [0; UnitKind::ALL.len()],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        research_discounts: Vec::new(),
    }
}

fn training(kind: UnitKind) -> ProductionState {
    ProductionState {
        id: 1,
        kind: aoe_protocol::ProductionKind::Unit(kind),
        progress_ticks: 0,
        total_ticks: 420,
    }
}

fn feudal_slot() -> usize {
    crate::building_ui::content::rules()
        .techs
        .iter()
        .position(|r| r.tech == Tech::FeudalAge as u8)
        .unwrap()
}

#[wasm_bindgen_test]
fn research_goes_to_the_idle_town_center_not_the_first_busy_one() {
    let mut busy = building(1);
    busy.production_queue = vec![training(UnitKind::Villager)];
    let idle = building(2);
    let player = player();
    for buildings in [vec![busy.clone(), idle.clone()], vec![idle, busy]] {
        let v = report(&buildings, Some(&player), PlayerId(0), u32::MAX);
        let at = 4 + feudal_slot() * 2;
        assert_eq!((v[at], v[at + 1]), (1.0, 2.0));
    }
}

#[wasm_bindgen_test]
fn an_imported_technology_appears_in_the_far_view_report() {
    use crate::building_ui::content;
    use aoe_simulation::civilisation::{CivilisationRules, ImportedResearch, ResearchBaseline};

    let tech = aoe_simulation::Tech::from_imported_slot(0).unwrap();
    let mut civ = CivilisationRules::new(1);
    civ.add_imported_research(
        tech,
        ImportedResearch {
            native_id: 1401,
            name: "Keen Arrows".into(),
            site: aoe_simulation::BuildingKind::Castle,
            age: aoe_simulation::Age::Dark,
            baseline: ResearchBaseline {
                cost: Default::default(),
                seconds: 1,
                requirement: None,
            },
            upgrades: Vec::new(),
        },
    );
    let words = aoe_simulation::browser_content_for(Some(&civ));
    let seated = aoe_simulation::BrowserContent::decode(&words).unwrap();
    let mut castle = building(1);
    castle.kind = aoe_protocol::BuildingKind::Castle;
    let old = content::replace_seat_rules(Some(std::sync::Arc::new(seated)));
    let v = report(&[castle], Some(&player()), PlayerId(0), u32::MAX);
    content::replace_seat_rules(old);
    let at = 4 + tech as usize * 2;
    assert_eq!((v[at], v[at + 1]), (1.0, 1.0));
}

#[wasm_bindgen_test]
fn unit_report_is_independent_of_selection_and_names_missing_producers() {
    let tc = building(1);
    let player = player();
    let v = report(&[tc.clone()], Some(&player), PlayerId(0), u32::MAX);
    let units = &v[v.len() - UnitKind::ALL.len()..];
    assert_eq!(units[UnitKind::Villager as usize], 1.0);
    // Nothing owned trains Militia.
    assert_eq!(
        units[UnitKind::Militia as usize],
        crate::building_ui::availability::Availability::Requirement.number()
    );
    let mut occupied = tc;
    occupied.production_queue = vec![training(UnitKind::Steward)];
    let v = report(&[occupied], Some(&player), PlayerId(0), u32::MAX);
    assert_ne!(
        v[v.len() - UnitKind::ALL.len() + UnitKind::Steward as usize],
        1.0
    );
}

#[wasm_bindgen_test]
fn training_report_uses_a_free_producer_and_reports_only_the_current_upgrade() {
    use aoe_protocol::{BuildingKind, ConstructionState};
    let mut full = building(1);
    full.kind = BuildingKind::Barracks;
    full.production_queue = vec![training(UnitKind::Militia); aoe_protocol::MAX_PRODUCTION_QUEUE];
    let mut free = building(2);
    free.kind = BuildingKind::Barracks;
    let mut future = building(3);
    future.kind = BuildingKind::ArcheryRange;
    future.construction = ConstructionState::UnderConstruction;
    let mut player = player();
    player.age = Age::Feudal;
    player.researched = Tech::FeudalAge.bit() | Tech::ManAtArms.bit();
    let data = report(&[full, free, future], Some(&player), PlayerId(0), u32::MAX);
    let units = &data[data.len() - UnitKind::ALL.len()..];
    assert_eq!(units[UnitKind::ManAtArms as usize], 1.0);
    assert_eq!(units[UnitKind::Militia as usize], 0.0);
    assert_eq!(
        units[UnitKind::Archer as usize],
        crate::building_ui::availability::Availability::Requirement.number()
    );
}

#[wasm_bindgen_test]
fn far_research_hides_age_and_prerequisite_locks_but_keeps_resource_locks() {
    use aoe_protocol::BuildingKind;

    let owner = PlayerId(0);
    let mut camp = building(1);
    camp.kind = BuildingKind::LumberCamp;
    let mut smith = building(2);
    smith.kind = BuildingKind::Blacksmith;
    let mut player = player();
    let code = |player: &GameplayPlayerState, tech: Tech| {
        report(
            &[camp.clone(), smith.clone()],
            Some(player),
            owner,
            u32::MAX,
        )[4 + tech as usize * 2]
    };
    assert_eq!(code(&player, Tech::DoubleBitAxe), 0.0);
    player.age = Age::Feudal;
    player.stockpile.food = 0;
    assert_eq!(code(&player, Tech::DoubleBitAxe), 5.0);
    player.age = Age::Castle;
    assert_eq!(code(&player, Tech::IronCasting), 0.0);
    player.researched |= Tech::Forging.bit();
    assert_eq!(code(&player, Tech::IronCasting), 5.0);
}

#[wasm_bindgen_test]
fn repeated_town_centers_distinguish_steward_and_queue_capacity() {
    use crate::building_ui::availability::Availability;

    let mut player = player();
    player.age = Age::Imperial;
    let unit_codes = |sites: &[_]| {
        let data = report(sites, Some(&player), PlayerId(0), u32::MAX);
        let units = &data[data.len() - UnitKind::ALL.len()..];
        [
            units[UnitKind::Steward as usize],
            units[UnitKind::Villager as usize],
        ]
    };
    let mut occupied = building(1);
    occupied.production_queue = vec![training(UnitKind::Steward)];
    let mut full = building(2);
    full.production_queue = vec![training(UnitKind::Villager); aoe_protocol::MAX_PRODUCTION_QUEUE];
    let ready = Availability::Ready.number();
    let mut sites = vec![occupied, full];
    for id in 3..103 {
        let mut copy = sites[id % 2].clone();
        copy.id = aoe_core::EntityId(id as u32);
        sites.push(copy);
    }
    assert_eq!(
        unit_codes(&sites),
        [Availability::QueueFull.number(), ready]
    );
    sites.push(building(103));
    assert_eq!(unit_codes(&sites), [ready, ready]);
    sites.reverse();
    assert_eq!(unit_codes(&sites), [ready, ready]);
}
