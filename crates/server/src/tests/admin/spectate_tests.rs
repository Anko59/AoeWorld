//! What `GET /spectate` tells a spectator's page about the clock (#2433).
use super::*;

/// The table as a page with a seat's `token` and the server's `secret` gets it; null when refused.
async fn table(server: &Server, token: &str, secret: &str) -> Value {
    let mut stream = TcpStream::connect(server.address).await.unwrap();
    let request = format!(
        "GET /spectate HTTP/1.1\r\nHost: x\r\nx-aoeworld-controller-token: {token}\r\nx-aoeworld-admin-token: {secret}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap_or_default()
}

#[tokio::test]
async fn the_clock_is_offered_only_to_whom_the_server_lets_set_it() {
    let gameplay = villages();
    let seats = gameplay.slot_infos().await;
    let token = seats.iter().find(|s| s.human).unwrap().token;
    let token: String = token.0.iter().map(|b| format!("{b:02x}")).collect();
    // A person plays: only the administrator watches, and may set the clock.
    let persons = server(gameplay, true).await;
    assert_eq!(request(&persons, "GET", "/spectate", None, "").await.0, 403);
    let shown = table(&persons, "", SECRET).await;
    assert_eq!(shown["clock"], true);
    assert_eq!(shown["side"], 256);
    // The person's own colour is blue, 0x4191f5, unless they chose another.
    assert_eq!(shown["players"][0]["colour"], 0x41_91f5);
    let red = "/spectate?colour=1";
    let (_, chosen) = request(&persons, "GET", red, Some(SECRET), "").await;
    assert_eq!(chosen["players"][0]["colour"], 0xf5_4141);
    assert_eq!(
        chosen["players"][1]["colour"], 0x41_91f5,
        "they change places"
    );
    // The seat's own token is no access.
    assert_eq!(table(&persons, &token, "").await, Value::Null);

    // A match without a person: whoever watches it has its clock.
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let ai = world
        .initialize_village(PlayerId(0), TileCoord::new(32, 32))
        .unwrap();
    let machines = GameplayService::from_scale_world_slots(world, [(PlayerId(0), ai, false)]);
    let machines = server(machines, false).await;
    assert_eq!(table(&machines, "", "").await["clock"], true);
}
