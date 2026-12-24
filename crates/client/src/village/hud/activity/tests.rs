use super::*;
use aoe_core::TileRect;
use aoe_protocol::{
    Age, BuildingKind, ConstructionState, ProductionKind, ProductionState, Tech, UnitKind,
};

fn producer(id: u32, queue: &[UnitKind]) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(id),
        player: PlayerId(0),
        kind: BuildingKind::TownCenter,
        footprint: TileRect::from_xywh(id as i32 * 10, 10, 4, 4),
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 1000,
        max_hp: 1000,
        los: 6,
        food_remaining: None,
        production_queue: queue
            .iter()
            .enumerate()
            .map(|(index, &kind)| ProductionState {
                id: index as u64 + 1,
                kind: ProductionKind::Unit(kind),
                progress_ticks: 0,
                total_ticks: 100,
            })
            .collect(),

        last_hit: None,
        age: Age::Castle,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
    }
}

#[test]
fn kingdom_activity_groups_all_owned_work_and_chooses_the_leading_active_producer() {
    let mut buildings = vec![
        producer(7, &[UnitKind::Villager, UnitKind::Villager]),
        producer(2, &[UnitKind::Villager]),
        producer(9, &[UnitKind::Villager]),
        producer(10, &[]),
    ];
    buildings[0].production_queue[0].progress_ticks = 25;
    buildings[1].production_queue[0].progress_ticks = 50;
    buildings[2].player = PlayerId(1);
    buildings[3].production_queue.push(ProductionState {
        id: 1,
        kind: ProductionKind::Technology(Tech::Loom),
        progress_ticks: 20,
        total_ticks: 100,
    });
    let summary = summarize(&buildings, PlayerId(0));
    assert_eq!(summary.len(), 2);
    let unit = summary[0];
    assert_eq!(
        (unit.count, unit.progress, unit.building),
        (3, 500, EntityId(2))
    );
    assert!(!unit.research);
    let tech = summary[1];
    assert!(tech.research);
    assert_eq!(
        (tech.kind, tech.count, tech.progress, tech.building),
        (Tech::Loom as u16, 1, 200, EntityId(10))
    );
    buildings.reverse();
    assert_eq!(summarize(&buildings, PlayerId(0)), summary);
}

#[test]
fn kingdom_activity_keeps_all_types_and_ignores_destroyed_or_unfinished_buildings() {
    let mut b = producer(1, &UnitKind::ALL[..8]);
    let summary = summarize(&[b.clone()], PlayerId(0));
    assert_eq!(summary.len(), 8);
    b.hp = 0;
    assert!(summarize(&[b.clone()], PlayerId(0)).is_empty());
    b.hp = 1000;
    b.construction = ConstructionState::UnderConstruction;
    assert!(summarize(&[b], PlayerId(0)).is_empty());
    assert!(summarize(&[], PlayerId(0)).is_empty());
}

#[test]
fn kingdom_activity_only_advances_queue_heads_and_clamps_progress() {
    let mut first = producer(1, &[UnitKind::Villager, UnitKind::Archer]);
    first.production_queue[1].progress_ticks = 90;
    let mut second = producer(2, &[UnitKind::Archer]);
    second.production_queue[0].progress_ticks = 10;
    let summary = summarize(&[first, second], PlayerId(0));
    let archers = summary
        .iter()
        .find(|e| e.kind == UnitKind::Archer as u16)
        .unwrap();
    assert_eq!(
        (archers.count, archers.progress, archers.building),
        (2, 100, EntityId(2))
    );
    let queued = producer(1, &[UnitKind::Villager, UnitKind::Archer]);
    let starting = producer(2, &[UnitKind::Archer]);
    let summary = summarize(&[queued, starting], PlayerId(0));
    let archers = summary
        .iter()
        .find(|e| e.kind == UnitKind::Archer as u16)
        .unwrap();
    assert_eq!(
        archers.building,
        EntityId(2),
        "an active producer wins over waiting work at zero progress"
    );
    let mut full = producer(3, &[UnitKind::Villager]);
    full.production_queue[0].progress_ticks = u64::MAX;
    assert_eq!(summarize(&[full.clone()], PlayerId(0))[0].progress, 1000);
    full.production_queue[0].total_ticks = 0;
    assert_eq!(summarize(&[full], PlayerId(0))[0].progress, 0);
}

#[test]
fn imported_unique_unit_in_production_gets_its_own_row_beside_built_in_units() {
    // Codes past the built-in list are imported units; the table names them by this same code.
    let imported = UnitKind::from_imported_land(0).expect("an imported land unit exists");
    assert!(imported.is_imported());
    let owned = producer(4, &[UnitKind::Villager, imported, imported]);
    let rows = summarize(&[owned], PlayerId(0));
    let row = rows
        .iter()
        .find(|e| !e.research && e.kind == imported as u16)
        .expect("the imported unit has a row");
    assert_eq!((row.count, row.building), (2, EntityId(4)));
    assert!(
        rows.iter()
            .any(|e| !e.research && e.kind == UnitKind::Villager as u16 && e.count == 1)
    );
}

#[test]
fn imported_civilisation_units_are_summarized_without_overflowing() {
    // The last code there is: an imported civilisation unit past every built-in.
    let (code, last) = (0..=u16::MAX)
        .rev()
        .find_map(|code| UnitKind::from_code(code).map(|kind| (code, kind)))
        .expect("unit codes exist");
    let rows = summarize(&[producer(3, &[last, last])], PlayerId(0));
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].research, rows[0].kind, rows[0].count),
        (false, code, 2)
    );
}
