use aoe_core::EntityId;
use aoe_protocol::{
    GameplayClientMessage, UnitKind, decode_gameplay_client, encode_gameplay_client,
};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn right_click_prioritizes_hunt_and_enemy_attack_before_gather_or_move() {
    use crate::unit_visuals::{ClickOrder, click_order};
    use aoe_protocol::UnitKind::*;
    assert_eq!(
        click_order(Villager, false, true, false, true),
        ClickOrder::Hunt
    );
    assert_eq!(
        click_order(Militia, false, true, false, true),
        ClickOrder::Attack
    );
    assert_eq!(
        click_order(Scout, false, false, true, true),
        ClickOrder::Attack
    );
    assert_eq!(
        click_order(Villager, false, false, true, true),
        ClickOrder::Attack
    );
    assert_eq!(
        click_order(Villager, false, false, false, true),
        ClickOrder::Gather
    );
    assert_eq!(
        click_order(Militia, false, false, false, true),
        ClickOrder::Move
    );
    assert_eq!(
        click_order(Villager, true, true, true, true),
        ClickOrder::Move
    );
}

#[wasm_bindgen_test]
fn gather_and_train_encode_the_selected_actor_and_sequence() {
    for message in [
        GameplayClientMessage::GatherOrder {
            sequence: 17,
            entity_id: EntityId(3),
            resource_id: 987654321,
        },
        GameplayClientMessage::TrainOrder {
            sequence: 18,
            building_id: EntityId(5),
            kind: UnitKind::Villager,
        },
    ] {
        assert_eq!(
            decode_gameplay_client(&encode_gameplay_client(&message).unwrap()).unwrap(),
            message
        );
    }
}

#[wasm_bindgen_test]
fn economy_refusals_explain_food_population_ownership_and_exhaustion() {
    use crate::playground::game::map::feedback::order_message;
    use aoe_protocol::CommandResult::*;
    for (result, words) in [
        (RejectedInsufficientFood, "not enough food"),
        (RejectedStewardExists, "already has a Steward"),
        (RejectedNotOwner, "another player"),
        (RejectedInvalidResource, "exhausted"),
    ] {
        assert!(order_message(result, None).contains(words));
    }
}

#[wasm_bindgen_test]
fn actor_hotspots_outside_native_pixels_remain_pickable_without_a_large_ground_hitbox() {
    use crate::unit_visuals::actor_hit;
    let bounds = [90.0, 160.0, 110.0, 190.0];
    let foot = [100.0, 200.0];
    assert!(actor_hit(bounds, foot, [100.0, 175.0], 1.0));
    assert!(actor_hit(bounds, foot, foot, 1.0));
    assert!(!actor_hit(bounds, foot, [106.0, 200.0], 1.0));
    assert!(!actor_hit(bounds, foot, [100.0, 206.0], 1.0));
}

#[wasm_bindgen_test]
fn steward_poses_use_the_king_for_standing_walking_and_death() {
    use crate::unit_visuals::{Pose, lifecycle_pose, unit_pose};
    use aoe_protocol::{GameplayUnitState, UnitTask};
    let mut u = GameplayUnitState {
        id: EntityId(9),
        player: aoe_core::PlayerId(0),
        position: aoe_core::WorldPosition::new(1024, 1024),
        moving: false,
        planning: false,
        facing: 0,
        kind: UnitKind::Steward,
        task: UnitTask::Idle,
        carried: None,
        gathering: None,
        hp: 75,
        max_hp: 75,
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
    };
    assert_eq!(unit_pose(&u, None), Pose::KingStand);
    u.moving = true;
    assert_eq!(unit_pose(&u, None), Pose::KingWalk);
    u.moving = false;
    u.task = UnitTask::Attacking;
    assert_eq!(unit_pose(&u, None), Pose::KingStand);
    u.hp = 0;
    u.task = UnitTask::Dying;
    u.death_tick = Some(aoe_core::Tick(10));
    assert_eq!(unit_pose(&u, None), Pose::KingDie);
    assert_eq!(
        lifecycle_pose(Pose::KingDie, u.death_tick, 31, 20),
        Pose::KingDecay
    );
}

#[wasm_bindgen_test]
fn captain_poses_use_mounted_hero_for_standing_walking_and_death() {
    use crate::unit_visuals::{Pose, lifecycle_pose, unit_pose};
    use aoe_protocol::{GameplayUnitState, UnitTask};
    let mut u = GameplayUnitState {
        id: EntityId(9),
        player: aoe_core::PlayerId(0),
        position: aoe_core::WorldPosition::new(1024, 1024),
        moving: false,
        planning: false,
        facing: 0,
        kind: UnitKind::Captain,
        task: UnitTask::Idle,
        carried: None,
        gathering: None,
        hp: 75,
        max_hp: 75,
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
        home_castle: Some(EntityId(8)),
        managed_by: None,
        commanded_by: None,
        command: Default::default(),
        stance: Default::default(),
    };
    assert_eq!(unit_pose(&u, None), Pose::CaptainStand);
    u.moving = true;
    assert_eq!(unit_pose(&u, None), Pose::CaptainWalk);
    u.moving = false;
    u.task = UnitTask::Attacking;
    assert_eq!(unit_pose(&u, None), Pose::CaptainAttack);
    u.hp = 0;
    u.task = UnitTask::Dying;
    u.death_tick = Some(aoe_core::Tick(10));
    assert_eq!(unit_pose(&u, None), Pose::CaptainDie);
    assert_eq!(
        lifecycle_pose(Pose::CaptainDie, u.death_tick, 47, 20),
        Pose::CaptainDie
    );
    assert_eq!(
        lifecycle_pose(Pose::CaptainDie, u.death_tick, 48, 20),
        Pose::CaptainDecay
    );
}
