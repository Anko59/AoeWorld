//! Bank objects: an event plays a container, which holds sounds, each with its volume.
use super::{Error, FORMAT, array, fail, number, slice, u32_at};
use std::collections::{BTreeSet, HashMap};

const SOUND: u8 = 2;
const ACTION: u8 = 3;
const EVENT: u8 = 4;
const RANDOM: u8 = 5;
const SWITCH: u8 = 6;
const MIXER: u8 = 7;
const BUS: u8 = 8;
const LAYERS: u8 = 9;
const PLAY: u8 = 4;
/// Property numbers in decibels: a node's volume and make-up gain, a bus's own volume.
const VOLUME: u8 = 0;
const BUS_VOLUME: u8 = 4;
const MAKE_UP_GAIN: u8 = 5;
const MAX_DEPTH: usize = 32;

struct Object {
    kind: u8,
    body: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recording {
    pub media: u32,
    /// Everything the game's mix adds on the way out, in decibels.
    pub decibels: f32,
}

struct Head {
    bus: u32,
    parent: u32,
    decibels: f32,
}

#[derive(Default)]
pub struct Graph {
    /// The number of the switch that chooses a civilisation's voice.
    voice_switch: u32,
    objects: HashMap<u32, Object>,
    children: HashMap<u32, Vec<u32>>,
    /// Nodes that name no parent the reader understands.
    pub(super) unread: Vec<String>,
}

impl Graph {
    pub(super) fn new(voice_switch: &str) -> Self {
        Self {
            voice_switch: number(voice_switch),
            ..Self::default()
        }
    }

    pub(super) fn add(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let mut at = 4;
        for _ in 0..u32_at(bytes, 0)? {
            let kind = slice(bytes, at, 1, FORMAT)?[0];
            let len = u32_at(bytes, at + 1)? as usize;
            let body = slice(bytes, at + 5, len, FORMAT)?;
            if matches!(kind, SOUND..=LAYERS) {
                self.objects.entry(u32_at(body, 0)?).or_insert(Object {
                    kind,
                    body: body.to_vec(),
                });
            }
            at += 5 + len;
        }
        Ok(())
    }

    /// A node names its parent; the parent's own list lies behind fields of changing length.
    pub(super) fn link(&mut self) {
        self.children.clear();
        self.unread.clear();
        for (&id, object) in &self.objects {
            match head(object) {
                Some(Ok(head)) => self.children.entry(head.parent).or_default().push(id),
                Some(Err(error)) => self.unread.push(format!("object {id}: {error}")),
                None => {}
            }
        }
        for ids in self.children.values_mut() {
            ids.sort_unstable();
        }
    }

    /// The recordings an event may play for a civilisation, in a fixed order.
    pub fn recordings(&self, event: u32, civilisation: &str) -> Result<Vec<Recording>, Error> {
        let mut media = BTreeSet::new();
        for target in self.targets(event)? {
            self.collect(target, number(civilisation), MAX_DEPTH, &mut media)?;
        }
        media
            .into_iter()
            .map(|(media, sound)| {
                Ok(Recording {
                    media,
                    decibels: self.decibels(sound)?,
                })
            })
            .collect()
    }

    /// Whether the event speaks differently for each civilisation.
    pub fn by_civilisation(&self, event: u32) -> Result<bool, Error> {
        let (mut open, mut seen) = (self.targets(event)?, BTreeSet::new());
        while let Some(id) = open.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(Object { kind: SWITCH, body }) = self.objects.get(&id)
                && self.choice(id, body)?.is_some()
            {
                return Ok(true);
            }
            open.extend(self.children.get(&id).into_iter().flatten());
        }
        Ok(false)
    }

    fn targets(&self, event: u32) -> Result<Vec<u32>, Error> {
        let Some(Object { kind: EVENT, body }) = self.objects.get(&event) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for index in 0..usize::from(slice(body, 11, 1, FORMAT)?[0]) {
            let id = u32_at(body, 12 + index * 4)?;
            if let Some(Object { kind: ACTION, body }) = self.objects.get(&id)
                && slice(body, 5, 1, FORMAT)?[0] == PLAY
            {
                out.push(u32_at(body, 6)?);
            }
        }
        Ok(out)
    }

    fn collect(
        &self,
        id: u32,
        civilisation: u32,
        depth: usize,
        out: &mut BTreeSet<(u32, u32)>,
    ) -> Result<(), Error> {
        let Some(object) = self.objects.get(&id) else {
            return Ok(());
        };
        if depth == 0 {
            return Err(fail(0, format!("object {id} is nested too deeply")));
        }
        if object.kind == SOUND {
            out.insert((u32_at(&object.body, 9)?, id));
            return Ok(());
        }
        let chosen = (object.kind == SWITCH)
            .then(|| self.choice(id, &object.body))
            .transpose()?
            .flatten();
        let children = match &chosen {
            Some((default, branches)) => branches
                .get(&civilisation)
                .or_else(|| branches.get(default)),
            None => self.children.get(&id),
        };
        for &child in children.into_iter().flatten() {
            self.collect(child, civilisation, depth - 1, out)?;
        }
        Ok(())
    }

    /// The branches of a container that switches on the civilisation.
    #[allow(clippy::type_complexity)]
    fn choice(&self, id: u32, body: &[u8]) -> Result<Option<(u32, HashMap<u32, Vec<u32>>)>, Error> {
        let Some(children) = self.children.get(&id) else {
            return Ok(None);
        };
        // The switch group stands ten bytes before the list of all children.
        let count = u32::try_from(children.len()).unwrap_or(u32::MAX);
        let list = (10..body.len().saturating_sub(4 + children.len() * 4)).find(|&at| {
            u32_at(body, at).is_ok_and(|n| n == count)
                && (0..children.len()).all(|n| {
                    u32_at(body, at + 4 + n * 4).is_ok_and(|c| children.binary_search(&c).is_ok())
                })
        });
        let Some(list) = list else { return Ok(None) };
        if u32_at(body, list - 9)? != self.voice_switch {
            return Ok(None);
        }
        let default = u32_at(body, list - 5)?;
        let mut at = list + 4 + children.len() * 4;
        let mut branches = HashMap::new();
        for _ in 0..u32_at(body, at)? {
            let (value, len) = (u32_at(body, at + 4)?, u32_at(body, at + 8)? as usize);
            if len > children.len() {
                return Err(fail(at, format!("{len} children in a branch of {id}")));
            }
            let ids = (0..len)
                .map(|n| u32_at(body, at + 12 + n * 4))
                .collect::<Result<_, _>>()?;
            branches.insert(value, ids);
            at += 8 + len * 4;
        }
        Ok(Some((default, branches)))
    }

    fn decibels(&self, sound: u32) -> Result<f32, Error> {
        let (mut total, mut id, mut bus) = (0.0, sound, 0);
        for _ in 0..MAX_DEPTH {
            let Some(head) = self.objects.get(&id).and_then(head).transpose()? else {
                break;
            };
            total += head.decibels;
            if bus == 0 {
                bus = head.bus;
            }
            id = head.parent;
        }
        for _ in 0..MAX_DEPTH {
            let Some(Object { kind: BUS, body }) = self.objects.get(&bus) else {
                break;
            };
            let parent = u32_at(body, 4)?;
            // The master bus names its output device where others end their header.
            let at = if parent == 0 { 12 } else { 8 };
            total += volume(body, at, &[VOLUME, BUS_VOLUME, MAKE_UP_GAIN])?;
            bus = parent;
        }
        if !total.is_finite() || total.abs() > 96.0 {
            return Err(fail(0, format!("volume {total} dB of sound {sound}")));
        }
        Ok(total)
    }
}

fn head(object: &Object) -> Option<Result<Head, Error>> {
    let at = match object.kind {
        SOUND => 22,
        RANDOM | SWITCH | MIXER | LAYERS => 4,
        _ => return None,
    };
    Some((|| {
        let body = &object.body;
        let [_, effects, _, metadata] = array(body, at)?;
        if effects != 0 || metadata != 0 {
            return Err(fail(at, "effects on a sound node are not supported"));
        }
        Ok(Head {
            bus: u32_at(body, at + 4)?,
            parent: u32_at(body, at + 8)?,
            decibels: volume(body, at + 13, &[VOLUME, MAKE_UP_GAIN])?,
        })
    })())
}

fn volume(body: &[u8], at: usize, wanted: &[u8]) -> Result<f32, Error> {
    let count = usize::from(slice(body, at, 1, FORMAT)?[0]);
    let mut total = 0.0;
    for (index, property) in slice(body, at + 1, count, FORMAT)?.iter().enumerate() {
        if wanted.contains(property) {
            total += f32::from_le_bytes(array(body, at + 1 + count + index * 4)?);
        }
    }
    Ok(total)
}
