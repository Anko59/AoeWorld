use super::super::commerce::{report, units};
use super::buildings::building;
use aoe_core::PlayerId;
use aoe_protocol::{Age, GameplayPlayerState, ProductionState, Stockpile, Tech, UnitKind};
use wasm_bindgen_test::wasm_bindgen_test;

fn player() -> GameplayPlayerState {
    GameplayPlayerState {
        reserve: Default::default(),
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
        unit_counts: [0; UnitKind::COUNT],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        research_discounts: Vec::new(),
        spies: Default::default(),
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

    let tech = aoe_simulation::Tech::from_imported_slot(1).unwrap();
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

/// What the menu says of `kind`, `None` when it is not on offer.
fn offer(units: &[(UnitKind, u8)], kind: UnitKind) -> Option<u8> {
    units.iter().find(|row| row.0 == kind).map(|row| row.1)
}

#[wasm_bindgen_test]
fn units_on_offer_are_independent_of_selection_and_leave_out_missing_producers() {
    let tc = building(1);
    let player = player();
    let v = units(&[tc.clone()], Some(&player), PlayerId(0));
    assert_eq!(offer(&v, UnitKind::Villager), Some(1));
    // Nothing owned trains Militia.
    assert_eq!(offer(&v, UnitKind::Militia), None);
    let mut occupied = tc;
    occupied.production_queue = vec![training(UnitKind::Steward)];
    let v = units(&[occupied], Some(&player), PlayerId(0));
    assert_ne!(offer(&v, UnitKind::Steward), Some(1));
}

#[wasm_bindgen_test]
fn units_on_offer_use_a_free_producer_and_only_the_current_upgrade() {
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
    let v = units(&[full, free, future], Some(&player), PlayerId(0));
    assert_eq!(offer(&v, UnitKind::ManAtArms), Some(1));
    assert_eq!(offer(&v, UnitKind::Militia), None);
    assert_eq!(offer(&v, UnitKind::Archer), None);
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
        let v = units(sites, Some(&player), PlayerId(0));
        [UnitKind::Steward, UnitKind::Villager].map(|kind| offer(&v, kind))
    };
    let mut occupied = building(1);
    occupied.production_queue = vec![training(UnitKind::Steward)];
    let mut full = building(2);
    full.production_queue = vec![training(UnitKind::Villager); aoe_protocol::MAX_PRODUCTION_QUEUE];
    let ready = Some(Availability::Ready as u8);
    let mut sites = vec![occupied, full];
    for id in 3..103 {
        let mut copy = sites[id % 2].clone();
        copy.id = aoe_core::EntityId(id as u32);
        sites.push(copy);
    }
    assert_eq!(
        unit_codes(&sites),
        [Some(Availability::QueueFull as u8), ready]
    );
    sites.push(building(103));
    assert_eq!(unit_codes(&sites), [ready, ready]);
    sites.reverse();
    assert_eq!(unit_codes(&sites), [ready, ready]);
}

#[wasm_bindgen_test]
fn an_imperial_replacement_is_the_only_offer_in_both_views() {
    use crate::building_ui::{availability, content};
    use aoe_simulation as sim;
    use sim::civilisation::{
        CivilisationRules, ImportedResearch, ImportedUnit, ResearchBaseline, TrainingSite,
        UnitUpgrade,
    };
    let owner = PlayerId(0);
    let mut profile = CivilisationRules::new(1);
    let mut range = building(1);
    range.kind = aoe_protocol::BuildingKind::ArcheryRange;
    let site = sim::BuildingKind::ArcheryRange;
    let upgrade = sim::Tech::from_imported_slot(1).unwrap();
    let imperial = sim::UnitKind::from_imported_land(319).unwrap();
    let last = UnitKind::from_code(imperial as u16).unwrap();
    profile.add_imported_unit(ImportedUnit {
        native_id: 3001,
        name: "Royal skirmisher".into(),
        age: sim::Age::Imperial,
        combat: sim::UnitCombat {
            kind: imperial,
            ..*sim::unit_combat(sim::UnitKind::EliteSkirmisher)
        },
        training_sites: vec![TrainingSite {
            building: site,
            required: None,
            seconds: 22,
        }],
        required: Some(upgrade),
        counted_prerequisites: Some(sim::civilisation::ResearchPrerequisites {
            technologies: sim::Tech::EliteSkirmisher.bit(),
            required: 1,
        }),
        projectile: None,
        range_hundredths: [0, 500],
        stat_effects: vec![],
        unit_class: 0,
    });
    profile.add_imported_research(
        upgrade,
        ImportedResearch {
            native_id: 3002,
            name: "Royal skirmisher".into(),
            site,
            age: sim::Age::Imperial,
            baseline: ResearchBaseline {
                cost: Default::default(),
                seconds: 10,
                requirement: Some(sim::civilisation::ResearchPrerequisites {
                    technologies: sim::Tech::EliteSkirmisher.bit(),
                    required: 1,
                }),
            },
            upgrades: vec![UnitUpgrade {
                from: sim::UnitKind::EliteSkirmisher,
                to: imperial,
            }],
        },
    );
    let content = sim::BrowserContent::decode(&sim::browser_content_for(Some(&profile))).unwrap();
    let native = content::fixture_roster(owner, [(owner, profile)]);
    let content = content.bind(native.owner().unwrap());
    let old = content::replace_seat_rules(Some(std::sync::Arc::new(content)));
    let old_roster = content::replace_native_roster(Some(native));
    assert_eq!(content::unit_class(last), aoe_core::UnitClass::Ranged);
    assert_eq!(content::line(last), UnitKind::Skirmisher);
    let mut player = player();
    player.age = Age::Imperial;
    for (mask, expected) in [
        (0, UnitKind::Skirmisher),
        (Tech::EliteSkirmisher.bit(), UnitKind::EliteSkirmisher),
        // The last step alone cannot skip the intermediate promotion.
        (upgrade.bit(), UnitKind::Skirmisher),
        (Tech::EliteSkirmisher.bit() | upgrade.bit(), last),
    ] {
        player.researched = mask;
        let far = units([&range], Some(&player), owner);
        for kind in [UnitKind::Skirmisher, UnitKind::EliteSkirmisher, last] {
            let code = availability::training(&range, Some(&player), owner, kind).number();
            assert_eq!(offer(&far, kind), (kind == expected).then_some(1));
            assert_eq!(code, if kind == expected { 1.0 } else { 0.0 });
        }
        assert_eq!(content::current(UnitKind::Skirmisher, mask), expected);
    }
    content::replace_seat_rules(old);
    content::replace_native_roster(old_roster);
}

#[wasm_bindgen_test]
fn shelter_filter_uses_the_seats_actual_unit_class() {
    use super::super::garrison::shelter_accepts;
    use crate::building_ui::content;
    use aoe_protocol::BuildingKind;
    use aoe_simulation as sim;

    for (class, admitted) in [
        (aoe_core::UnitClass::Infantry, true),
        (aoe_core::UnitClass::Cavalry, false),
    ] {
        let mut seat = sim::BrowserContent::decode(&sim::browser_content()).unwrap();
        let mut unit = seat.units.pop().unwrap();
        unit.combat.kind = sim::UnitKind::from_imported_land(319).unwrap();
        unit.class = class;
        let kind = UnitKind::from_code(unit.combat.kind as u16).unwrap();
        seat.units.push(unit);
        let old = content::replace_seat_rules(Some(std::sync::Arc::new(seat)));
        assert_eq!(shelter_accepts(BuildingKind::TownCenter, kind), admitted);
        assert!(shelter_accepts(BuildingKind::Castle, kind));
        content::replace_seat_rules(old);
    }
}

#[wasm_bindgen_test]
fn spies_castle_button_uses_the_live_eligible_realms_and_price() {
    let mut castle = building(1);
    castle.kind = aoe_protocol::BuildingKind::Castle;
    let mut p = player();
    p.age = Age::Imperial;
    let code = |p: &GameplayPlayerState| {
        report([&castle], Some(p), p.player, 0)[4 + Tech::Spies as usize * 2]
    };
    assert_eq!(code(&p), 16.0);
    p.spies.targets.push(PlayerId(2));
    p.spies.gold = 11000;
    assert_eq!(code(&p), 7.0);
    p.stockpile.gold = p.spies.gold;
    assert_eq!(code(&p), 1.0);
}
