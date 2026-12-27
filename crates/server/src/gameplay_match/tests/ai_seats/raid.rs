use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::CommandResult;
use aoe_simulation::{STAGE_VERSION, StageBuilding, StageList};

use super::*;
use crate::gameplay::SlotSetup;

#[tokio::test]
async fn rust_ai_scout_intercepts_a_visible_raider_across_its_town() {
    let state = match_state(7).await;
    let human = PlayerId(0);
    let ai = PlayerId(1);
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let host = world
        .initialize_village(human, TileCoord::new(205, 101))
        .unwrap();
    let defender = world
        .initialize_village(ai, TileCoord::new(125, 101))
        .unwrap();
    let footprint = world
        .buildings()
        .find(|b| b.player == ai && b.kind == BuildingKind::TownCenter)
        .unwrap()
        .footprint;
    let x = (footprint.min.x + footprint.max.x) / 2;
    let y = (footprint.min.y + footprint.max.y) / 2;
    let at = |dx, dy| WorldPosition::from_tile_center(TileCoord::new(x + dx, y + dy)).unwrap();
    world.advance();
    world.issue_move(defender, at(-19, 0)).unwrap();
    let hz = u64::from(world.config().tick_hz);
    for _ in 0..30 * hz {
        world.advance();
        if world.unit(defender).unwrap().position == at(-19, 0) {
            break;
        }
    }
    assert_eq!(world.unit(defender).unwrap().position, at(-19, 0));

    let stage = StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: Vec::new(),
        buildings: vec![StageBuilding {
            player: ai,
            kind: BuildingKind::Outpost,
            footprint: TileRect::from_xywh(x + 16, y + 3, 1, 1),
        }],
        units: Vec::new(),
    };
    assert_eq!(world.apply_stage_list(&stage).buildings_skipped, 0);
    let raider = world.spawn_kind(human, UnitKind::Scout, at(19, 0)).unwrap();
    world.advance();
    assert!(world.unit_visible_to(ai, raider));
    let game = GameplayService::from_world_slots(
        world,
        vec![
            SlotSetup {
                player: human,
                primary_unit_id: host,
                human: true,
            },
            SlotSetup {
                player: ai,
                primary_unit_id: defender,
                human: false,
            },
        ],
        None,
        None,
    );
    *state.gameplay.write().await = game.clone();
    let mut seats = SteppedSeats::new(&state, &game).await;
    assert_eq!(seats.len(), 1);
    for _ in 0..3 * hz {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
        if game
            .world
            .read()
            .await
            .unit(defender)
            .unwrap()
            .attack_target
            == Some(raider)
        {
            assert!(game.ai_order_log().iter().any(|order| {
                let action: serde_json::Value = serde_json::from_str(&order.order).unwrap();
                order.player == ai
                    && order.result == CommandResult::Accepted
                    && action["Attack"]["entity_id"].as_u64() == Some(u64::from(defender.0))
                    && action["Attack"]["target_id"].as_u64() == Some(u64::from(raider.0))
            }));
            return;
        }
    }
    panic!(
        "the scout did not intercept the raider: {:?}",
        game.ai_order_log()
    );
}

#[tokio::test]
async fn rust_ai_shelters_workers_and_counter_attacks_through_ordinary_orders() {
    let state = match_state(7).await;
    let game = GameplayService::ai_raid_demo(Seed(7)).expect("the raid scene");
    *state.gameplay.write().await = game.clone();
    let human = PlayerId(0);
    let ai = PlayerId(1);
    let (own_center, enemy_center, raiders, tower, start, hz) = {
        let mut world = game.world.write().await;
        world.set_damage_observation(true);
        let building = |player, kind| {
            world
                .buildings()
                .find(|b| b.player == player && b.kind == kind)
                .unwrap()
                .id
        };
        let own_center = building(ai, BuildingKind::TownCenter);
        let enemy_center = building(human, BuildingKind::TownCenter);
        let raiders: Vec<_> = world
            .units()
            .filter(|u| u.player == human && matches!(u.kind, UnitKind::Archer | UnitKind::Militia))
            .map(|u| u.id)
            .collect();
        (
            own_center,
            enemy_center,
            raiders,
            building(ai, BuildingKind::WatchTower),
            world.tick().0,
            u64::from(world.config().tick_hz),
        )
    };
    assert_eq!(raiders.len(), 2);
    let mut seats = SteppedSeats::new(&state, &game).await;
    game.set_paused(false);
    let mut town_fired = false;
    let mut tower_fired = false;
    let mut sheltered = false;
    let mut released = None;
    let mut sheltered_again = false;
    let mut clearance = None;
    let mut counter_hit = false;
    for _ in 0..60 * hz {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
        let mut world = game.world.write().await;
        let hits = world.take_damage_observations();
        town_fired |= hits
            .iter()
            .any(|hit| hit.attacker == own_center && raiders.contains(&hit.target));
        tower_fired |= hits
            .iter()
            .any(|hit| hit.attacker == tower && raiders.contains(&hit.target));
        // The Town Center's own office (a Steward, #1524 W3) always sits inside: workers shelter.
        let occupied = world
            .building(own_center)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.kind != UnitKind::Steward);
        sheltered |= occupied;
        if sheltered && !occupied {
            released.get_or_insert(world.tick().0);
        }
        sheltered_again |= released.is_some() && occupied;
        if raiders
            .iter()
            .all(|&id| world.unit(id).is_none_or(|u| u.hp == 0))
        {
            clearance.get_or_insert(world.tick().0);
        }
        counter_hit |= clearance.is_some()
            && hits.iter().any(|hit| {
                hit.target == enemy_center
                    && world.unit(hit.attacker).is_some_and(|u| u.player == ai)
            });
        if released.is_some_and(|tick| world.tick().0 >= tick + 3 * hz) && counter_hit {
            break;
        }
    }

    let mut first_defence = None;
    let mut counter_order = false;
    for order in game.ai_order_log() {
        assert_eq!(order.player, ai);
        if order.result != CommandResult::Accepted {
            continue;
        }
        let action: serde_json::Value = serde_json::from_str(&order.order).unwrap();
        let target = action["Attack"]["target_id"].as_u64();
        if raiders.iter().any(|id| Some(u64::from(id.0)) == target) {
            first_defence.get_or_insert(order.tick);
        }
        counter_order |= clearance.is_some_and(|tick| order.tick >= tick)
            && (target == Some(u64::from(enemy_center.0))
                || action["Formation"]["attack_move"].as_bool() == Some(true));
    }
    assert!(
        first_defence.is_some_and(|tick| tick - start <= 2 * hz),
        "{first_defence:?}, start {start}"
    );
    assert!(
        sheltered && town_fired && tower_fired && released.is_some() && clearance.is_some(),
        "sheltered={sheltered} town_fired={town_fired} tower_fired={tower_fired} released={released:?} clearance={clearance:?}"
    );
    assert!(!sheltered_again, "the cleared raid drew a second shelter");
    let counter_attacks = game.ai_seats.counter_attacks();
    assert!(
        counter_order && counter_hit,
        "counter order={counter_order}, hit={counter_hit}, launches={counter_attacks}, clearance={clearance:?}"
    );
    assert_eq!(counter_attacks, 1);
}
