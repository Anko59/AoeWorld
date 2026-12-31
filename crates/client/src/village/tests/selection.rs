use super::super::selection::{Selection, box_members};
use aoe_core::{EntityId, PlayerId, ScreenPoint};
use aoe_protocol::UnitKind;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn captains_can_join_formations_while_patrol_uses_stance_eligibility() {
    use super::super::orders::{can_choose_stance, can_form};

    assert!(can_form(UnitKind::General));
    assert!(can_choose_stance(UnitKind::General));
    assert!(!super::super::orders::can_patrol(UnitKind::General));
    assert!(can_form(UnitKind::Captain));
    assert!(!can_choose_stance(UnitKind::Captain));
    assert!(can_choose_stance(UnitKind::Militia));
    assert!(can_choose_stance(UnitKind::Galley));
    assert!(!can_form(UnitKind::Galley));
}

#[wasm_bindgen_test]
fn idle_finder_updates_jobs_removals_and_cycles_in_id_order() {
    use super::super::selection::IdleFinder;
    use aoe_protocol::UnitTask;
    let mut finder = IdleFinder::default();
    let mut unit = super::workers::villager(UnitTask::Idle);
    for id in [7, 2, 4] {
        unit.id = EntityId(id);
        finder.update(&unit, true);
    }
    assert_eq!(finder.len(), 3);
    for id in [2, 4, 7, 2] {
        assert_eq!(finder.next(), Some(EntityId(id)));
    }
    finder.clear();
    for id in [7, 2, 4] {
        unit.id = EntityId(id);
        finder.update(&unit, true);
    }
    assert_eq!(
        finder.next(),
        Some(EntityId(4)),
        "Camera snapshots keep the cursor"
    );
    unit.id = EntityId(4);
    unit.moving = true;
    finder.update(&unit, true);
    unit.id = EntityId(7);
    finder.remove(unit.id);
    assert_eq!(finder.next(), Some(EntityId(2)));
    unit.id = EntityId(2);
    // An owner change or an ineligible kind removes it from the index.
    finder.update(&unit, false);
    assert_eq!(finder.len(), 0);
    assert_eq!(finder.next(), None);
    unit.moving = false;
    for task in [
        UnitTask::Building,
        UnitTask::Gathering,
        UnitTask::Returning,
        UnitTask::Dying,
    ] {
        unit.task = task;
        finder.update(&unit, true);
        assert_eq!(finder.len(), 0, "{task:?}");
    }
    unit.task = UnitTask::Carrying;
    finder.update(&unit, true);
    assert_eq!(finder.len(), 1, "An idle worker can still carry resources");
    unit.auto_scout = true;
    finder.update(&unit, true);
    assert_eq!(finder.len(), 0, "Auto-scout waiting for a route is working");
}

#[wasm_bindgen_test]
fn box_selects_every_owned_unit_inside_in_either_drag_direction() {
    let candidates = [
        (EntityId(1), PlayerId(0), ScreenPoint { x: 20.0, y: 30.0 }),
        (EntityId(2), PlayerId(0), ScreenPoint { x: 40.0, y: 50.0 }),
        (EntityId(3), PlayerId(1), ScreenPoint { x: 30.0, y: 40.0 }),
        (EntityId(4), PlayerId(0), ScreenPoint { x: 90.0, y: 10.0 }),
    ];
    let a = ScreenPoint { x: 10.0, y: 20.0 };
    let b = ScreenPoint { x: 50.0, y: 60.0 };
    for (start, end) in [(a, b), (b, a)] {
        assert_eq!(
            box_members(candidates, PlayerId(0), start, end),
            vec![EntityId(1), EntityId(2)]
        );
    }
}

#[wasm_bindgen_test]
fn building_and_units_are_exclusive_and_type_selection_is_visible_and_owned() {
    let mut selected = Selection::default();
    selected.units = vec![EntityId(1), EntityId(2)];
    selected.building(EntityId(7));
    assert!(selected.units.is_empty());
    assert_eq!(selected.building_id, Some(EntityId(7)));
    selected.same_kind(
        [
            (EntityId(1), PlayerId(0), UnitKind::Villager, true),
            (EntityId(2), PlayerId(0), UnitKind::Villager, false),
            (EntityId(3), PlayerId(0), UnitKind::Scout, true),
            (EntityId(4), PlayerId(1), UnitKind::Villager, true),
        ],
        PlayerId(0),
        UnitKind::Villager,
    );
    assert_eq!(selected.units, vec![EntityId(1)]);
    assert_eq!(selected.building_id, None);
}

#[wasm_bindgen_test]
fn resources_are_exclusive_with_units_and_buildings() {
    let mut selected = Selection::default();
    selected.building(EntityId(1));
    selected.resource(42);
    assert!(selected.units.is_empty());
    assert_eq!(selected.building_id, None);
    assert_eq!(selected.resource_id, Some(42));
    selected.units(vec![EntityId(2)]);
    assert_eq!(selected.resource_id, None);
}

#[wasm_bindgen_test]
fn building_group_selection_is_owned_on_screen_and_exclusive_with_units_and_resources() {
    use aoe_protocol::BuildingKind;
    let mut selected = Selection::default();
    selected.same_buildings(
        [
            (EntityId(1), PlayerId(0), BuildingKind::Barracks, true),
            (EntityId(2), PlayerId(0), BuildingKind::Barracks, true),
            (EntityId(3), PlayerId(1), BuildingKind::Barracks, true),
            (EntityId(4), PlayerId(0), BuildingKind::Barracks, false),
            (EntityId(5), PlayerId(0), BuildingKind::Stable, true),
        ],
        PlayerId(0),
        BuildingKind::Barracks,
        EntityId(2),
    );
    assert_eq!(selected.buildings, [EntityId(1), EntityId(2)]);
    assert_eq!(selected.building_id, Some(EntityId(2)));
    assert!(selected.units.is_empty());
    selected.units(vec![EntityId(9)]);
    assert!(selected.buildings.is_empty());
    selected.building(EntityId(8));
    assert_eq!(selected.buildings, [EntityId(8)]);
    selected.resource(42);
    assert!(selected.buildings.is_empty());
}

#[wasm_bindgen_test]
fn villager_jobs_follow_the_task_load_and_gathering() {
    use super::super::selection::job_of;
    use aoe_protocol::{CarriedResource, ResourceKind, UnitTask};
    let mut unit = super::workers::villager(UnitTask::Gathering);
    unit.gathering = Some(ResourceKind::Wood);
    assert_eq!(job_of(&unit), 1, "wood gathering");
    unit.gathering = Some(ResourceKind::Food);
    assert_eq!(job_of(&unit), 0, "food gathering");
    unit.gathering = None;
    unit.carried = Some(CarriedResource {
        kind: ResourceKind::Gold,
        amount: 5,
    });
    unit.task = UnitTask::Returning;
    assert_eq!(job_of(&unit), 2, "carrying gold back");
    unit.carried = None;
    unit.task = UnitTask::Farming;
    assert_eq!(job_of(&unit), 0, "farming needs no load");
    unit.task = UnitTask::Building;
    assert_eq!(job_of(&unit), 4, "building");
    unit.task = UnitTask::Idle;
    assert_eq!(job_of(&unit), 5, "idle");
    unit.task = UnitTask::Moving;
    assert_eq!(job_of(&unit), 5, "moving without a job is idle");
}

#[wasm_bindgen_test]
fn portrait_clicks_follow_the_panel_modifiers() {
    use super::super::selection::narrow_by_portrait;
    let kinds = |id: EntityId| match id.0 {
        0 => Some(UnitKind::Scout),
        2 | 3 => Some(UnitKind::Villager),
        _ => None,
    };
    let group = [EntityId(0), EntityId(2), EntityId(3)];
    let ids = |v: Vec<EntityId>| v.into_iter().map(|id| id.0).collect::<Vec<_>>();
    assert_eq!(
        ids(narrow_by_portrait(&group, EntityId(2), kinds, false, false)),
        [2]
    );
    assert_eq!(
        ids(narrow_by_portrait(&group, EntityId(0), kinds, true, false)),
        [2, 3]
    );
    assert_eq!(
        ids(narrow_by_portrait(&group, EntityId(2), kinds, false, true)),
        [2, 3]
    );
    assert_eq!(
        ids(narrow_by_portrait(&group, EntityId(2), kinds, true, true)),
        [0]
    );
    // An unknown clicked kind leaves a Ctrl-selection untouched.
    assert_eq!(
        ids(narrow_by_portrait(&group, EntityId(9), kinds, false, true)),
        [0, 2, 3]
    );
}

#[wasm_bindgen_test]
fn bottom_menu_shift_selection_toggles_units_and_buildings_individually() {
    let mut selection = Selection::default();
    selection.units(vec![EntityId(9)]);
    selection.toggle_building(EntityId(7));
    selection.toggle_building(EntityId(4));
    assert_eq!(selection.units, [EntityId(9)]);
    assert_eq!(selection.buildings, [EntityId(4), EntityId(7)]);
    assert_eq!(selection.building_id, Some(EntityId(7)));
    selection.toggle_building(EntityId(7));
    selection.toggle_unit(EntityId(9));
    assert!(selection.units.is_empty());
    assert_eq!(selection.building_id, Some(EntityId(4)));
    assert_eq!(selection.buildings, [EntityId(4)]);
}

#[wasm_bindgen_test]
fn bottom_menu_combat_capabilities_follow_the_current_unit_stats() {
    use aoe_protocol::UnitKind as U;
    let stance = super::super::orders::can_choose_stance;
    let formation = super::super::orders::can_form;
    for unit in [
        U::Scout,
        U::LightCavalry,
        U::CavalryArcher,
        U::BombardCannon,
        U::TrebuchetUnpacked,
    ] {
        assert!(stance(unit));
        assert!(formation(unit));
    }
    assert!(formation(U::Monk));
    assert!(!stance(U::Monk));
    for unit in [U::Galleon, U::Hulk, U::CannonGalleon] {
        assert!(stance(unit));
        assert!(!formation(unit));
    }
    for unit in [
        U::Villager,
        U::Steward,
        U::Vassal,
        U::FishingShip,
        U::TradeCog,
    ] {
        assert!(!stance(unit));
        assert!(!formation(unit));
    }
}

#[wasm_bindgen_test]
fn every_trainable_fighter_gets_stance_and_formation_commands() {
    use aoe_protocol::UnitKind as U;
    let units = &crate::building_ui::content::rules().units;
    let mut fighters = 0;
    for kind in U::ALL {
        let combat = &units[kind as usize].combat;
        if combat.training.is_none()
            || combat.attack == 0
            || matches!(kind, U::Villager | U::Captain)
        {
            continue;
        }
        fighters += 1;
        assert!(
            super::super::orders::can_choose_stance(kind),
            "{kind:?} stance"
        );
        assert_eq!(
            super::super::orders::can_form(kind),
            !kind.is_naval(),
            "{kind:?} formation"
        );
    }
    assert!(
        fighters > 20,
        "only {fighters} trainable fighters were checked"
    );
}

#[wasm_bindgen_test]
fn selection_keeps_ten_thousand_units() {
    let mut selection = Selection::default();
    let units = (0..10_000).map(EntityId).collect::<Vec<_>>();
    selection.units(units.clone());
    assert_eq!(selection.units, units);
}
