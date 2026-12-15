use super::*;
use aoe_sdk::{TileRect, ViewPolicy, World};
use std::time::Duration;

async fn exact_view(client: &Client, region: TileRect, known: TileCoord) -> World {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let world = client.next_decision().await.unwrap().world;
            if world.fog().region() == Some(region) && world.land_known(known) {
                return world;
            }
        }
    })
    .await
    .expect("the SDK receives exact fog and terrain for the subscribed window")
}

#[tokio::test]
async fn moving_the_view_extends_the_land_proof_from_the_servers_fog_feed() {
    let url = format!("http://{}", server().await);
    // Two seats start away from the initial central subscription, so it
    // cannot reveal either side of the seam before the fixed view arrives.
    let info = start_match(
        &url,
        SECRET,
        &MatchMap::flat(500, 3),
        &[SlotKind::Ai, SlotKind::Ai],
    )
    .await
    .unwrap();
    let slot = &info.slots[0];
    let (x, y) = slot.start_tile;
    let left = TileRect::from_xywh(x - 31, y - 15, 32, 32);
    let right = TileRect::from_xywh(x + 1, y - 15, 32, 32);
    let from = TileCoord::new(x - 2, y);
    let edge = TileCoord::new(x, y);
    let to = TileCoord::new(x + 2, y);
    let client = Client::connect(
        &url,
        &slot.token,
        ConnectOptions {
            view: ViewPolicy::Fixed(left),
            ..ConnectOptions::default()
        },
    )
    .await
    .unwrap();

    let before = exact_view(&client, left, edge).await;
    assert!(!before.known_water(edge));
    assert!(!before.known_water(to));
    assert!(!before.land_known(to));
    assert!(!before.land_reachable(from, to));
    assert_eq!(before.land_frontier(from, to), Some(edge));

    client.set_view(ViewPolicy::Fixed(right));
    let after = exact_view(&client, right, to).await;
    assert!(!after.known_water(to));
    assert!(after.land_reachable(from, to));
    assert_eq!(after.land_frontier(from, to), Some(to));
    assert_eq!(before.land_frontier(from, to), Some(edge));
}
