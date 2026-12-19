use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_sdk::{Client, CommandResult, ConnectOptions, Event, Order};
use std::time::Duration;
use tokio::net::TcpListener;

#[tokio::test]
async fn sdk_moves_both_generals_and_dismisses_idle_workers_over_websocket() {
    // Seed the officers before serving the match. All observations after joining
    // come from the SDK client's own subscription.
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(2352)).unwrap()).unwrap();
    let player = PlayerId(0);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let center = world
        .place_town_center(player, TileCoord::new(100, 100))
        .unwrap();
    let steward = world
        .spawn_kind(player, UnitKind::Steward, at(99, 101))
        .unwrap();
    world.issue_garrison(player, steward, center).unwrap();
    for _ in 0..40 {
        world.advance();
        if world.steward_town_center(steward) == Some(center) {
            break;
        }
    }
    assert_eq!(world.steward_town_center(steward), Some(center));
    // Keep the worker unmanaged even if several ticks elapse during connection.
    let settings = aoe_simulation::StewardSettings {
        cap: 0,
        ..Default::default()
    };
    world
        .issue_steward_settings(player, steward, settings)
        .unwrap();
    let worker = world.spawn_villager(player, at(97, 101)).unwrap();
    let generals = [96, 98].map(|y| {
        world
            .spawn_kind(player, UnitKind::General, at(96, y))
            .unwrap()
    });
    let game = GameplayService::from_scale_world_slots(world, [(player, generals[0], false)]);
    let token = hex(game.slot_infos().await[0].token);
    let state = empty_state();
    *state.gameplay.write().await = game;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(state.clone().run_ticks());
    tokio::spawn(async move { axum::serve(listener, crate::app(state)).await.unwrap() });

    let client = Client::connect(&url, &token, ConnectOptions::default())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        let before = client.next_decision().await.unwrap().world;
        let idle = before.unit(worker).unwrap();
        assert!(idle.alive() && idle.idle() && idle.managed_by().is_none());
        let starts = generals.map(|id| before.unit(id).unwrap().position());
        let movement = client.send(Order::GeneralMoveAloneSelection {
            units: generals.to_vec(),
            to: at(110, 97),
        });
        let dismiss = client.send(Order::StewardDismiss { unit: steward });
        let mut pending = vec![movement, dismiss];
        loop {
            let decision = client.next_decision().await.unwrap();
            for event in decision.events {
                if let Event::OrderResult { sequence, result } = event
                    && pending.contains(&sequence)
                {
                    assert_eq!(result, CommandResult::Accepted, "order {sequence}");
                    pending.retain(|&id| id != sequence);
                }
            }
            let view = decision.world;
            if pending.is_empty()
                && generals.into_iter().zip(starts).all(|(id, start)| {
                    view.unit(id)
                        .is_some_and(|unit| unit.position().x > start.x)
                })
                && view.unit(worker).is_none_or(|unit| !unit.alive())
            {
                return;
            }
        }
    })
    .await
    .expect("both orders accepted, both Generals advance and the idle villager is dismissed");
}
