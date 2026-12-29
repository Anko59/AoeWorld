//! One disposable game server and map store for the entire browser run.
use super::{Server, landscape, ready, stale};
use crate::browser_ports;
use std::{
    net::SocketAddr,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type Failure = Box<dyn std::error::Error>;

pub(super) struct Game {
    pub(super) address: SocketAddr,
    pub(super) fixture: landscape::Fixture,
    pub(super) server: Server,
}

impl Game {
    pub(super) fn start(root: &Path, binary: &Path, maps: &Path) -> Result<Self, Failure> {
        let listener = browser_ports::configured(1)?
            .into_iter()
            .next()
            .ok_or("no server port")?;
        let address = listener.local_addr()?;
        let fixture =
            landscape::prepare(root, Some(maps)).map_err(|error| stale::annotate(error, maps))?;
        drop(listener);
        let child = Command::new(binary)
            .current_dir(root)
            .env("AOE_BIND", address.to_string())
            .env("AOE_SCENARIO", "smoke")
            .env("AOE_MAP_PACKAGE_DIRECTORY", fixture.directory.path())
            .env("AOE_AI_RUNTIME", "python")
            .env("AOE_MATCH_TOKEN", "browser-tests-admin-secret")
            .env_remove("AOE_AI_COMMAND")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        let mut game = Self {
            address,
            fixture,
            server: Server(child),
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while !ready(address) {
            game.check_alive()?;
            if Instant::now() >= deadline {
                return Err("test server did not become healthy within 20s".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(game)
    }

    pub(super) fn check_alive(&mut self) -> Result<(), Failure> {
        if let Some(status) = self.server.0.try_wait()? {
            return Err(format!("test server exited during browser run: {status}").into());
        }
        Ok(())
    }
}
