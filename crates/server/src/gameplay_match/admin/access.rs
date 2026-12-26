//! Who may look into the whole match: whoever knows the server's secret
//! (`AOE_MATCH_TOKEN`). A program sends it in a header. A person types it once;
//! the browser then keeps a cookie that no script can read and that is worth
//! this server's administration only: the secret itself cannot be had from it.
use crate::{AppState, gameplay_transport::same_secret};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::Mutex;

const ADMIN_TOKEN_HEADER: &str = "x-aoeworld-admin-token";
const COOKIE: &str = "aoeworld-admin";
const DAYS: u32 = 90;

/// One try at a time, and a wrong one takes a second: nobody guesses quickly.
static TRY: Mutex<()> = Mutex::const_new(());
const WRONG: Duration = Duration::from_secs(1);

/// The cookie's value. It outlives a restart, but not a changed secret.
fn pass(secret: &str) -> String {
    let key = blake3::derive_key(
        "AoeWorld 2026-12-26 administration cookie",
        secret.as_bytes(),
    );
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn cookie(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(|(name, value)| (name == COOKIE).then_some(value))
}

/// Whether a request comes from the server's administrator.
pub(crate) fn presents_secret(state: &AppState, headers: &HeaderMap) -> bool {
    let Some(secret) = state.match_admin_token.as_deref() else {
        return false;
    };
    let sent = headers.get(ADMIN_TOKEN_HEADER);
    if sent.is_some_and(|sent| same_secret(secret.as_bytes(), sent.as_bytes())) {
        return true;
    }
    let mut kept = cookie(headers).peekable();
    kept.peek().is_some() && {
        let pass = pass(secret);
        kept.any(|kept| same_secret(pass.as_bytes(), kept.as_bytes()))
    }
}

type Error = (StatusCode, &'static str);

/// `GET /admin/session`: whether this server has an administration, whether the
/// asker holds it, and whether they may watch the match. Every game page asks,
/// so a no is no error.
async fn check(State(state): State<AppState>, headers: HeaderMap) -> Json<Value> {
    let access = presents_secret(&state, &headers);
    let open = state.gameplay.read().await.open_to_all();
    Json(json!({
        "configured": state.match_admin_token.is_some(),
        "access": access,
        "watch": access || open,
    }))
}

/// Neither `Debug` nor a log line may show it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    secret: String,
}

fn set_cookie(value: &str, seconds: u32) -> Response {
    // Not `Secure`: the game is played at http://localhost or in the house.
    let line = format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={seconds}");
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, line)]).into_response()
}

/// `POST /admin/session`: exchanges the secret for the cookie.
async fn enter(State(state): State<AppState>, Json(entry): Json<Entry>) -> Result<Response, Error> {
    // No cookie can be earned on a server without a secret.
    let secret = state.match_admin_token.as_deref().ok_or((
        StatusCode::FORBIDDEN,
        "this server was started without an admin secret (AOE_MATCH_TOKEN)",
    ))?;
    let _turn = TRY.lock().await;
    if !same_secret(secret.as_bytes(), entry.secret.trim().as_bytes()) {
        tokio::time::sleep(WRONG).await;
        return Err((
            StatusCode::FORBIDDEN,
            "that is not this server's admin secret",
        ));
    }
    Ok(set_cookie(&pass(secret), DAYS * 24 * 60 * 60))
}

/// `DELETE /admin/session`: this browser forgets its access.
async fn leave() -> Response {
    set_cookie("", 0)
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/admin/session", get(check).post(enter).delete(leave))
}
