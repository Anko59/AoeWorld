//! Notes of the whole map, taken while a game plays: what a spectator's page far out is sent at that
//! tick, in the page's own messages. Later any page shows them without the game being played again
//! (docs/spectator.md).
use super::Result;
use crate::GameplayService;
use crate::gameplay::{Access, economy::overlaps};
use aoe_core::TileRect;
use aoe_protocol::{GameplayServerMessage as Message, subscription_windows};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
use tokio::sync::mpsc;

const NOTES: &str = "map.notes";
/// More messages than one view of the whole map has.
const VIEW_MESSAGES: usize = 1024;

/// Writes notes one after the other: tick, length, then the messages, packed. A game that is killed
/// leaves whole notes and at most one torn one.
pub(crate) struct NoteWriter(File);

impl NoteWriter {
    pub(crate) fn create(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder)?;
        Ok(Self(File::create_new(folder.join(NOTES))?))
    }

    pub(crate) fn write(&mut self, tick: u64, messages: &[Message]) -> Result<()> {
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(&postcard::to_allocvec(messages)?)?;
        let packed = packed.finish()?;
        let mut note = tick.to_le_bytes().to_vec();
        note.extend(u32::try_from(packed.len())?.to_le_bytes());
        note.extend(packed);
        self.0.write_all(&note)?;
        Ok(())
    }
}

/// The last note of `folder` not after `tick`.
pub(crate) fn note_at(folder: &Path, tick: u64) -> Result<Option<Vec<Message>>> {
    let mut file = File::open(folder.join(NOTES))?;
    let size = file.metadata()?.len();
    let (mut at, mut found) = (0, None);
    while at + 12 <= size {
        let (mut noted, mut length) = ([0; 8], [0; 4]);
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut noted)?;
        file.read_exact(&mut length)?;
        let length = u64::from(u32::from_le_bytes(length));
        if u64::from_le_bytes(noted) > tick || at + 12 + length > size {
            break;
        }
        found = Some((at + 12, length));
        at += 12 + length;
    }
    let Some((start, length)) = found else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    GzDecoder::new(file.take(length)).read_to_end(&mut bytes)?;
    Ok(Some(postcard::from_bytes(&bytes)?))
}

/// The message as an answer to the view a page asked for as `revision`.
fn answering(mut message: Message, asked: u64) -> Message {
    match &mut message {
        Message::Snapshot { revision, .. }
        | Message::WildlifeState { revision, .. }
        | Message::Projectiles { revision, .. }
        | Message::Holdings { revision, .. }
        | Message::MoveQueues { revision, .. }
        | Message::HierarchyAlerts { revision, .. } => *revision = asked,
        Message::FogState(fog) => fog.revision = asked,
        Message::Relics(view) => view.revision = asked,
        Message::Diplomacy(view) => view.revision = asked,
        _ => {}
    }
    message
}

/// What of a note a page looking at `region` is shown: one snapshot, made of every window the region
/// touches, and what belongs to no place. Fog stays as the page has it: a spectator sees all.
fn seen_from(note: &[Message], region: TileRect) -> Vec<Message> {
    let mut shown = Vec::new();
    let mut whole: Option<usize> = None;
    let mut known = std::collections::BTreeSet::new();
    for message in note {
        let Message::Snapshot {
            units, buildings, ..
        } = message
        else {
            if !matches!(message, Message::FogState(_)) {
                shown.push(message.clone());
            }
            continue;
        };
        let units = units
            .iter()
            .filter(|unit| region.contains(unit.position.tile_floor()))
            .cloned();
        // A building on the seam of two windows is in both.
        let buildings: Vec<_> = buildings
            .iter()
            .filter(|b| overlaps(b.footprint, region) && known.insert(b.id))
            .cloned()
            .collect();
        if let Some(Message::Snapshot {
            units: all,
            buildings: standing,
            ..
        }) = whole.and_then(|at| shown.get_mut(at))
        {
            all.extend(units);
            standing.extend(buildings);
            continue;
        }
        let units = units.collect();
        let mut first = message.clone();
        if let Message::Snapshot {
            units: all,
            buildings: standing,
            ..
        } = &mut first
        {
            (*all, *standing) = (units, buildings);
        }
        whole = Some(shown.len());
        shown.push(first);
    }
    shown
}

impl GameplayService {
    /// What a spectator of the whole map is sent now. It comes and goes between two ticks, so the
    /// match never has a watcher.
    pub(crate) async fn note(&self) -> Result<Vec<Message>> {
        let (sender, mut told) = mpsc::channel(VIEW_MESSAGES);
        let joined = self.register_access(Access::Spectate, sender).await;
        let (session, _) = joined.map_err(|_| "nobody can watch this match")?;
        let config = self.world.read().await.config();
        let whole = TileRect::from_xywh(0, 0, config.width_tiles, config.height_tiles);
        let mut note = Vec::new();
        let mut windows = 0;
        for window in subscription_windows(whole) {
            windows += 1;
            self.subscribe(session, windows, window, false).await;
            let view = std::iter::from_fn(|| told.try_recv().ok());
            // What is not of one place comes with every window; once is enough.
            note.extend(view.filter(|m| windows == 1 || matches!(m, Message::Snapshot { .. })));
        }
        self.disconnect(session).await;
        let seen = note
            .iter()
            .filter(|m| matches!(m, Message::Snapshot { .. }));
        if seen.count() as u64 != windows {
            return Err("a part of the map holds more units than one page may be sent".into());
        }
        Ok(note)
    }

    /// Sends a note to every page that watches, in place of what it was shown.
    pub(crate) async fn show_note(&self, note: &[Message]) {
        let pages: Vec<_> = {
            let sessions = self.sessions.lock().await;
            let asked = |s: &crate::gameplay::Session| Some((s.sender.clone(), s.subscription?));
            sessions.values().filter_map(asked).collect()
        };
        for (page, asked) in pages {
            for message in seen_from(note, asked.region) {
                if page.send(answering(message, asked.revision)).await.is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/notes.rs"]
mod tests;
