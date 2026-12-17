use super::{Server, http_json};
use aoe_map::MapRequest;

#[tokio::test]
async fn setup_estimate_uses_villager_speed_and_canonical_enemy_spacing() {
    let server = Server::start(None, None).await;
    let address = server.address;
    let request = serde_json::to_string(&MapRequest::default()).expect("request JSON");
    for (opponents, distance) in [(0, None), (1, Some(339)), (3, Some(240)), (99, Some(40))] {
        let request = request.clone();
        let response = tokio::task::spawn_blocking(move || {
            http_json(
                address,
                &format!("/maps/estimate?opponents={opponents}"),
                &request,
            )
        })
        .await
        .expect("response");
        assert!(response.starts_with("HTTP/1.1 200"));
        let (_, body) = response.split_once("\r\n\r\n").expect("HTTP body");
        let estimate: serde_json::Value = serde_json::from_str(body).expect("estimate JSON");
        assert_eq!(estimate["villager_crossing_seconds"], 625);
        assert_eq!(
            estimate["mean_nearest_enemy_tiles"],
            serde_json::json!(distance)
        );
    }
    let response = tokio::task::spawn_blocking(move || {
        http_json(address, "/maps/estimate?opponents=1000", &request)
    })
    .await
    .expect("response");
    assert!(response.starts_with("HTTP/1.1 400"));
}
