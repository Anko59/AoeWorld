//! The admin panel's access: asked once, kept in a cookie, needed by every
//! route that shows more than one's own realm.
use super::*;

/// Status, `Set-Cookie` and body of a request that sends `cookie`.
async fn ask(
    server: &Server,
    method: &str,
    path: &str,
    cookie: &str,
    body: &str,
) -> (u16, Option<String>, Value) {
    let mut stream = TcpStream::connect(server.address).await.unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: x\r\nCookie: theme=dark; {cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    let set = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .map(str::to_owned);
    let body = serde_json::from_str(body).unwrap_or_else(|_| json!(body));
    (status, set, body)
}

const CLOSED: [&str; 8] = [
    "/spectate",
    "/admin/history",
    "/admin/minutes",
    "/admin/land",
    "/admin/encounters",
    "/admin/battles",
    "/admin/events",
    "/admin/machine",
];

#[tokio::test]
async fn the_secret_is_exchanged_once_for_a_cookie_that_opens_every_route() {
    let server = server(villages(), true).await;
    for path in CLOSED {
        assert_eq!(ask(&server, "GET", path, "", "").await.0, 403, "{path}");
    }
    let session = ask(&server, "GET", "/admin/session", "", "").await.2;
    let closed = json!({"configured": true, "access": false, "watch": false});
    assert_eq!(session, closed);

    let wrong = json!({"secret": "not the secret"}).to_string();
    let (status, set, _) = ask(&server, "POST", "/admin/session", "", &wrong).await;
    assert_eq!((status, set), (403, None));

    let right = json!({"secret": SECRET}).to_string();
    let (status, set, _) = ask(&server, "POST", "/admin/session", "", &right).await;
    let set = set.expect("a cookie");
    assert_eq!(status, 204);
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"));
    assert!(!set.contains(SECRET), "the cookie does not hold the secret");
    let cookie = set.split(';').next().unwrap();
    for path in CLOSED {
        let (status, _, body) = ask(&server, "GET", path, cookie, "").await;
        assert_eq!(status, 200, "{path}: {body}");
    }
    let session = ask(&server, "GET", "/admin/session", cookie, "").await.2;
    assert_eq!(session["access"], true);
    assert_eq!(session["watch"], true);

    // The secret itself is no cookie, and leaving empties it.
    let secret = format!("aoeworld-admin={SECRET}");
    assert_eq!(
        ask(&server, "GET", "/admin/match", &secret, "").await.0,
        403
    );
    let left = ask(&server, "DELETE", "/admin/session", cookie, "").await.1;
    assert!(left.unwrap().starts_with("aoeworld-admin=;"));
}

#[tokio::test]
async fn a_server_without_a_secret_has_no_administration() {
    let server = server(villages(), false).await;
    let session = ask(&server, "GET", "/admin/session", "", "").await.2;
    let none = json!({"configured": false, "access": false, "watch": false});
    assert_eq!(session, none);
    let any = json!({"secret": ""}).to_string();
    let (status, set, _) = ask(&server, "POST", "/admin/session", "", &any).await;
    assert_eq!((status, set), (403, None));
}

#[tokio::test]
async fn the_history_of_every_realm_answers_what_is_asked_and_refuses_the_rest() {
    let server = server(villages(), true).await;
    let get = async |path: &str| request(&server, "GET", path, Some(SECRET), "").await;
    let (status, body) = get("/admin/history?fields=population,food_rate,kills&points=20").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["hz"], 20);
    for realm in ["0", "1"] {
        let population = &body["realms"][realm]["population"];
        assert_eq!(
            population.as_array().unwrap().len(),
            body["ticks"].as_array().unwrap().len()
        );
    }
    assert_eq!(get("/admin/history?fields=secrets").await.0, 400);
    assert_eq!(get("/admin/history?points=1000").await.0, 400);
    let (_, minutes) = get("/admin/minutes").await;
    let kinds = minutes["unit_kinds"].as_array().unwrap();
    assert_eq!(kinds.len(), aoe_simulation::UnitKind::COUNT);
}
