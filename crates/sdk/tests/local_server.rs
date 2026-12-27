//! The SDK against a real local server: two bots in one match.
use aoe_scenario::SMOKE;
use aoe_sdk::{
    Bot, BuildingKind, Client, ConnectOptions, Decision, MatchMap, Order, ResourceKind, RunLimits,
    SlotKind, TileCoord, UnitKind, run_bot, start_match,
};
use aoe_server::{AppState, Config, app};
use std::net::SocketAddr;
use tokio::net::TcpListener;

const SECRET: &str = "sdk-test-secret-0123456789";

#[path = "local_server/connection.rs"]
mod connection;
#[path = "local_server/deals.rs"]
mod deals;
#[path = "local_server/land.rs"]
mod land;
#[path = "local_server/production.rs"]
mod production;
#[path = "local_server/sharing.rs"]
mod sharing;

async fn server() -> SocketAddr {
    // The flat test ground is stored as a map package: give it a directory.
    let packages = tempfile::tempdir().unwrap().keep();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = AppState::new(
        &Config {
            bind: address,
            scenario: SMOKE,
            tick_hz: 60,
            asset_pack: None,
            map_package_directory: Some(packages),
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        },
        "sdk-test",
    )
    .unwrap()
    .with_match_admin_token(SECRET);
    tokio::spawn(state.clone().run_ticks());
    tokio::spawn(async move { axum::serve(listener, app(state)).await.unwrap() });
    address
}

/// The scout circles the base in widening rings to find trees; villagers
/// then fetch wood and the Town Center keeps training villagers.
#[derive(Default)]
struct EconomyBot {
    waypoints: Vec<TileCoord>,
    next: usize,
}

impl EconomyBot {
    fn plan(&mut self, around: TileCoord) {
        for radius in [10.0_f64, 20.0, 30.0, 40.0] {
            for step in 0..10 {
                let angle = std::f64::consts::TAU * f64::from(step) / 10.0;
                self.waypoints.push(TileCoord::new(
                    around.x + (angle.cos() * radius) as i32,
                    around.y + (angle.sin() * radius) as i32,
                ));
            }
        }
    }
}

impl Bot for EconomyBot {
    fn decide(&mut self, decision: &Decision, orders: &mut Vec<Order>) {
        let world = &decision.world;
        let (Some(center), Some(economy)) = (world.town_center(), world.economy()) else {
            return;
        };
        if self.waypoints.is_empty() {
            self.plan(center.center());
        }
        for scout in world.idle_units(Some(UnitKind::Scout)) {
            if let Some(to) = self.waypoints.get(self.next).copied() {
                self.next += 1;
                orders.push(Order::Move {
                    unit: scout.id(),
                    to,
                });
            }
        }
        for villager in world.idle_units(Some(UnitKind::Villager)) {
            if let Some(node) = world.nearest_resource(ResourceKind::Wood, villager.tile()) {
                orders.push(Order::Gather {
                    unit: villager.id(),
                    resource: node.id,
                });
            }
        }
        if center.state.production_queue.is_empty() && economy.stockpile().food >= 50 {
            orders.push(Order::Train {
                building: center.id(),
                kind: UnitKind::Villager,
            });
        }
    }
}

#[tokio::test]
async fn two_bots_join_their_slots_and_grow() {
    let address = server().await;
    let url = format!("http://{address}");
    let info = start_match(
        &url,
        SECRET,
        &MatchMap::flat(500, 3),
        &[SlotKind::Ai, SlotKind::Ai],
    )
    .await
    .unwrap();
    assert_eq!(info.slots.len(), 2);
    let options = ConnectOptions {
        decision_hz: 2.0,
        ..ConnectOptions::default()
    };
    let mut clients = Vec::new();
    for slot in &info.slots {
        clients.push(
            Client::connect(&url, &slot.token, options.clone())
                .await
                .unwrap(),
        );
    }
    let run = |client: Client| async move {
        let mut bot = EconomyBot::default();
        let limits = RunLimits {
            until_tick: Some(1_500),
            max_decisions: None,
        };
        let (summary, result) = run_bot(&client, &mut bot, limits).await;
        result.unwrap();
        (summary, client.world())
    };
    let second = clients.pop().unwrap();
    let first = clients.pop().unwrap();
    let ((a_summary, a_world), (b_summary, b_world)) = tokio::join!(run(first), run(second));
    for (summary, world, slot) in [
        (&a_summary, &a_world, &info.slots[0]),
        (&b_summary, &b_world, &info.slots[1]),
    ] {
        assert_eq!(world.me().map(|p| p.0), Some(slot.player));
        assert!(
            summary.orders_sent > 3,
            "{summary:?}, player={:?}, units={:?}, scout queues={:?}",
            slot.player,
            world.my_units(None),
            world
                .my_units(Some(UnitKind::Scout))
                .iter()
                .map(|u| world.move_queue(u.id()))
                .collect::<Vec<_>>()
        );
        assert!(summary.orders_accepted > 0, "{summary:?}");
        let villagers = world.my_units(Some(UnitKind::Villager)).len();
        assert!(villagers > 3, "the economy grew: {villagers} villagers");
        assert!(world.loaded_chunks() > 0, "map chunks were read");
        let (width, height) = world.map_size();
        let map = aoe_sdk::TileRect::from_xywh(0, 0, width, height);
        for kind in [
            None,
            Some(ResourceKind::Food),
            Some(ResourceKind::Wood),
            Some(ResourceKind::Gold),
            Some(ResourceKind::Stone),
        ] {
            let known = world.resources(kind);
            assert_eq!(world.resources_in(kind, map), known);
            let filtered: Vec<_> = world
                .resources(None)
                .into_iter()
                .filter(|node| kind.is_none_or(|k| node.kind == k))
                .collect();
            assert_eq!(known, filtered);
            assert!(known.windows(2).all(|pair| pair[0].id < pair[1].id));
        }
        let stock = world.economy().unwrap().stockpile();
        assert!(stock.wood > 0 || stock.food > 0);
        assert!(
            !world
                .my_buildings(Some(BuildingKind::TownCenter))
                .is_empty()
        );
        // Fog: the opponent is far away and never shows up.
        assert!(world.visible_enemies().is_empty());
        assert!(world.known_enemy_buildings().is_empty());
    }
}

#[tokio::test]
async fn a_wrong_token_is_refused_and_a_bad_one_is_rejected_locally() {
    let address = server().await;
    let url = format!("http://{address}");
    let info = start_match(&url, SECRET, &MatchMap::flat(500, 3), &[SlotKind::Ai])
        .await
        .unwrap();
    let mut wrong = info.slots[0].token.clone();
    wrong.replace_range(0..2, if &wrong[0..2] == "00" { "01" } else { "00" });
    let refused = Client::connect(&url, &wrong, ConnectOptions::default()).await;
    assert!(matches!(
        refused,
        Err(aoe_sdk::SdkError::Refused { code: 403, .. })
    ));
    assert!(matches!(
        Client::connect(&url, "xyz", ConnectOptions::default()).await,
        Err(aoe_sdk::SdkError::InvalidToken)
    ));
    assert!(
        start_match(
            &url,
            "wrong-secret",
            &MatchMap::flat(500, 3),
            &[SlotKind::Ai]
        )
        .await
        .is_err()
    );
}

/// A lost TCP connection is rejoined
/// with the slot token; the bot sees later decisions, not a closed client.
#[tokio::test]
async fn a_client_rejoins_its_slot_after_the_connection_is_lost() {
    let address = server().await;
    let (proxy, disconnect) = connection::proxy(address).await;
    let url = format!("http://{address}");
    let info = start_match(&url, SECRET, &MatchMap::flat(500, 3), &[SlotKind::Ai])
        .await
        .unwrap();
    let token = info.slots[0].token.clone();
    let client = Client::connect(
        &format!("http://{proxy}"),
        &token,
        ConnectOptions::default(),
    )
    .await
    .unwrap();
    let before = client.next_decision().await.unwrap().world.tick();
    disconnect.send(()).unwrap();
    let after = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            let decision = client.next_decision().await.unwrap();
            if decision.world.tick() > before + 60 && client.connection_stats().rejoins > 0 {
                return decision.world.tick();
            }
        }
    })
    .await
    .expect("decisions resume after the lost connection");
    assert!(after > before);
    assert!(client.connection_stats().drops > 0);
    assert!(!client.is_closed());
}

/// Commands issued while the client is away are not lost: the view policy is
/// kept, and each order that could not be sent reports a failure result.
#[tokio::test]
async fn commands_issued_while_rejoining_are_kept_or_reported() {
    use aoe_sdk::{Event, ViewPolicy};

    let address = server().await;
    let (proxy, disconnect) = connection::proxy(address).await;
    let url = format!("http://{address}");
    let info = start_match(&url, SECRET, &MatchMap::flat(500, 3), &[SlotKind::Ai])
        .await
        .unwrap();
    let token = info.slots[0].token.clone();
    let client = Client::connect(
        &format!("http://{proxy}"),
        &token,
        ConnectOptions::default(),
    )
    .await
    .unwrap();
    let first = client.next_decision().await.unwrap();
    let unit = first.world.my_units(None)[0].id();
    assert_eq!(client.connection_stats().drops, 0);
    // Joining the same seat no longer closes an existing socket. Exercise a
    // real transport loss instead, without changing the authoritative match.
    disconnect.send(()).unwrap();
    // The client notices the drop, then waits before rejoining: issue commands there.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while client.connection_stats().drops == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the SDK observes the lost socket");
    let sequences: Vec<u64> = (0..3).map(|_| client.send(Order::Stop { unit })).collect();
    client.set_view(ViewPolicy::Fixed(aoe_sdk::TileRect::from_xywh(
        0, 0, 40, 40,
    )));
    let mut reported = Vec::new();
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while reported.len() < sequences.len() {
            let decision = client.next_decision().await.unwrap();
            for event in decision.events {
                if let Event::OrderResult { sequence, result } = event
                    && sequences.contains(&sequence)
                {
                    assert_eq!(result, aoe_sdk::CommandResult::RejectedDisconnected);
                    reported.push(sequence);
                }
            }
        }
    })
    .await
    .expect("every unsent order reports a result");
    let stats = client.connection_stats();
    assert!(stats.drops >= 1 && stats.rejoins >= 1, "{stats:?}");
    assert!(stats.reconnect_seconds > 0.0);
    assert!(!client.is_closed());
}

#[tokio::test]
async fn a_view_focus_clamps_to_the_map_and_restores_the_original_policy() {
    use aoe_sdk::{TileRect, ViewPolicy};

    async fn wait_for_region(client: &Client, expected: TileRect) {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let decision = client.next_decision().await.unwrap();
                if decision.world.fog().region() == Some(expected) {
                    return;
                }
            }
        })
        .await
        .expect("the server sends fog for the requested region");
    }

    let url = format!("http://{}", server().await);
    let info = start_match(&url, SECRET, &MatchMap::flat(500, 3), &[SlotKind::Ai])
        .await
        .unwrap();
    let home = TileRect::from_xywh(40, 40, 40, 32);
    let client = Client::connect(
        &url,
        &info.slots[0].token,
        ConnectOptions {
            view: ViewPolicy::Fixed(home),
            ..ConnectOptions::default()
        },
    )
    .await
    .unwrap();
    wait_for_region(&client, home).await;
    client.focus_view(Some(TileCoord::new(499, 499)));
    wait_for_region(&client, TileRect::from_xywh(460, 468, 40, 32)).await;
    client.focus_view(None);
    wait_for_region(&client, home).await;
}
