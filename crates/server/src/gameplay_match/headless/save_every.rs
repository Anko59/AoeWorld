//! `ai-games --save-every` and `--note-every`: ordinary saves and notes of the map while a match plays,
//! to go straight to any moment of it later (docs/spectator.md) or to start other games from its middle
//! (docs/ai-league.md).
use super::{HeadlessError, HeadlessMatch};
use crate::replay::{notes::NoteWriter, save_name};
use std::path::{Path, PathBuf};

/// What a match keeps of itself while it plays, each with the ticks between two of them.
#[derive(Default)]
pub(super) struct Kept {
    saves: Option<(u64, PathBuf)>,
    notes: Option<(u64, NoteWriter)>,
}

fn checked(ticks: u64) -> Result<u64, HeadlessError> {
    match ticks {
        0 => Err(HeadlessError("at least one tick has to pass".into())),
        ticks => Ok(ticks),
    }
}

impl HeadlessMatch {
    /// Saves the match into `folder` at every multiple of `ticks` from now on, each file named by its
    /// tick (`…-t3000.save`). Saving only reads the match: the game stays the same.
    pub async fn save_every(&self, ticks: u64, folder: &Path) -> Result<(), HeadlessError> {
        self.kept.lock().await.saves = Some((checked(ticks)?, folder.to_owned()));
        Ok(())
    }

    /// Notes the whole map into `folder` at every multiple of `ticks` from now on, for a page to show
    /// it without the game being played again.
    pub async fn note_every(&self, ticks: u64, folder: &Path) -> Result<(), HeadlessError> {
        let notes = NoteWriter::create(folder)
            .map_err(|error| HeadlessError(format!("notes of the map: {error}")))?;
        self.kept.lock().await.notes = Some((checked(ticks)?, notes));
        Ok(())
    }

    /// Keeps what is due. A full disk ends the saves or the notes, never the game.
    pub(super) async fn keep(&self) {
        let mut kept = self.kept.lock().await;
        if kept.saves.is_none() && kept.notes.is_none() {
            return;
        }
        let (tick, _) = self.gameplay.tick_and_units().await;
        if let Some((_, folder)) = kept.saves.as_ref().filter(|k| tick.is_multiple_of(k.0))
            && let Err(error) = self
                .gameplay
                .save_game(folder.clone(), save_name(tick))
                .await
        {
            tracing::error!(%error, tick, "a match is no longer saved while it plays");
            kept.saves = None;
        }
        if let Some((_, notes)) = kept.notes.as_mut().filter(|k| tick.is_multiple_of(k.0)) {
            let written = match self.gameplay.note().await {
                Ok(note) => notes.write(tick, &note),
                Err(error) => Err(error),
            };
            if let Err(error) = written {
                tracing::error!(%error, tick, "the map is no longer noted while its match plays");
                kept.notes = None;
            }
        }
    }
}
