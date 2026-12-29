//! The private pack's sound list: which clip answers which cue, and how loud.
use super::{
    Error, Graph, Library, Recording, convert,
    cues::{NAMED, Source, TAUNTS},
    fail, number,
};
use crate::dat::de_civ::{Civ, Dat, Unit};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File},
    io::{Read, Seek, Write},
    path::Path,
};

/// A civilisation by its DAT slot, its name in our game and its name in the banks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    pub game: String,
    pub bank: String,
}

impl Voice {
    #[must_use]
    pub fn new(internal: &str) -> Self {
        let (game, bank) = match internal {
            "Indians" => ("Hindustanis", "Hindustanis"),
            "Incas" => ("Inca", internal),
            "Mayans" => ("Maya", internal),
            "Puru" => (internal, "Pauravas"),
            name => (name, name),
        };
        Self {
            game: game.into(),
            bank: bank.into(),
        }
    }
}

/// One cue's clips: the same for everybody, or by civilisation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(untagged)]
pub enum Set {
    Shared(Vec<usize>),
    Spoken(BTreeMap<String, Vec<usize>>),
}

/// Position in a unit's row: created, selected, attack, move, hit, die, work.
pub type Row = [Option<usize>; 7];

#[derive(Debug, Default, Serialize)]
pub struct Catalogue {
    /// File name, gain and seconds of every clip.
    pub clips: Vec<(String, f32, f64)>,
    pub sets: Vec<Set>,
    pub cues: BTreeMap<String, usize>,
    /// By DE unit number; `125:Persians` where a civilisation differs.
    pub units: BTreeMap<String, Row>,
    /// What could not be read; one odd recording must not cost all the others.
    #[serde(skip)]
    pub skipped: Vec<String>,
}

impl Catalogue {
    /// Write the list under its own hash and return its name.
    pub fn publish(&self, pack: &Path) -> Result<String, Error> {
        let json = serde_json::to_vec(self)?;
        let name = format!("sounds-{}.json", digest(&json));
        publish(&pack.join(&name), &json)?;
        Ok(name)
    }
}

fn digest(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex()[..32].to_owned()
}

/// Store a clip under its hash and return its name.
pub fn store(pack: &Path, bytes: &[u8], extension: &str) -> Result<String, Error> {
    let name = format!("sound-{}.{extension}", digest(bytes));
    publish(&pack.join(&name), bytes)?;
    Ok(name)
}

/// Replace a file only once its bytes are complete.
pub fn publish(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let draft = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::create_new(&draft)?;
    let result = file
        .write_all(bytes)
        .and_then(|()| fs::rename(&draft, path));
    if result.is_err() {
        let _ = fs::remove_file(draft);
    }
    Ok(result?)
}

/// Where the list comes from; `clip` stores a recording and returns its name and length.
struct Builder<'a, R> {
    library: &'a mut Library<R>,
    graph: &'a Graph,
    voices: &'a [Voice],
    pack: &'a Path,
    files: HashMap<u32, Option<(String, f64)>>,
    clips: HashMap<(u32, u32), usize>,
    sets: BTreeMap<Set, usize>,
    events: HashMap<BTreeSet<u32>, Option<usize>>,
    out: Catalogue,
}

/// Import every recording that the units and the named cues can play.
pub fn build<R: Read + Seek, B: AsRef<[u8]>>(
    library: &mut Library<R>,
    graph: &Graph,
    dat: &Dat<B>,
    voices: &[Voice],
    pack: &Path,
) -> Result<Catalogue, Error> {
    if voices.len() != dat.civs.len() {
        return Err(fail(
            0,
            format!("{} names for {} DAT slots", voices.len(), dat.civs.len()),
        ));
    }
    let mut builder = Builder {
        library,
        graph,
        voices,
        pack,
        files: HashMap::new(),
        clips: HashMap::new(),
        sets: BTreeMap::new(),
        events: HashMap::new(),
        out: Catalogue {
            skipped: graph.unread.clone(),
            ..Catalogue::default()
        },
    };
    for (name, source) in NAMED {
        let events = match *source {
            Source::Event(event) => BTreeSet::from([number(event)]),
            Source::Work(id) => {
                let slot = usize::from(dat.civs.len() > 1);
                let unit = dat.unit(slot, id)?;
                unit.map(|unit| work(dat, &unit)).unwrap_or_default()
            }
        };
        builder.named(name, &events)?;
    }
    for taunt in TAUNTS {
        let events = BTreeSet::from([number(&format!("Play_Taunt_{taunt:02}"))]);
        builder.named(&format!("taunt-{taunt}"), &events)?;
    }
    builder.units(dat)?;
    Ok(builder.out)
}

impl<R: Read + Seek> Builder<'_, R> {
    fn named(&mut self, name: &str, events: &BTreeSet<u32>) -> Result<(), Error> {
        if let Some(set) = self.set(events)? {
            self.out.cues.insert(name.into(), set);
        }
        Ok(())
    }

    fn units<B: AsRef<[u8]>>(&mut self, dat: &Dat<B>) -> Result<(), Error> {
        let slots = dat.civs.iter().map(Civ::unit_slots);
        for id in 0..slots.max().unwrap_or(0) {
            let mut rows = Vec::new();
            for civ in 0..dat.civs.len() {
                if let Some(unit) = dat.unit(civ, id)? {
                    let mut row = Row::default();
                    for (field, events) in row.iter_mut().zip(fields(dat, &unit)) {
                        *field = self.set(&events)?;
                    }
                    rows.push((civ, row));
                }
            }
            let mut counts = BTreeMap::<Row, usize>::new();
            for (_, row) in &rows {
                *counts.entry(*row).or_default() += 1;
            }
            let Some((common, _)) = counts.into_iter().max_by_key(|&(_, count)| count) else {
                continue;
            };
            if common != Row::default() {
                self.out.units.insert(id.to_string(), common);
            }
            for (civ, row) in rows {
                if row != common && civ > 0 {
                    let key = format!("{id}:{}", self.voices[civ].game);
                    self.out.units.insert(key, row);
                }
            }
        }
        Ok(())
    }

    fn set(&mut self, events: &BTreeSet<u32>) -> Result<Option<usize>, Error> {
        if let Some(&known) = self.events.get(events) {
            return Ok(known);
        }
        let mut spoken = false;
        for &event in events {
            // An unreadable event is reported by `clips`.
            spoken |= self.graph.by_civilisation(event).unwrap_or(false);
        }
        let set = if spoken {
            let mut civs = BTreeMap::new();
            for voice in self.voices {
                let clips = self.clips(events, &voice.bank)?;
                if !clips.is_empty() {
                    civs.insert(voice.game.clone(), clips);
                }
            }
            (!civs.is_empty()).then_some(Set::Spoken(civs))
        } else {
            let clips = self.clips(events, "")?;
            (!clips.is_empty()).then_some(Set::Shared(clips))
        };
        let index = set.map(|set| {
            *self.sets.entry(set).or_insert_with_key(|set| {
                self.out.sets.push(set.clone());
                self.out.sets.len() - 1
            })
        });
        self.events.insert(events.clone(), index);
        Ok(index)
    }

    fn clips(&mut self, events: &BTreeSet<u32>, civ: &str) -> Result<Vec<usize>, Error> {
        let mut out = BTreeSet::new();
        for &event in events {
            match self.graph.recordings(event, civ) {
                Ok(recordings) => {
                    for recording in recordings {
                        out.extend(self.clip(recording)?);
                    }
                }
                Err(error) => self.out.skipped.push(format!("event {event}: {error}")),
            }
        }
        Ok(out.into_iter().collect())
    }

    fn clip(&mut self, recording: Recording) -> Result<Option<usize>, Error> {
        let key = (recording.media, recording.decibels.to_bits());
        if let Some(&index) = self.clips.get(&key) {
            return Ok(Some(index));
        }
        if !self.files.contains_key(&recording.media) {
            let id = recording.media;
            let file = match self.library.recording(id)?.map(|b| convert(&b, id)) {
                Some(Ok(clip)) => {
                    let name = store(self.pack, &clip.bytes, clip.extension)?;
                    Some((name, clip.seconds))
                }
                Some(Err(error)) => {
                    self.out.skipped.push(format!("recording {id}: {error}"));
                    None
                }
                None => {
                    let line = format!("recording {id} is in no package");
                    self.out.skipped.push(line);
                    None
                }
            };
            self.files.insert(id, file);
        }
        let Some((name, seconds)) = self.files[&recording.media].clone() else {
            return Ok(None);
        };
        let gain = 10_f32.powf(recording.decibels / 20.0);
        let index = self.out.clips.len();
        let round = |value: f64| (value * 1000.0).round() / 1000.0;
        self.out
            .clips
            .push((name, (gain * 1000.0).round() / 1000.0, round(seconds)));
        self.clips.insert(key, index);
        Ok(Some(index))
    }
}

/// The events of each field of a `Row`.
fn fields<B: AsRef<[u8]>>(dat: &Dat<B>, unit: &Unit) -> [BTreeSet<u32>; 7] {
    let event = |id: u32| (id != 0).then_some(id).into_iter().collect();
    let hit = unit
        .combat
        .as_ref()
        .map_or_else(BTreeSet::new, |combat| first(dat, &combat.attack_graphics));
    let falls = unit.building.as_ref().map_or(-1, |b| b.graphics[2]);
    [
        event(unit.sounds.created),
        event(unit.sounds.selected),
        event(unit.sounds.attack),
        event(unit.sounds.moving),
        hit,
        first(dat, &[unit.dying, falls]),
        work(dat, unit),
    ]
}

/// The sounds of the first graphic that has any.
fn first<B: AsRef<[u8]>>(dat: &Dat<B>, graphics: &[i16]) -> BTreeSet<u32> {
    graphics
        .iter()
        .filter_map(|&id| dat.graphics.get(usize::try_from(id).ok()?)?.as_ref())
        .map(|graphic| graphic.sounds.clone())
        .find(|sounds| !sounds.is_empty())
        .unwrap_or_default()
}

/// The sounds of the graphic a unit works with.
fn work<B: AsRef<[u8]>>(dat: &Dat<B>, unit: &Unit) -> BTreeSet<u32> {
    let working: Vec<_> = (unit.tasks.iter().chain(&unit.shared_tasks))
        .map(|task| task.graphics[2])
        .collect();
    first(dat, &working)
}
