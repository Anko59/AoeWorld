//! `make film`: a video of a recorded game (docs/spectator.md). It serves the
//! recording, runs it to the first minute, and films the real client while the
//! game goes on, the camera on a path or on the biggest fights. The film is a
//! showcase take of one browser scene, so recorder and encoder are the same.
use super::compare::server::Server;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Reading a late game's save and its map, before the server answers.
const RESTORE: Duration = Duration::from_secs(900);
/// A game that has not moved for this long will not reach the first minute.
const STANDS: Duration = Duration::from_secs(180);

/// What to film, from FILM_*.
#[derive(Debug, PartialEq)]
pub(crate) struct Film {
    pub(crate) game: PathBuf,
    pub(crate) from: f64,
    pub(crate) to: f64,
    /// `fights`, or `minute,x,y;…`.
    pub(crate) camera: String,
    pub(crate) title: String,
    /// Length of the film.
    pub(crate) seconds: u32,
}

impl Film {
    pub(crate) fn from_env(env: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let number = |name: &str, default: Option<f64>| -> Result<f64> {
            let value = match env(name).filter(|value| !value.is_empty()) {
                Some(text) => text
                    .parse()
                    .map_err(|_| format!("{name}={text}: not a number"))?,
                None => default.ok_or_else(|| format!("{name} is unset (docs/spectator.md)"))?,
            };
            if !f64::is_finite(value) || value < 0.0 {
                return Err(format!("{name}={value}: use zero or more").into());
            }
            Ok(value)
        };
        let text = |name: &str, default: &str| {
            env(name)
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| default.to_owned())
        };
        let game = PathBuf::from(text("FILM_GAME", ""));
        if !game.join("orders.jsonl").is_file() {
            return Err(
                "FILM_GAME must be the folder of a recorded game (docs/spectator.md)".into(),
            );
        }
        let (from, to) = (number("FILM_FROM", None)?, number("FILM_TO", None)?);
        if to <= from {
            return Err("FILM_TO must be after FILM_FROM (game minutes)".into());
        }
        let camera = text("FILM_CAMERA", "fights");
        let path = |point: &str| {
            let numbers: Vec<_> = point.split(',').map(str::parse::<f64>).collect();
            numbers.len() == 3
                && numbers
                    .iter()
                    .all(|n| n.as_ref().is_ok_and(|n| n.is_finite()))
        };
        if camera != "fights" && !camera.split(';').all(path) {
            return Err(format!("FILM_CAMERA={camera}: use `fights` or `minute,x,y;…`").into());
        }
        let seconds = number("FILM_SECONDS", Some(60.0))?.clamp(5.0, 240.0) as u32;
        let title = text("FILM_TITLE", "A recorded game");
        Ok(Self {
            game,
            from,
            to,
            camera,
            title,
            seconds,
        })
    }

    /// How much faster than real time the game must run to fit the film.
    pub(crate) fn speed_percent(&self) -> u32 {
        let percent = (self.to - self.from) * 60.0 / f64::from(self.seconds) * 100.0;
        percent.round().clamp(25.0, 3200.0) as u32
    }

    pub(crate) fn storyboard(&self) -> Value {
        // The page starts the clock once it shows the match (`film`).
        let path = format!(
            "/?play=1&spectate=1&film={}&camera={}#renderer=webgpu",
            self.speed_percent(),
            self.camera
        );
        json!({"title": self.title, "renderer": "webgpu", "viewport": "large", "scenes": [
            {"kind": "browser", "path": path, "caption": self.title, "seconds": self.seconds,
             "steps": [{"wait_for": {"selector": "body[data-film=\"running\"]", "timeout_ms": 120000}}]}
        ]})
    }
}

/// The game minutes a film shows, from what the server was asked while it was
/// made: the clock starts with the page, and the film ends `seconds` later.
#[derive(Default)]
pub(crate) struct Shown {
    started: Option<(f64, f64)>,
    last: Option<f64>,
}

impl Shown {
    /// At `second` of the take the game stands at `minute`.
    pub(crate) fn at(&mut self, second: f64, minute: f64, paused: bool, length: f64) {
        if paused {
            return;
        }
        let (began, _) = *self.started.get_or_insert((second, minute));
        if second - began <= length {
            self.last = Some(minute);
        }
    }

    pub(crate) fn report(&self, film: &Film) -> String {
        let (Some((_, from)), Some(to)) = (self.started, self.last) else {
            return "film: the clock never ran, so it shows one moment".to_owned();
        };
        let mut text = format!("film: shows game minutes {from:.1} to {to:.1}");
        if film.to - to > (film.to - film.from) * 0.05 {
            text += &format!(
                ", not to {}: the recording ended or this machine was too slow; take a longer FILM_SECONDS or an earlier FILM_TO",
                film.to
            );
        }
        text
    }
}

/// One request to this machine's server; its body when it succeeded.
fn ask(server: &str, method: &str, path: &str, body: &str) -> Result<String> {
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut stream = TcpStream::connect(address)?;
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    write!(
        stream,
        "{method} {path} HTTP/1.0\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let (head, body) = answer.split_once("\r\n\r\n").ok_or("no HTTP answer")?;
    if !head
        .split(' ')
        .nth(1)
        .is_some_and(|code| code.starts_with('2'))
    {
        return Err(format!(
            "{method} {path}: {} {body}",
            head.lines().next().unwrap_or("")
        )
        .into());
    }
    Ok(body.to_owned())
}

pub(crate) fn execute(root: &Path) -> Result<()> {
    let film = Film::from_env(|name| std::env::var(name).ok())?;
    let pack =
        std::env::var("AOE_ASSET_PACK").map_err(|_| "AOE_ASSET_PACK is unset: name the art")?;
    let packages = std::env::var("AOE_MAP_PACKAGE_DIRECTORY")
        .map_err(|_| "AOE_MAP_PACKAGE_DIRECTORY is unset: name the folder with the game's map")?;
    let work = root.join(".cache/showcase");
    std::fs::create_dir_all(&work)?;
    let game = film.game.canonicalize()?.display().to_string();
    let envs = [
        ("AOE_ASSET_PACK", pack),
        ("AOE_MAP_PACKAGE_DIRECTORY", packages),
        ("AOE_WATCH_GAME", game),
    ];
    let server = Server::start_with(
        &root.join("target/release/aoe-server"),
        root,
        envs,
        &work.join("film-server.log"),
        RESTORE,
    )?;
    let state = || -> Result<Value> {
        Ok(serde_json::from_str(&ask(
            &server.url,
            "GET",
            "/spectate",
            "",
        )?)?)
    };
    let opened = state()?;
    let hz = opened["tick_hz"]
        .as_f64()
        .ok_or("the server names no tick rate")?;
    let first = (film.from * 60.0 * hz).round() as u64;
    let start = opened["recorded"]["start_tick"].as_u64().unwrap_or(0);
    if first < start {
        let minute = start as f64 / hz / 60.0;
        return Err(format!("the recording starts at minute {minute:.1}, after FILM_FROM").into());
    }
    ask(
        &server.url,
        "POST",
        "/spectate/seek",
        &json!({"tick": first}).to_string(),
    )?;
    let (mut reached, mut moved) = (0, Instant::now());
    loop {
        let now = state()?;
        if let Some(tick) = now["recorded"]["differs_at"].as_u64() {
            return Err(format!("this build plays another game than the recorded one from tick {tick}: use the revision its first line names").into());
        }
        let tick = now["tick"].as_u64().unwrap_or(0);
        if tick >= first {
            break;
        }
        if tick > reached {
            (reached, moved) = (tick, Instant::now());
        }
        if now["recorded"]["ended"] == true {
            return Err("the recording ends before FILM_FROM".into());
        }
        if moved.elapsed() > STANDS {
            let minute = reached as f64 / hz / 60.0;
            return Err(format!(
                "the game stands at minute {minute:.1} and does not reach FILM_FROM"
            )
            .into());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    ask(&server.url, "POST", "/match/pause", r#"{"paused":true}"#)?;
    let storyboard = work.join("film.json");
    std::fs::write(&storyboard, film.storyboard().to_string())?;
    let mut take = Command::new(std::env::var("MAKE").unwrap_or_else(|_| "make".into()))
        .args(["--no-print-directory", "showcase"])
        .env("SHOWCASE_STORYBOARD", &storyboard)
        .env("SHOWCASE_APP_URL", &server.url)
        .env("SHOWCASE_LEVEL", "max")
        .env("SHOWCASE_SILENT", "1")
        .spawn()?;
    let (began, mut shown) = (Instant::now(), Shown::default());
    let status = loop {
        if let Some(status) = take.try_wait()? {
            break status;
        }
        if let Ok(now) = state() {
            let minute = now["tick"].as_f64().unwrap_or(0.0) / hz / 60.0;
            let paused = now["paused"] == true;
            let second = began.elapsed().as_secs_f64();
            shown.at(second, minute, paused, f64::from(film.seconds));
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    if !status.success() {
        return Err(format!("filming failed; the server said:\n{}", server.log_tail()).into());
    }
    println!("{}", shown.report(&film));
    Ok(())
}

#[cfg(test)]
mod tests;
