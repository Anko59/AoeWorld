//! `Context` (`ai/aoe_ai/context.py`): what one decision reads, spends and measures.
use aoe_sdk::{BuildingKind, UnitKind};

use super::fake::{FakeWorld, base, building, soldier, unit_of, with_context};
use crate::blackboard::Blackboard;
use crate::config::Config;

#[test]
fn soldiers_a_general_leads_take_his_orders_not_ours() {
    let (mut units, buildings) = base(2);
    let mut led = soldier(302, (55, 55));
    led.commanded_by = Some(900);
    units.extend([soldier(300, (55, 55)), soldier(301, (56, 55)), led]);
    let world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let (ids, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        let army: Vec<u32> = ctx.army.iter().map(|u| u.id).collect();
        let led: Vec<u32> = ctx.led.iter().map(|u| u.id).collect();
        (army, led)
    });
    assert_eq!(ids, (vec![300, 301], vec![302]));
}

#[test]
fn only_queued_units_count_against_free_population() {
    let (units, mut buildings) = base(3);
    buildings[0].queue_length = 3;
    buildings[0].queued_units = vec![UnitKind::Villager; 2];
    buildings[0].queued_technologies = vec![aoe_sdk::Tech::Loom];
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    buildings[1].queue_length = 1;
    buildings[1].queued_units = vec![UnitKind::Militia];
    let world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let (free, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        assert_eq!(ctx.queued, 3);
        ctx.free_population()
    });
    assert_eq!(free, 10 - 4 - 3);
}

#[test]
fn combat_lines_count_soldiers_warships_queued_units_and_garrisons_by_line() {
    let (mut units, mut buildings) = base(4);
    let mut dead = soldier(310, (55, 55));
    dead.alive = false;
    units.extend([
        soldier(300, (55, 55)),
        soldier(301, (56, 55)),
        unit_of(302, UnitKind::WarGalley, (80, 80)),
        dead,
    ]);
    buildings[0].queue_length = 1;
    buildings[0].queued_units = vec![UnitKind::Spearman];
    buildings[0].garrison = vec![
        (400, UnitKind::Archer, 30, 30),
        (401, UnitKind::Spearman, 0, 30),
        (402, UnitKind::Villager, 25, 25),
    ];
    let world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let (total, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.combat_lines().values().sum::<u32>()
    });
    assert_eq!(
        total,
        2 + 1 + 1 + 1,
        "two soldiers, a warship, a queued spearman and a garrisoned archer"
    );
}
