//! Seats played by programs of their own (`ai-games --programs`, docs/ai-league.md).
use super::BoxError;
use aoe_ai::{Brain, Config, program::BrainPlayer};
use aoe_server::{HeadlessMatch, SeatProgram, SeatReport};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::Duration};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    command: Vec<String>,
    #[serde(default)]
    decision_hz: Option<f64>,
    /// The first ancestors of its AI (docs/ai-league.md): seats that share one stay enemies.
    #[serde(default)]
    families: Vec<String>,
}

pub(super) struct Seats {
    pub programs: Vec<SeatProgram>,
    /// Only the decision rate counts: the programs play.
    pub configs: Vec<Config>,
}

impl Seats {
    pub fn read(path: &Path, answer_seconds: f64, pacts: bool) -> Result<Self, BoxError> {
        let answer_limit = Duration::try_from_secs_f64(answer_seconds)?;
        let entries: Vec<Entry> = serde_json::from_slice(&fs::read(path)?)?;
        let mut seats = Self {
            programs: Vec::new(),
            configs: Vec::new(),
        };
        for entry in entries {
            let mut config = Config::default();
            config.decision_hz = entry.decision_hz.unwrap_or(config.decision_hz);
            seats.configs.push(config);
            seats.programs.push(SeatProgram {
                command: entry.command,
                answer_limit,
                families: entry.families,
                pacts,
            });
        }
        Ok(seats)
    }
}

/// What the programs did, and the waste counters of their realms: information, never a score.
#[derive(Serialize)]
pub(super) struct Outcome {
    seats: Vec<SeatReport>,
    /// March reversals, idle army minutes and stuck unit minutes of each seat.
    waste: Vec<[u64; 3]>,
    /// The civilisation of each seat; none without a catalogue.
    civilisations: Vec<Option<String>>,
}

impl Outcome {
    pub async fn read(game: &HeadlessMatch) -> Result<Self, BoxError> {
        let seats = game.seat_reports().await;
        let players: Vec<_> = seats
            .iter()
            .map(|seat| aoe_core::PlayerId(seat.player))
            .collect();
        let (waste, civilisations) = game
            .gameplay()
            .inspect_scale_world(|world| {
                let name = |p| Some(world.civilisation_rules(p)?.name()?.to_owned());
                (
                    players.iter().map(|&p| world.march_waste(p)).collect(),
                    players.iter().map(|&p| name(p)).collect(),
                )
            })
            .await;
        Ok(Self {
            seats,
            waste,
            civilisations,
        })
    }
}

/// Forward the maintained player’s own decisions, including diplomacy.
struct Maintained(Box<dyn aoe_sdk::program::Player + Send + Sync>);

impl aoe_sdk::program::Player for Maintained {
    fn decide(
        &mut self,
        world: &aoe_sdk::World,
        events: &[aoe_sdk::Event],
        orders: &mut aoe_sdk::program::Orders,
    ) {
        self.0.decide(world, events, orders);
    }
}

pub fn play_seat(config: Option<&Path>, entry: Option<&str>) -> Result<(), BoxError> {
    if let Some(id) = entry {
        use aoe_ai::levels::{LEVELS, Play};
        let entry = LEVELS
            .iter()
            .find(|e| e.id == id)
            .ok_or("unknown maintained AI")?;
        match entry.play {
            Play::Brain(make) => aoe_sdk::program::play(&mut BrainPlayer(Brain::new(make())))?,
            Play::Player { make, .. } => aoe_sdk::program::play(&mut Maintained(make()))?,
            Play::Pool { .. } => return Err("expected a maintained AI".into()),
        }
        return Ok(());
    }
    let config = match config {
        Some(path) => serde_json::from_slice(&fs::read(path)?)?,
        None => Config::default(),
    };
    config.validate_against_default()?;
    aoe_sdk::program::play(&mut BrainPlayer(Brain::new(config)))?;
    Ok(())
}
