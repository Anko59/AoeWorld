use crate::playground::game::village::hud::worker_resource;
use aoe_core::{EntityId, PlayerId, WorldPosition};
use aoe_protocol::{CarriedResource, GameplayUnitState, ResourceKind, UnitKind, UnitTask};
use wasm_bindgen_test::wasm_bindgen_test;

pub(super) fn villager(task: UnitTask) -> GameplayUnitState {
    GameplayUnitState {
        id: EntityId(1),
        player: PlayerId(0),
        position: WorldPosition::new(0, 0),
        moving: false,
        planning: false,
        facing: 0,
        kind: UnitKind::Villager,
        task,
        carried: None,
        gathering: None,
        hp: 25,
        max_hp: 25,
        attack_target: None,
        last_hit: None,
        death_tick: None,
        hunt_target: None,
        death_hunt: None,
        auto_scout: false,
        can_auto_scout: false,
        sergeant: false,
        cargo: 0,
        native_action: None,
        home_castle: None,
        managed_by: None,
        commanded_by: None,
        command: Default::default(),
        stance: Default::default(),
    }
}

/// AoE2's top bar counts every villager on a food, wood, gold or stone job,
/// whatever stage of the job it is in.
#[wasm_bindgen_test]
fn every_stage_of_every_food_job_counts_as_a_food_villager() {
    for task in [
        UnitTask::Gathering,
        UnitTask::Farming,
        UnitTask::Fishing,
        UnitTask::Moving,
        UnitTask::Returning,
        UnitTask::Carrying,
    ] {
        let mut u = villager(task);
        u.gathering = Some(ResourceKind::Food);
        assert_eq!(worker_resource(&u), Some(ResourceKind::Food), "{task:?}");
        u.gathering = Some(ResourceKind::Wood);
        assert_eq!(worker_resource(&u), Some(ResourceKind::Wood), "{task:?}");
    }
    // Hunters and shepherds before the carcass job have only a hunt target.
    for task in [UnitTask::Hunting, UnitTask::Shepherding, UnitTask::Moving] {
        let mut u = villager(task);
        u.hunt_target = Some(EntityId(9));
        assert_eq!(worker_resource(&u), Some(ResourceKind::Food), "{task:?}");
    }
    for task in [
        UnitTask::Idle,
        UnitTask::Building,
        UnitTask::Attacking,
        UnitTask::Moving,
        UnitTask::Carrying,
    ] {
        let mut u = villager(task);
        u.carried = Some(CarriedResource {
            kind: ResourceKind::Food,
            amount: 3,
        });
        assert_eq!(worker_resource(&u), None, "{task:?} without a job");
    }
    let mut dead = villager(UnitTask::Gathering);
    dead.gathering = Some(ResourceKind::Gold);
    dead.hp = 0;
    assert_eq!(worker_resource(&dead), None);
}

/// A Steward's board counts its own living villagers by the resource they work.
#[wasm_bindgen_test]
fn a_stewards_crews_count_only_its_own_villagers_by_resource() {
    let steward = EntityId(9);
    let mut wood = villager(UnitTask::Gathering);
    wood.managed_by = Some(steward);
    wood.gathering = Some(ResourceKind::Wood);
    let mut idle = villager(UnitTask::Idle);
    idle.managed_by = Some(steward);
    let mut dead = wood.clone();
    dead.hp = 0;
    let stranger = villager(UnitTask::Gathering);
    // Managed fishing ships are not villagers: the server's total leaves them out.
    let mut ship = wood.clone();
    ship.kind = UnitKind::FishingShip;
    let units = [wood, idle, dead, stranger, ship];
    assert_eq!(
        crate::playground::game::village::steward::crew_count(units.iter(), steward),
        [0, 1, 0, 0, 1]
    );
}
