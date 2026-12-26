use crate::playground::game::network::{merge_buildings, removed_buildings};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_protocol::{BuildingKind, ConstructionState, GameplayBuildingState, MAX_ECONOMY_BUILDINGS};
use wasm_bindgen_test::wasm_bindgen_test;

pub(super) fn building(id: usize) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(id as u32),
        player: PlayerId(0),
        kind: BuildingKind::TownCenter,
        footprint: TileRect {
            min: TileCoord::new(0, 0),
            max: TileCoord::new(4, 4),
        },
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 2400,
        max_hp: 2400,
        los: 8,
        food_remaining: None,

        production_queue: vec![],
        last_hit: None,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
        age: aoe_protocol::Age::Dark,
    }
}

/// The kept list after a message, or none when it would outgrow its limit.
fn merged(
    mut rows: Vec<GameplayBuildingState>,
    changed: Vec<GameplayBuildingState>,
    removals: &[EntityId],
) -> Option<Vec<GameplayBuildingState>> {
    let gone = removed_buildings(&rows, &changed, removals)?;
    merge_buildings(&mut rows, changed, &gone);
    Some(rows)
}

fn ids(rows: &[GameplayBuildingState]) -> Vec<u32> {
    rows.iter().map(|b| b.id.0).collect()
}

#[wasm_bindgen_test]
fn building_deltas_enforce_the_merged_limit_and_allow_replacements_and_removals() {
    // The complete retained-world cap is independent of the wire-message cap.
    // Keep the actual boundary exercised, including atomic overflow rejection.
    const LIMIT: usize = aoe_protocol::MAX_RETAINED_BUILDINGS;
    let retained: Vec<_> = (0..LIMIT).map(building).collect();
    let next = || vec![building(LIMIT + 99)];
    assert!(removed_buildings(&retained, &next(), &[]).is_none());
    let absent = EntityId((LIMIT + 1) as u32);
    assert!(removed_buildings(&retained, &next(), &[absent]).is_none());
    let replaced = merged(retained, vec![building(0)], &[]).unwrap();
    assert_eq!(replaced.len(), LIMIT);
    let swapped = merged(replaced, next(), &[EntityId(0)]).unwrap();
    assert_eq!(swapped.len(), LIMIT);
    assert_eq!(swapped[0].id, EntityId(1));
    assert_eq!(swapped[LIMIT - 1].id, EntityId((LIMIT + 99) as u32));
    assert!(removed_buildings(&swapped, &[building(LIMIT + 100)], &[]).is_none());
}

#[wasm_bindgen_test]
fn retained_buildings_can_span_multiple_bounded_messages() {
    let retained: Vec<_> = (0..MAX_ECONOMY_BUILDINGS).map(building).collect();
    let merged =
        merged(retained, vec![building(MAX_ECONOMY_BUILDINGS)], &[]).expect("another batch");
    assert_eq!(merged.len(), MAX_ECONOMY_BUILDINGS + 1);
}

#[wasm_bindgen_test]
fn building_deltas_keep_the_list_ordered_whatever_changes() {
    let rows: Vec<_> = [2, 4, 6, 8].map(building).into();
    let mut hurt = building(4);
    hurt.hp = 1;
    // 8 is both changed and removed: it stays. 5 was never known.
    let mut healed = building(8);
    healed.hp = 7;
    let changed = vec![building(1), building(3), hurt, healed, building(9)];
    let rows = merged(rows, changed, &[EntityId(5), EntityId(6), EntityId(8)]).unwrap();
    assert_eq!(ids(&rows), [1, 2, 3, 4, 8, 9]);
    assert_eq!((rows[3].hp, rows[4].hp), (1, 7));
    let rows = merged(rows, vec![], &[EntityId(1), EntityId(9)]).unwrap();
    assert_eq!(ids(&rows), [2, 3, 4, 8]);
    assert_eq!(ids(&merged(vec![], vec![building(3)], &[]).unwrap()), [3]);
}

#[wasm_bindgen_test]
fn only_what_the_far_view_draws_of_a_building_changes_its_sites() {
    use crate::playground::game::strategic::changed_sites;
    let before = vec![building(1), building(2)];
    let changed = |edit: fn(&mut GameplayBuildingState)| {
        let mut after = before.clone();
        edit(&mut after[1]);
        let changed = changed_sites(&before, &after);
        assert!(changed.iter().all(|id| *id == EntityId(2)));
        !changed.is_empty()
    };
    assert!(!changed(|_| {}));
    assert!(!changed(|b| b.hp -= 1));
    assert!(!changed(|b| b.farm_reseeds += 1));
    assert!(changed(|b| b.hp = 0));
    assert!(changed(|b| b.player = PlayerId(1)));
    assert!(changed(|b| b.kind = BuildingKind::Castle));
    assert!(changed(|b| b.age = aoe_protocol::Age::Castle));
    assert!(changed(|b| b.footprint.max.x += 1));
    let ids = |after: &[GameplayBuildingState]| Vec::from_iter(changed_sites(&before, after));
    assert_eq!(ids(&before[..1]), [EntityId(2)]);
    // A finished road is no site, but the far view draws it.
    let mut road = building(3);
    road.kind = BuildingKind::Road;
    let mut laid = before.clone();
    laid.push(road);
    assert_eq!(ids(&laid), [EntityId(3)]);
}

#[wasm_bindgen_test]
fn sites_follow_changes_of_map_and_colours_between_building_messages() {
    use crate::playground::game::strategic::{all_sites_due, note_sites};

    let village = crate::playground::game::village::Village::default();
    let owner = PlayerId(0);
    let team = [10, 20, 30];
    let initial = [building(1), building(2)];
    note_sites(&village, &[], &initial);
    assert!(village.sites_due.borrow().is_empty());
    assert!(all_sites_due(&village, owner, team, false));
    for _ in 0..100 {
        assert!(!all_sites_due(&village, owner, team, false));
    }

    let mut after = [building(2), building(4)];
    after[0].hp -= 1;
    after[1].kind = BuildingKind::Road;
    note_sites(&village, &initial, &after);
    assert!(!all_sites_due(&village, owner, team, false));
    assert_eq!(
        Vec::from_iter(village.sites_due.take()),
        [EntityId(1), EntityId(4)]
    );
    assert!(village.crossings_due.get());
    assert!(all_sites_due(&village, owner, team, true));
    assert!(!all_sites_due(&village, owner, team, false));
    assert!(all_sites_due(&village, PlayerId(2), team, false));
    assert!(all_sites_due(&village, PlayerId(2), [4; 3], false));
    village.sites_sent.set(None);
    assert!(all_sites_due(&village, PlayerId(2), [4; 3], false));
}

#[wasm_bindgen_test]
fn a_hidden_page_catches_up_from_the_current_sites_after_many_changes() {
    use crate::playground::game::strategic::{all_sites_due, note_sites};

    let village = crate::playground::game::village::Village::default();
    let due = || all_sites_due(&village, PlayerId(0), [0; 3], false);
    assert!(due());
    let batch: Vec<_> = (1..=MAX_ECONOMY_BUILDINGS).map(building).collect();
    note_sites(&village, &[], &batch);
    assert_eq!(village.sites_due.borrow().len(), batch.len());
    note_sites(&village, &[], &[building(batch.len() + 1)]);
    assert!(village.sites_due.borrow().is_empty());
    assert!(due());
    assert!(!due());
}

#[wasm_bindgen_test]
fn selected_buildings_are_looked_up_in_list_order() {
    let known: Vec<_> = (1..6).map(building).collect();
    let mut selected = crate::playground::game::village::selection::Selection::default();
    assert_eq!(selected.buildings_in(&known).count(), 0);
    selected.building(EntityId(4));
    selected.buildings = vec![EntityId(2), EntityId(4), EntityId(9)];
    let found: Vec<_> = selected.buildings_in(&known).map(|b| b.id.0).collect();
    assert_eq!(found, [2, 4]);
}

fn rich_player(researched: u128) -> aoe_protocol::GameplayPlayerState {
    aoe_protocol::GameplayPlayerState {
        player: PlayerId(0),
        age: aoe_protocol::Age::Castle,
        researched,
        stockpile: aoe_protocol::Stockpile {
            food: 10000,
            wood: 10000,
            gold: 10000,
            stone: 10000,
        },
        population_used: 5,
        population_cap: 100,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::ALL.len()],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        research_discounts: Vec::new(),
        market_prices: Default::default(),
    }
}

#[wasm_bindgen_test]
fn build_menu_snapshot_keeps_costs_prerequisites_and_fresh_player_state() {
    use crate::building_ui::availability::BuildMenu;
    let mut player = rich_player(0);
    player.stockpile.wood = 61;
    let mill = 1 << BuildingKind::Mill as u8;
    let menu = BuildMenu::new(Some(&player), mill, true, false);
    assert!(menu.enabled(BuildingKind::Farm, 1));
    assert!(!menu.enabled(BuildingKind::Farm, 2));
    assert!(!BuildMenu::new(Some(&player), 0, true, false).enabled(BuildingKind::Farm, 1));
    assert!(!BuildMenu::new(Some(&player), mill, false, false).enabled(BuildingKind::Farm, 1));
    assert!(!BuildMenu::new(None, mill, true, false).enabled(BuildingKind::Farm, 1));
    // A menu owns its per-update inputs. The next update must take new inputs,
    // rather than retaining a world/player cache across HUD calls.
    player.stockpile.wood = 0;
    assert!(menu.enabled(BuildingKind::Farm, 1));
    assert!(!BuildMenu::new(Some(&player), mill, true, false).enabled(BuildingKind::Farm, 1));
    player.stockpile.wood = 10_000;
    player.age = aoe_protocol::Age::Dark;
    assert!(!BuildMenu::new(Some(&player), mill, true, false).enabled(BuildingKind::Castle, 1));
    player.age = aoe_protocol::Age::Castle;
    assert!(BuildMenu::new(Some(&player), mill, true, false).enabled(BuildingKind::Castle, 1));
}

#[wasm_bindgen_test]
fn training_buttons_allow_fifteen_entries_with_housing() {
    use crate::building_ui::availability::training;
    let mut b = building(1);
    let player = rich_player(0);
    for _ in 0..15 {
        assert_eq!(
            training(
                &b,
                Some(&player),
                PlayerId(0),
                aoe_protocol::UnitKind::Villager
            )
            .number(),
            1.0
        );
        b.production_queue.push(aoe_protocol::ProductionState {
            id: 1,
            kind: aoe_protocol::ProductionKind::Unit(aoe_protocol::UnitKind::Villager),
            progress_ticks: 0,
            total_ticks: 500,
        });
    }
    assert_eq!(
        training(
            &b,
            Some(&player),
            PlayerId(0),
            aoe_protocol::UnitKind::Villager
        )
        .number(),
        crate::building_ui::availability::Availability::QueueFull.number()
    );
}

#[wasm_bindgen_test]
fn production_lines_expose_only_the_current_unit_and_next_technology() {
    use crate::building_ui::{
        availability::{primary_training, research, training},
        content,
    };
    use aoe_protocol::{Tech, UnitKind};
    let mut b = building(1);
    b.kind = BuildingKind::Barracks;
    for (mask, current, next) in [
        (0, UnitKind::Militia, Some(Tech::ManAtArms)),
        (
            Tech::ManAtArms.bit(),
            UnitKind::ManAtArms,
            Some(Tech::LongSwordsman),
        ),
        (
            Tech::ManAtArms.bit() | Tech::LongSwordsman.bit(),
            UnitKind::LongSwordsman,
            None,
        ),
    ] {
        let player = rich_player(mask);
        assert_eq!(primary_training(&b, Some(&player)), Some(current));
        for unit in [
            UnitKind::Militia,
            UnitKind::ManAtArms,
            UnitKind::LongSwordsman,
        ] {
            assert_eq!(
                training(&b, Some(&player), PlayerId(0), unit).number() == 1.0,
                unit == current
            );
        }
        for tech in [Tech::ManAtArms, Tech::LongSwordsman] {
            let status = research(
                &b,
                Some(&player),
                PlayerId(0),
                u32::MAX,
                false,
                &content::rules().techs[tech as usize],
            )
            .number();
            assert_eq!(status == 1.0, Some(tech) == next);
            if Some(tech) != next {
                assert!(status == 0.0 || status == 3.0);
            }
        }
    }
}

#[wasm_bindgen_test]
fn research_availability_uses_the_discount_in_the_seated_browser_rules() {
    use crate::building_ui::{
        availability::{Availability, research},
        content,
    };
    use aoe_protocol::Tech;
    use aoe_simulation::civilisation::CivilisationRules;

    let owner = PlayerId(0);
    let mut civ = CivilisationRules::new(1);
    civ.set_research_cost_factors([10_000, 9_500, 9_000, 8_500]);
    let native = content::fixture_roster(owner, [(owner, civ)]);
    let old = content::replace_native_roster(Some(native));
    let mut player = rich_player(Tech::FeudalAge.bit() | Tech::CastleAge.bit());
    player.stockpile.gold = 45;
    let result = research(
        &building(1),
        Some(&player),
        owner,
        0,
        false,
        &content::rules().techs[Tech::Loom as usize],
    );
    content::replace_native_roster(old);
    assert!(matches!(result, Availability::Ready));
}

#[wasm_bindgen_test]
fn age_technology_line_exposes_only_its_current_step() {
    use crate::building_ui::{availability::research, content};
    use aoe_protocol::{Age, Tech};
    let b = building(1);
    for (age, mask, next) in [
        (Age::Dark, 0, Some(Tech::FeudalAge)),
        (Age::Feudal, Tech::FeudalAge.bit(), Some(Tech::CastleAge)),
        (
            Age::Castle,
            Tech::FeudalAge.bit() | Tech::CastleAge.bit(),
            None,
        ),
    ] {
        let mut player = rich_player(mask);
        player.age = age;
        for tech in [Tech::FeudalAge, Tech::CastleAge] {
            let status = research(
                &b,
                Some(&player),
                PlayerId(0),
                u32::MAX,
                false,
                &content::rules().techs[tech as usize],
            )
            .number();
            assert_eq!(status == 1.0, Some(tech) == next);
            if Some(tech) != next {
                assert!(status == 0.0 || status == 3.0);
            }
        }
    }
}

#[wasm_bindgen_test]
fn training_buttons_allow_queues_at_or_above_population_space() {
    use crate::building_ui::availability::{Availability, training};
    let b = building(1);
    let mut p = rich_player(0);
    for used in [100, 101] {
        p.population_used = used;
        assert!(matches!(
            training(&b, Some(&p), PlayerId(0), aoe_protocol::UnitKind::Villager),
            Availability::Ready
        ));
    }
    p.population_cap = 105;
    assert_eq!(
        training(&b, Some(&p), PlayerId(0), aoe_protocol::UnitKind::Villager).number(),
        1.0
    );
}

#[wasm_bindgen_test]
fn age_progress_follows_only_the_owners_age_research_on_any_building() {
    use super::super::building_panel::age_research_progress as progress;
    use aoe_protocol::{ProductionKind, ProductionState, Tech};
    let research = |tech, done, total| ProductionState {
        id: 1,
        kind: ProductionKind::Technology(tech),
        progress_ticks: done,
        total_ticks: total,
    };
    let mut centre = building(1);
    let mut mill = building(2);
    assert_eq!(progress(&[centre.clone(), mill.clone()], PlayerId(0)), None);
    // Ordinary technologies are not age-ups.
    mill.production_queue = vec![research(Tech::Loom, 10, 20)];
    assert_eq!(progress(&[mill.clone()], PlayerId(0)), None);
    centre.production_queue = vec![research(Tech::CastleAge, 30, 120)];
    let list = [mill.clone(), centre.clone()];
    assert_eq!(progress(&list, PlayerId(0)), Some((2, 0.25)));
    // An opponent's age-up and a zero-length research never leak through.
    assert_eq!(progress(&list, PlayerId(1)), None);
    centre.production_queue = vec![research(Tech::ImperialAge, 5, 0)];
    assert_eq!(progress(&[centre], PlayerId(0)), Some((3, 1.0)));
}
