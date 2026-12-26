//! A whole game as one folder: a save of the world before its first recorded
//! tick, and `orders.jsonl`, the orders every tick applied. Playing
//! the orders on the save gives the same game again, tick for tick, on the
//! simulation that recorded it; a world hash now and then proves it.
//!
//! The file grows while the game runs, so a running game is watched by
//! following it (#2433).
use super::{RecordedCommand, Result};
use aoe_core::TileRect;
use aoe_simulation::HumanView;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

pub(crate) const ORDERS: &str = "orders.jsonl";

/// The name of a save taken at `tick` while the game played (`--save-every`).
pub(crate) fn save_name(tick: u64) -> String {
    format!("t{tick}")
}

/// The latest save of `folder` after `start` and not after `tick`: its tick and its id.
pub(crate) fn save_before(folder: &Path, start: u64, tick: u64) -> Option<(u64, String)> {
    let saves = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let id = name.strip_suffix(".save")?;
            let at = id.rsplit_once("-t")?.1.parse().ok()?;
            (at > start && at <= tick).then(|| (at, id.to_owned()))
        });
    saves.max()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameHeader {
    /// The source revision of the server that recorded; another one may play
    /// the same orders into a different game.
    pub revision: String,
    /// The save in the same folder the game starts from.
    pub save: String,
    pub start_tick: u64,
    pub tick_hz: u32,
    pub initial_hash: [u8; 32],
    /// The part of the map played on, in the map's own tiles.
    pub cut: Option<TileRect>,
}

/// Where a game is recorded, by which build.
#[derive(Clone, Debug)]
pub struct RecordTo {
    /// Empty or new, one per game.
    pub folder: PathBuf,
    pub revision: String,
    pub marks: Marks,
}

/// One line of `orders.jsonl`. A tick without orders writes nothing.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GameRow {
    Header(GameHeader),
    /// The people's views from this tick on: they choose which units are
    /// simulated in detail.
    Views {
        tick: u64,
        views: Vec<HumanView>,
    },
    /// The orders applied before the step of `tick`, in their order.
    Orders {
        tick: u64,
        commands: Vec<RecordedCommand>,
    },
    /// The world after the step to `tick`.
    Reached {
        tick: u64,
        hash: Option<[u8; 32]>,
    },
    End {
        tick: u64,
    },
}

impl GameRow {
    /// The tick whose step this row belongs to.
    fn step(&self) -> u64 {
        match self {
            Self::Header(_) => 0,
            Self::Views { tick, .. } | Self::Orders { tick, .. } => *tick,
            Self::Reached { tick, .. } => tick.saturating_sub(1),
            Self::End { tick } => *tick,
        }
    }
}

/// How often a row says how far the game is, and how often it proves it.
#[derive(Clone, Copy, Debug)]
pub struct Marks {
    pub reached_every: u64,
    /// Zero writes no hash: a hash reads the whole world.
    pub hash_every: u64,
}
impl Default for Marks {
    fn default() -> Self {
        Self {
            reached_every: 10,
            hash_every: 600,
        }
    }
}

pub(crate) struct GameRecorder {
    file: BufWriter<File>,
    marks: Marks,
    views: Vec<HumanView>,
}

impl GameRecorder {
    pub(crate) fn create(folder: &Path, header: GameHeader, marks: Marks) -> Result<Self> {
        let mut recorder = Self {
            file: BufWriter::new(File::create_new(folder.join(ORDERS))?),
            marks,
            views: Vec::new(),
        };
        recorder.row(&GameRow::Header(header))?;
        recorder.file.flush()?;
        Ok(recorder)
    }

    fn row(&mut self, row: &GameRow) -> Result<()> {
        serde_json::to_writer(&mut self.file, row)?;
        self.file.write_all(b"\n")?;
        Ok(())
    }

    /// Writes what the step from `tick` ran with; `hash` is asked only when due.
    pub(crate) fn stepped(
        &mut self,
        tick: u64,
        commands: Vec<RecordedCommand>,
        views: &[HumanView],
        hash: impl FnOnce() -> [u8; 32],
    ) -> Result<()> {
        if self.views != views {
            self.views = views.to_vec();
            self.row(&GameRow::Views {
                tick,
                views: views.to_vec(),
            })?;
        }
        if !commands.is_empty() {
            self.row(&GameRow::Orders { tick, commands })?;
        }
        let reached = tick + 1;
        let due = |every: u64| every > 0 && reached.is_multiple_of(every);
        let hash = due(self.marks.hash_every).then(hash);
        if hash.is_some() || due(self.marks.reached_every) {
            self.row(&GameRow::Reached {
                tick: reached,
                hash,
            })?;
            // A follower sees whole marks: everything up to the last one.
            self.file.flush()?;
        }
        Ok(())
    }

    pub(crate) fn end(mut self, tick: u64) -> Result<()> {
        self.row(&GameRow::End { tick })?;
        self.file.flush()?;
        self.file.get_ref().sync_all()?;
        Ok(())
    }
}

/// What one tick of a played recording needs.
#[derive(Default)]
pub(crate) struct PlayedTick {
    pub(crate) commands: Vec<RecordedCommand>,
    pub(crate) views: Option<Vec<HumanView>>,
    /// The recorded world after this tick, when it was written down.
    pub(crate) hash: Option<[u8; 32]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Progress {
    /// The game itself is not further than this yet.
    Waiting,
    Ended,
}

/// Reads a recording tick by tick, also while it is still being written.
pub(crate) struct GameReader {
    rows: BufReader<File>,
    /// A line the game has not finished writing.
    partial: String,
    /// Rows read ahead, up to the last mark.
    ahead: VecDeque<GameRow>,
    pub(crate) header: GameHeader,
    /// The steps before this tick are complete in the file.
    reached: u64,
    ended: bool,
}

impl GameReader {
    pub(crate) fn open(folder: &Path) -> Result<Self> {
        let mut rows = BufReader::new(File::open(folder.join(ORDERS))?);
        let mut line = String::new();
        rows.read_line(&mut line)?;
        let GameRow::Header(header) = serde_json::from_str(&line)? else {
            return Err("a recording starts with its header".into());
        };
        Ok(Self {
            rows,
            partial: String::new(),
            ahead: VecDeque::new(),
            reached: header.start_tick,
            header,
            ended: false,
        })
    }

    fn read_row(&mut self) -> Result<Option<GameRow>> {
        self.rows.read_line(&mut self.partial)?;
        if !self.partial.ends_with('\n') {
            return Ok(None);
        }
        let row = serde_json::from_str(&self.partial)?;
        self.partial.clear();
        Ok(Some(row))
    }

    /// Passes over every step before `tick`: the views that count from there on, and the recorded
    /// world at `tick` when it was written down. None when the file does not reach `tick` yet.
    pub(crate) fn skip_to(&mut self, tick: u64) -> Result<Option<PlayedTick>> {
        let mut at = PlayedTick::default();
        while self.reached < tick && !self.ended {
            let Some(row) = self.read_row()? else {
                return Ok(None);
            };
            if let GameRow::Reached { tick, .. } | GameRow::End { tick } = &row {
                self.reached = *tick;
                self.ended = matches!(row, GameRow::End { .. });
            }
            match row {
                GameRow::Reached { tick: to, hash } if to == tick => at.hash = hash,
                // A mark says how far the game is only now and then: what it closes lies on both
                // sides of `tick`.
                row if row.step() >= tick => self.ahead.push_back(row),
                GameRow::Views { views, .. } => at.views = Some(views),
                _ => {}
            }
        }
        Ok((self.reached >= tick).then_some(at))
    }

    /// Everything of the step from `tick`, or why there is none (yet).
    pub(crate) fn step(&mut self, tick: u64) -> Result<std::result::Result<PlayedTick, Progress>> {
        while self.reached <= tick && !self.ended {
            let Some(row) = self.read_row()? else {
                return Ok(Err(Progress::Waiting));
            };
            if let GameRow::Reached { tick, .. } | GameRow::End { tick } = &row {
                self.reached = *tick;
                self.ended = matches!(row, GameRow::End { .. });
            }
            self.ahead.push_back(row);
        }
        if self.reached <= tick {
            return Ok(Err(Progress::Ended));
        }
        let mut played = PlayedTick::default();
        while self.ahead.front().is_some_and(|row| row.step() <= tick) {
            match self.ahead.pop_front() {
                Some(GameRow::Views { views, .. }) => played.views = Some(views),
                Some(GameRow::Orders { tick: at, commands }) => {
                    if at != tick {
                        return Err("the recording skips a tick's orders".into());
                    }
                    played.commands = commands;
                }
                Some(GameRow::Reached { hash, .. }) => played.hash = hash,
                _ => {}
            }
        }
        Ok(Ok(played))
    }
}

#[cfg(test)]
#[path = "tests/game.rs"]
mod tests;
