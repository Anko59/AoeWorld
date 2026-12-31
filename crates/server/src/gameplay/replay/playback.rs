//! Recording a game into a folder and playing it again as an ordinary match
//! without AIs: watchers connect to it like to any other game (#2433).
use super::game::{
    GameHeader, GameReader, GameRecorder, PlayedTick, Progress, RecordTo, save_before,
};
use super::notes::Note;
use super::{RecordedCommand, Result};
use crate::GameplayService;
use crate::civilisations::Civilisations;
use crate::gameplay::commands::queue::QueuedCommand;
use crate::gameplay::tick::IntakeOrder;
use aoe_core::TileRect;
use aoe_simulation::OrderIssuer;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// A recorded game being played, and where it is.
pub(crate) struct Playback {
    reader: GameReader,
    folder: PathBuf,
    /// The step read ahead, not yet taken by the tick.
    ready: Option<PlayedTick>,
    /// Runs without pause up to this tick.
    target: u64,
    ended: bool,
    /// The first tick whose world was not the recorded one.
    differs_at: Option<u64>,
    /// It went on from a save in its middle that is not the recorded world.
    from_save: bool,
}

/// Where a played recording is, for its watchers.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(crate) struct PlaybackState {
    pub(crate) start_tick: u64,
    pub(crate) ended: bool,
    pub(crate) seeking: bool,
    pub(crate) differs_at: Option<u64>,
    pub(crate) from_save: bool,
}

/// What the clock does with a match now.
pub(crate) enum Clock {
    /// An ordinary match: steps at its own pace.
    Match,
    Step {
        unpaced: bool,
    },
    Wait,
}

/// The recording side and the playing side; a match has at most one.
#[derive(Default)]
pub(crate) struct Tape {
    recorder: Mutex<Option<GameRecorder>>,
    playback: Mutex<Option<Playback>>,
    /// What the watchers are shown in place of the game that stands still.
    noted: Mutex<Option<Arc<Note>>>,
    /// Held while the game is put back to its start: a second whole world
    /// beside this one is enough.
    restarting: Arc<tokio::sync::Mutex<()>>,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

impl Tape {
    pub(in crate::gameplay) fn noted(&self) -> Option<Arc<Note>> {
        held(&self.noted).clone()
    }

    /// Shows `note` instead of the game, or the game again; returns what was shown before.
    pub(super) fn show(&self, note: Option<Arc<Note>>) -> Option<Arc<Note>> {
        std::mem::replace(&mut *held(&self.noted), note)
    }

    pub(super) fn records(&self) -> bool {
        held(&self.recorder).is_some()
    }

    pub(super) fn stepped(
        &self,
        tick: u64,
        commands: Vec<RecordedCommand>,
        world: &aoe_simulation::GameWorld,
    ) -> Result<()> {
        let mut recorder = held(&self.recorder);
        let Some(open) = recorder.as_mut() else {
            return Ok(());
        };
        let written = open.stepped(tick, commands, world.human_views(), || {
            world.canonical_hash()
        });
        // A full disk ends the recording, never the game.
        if written.is_err() {
            *recorder = None;
        }
        written
    }
}

impl GameplayService {
    /// Records this match from now on into the empty `folder`. The match that
    /// goes on is the returned one, restored from the save just written, so
    /// that playing starts from exactly the same world. Seat the players
    /// after this call.
    pub async fn recorded(
        self,
        to: &RecordTo,
        packages: &Path,
        cut: Option<TileRect>,
        civilisations: Option<&Civilisations>,
    ) -> Result<Self> {
        let folder = to.folder.as_path();
        std::fs::create_dir_all(folder)?;
        let hz = self.tick_hz().await;
        let card = self
            .save_game(folder.to_owned(), "start".to_owned())
            .await?;
        let service =
            Self::restored(folder, &card.id, packages, (hz, cut), None, civilisations).await?;
        let header = {
            let world = service.world.read().await;
            GameHeader {
                revision: to.revision.clone(),
                save: card.id,
                start_tick: world.tick().0,
                tick_hz: hz,
                initial_hash: world.canonical_hash(),
                cut,
            }
        };
        *held(&service.tape.recorder) = Some(GameRecorder::create(folder, header, to.marks)?);
        Ok(service)
    }

    /// Writes the end of the recording. A game that is killed has none and
    /// plays up to its last mark.
    pub async fn finish_recording(&self) -> Result<()> {
        let tick = self.world.read().await.tick().0;
        match held(&self.tape.recorder).take() {
            Some(recorder) => recorder.end(tick),
            None => Ok(()),
        }
    }

    pub(super) async fn restored(
        folder: &Path,
        save: &str,
        packages: &Path,
        (hz, cut): (u32, Option<TileRect>),
        opening: Option<&str>,
        civilisations: Option<&Civilisations>,
    ) -> Result<Self> {
        let opening = opening.map(str::to_owned);
        let save = folder.join(format!("{save}.save"));
        let packages = packages.to_owned();
        let civilisations = civilisations.cloned();
        let (service, _) = tokio::task::spawn_blocking(move || {
            let civilisations = civilisations.as_ref();
            Self::from_saved_cut(
                &save,
                &packages,
                (hz, cut),
                opening.as_deref(),
                civilisations,
            )
        })
        .await??;
        Ok(service)
    }

    /// The recorded game of `folder` at its first tick, played by the clock.
    pub async fn from_recorded_game(folder: &Path, packages: &Path) -> Result<Self> {
        let reader = GameReader::open(folder)?;
        let header = reader.header.clone();
        let service = Self::restored(
            folder,
            &header.save,
            packages,
            (header.tick_hz, header.cut),
            Some(&header.save),
            None,
        )
        .await?;
        {
            let world = service.world.read().await;
            if world.tick().0 != header.start_tick || world.canonical_hash() != header.initial_hash
            {
                let revision = header.revision;
                return Err(format!(
                    "this server restores another world than the one recorded by revision {revision}"
                )
                .into());
            }
        }
        service.plays(folder, reader, None);
        Ok(service)
    }

    /// The recorded game of `folder` from the last save before `tick` that was taken while it played.
    /// The orders are the recorded ones, the world is only nearly so: a save lets every unit go on
    /// with its job, but not from the middle of its step. So it says from the start that it differs,
    /// unless the recording holds the world of that tick and it is the same.
    pub async fn from_save_of_recorded_game(
        folder: &Path,
        packages: &Path,
        tick: u64,
    ) -> Result<Self> {
        let mut reader = GameReader::open(folder)?;
        let (at, save) = save_before(folder, reader.header.start_tick, tick)
            .ok_or("no save was taken before then while the game played")?;
        let reached = reader
            .skip_to(at)?
            .ok_or("the recording does not reach its save")?;
        let (hz, cut) = (reader.header.tick_hz, reader.header.cut);
        let service = Self::restored(
            folder,
            &save,
            packages,
            (hz, cut),
            Some(&reader.header.save),
            None,
        )
        .await?;
        let same = {
            let world = service.world.read().await;
            if world.tick().0 != at {
                return Err(format!("the save {save} is not of tick {at}").into());
            }
            let hash = reached.hash;
            hash.is_some_and(|hash| world.canonical_hash() == hash)
        };
        service.plays(folder, reader, (!same).then_some(at));
        if let Some(views) = reached.views {
            service.show_recorded_views(views);
        }
        Ok(service)
    }

    /// Lets `reader` give this match its orders from now on.
    fn plays(&self, folder: &Path, reader: GameReader, differs_at: Option<u64>) {
        *held(&self.tape.playback) = Some(Playback {
            reader,
            folder: folder.to_owned(),
            ready: None,
            target: 0,
            ended: false,
            differs_at,
            from_save: differs_at.is_some(),
        });
    }

    fn show_recorded_views(&self, views: Vec<aoe_simulation::HumanView>) {
        let mut shown = held(&self.human_views);
        shown.clear();
        // Keys no session has, in the recorded order.
        let first = u64::MAX - views.len() as u64;
        shown.extend((first..u64::MAX).zip(views));
    }

    /// The orders of the step the clock announced, when this match is played
    /// from a recording. The recorded people's views go with them: they choose
    /// what the simulation details.
    pub(in crate::gameplay) fn recorded_intake(&self) -> Option<Vec<IntakeOrder>> {
        let mut playback = held(&self.tape.playback);
        let step = playback.as_mut()?.ready.as_mut()?;
        let commands = std::mem::take(&mut step.commands);
        if let Some(views) = step.views.take() {
            self.show_recorded_views(views);
        }
        let person = |player| self.slots.iter().any(|s| s.human && s.player == player);
        let order = |command: RecordedCommand| IntakeOrder {
            session_id: u64::MAX,
            player: command.player,
            issuer: if person(command.player) {
                OrderIssuer::Player
            } else {
                OrderIssuer::RustAi
            },
            command: QueuedCommand::recorded(command.action).into_pending(),
        };
        Some(commands.into_iter().map(order).collect())
    }

    pub(crate) fn playback(&self) -> Option<PlaybackState> {
        held(&self.tape.playback)
            .as_ref()
            .map(|playback| PlaybackState {
                start_tick: playback.reader.header.start_tick,
                ended: playback.ended,
                seeking: playback.target > 0,
                differs_at: playback.differs_at,
                from_save: playback.from_save,
            })
    }

    /// Whether the clock stands: paused, and not on the way to a minute.
    pub(crate) fn stands(&self) -> bool {
        self.paused() && !self.playback().is_some_and(|playback| playback.seeking)
    }

    /// The right to put the played game back to its start, one at a time.
    pub(crate) fn restart(&self) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        self.tape.restarting.clone().try_lock_owned().ok()
    }

    /// The folder of the recorded game being played.
    pub(crate) fn recorded_folder(&self) -> Option<PathBuf> {
        held(&self.tape.playback)
            .as_ref()
            .map(|playback| playback.folder.clone())
    }

    /// The part of map `hash` the played game lies on, when it is not all of
    /// it: whoever serves that map to a watcher serves this part.
    pub(crate) fn recorded_part(&self, hash: &[u8; 32]) -> Option<TileRect> {
        if self.map_hash() != Some(*hash) {
            return None;
        }
        held(&self.tape.playback).as_ref()?.reader.header.cut
    }

    /// Runs on to `tick` as fast as the server can.
    pub(crate) fn play_to(&self, tick: u64) {
        if let Some(playback) = held(&self.tape.playback).as_mut() {
            playback.target = tick;
        }
    }

    /// Asked before every tick: a played game steps only when its next orders
    /// are known.
    pub(crate) async fn clock(&self) -> Clock {
        if held(&self.tape.playback).is_none() {
            return Clock::Match;
        }
        self.end_note().await;
        let tick = self.world.read().await.tick().0;
        let mut guard = held(&self.tape.playback);
        let Some(playback) = guard.as_mut() else {
            return Clock::Match;
        };
        if playback.target <= tick {
            playback.target = 0;
        }
        let step = Clock::Step {
            unpaced: playback.target > 0,
        };
        // Paused after it was read, before it was applied: still the next one.
        if playback.ready.is_some() {
            return step;
        }
        match playback.reader.step(tick) {
            Ok(Ok(played)) => {
                playback.ready = Some(played);
                step
            }
            Ok(Err(progress)) => {
                playback.ended = progress == Progress::Ended;
                playback.target = 0;
                Clock::Wait
            }
            Err(error) => {
                if !playback.ended {
                    tracing::error!(%error, "a recorded game cannot be read further");
                }
                playback.ended = true;
                playback.target = 0;
                Clock::Wait
            }
        }
    }

    /// Asked after every tick: compares the world with the recorded one.
    pub(crate) async fn check_playback(&self) {
        let Some(expected) = held(&self.tape.playback)
            .as_mut()
            .and_then(|playback| playback.ready.take())
            .and_then(|step| step.hash)
        else {
            return;
        };
        let (tick, hash) = {
            let world = self.world.read().await;
            (world.tick().0, world.canonical_hash())
        };
        if hash != expected
            && let Some(playback) = held(&self.tape.playback).as_mut()
            && playback.differs_at.is_none()
        {
            tracing::error!(tick, "the played game is no longer the recorded one");
            playback.differs_at = Some(tick);
        }
    }
}

#[cfg(test)]
#[path = "tests/playback.rs"]
mod tests;
