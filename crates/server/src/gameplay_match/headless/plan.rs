use crate::civilisations::Civilisations;
use std::path::PathBuf;

/// How a headless match starts.
#[derive(Clone, Debug)]
pub struct HeadlessPlan {
    /// The directory that holds the map package (`<hash>.json` and its pages).
    pub package_directory: PathBuf,
    /// The package to play on, by its content hash (64 hex digits).
    pub map_hash: String,
    /// Seats, all played by the Rust AI.
    pub seats: usize,
    /// Seeds the village layout, as `seed` of `POST /match`.
    pub seed: u64,
    /// The late-game recipe (`late_game.rs`) at this scale in percent (0 and
    /// 100 keep the owner's shapes), seeded around every village before the
    /// first tick. `None` is a fresh start.
    pub late_game_percent: Option<u32>,
    /// Keep the orders the seats had applied (`HeadlessMatch::order_log`). It
    /// costs one serialization per order on the tick path: off, a run is timed
    /// as a live server runs.
    pub record_orders: bool,
    /// Slot 0 is a scripted person instead of an AI: it watches like a browser
    /// and gives a few orders, by tick number (`human.rs`).
    pub human: bool,
    /// The catalogue of the game: a new game deals every seat a civilisation of it, and every
    /// file the game writes names them by id. `None` plays the general civilisation.
    pub civilisations: Option<Civilisations>,
}
