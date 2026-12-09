//! One run for one process to play, and how the parent hands it to a child.
use super::judge::Comparison;
use std::path::{Path, PathBuf};

/// What a measurement leaves out of what no person watches: a probe row of
/// the scale roadmap (#1370 B0), never a real game. Without a person seated
/// it changes nothing.
#[derive(clap::ValueEnum, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Unwatched {
    /// Row 1: the game as played.
    #[default]
    AsPlayed,
    /// Row 2: simulate all units as watched.
    AllWatched,
    /// Row 3: units no person watches do not move.
    Still,
    /// Row 4: as `still`, and the economy of land no person watches stops:
    /// no Steward visit, no villager job, no villager route.
    NoEconomy,
    /// Row 3a: as `still` for military units only (prices B3).
    StillArmies,
}

impl Unwatched {
    pub(super) fn probe(self) -> aoe_simulation::UnwatchedProbe {
        match self {
            Self::AsPlayed | Self::AllWatched => aoe_simulation::UnwatchedProbe::AsPlayed,
            Self::Still => aoe_simulation::UnwatchedProbe::Still,
            Self::NoEconomy => aoe_simulation::UnwatchedProbe::NoEconomy,
            Self::StillArmies => aoe_simulation::UnwatchedProbe::StillArmies,
        }
    }
}

/// One scenario at one worker count: everything a child needs to play it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Plan {
    pub package_directory: PathBuf,
    pub map_hash: String,
    /// The id of the scenario (`scenarios`).
    pub scenario: String,
    pub seats: usize,
    /// Ticks played, the scenario's own length unless a flag changed it.
    pub ticks: u64,
    pub seed: u64,
    /// The late-game scale a flag asked for, over the scenario's own.
    pub late_percent: Option<u32>,
    pub workers: usize,
    pub hash_every: u64,
    pub sample_every: u64,
    pub record_orders: bool,
    /// Ticks counted by Callgrind from the start of each window (`counted`); 0: none.
    pub count_slice: u64,
    /// A native child writes the world at each counted window's first tick beside its report
    /// (`counted`): the counted play then starts from it instead of replaying the lead-in.
    pub snapshot_out: bool,
    /// A counted child starts from this snapshot (`--snapshot-out` wrote it).
    pub snapshot_in: Option<PathBuf>,
    /// The directory of the nightly game's stage lists, for a `stage-…` scenario.
    pub stage_directory: PathBuf,
    /// The probe row played (`Unwatched`).
    pub unwatched: Unwatched,
}

impl Plan {
    /// The arguments that make `game-score` play this plan and write `out`.
    pub(super) fn child_args(&self, out: &Path) -> Vec<String> {
        let mut args = vec![
            "game-score".to_owned(),
            "--package-directory".into(),
            self.package_directory.display().to_string(),
            "--map-hash".into(),
            self.map_hash.clone(),
            "--scenario".into(),
            self.scenario.clone(),
            "--seats".into(),
            self.seats.to_string(),
            "--ticks".into(),
            self.ticks.to_string(),
            "--seed".into(),
            self.seed.to_string(),
            "--workers".into(),
            self.workers.to_string(),
            "--hash-every".into(),
            self.hash_every.to_string(),
            "--sample-every".into(),
            self.sample_every.to_string(),
            "--stage-directory".into(),
            self.stage_directory.display().to_string(),
            "--child".into(),
            out.display().to_string(),
        ];
        if let Some(percent) = self.late_percent {
            args.extend(["--late-percent".to_owned(), percent.to_string()]);
        }
        if !self.record_orders {
            args.push("--no-orders".into());
        }
        if self.count_slice > 0 {
            args.extend(["--count-slice".to_owned(), self.count_slice.to_string()]);
        }
        if self.snapshot_out {
            args.push("--snapshot-out".to_owned());
        }
        if let Some(path) = &self.snapshot_in {
            args.extend(["--snapshot-in".to_owned(), path.display().to_string()]);
        }
        if let Some(row) = clap::ValueEnum::to_possible_value(&self.unwatched)
            .filter(|_| self.unwatched != Unwatched::AsPlayed)
        {
            args.extend(["--unwatched".to_owned(), row.get_name().to_owned()]);
        }
        args
    }

    /// The replay that finds the exact first tick where `failed` differs:
    /// this plan at the base run's workers, hashed at every tick up to the
    /// coarse difference. One tick more than that tick: an order logged at
    /// tick T is applied by the call that makes tick T + 1, and its effect
    /// shows only then.
    pub(super) fn replay(&self, failed: &Comparison) -> Self {
        Self {
            ticks: failed
                .first_differing_tick
                .map_or(self.ticks, |tick| (tick + 1).min(self.ticks)),
            hash_every: 1,
            workers: failed.base_workers,
            ..self.clone()
        }
    }
}
