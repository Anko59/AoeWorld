//! Notes of the whole map, taken while a game plays: what a spectator far out sees at that tick.
//! Later any page shows them without the game being played again (docs/spectator.md).
use super::Result;
use crate::GameplayService;
use crate::gameplay::{Session, Slot, Subscription, sight::Sight};
use crate::gameplay::{
    diplomacy, economy, fanout::subscription::Delivery, minimap, relics, wildlife,
};
use aoe_core::{Tick, TileRect, WorldPosition};
use aoe_protocol::{
    AnimalState, FogState, GameplayBuildingState, GameplayPlayerState,
    GameplayServerMessage as Message, GameplayUnitState, ProjectileState,
};
use aoe_simulation::GameWorld;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::Arc,
};

const NOTES: &str = "map.notes";

/// All a spectator can see of a world at one tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Note {
    tick: Tick,
    units: Vec<GameplayUnitState>,
    buildings: Vec<GameplayBuildingState>,
    animals: Vec<AnimalState>,
    /// Each with where it was in its flight.
    projectiles: Vec<(WorldPosition, ProjectileState)>,
    /// The first seat, whose panel a spectator starts with.
    players: Vec<GameplayPlayerState>,
    /// What belongs to no place: land, scores, small map, relics.
    everywhere: Vec<Message>,
}

impl Note {
    /// Reads the world only: no page watches, so the game stays the same.
    fn of(world: &GameWorld, slots: &[Slot]) -> Option<Self> {
        let first = slots.first()?;
        let config = world.config();
        let whole = TileRect::from_xywh(0, 0, config.width_tiles, config.height_tiles);
        let player = first.player;
        let sight = Sight { player, all: true };
        let tick = world.tick();
        let units = economy::query_units(world, whole, first.primary_unit_id, sight);
        let state = |unit| economy::unit_state(world, unit).for_viewer(player);
        let (buildings, _) = economy::first_buildings(world, sight, whole, false, usize::MAX);
        let land = world.land_control_seen(player, true);
        let scores = diplomacy::scores::Scores::new(world, slots);
        let seats = diplomacy::view(world, slots, player, 0, false, Some(&scores));
        let found = relics::view(world, sight, 0, whole, relics::markers(world));
        let places: BTreeMap<_, _> = world
            .projectiles()
            .map(|p| (p.id, p.position(tick)))
            .collect();
        let flying = wildlife::projectiles(world, whole, sight).into_iter();
        let mut everywhere = vec![
            economy::holdings::message(&land, 0, tick),
            diplomacy::replacement(player, 0, seats.as_ref()),
            minimap::overview(world, sight),
        ];
        everywhere.extend(found.map(Message::Relics));
        Some(Self {
            tick,
            units: units.iter().map(state).collect(),
            buildings: buildings.into_values().collect(),
            animals: wildlife::animals(world, whole, sight),
            projectiles: flying.map(|p| (places[&p.id], p)).collect(),
            players: economy::player(world, player).into_iter().collect(),
            everywhere,
        })
    }

    /// This note as the answer to the view a page asked for. Far out a page holds every building of
    /// the map, as in a live game: its region may be narrower than the map.
    fn seen_from(&self, asked: Subscription) -> Vec<Message> {
        let Subscription {
            revision, region, ..
        } = asked;
        let tick = self.tick;
        let here = |at: WorldPosition| region.contains(at.tile_floor());
        let within =
            |b: &&GameplayBuildingState| !asked.unit_zoom || economy::overlaps(b.footprint, region);
        let units = self.units.iter().filter(|u| here(u.position));
        let buildings = self.buildings.iter().filter(within);
        let mut shown = Message::view(
            (revision, tick),
            &units.copied().collect::<Vec<_>>(),
            &self.players,
            &buildings.cloned().collect::<Vec<_>>(),
        );
        // Before the animals and relics: it says whose view they are remembered for.
        shown.push(Message::FogState(FogState {
            revision,
            tick,
            region,
            disabled: true,
            tiles: Vec::new(),
            overview: Vec::new(),
        }));
        let animals = self.animals.iter().filter(|a| here(a.position));
        shown.push(Message::WildlifeState {
            revision,
            tick,
            animals: animals.copied().collect(),
        });
        let flying = self.projectiles.iter();
        let flying = flying.filter(|(at, _)| here(*at)).map(|(_, p)| *p);
        shown.push(Message::Projectiles {
            revision,
            tick,
            projectiles: flying.collect(),
        });
        for message in &self.everywhere {
            let mut message = message.clone();
            match &mut message {
                Message::Holdings { revision: of, .. } => *of = revision,
                Message::Relics(view) => view.revision = revision,
                Message::Diplomacy(view) => view.revision = revision,
                _ => {}
            }
            shown.push(message);
        }
        shown
    }

    /// Sends a page its part, when it said where it looks.
    pub(in crate::gameplay) fn show(&self, session: &mut Session) {
        if let Some(asked) = session.asked.take().or(session.subscription) {
            session.subscription = Some(asked);
            let view = self.seen_from(asked);
            let delivery = &mut session.subscription_delivery;
            // A page that is gone is taken off by its own connection.
            Delivery::offer(delivery, &session.sender, Box::new(view.into_iter()));
        }
    }
}

/// Writes notes one after the other: tick, length, then the note, packed. A game that is killed
/// leaves whole notes and at most one torn one.
pub(crate) struct NoteWriter(File);

impl NoteWriter {
    pub(crate) fn create(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder)?;
        Ok(Self(File::create_new(folder.join(NOTES))?))
    }

    pub(crate) fn write(&mut self, note: &Note) -> Result<()> {
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(&postcard::to_allocvec(note)?)?;
        let packed = packed.finish()?;
        let mut row = note.tick.0.to_le_bytes().to_vec();
        row.extend(u32::try_from(packed.len())?.to_le_bytes());
        row.extend(packed);
        self.0.write_all(&row)?;
        Ok(())
    }
}

/// The last note of `folder` not after `tick`.
pub(crate) fn note_at(folder: &Path, tick: u64) -> Result<Option<Note>> {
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

impl GameplayService {
    pub(crate) async fn note(&self) -> Result<Note> {
        let world = self.world.read().await;
        Ok(Note::of(&world, &self.slots).ok_or("a match without seats has no watchers")?)
    }

    /// Shows every page `note` in place of the game, which stands still, until the game goes on. A
    /// page takes only what is newer than what it has, so for the first note, and for an earlier one,
    /// the pages connect again, which they do by themselves.
    pub(crate) async fn show_note(&self, mut note: Note) {
        // Recorded diplomacy carries the labels the recording machine knew.
        let names = self.seat_names();
        for message in &mut note.everywhere {
            if let Message::Diplomacy(view) = message {
                for seat in &mut view.seats {
                    if let Some(name) = names.get(&seat.player) {
                        seat.name = Some(name.clone());
                    }
                }
            }
        }
        let note = Arc::new(note);
        let mut sessions = self.sessions.lock().await;
        let before = self.tape.show(Some(note.clone()));
        if before.is_some_and(|before| before.tick <= note.tick) {
            for session in sessions.values_mut() {
                note.show(session);
            }
        } else {
            sessions.clear();
        }
    }

    /// Before the game goes on: pages that hold a note connect again and see the game.
    pub(super) async fn end_note(&self) {
        if self.tape.noted().is_some() {
            let mut sessions = self.sessions.lock().await;
            self.tape.show(None);
            sessions.clear();
        }
    }
}

#[cfg(test)]
#[path = "tests/notes.rs"]
mod tests;
