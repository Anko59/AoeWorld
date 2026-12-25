//! Combat wire state: hit points, attack target, last hit and the attack order.
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect, WorldPosition};
use aoe_protocol::{
    BuildingKind, GameplayBuildingState, GameplayError, GameplayServerMessage, GameplayUnitState,
    HitState, UnitKind, UnitTask, decode_gameplay_server, encode_gameplay_server,
};

fn unit(hp: u16, task: UnitTask, target: Option<EntityId>) -> GameplayUnitState {
    GameplayUnitState {
        id: EntityId(7),
        player: PlayerId(1),
        position: WorldPosition::new(2_048, 4_096),
        moving: false,
        planning: false,
        facing: 2,
        kind: UnitKind::Militia,
        task,
        carried: None,
        gathering: None,
        hp,
        max_hp: 40,
        attack_target: target,
        last_hit: Some(HitState {
            attacker: EntityId(3),
            tick: Tick(41),
        }),
        death_tick: None,
        hunt_target: None,
        death_hunt: None,
        auto_scout: false,
        can_auto_scout: false,
        sergeant: false,
        cargo_count: 0,
        native_action: None,
        home_castle: None,
        managed_by: None,
        commanded_by: None,
        general: None,
        stance: Default::default(),
    }
}

#[test]
fn trebuchet_native_transition_is_bounded_to_a_live_stationary_trebuchet() {
    let at = Tick(220);
    let mut actor = unit(40, UnitTask::Attacking, Some(EntityId(6)));
    actor.kind = UnitKind::TrebuchetUnpacked;
    actor.native_action = Some(aoe_protocol::NativeAction::TrebuchetTransform(at));
    let message = |unit| GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(42),
        units: vec![unit],
        players: vec![],
        buildings: vec![],
    };
    let bytes = encode_gameplay_server(&message(actor)).unwrap();
    assert_eq!(&bytes[bytes.len() - 6..], &[1, 0, 0xdc, 0x01, 0, 0]);
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message(actor));
    actor.moving = true;
    assert!(encode_gameplay_server(&message(actor)).is_err());
    actor.moving = false;
    actor.kind = UnitKind::Militia;
    assert!(encode_gameplay_server(&message(actor)).is_err());
}

fn center(hp: u16) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(1),
        player: PlayerId(0),
        kind: BuildingKind::TownCenter,
        footprint: TileRect::new(TileCoord::new(5, 5), TileCoord::new(9, 9)),
        production_queue: vec![],
        construction: aoe_protocol::ConstructionState::Complete,
        progress_permille: 1000,
        los: 8,
        food_remaining: None,

        hp,
        max_hp: 2400,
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

fn tick_with(
    units: Vec<GameplayUnitState>,
    buildings: Vec<GameplayBuildingState>,
) -> GameplayServerMessage {
    GameplayServerMessage::Tick {
        revision: 4,
        tick: Tick(42),
        changed_units: units,
        removals: vec![],
        changed_players: vec![],
        changed_buildings: buildings,
        building_removals: vec![],
    }
}

fn round_trips(message: &GameplayServerMessage) {
    let bytes = encode_gameplay_server(message).unwrap();
    assert_eq!(&decode_gameplay_server(&bytes).unwrap(), message);
}

#[test]
fn inconsistent_combat_state_is_refused() {
    let refused = |message: GameplayServerMessage| {
        assert!(matches!(
            encode_gameplay_server(&message),
            Err(GameplayError::InvalidEconomyState)
        ));
    };
    refused(tick_with(vec![unit(41, UnitTask::Idle, None)], vec![]));
    refused(tick_with(vec![unit(0, UnitTask::Idle, None)], vec![]));
    refused(tick_with(vec![unit(10, UnitTask::Dying, None)], vec![]));
    refused(tick_with(
        vec![unit(0, UnitTask::Dying, Some(EntityId(9)))],
        vec![],
    ));
    refused(tick_with(vec![], vec![center(0)]));
    refused(tick_with(vec![], vec![center(2401)]));
    let mut no_health = unit(0, UnitTask::Dying, None);
    no_health.max_hp = 0;
    refused(tick_with(vec![no_health], vec![]));
}

#[test]
fn projectile_view_round_trips_more_than_four_thousand_live_shots() {
    use aoe_protocol::{ProjectileKind, ProjectileState};
    let at = WorldPosition::new(2048, 2048);
    let projectiles = (1..=5_000)
        .map(|id| ProjectileState {
            id,
            attacker: Some(EntityId(1)),
            from: at,
            to: at,
            launched: Tick(40),
            impact: Tick(55),
            kind: ProjectileKind::Arrow,
        })
        .collect();
    round_trips(&GameplayServerMessage::Projectiles {
        revision: 1,
        tick: Tick(42),
        projectiles,
    });
}
