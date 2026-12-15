//! Browser client stops are independent of gameplay delivery and frame summaries.
use crate::AppState;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, Uri, header},
    routing::post,
};
use serde::Deserialize;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(10);
const STARTUP_REPORTS: usize = 8;
const SESSION_REPORTS: usize = 128;
const PER_SESSION: usize = 4;
const MAX_DETAIL_CHARS: usize = 2000;
// Bounded body: room for a 2000-character detail (up to 4 bytes each in UTF-8) plus the JSON framing.
const MAX_BODY_BYTES: usize = 9 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Reason {
    Panic,
    WasmTrap,
    OutOfMemory,
    UnhandledError,
    UnhandledRejection,
    Startup,
    GraphicsContext,
    FrameTimeout,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Renderer {
    Webgpu,
    Webgl2,
    Canvas2d,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    reason: Reason,
    renderer: Option<Renderer>,
    #[serde(default)]
    detail: Option<String>,
}

fn bounded_detail(detail: &str) -> String {
    detail.chars().take(MAX_DETAIL_CHARS).collect()
}

/// One report must stay one log line: truncate, then escape backslashes
/// and line breaks so embedded newlines cannot forge extra log lines.
fn escaped_detail(detail: Option<&str>) -> String {
    detail
        .map_or_else(String::new, bounded_detail)
        .replace('\\', "\\\\")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

#[derive(Default)]
pub(crate) struct Reports {
    startup: VecDeque<Instant>,
    sessions: VecDeque<(Instant, aoe_protocol::ResumeToken)>,
}

impl Reports {
    fn admit(&mut self, token: Option<aoe_protocol::ResumeToken>, now: Instant) -> bool {
        if let Some(token) = token {
            while self
                .sessions
                .front()
                .is_some_and(|(at, _)| now.duration_since(*at) >= WINDOW)
            {
                self.sessions.pop_front();
            }
            if self.sessions.len() >= SESSION_REPORTS
                || self
                    .sessions
                    .iter()
                    .filter(|(_, seen)| *seen == token)
                    .count()
                    >= PER_SESSION
            {
                return false;
            }
            self.sessions.push_back((now, token));
        } else {
            while self
                .startup
                .front()
                .is_some_and(|at| now.duration_since(*at) >= WINDOW)
            {
                self.startup.pop_front();
            }
            if self.startup.len() >= STARTUP_REPORTS {
                return false;
            }
            self.startup.push_back(now);
        }
        true
    }
}

fn same_origin(headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin";
    }
    // Browsers can omit Fetch Metadata on an ordinary HTTP LAN server.
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<Uri>().ok());
    origin.is_some_and(|origin| {
        matches!(origin.scheme_str(), Some("http" | "https"))
            && origin
                .authority()
                .zip(headers.get(header::HOST))
                .is_some_and(|(authority, host)| {
                    host.as_bytes()
                        .eq_ignore_ascii_case(authority.as_str().as_bytes())
                })
    })
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route(
        "/client/stop",
        post(receive).layer(DefaultBodyLimit::max(MAX_BODY_BYTES)),
    )
}

async fn receive(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode, StatusCode> {
    if !same_origin(&headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    let gameplay = state.gameplay.read().await.clone();
    let token = crate::maps::controller_token(&headers);
    if headers.contains_key("x-aoeworld-controller-token")
        && token.is_none_or(|token| !gameplay.is_human_token(token))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if !state.client_stops.lock().await.admit(token, Instant::now()) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    tracing::warn!(
        world_id = gameplay.world_id(),
        authenticated = token.is_some(),
        reason = ?report.reason,
        renderer = ?report.renderer,
        detail = %escaped_detail(report.detail.as_deref()),
        "browser game client stopped"
    );
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_stop_detail_is_truncated_to_2000_chars() {
        let overlong = "x".repeat(MAX_DETAIL_CHARS + 500);
        let bounded = bounded_detail(&overlong);
        assert_eq!(bounded.chars().count(), MAX_DETAIL_CHARS);
        assert_eq!(
            escaped_detail(Some(&overlong)).chars().count(),
            MAX_DETAIL_CHARS
        );
    }

    #[test]
    fn client_stop_detail_escapes_newlines_into_one_log_line() {
        assert_eq!(
            escaped_detail(Some("boom\nsecond\\line\rthird")),
            "boom\\nsecond\\\\line\\rthird"
        );
        assert!(!escaped_detail(Some("a\nb\rc")).contains(['\n', '\r']));
    }

    #[test]
    fn client_stop_absent_detail_logs_empty() {
        assert_eq!(escaped_detail(None), "");
        assert_eq!(escaped_detail(Some("")), "");
    }
}
