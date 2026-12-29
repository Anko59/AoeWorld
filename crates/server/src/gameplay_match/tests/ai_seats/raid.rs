use aoe_core::{PlayerId, Seed};
use aoe_protocol::CommandResult;

use super::*;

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
        // The King and the Steward stay seated throughout the raid.
        let occupied = world
            .building(own_center)
            .unwrap()
            .garrison
            .iter()
            .any(|g| !matches!(g.unit.kind, UnitKind::Steward | UnitKind::King));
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
