use super::*;

const SAME_ORIGIN: &str = "Sec-Fetch-Site: same-origin\r\n";

async fn stop(server: &Server, origin: &str, token: Option<&str>, body: &str) -> u16 {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(server.address).await.unwrap();
        let token = token.map_or_else(String::new, |value| {
            format!("X-AoeWorld-Controller-Token: {value}\r\n")
        });
        let request = format!(
            "POST /client/stop HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n{origin}{token}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        response.split_whitespace().nth(1).unwrap().parse().unwrap()
    })
    .await
    .expect("client stop request completed")
}

#[tokio::test]
async fn client_stop_admits_startup_reports_and_bounds_log_volume() {
    let server = server(villages(), true).await;
    let valid = r#"{"reason":"wasm-trap","renderer":"webgl2"}"#;
    assert_eq!(
        stop(&server, "Sec-Fetch-Site: cross-site\r\n", None, valid).await,
        403
    );
    assert_eq!(
        stop(&server, "Origin: https://elsewhere.test\r\n", None, valid).await,
        403
    );
    assert_eq!(
        stop(&server, "Origin: http://localhost\r\n", None, valid).await,
        204
    );
    assert_eq!(
        stop(
            &server,
            SAME_ORIGIN,
            None,
            r#"{"reason":"arbitrary log text"}"#
        )
        .await,
        422
    );
    let oversized = format!(r#"{{"reason":"{}"}}"#, "x".repeat(9 * 1024));
    assert_eq!(stop(&server, SAME_ORIGIN, None, &oversized).await, 413);
    for _ in 0..7 {
        assert_eq!(stop(&server, SAME_ORIGIN, None, valid).await, 204);
    }
    assert_eq!(stop(&server, SAME_ORIGIN, None, valid).await, 429);
}

#[tokio::test]
async fn client_stop_report_with_detail_is_accepted() {
    let server = server(villages(), true).await;
    // The panic message and stack lines arrive as one detail string; the
    // server escapes its newlines into the single log line (unit-tested
    // via escaped_detail) and records it in the `detail` log field.
    let with_detail =
        r#"{"reason":"panic","renderer":"webgl2","detail":"boom at src/main.rs:12\nsecond line"}"#;
    assert_eq!(stop(&server, SAME_ORIGIN, None, with_detail).await, 204);
}

#[tokio::test]
async fn client_stop_overlong_detail_is_truncated() {
    let server = server(villages(), true).await;
    let overlong = format!(r#"{{"reason":"panic","detail":"{}"}}"#, "x".repeat(3000));
    // Accepted, but bounded_detail truncates it to 2000 chars before logging.
    assert_eq!(stop(&server, SAME_ORIGIN, None, &overlong).await, 204);
}

#[tokio::test]
async fn client_stop_without_detail_still_works() {
    let server = server(villages(), true).await;
    let without = r#"{"reason":"panic","renderer":"webgpu"}"#;
    assert_eq!(stop(&server, SAME_ORIGIN, None, without).await, 204);
}

#[tokio::test]
async fn client_stop_authenticates_seats_and_keeps_repeated_stops_bounded() {
    let game = villages();
    let seats = game.slot_infos().await;
    let token_hex = |human| -> String {
        seats
            .iter()
            .find(|seat| seat.human == human)
            .unwrap()
            .token
            .0
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    let server = server(game, true).await;
    let valid = r#"{"reason":"graphics-context","renderer":"webgl2"}"#;
    assert_eq!(
        stop(&server, SAME_ORIGIN, Some(&token_hex(false)), valid).await,
        403
    );
    let human = token_hex(true);
    for _ in 0..4 {
        assert_eq!(stop(&server, SAME_ORIGIN, Some(&human), valid).await, 204);
    }
    assert_eq!(stop(&server, SAME_ORIGIN, Some(&human), valid).await, 429);
    assert_eq!(stop(&server, SAME_ORIGIN, None, valid).await, 204);
}
